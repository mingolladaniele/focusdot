//! Windows shell of focusdot: the hidden tray and single-instance windows, the tray popup
//! (prototype P, Glance style: acrylic, opens on hover or click) drawn with Direct2D, hidden
//! EDIT controls that hold the preset form text, toasts and the tray menu.

mod gfx;
mod sys;
mod ui;

use std::cell::RefCell;
use std::time::{Instant, SystemTime};

use windows::core::{w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, DeleteObject, EndPaint, InvalidateRect, ScreenToClient, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, FF_DONTCARE, FW_NORMAL, HBRUSH, HFONT, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{
    EM_GETSEL, EM_SETSEL, MARGINS, TTTOOLINFOW, TOOLTIPS_CLASSW, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW, TTM_SETMAXTIPWIDTH,
    TTS_ALWAYSTIP, TTS_NOPREFIX,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, SetWindowSubclass, Shell_NotifyIconGetRect, Shell_NotifyIconW, NIF_ICON,
    NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetClientRect,
    GetMessageW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, KillTimer, LoadCursorW,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SendMessageW, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, TrackPopupMenuEx,
    TranslateMessage, ASFW_ANY, CW_USEDEFAULT, ES_AUTOHSCROLL, HICON, HMENU,
    HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG,
    SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNA, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_TOPALIGN, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLEAR, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_COPYDATA,
    WM_CUT, WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_PAINT, WM_PASTE, WM_SETCURSOR,
    WM_SETFOCUS, WM_SETFONT, WM_TIMER, WM_UNDO, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_OVERLAPPED, WS_POPUP, WS_TABSTOP,
};

use focusdot::core::{data_dir, Core, WallClock};
use focusdot::layout::{clamp_content_height, icon_edge, popup_anchor, popup_near_icon, Rect};
use focusdot::presets::Preset;
use focusdot::timer::TimerSnapshot;
use focusdot::tray_model::{
    menu_model, render_icon, tray_icon_size, tray_look, tray_tooltip, Node, TrayLook,
};
use focusdot::view::{self, Command};

use gfx::{Gfx, Prim, R};
use sys::{wide, IDENTIFIER};
use ui::{Frame, Hit, Model, Ui, View};

const WM_TRAY: u32 = WM_APP + 1;
/// Posted by an EDIT subclass: wparam = virtual key, lparam = field index | shift << 8.
const WM_EDIT_KEY: u32 = WM_APP + 2;
/// Re-layout and repaint later (posted from places that cannot borrow the app).
const WM_REFRESH: u32 = WM_APP + 3;
/// Show the popup pinned (second launch).
const WM_SHOW_MAIN: u32 = WM_APP + 4;
const WM_REFIT: u32 = WM_APP + 5;
const TRAY_ID: u32 = 1;
const TIMER_TICK: usize = 1;
const TIMER_DISARM: usize = 2;
const TIMER_ANIM: usize = 3;
const TIMER_HOVER: usize = 4;
const TIMER_LEAVE: usize = 5;
/// Glance: the popup opens after the cursor rests 400 ms on the icon and closes 300 ms after
/// it leaves both the icon and the popup.
const HOVER_OPEN_MS: u32 = 400;
const HOVER_CLOSE_MS: u64 = 300;
const POPUP_MARGIN: f64 = 12.0;
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
const NIN_POPUPCLOSE: u32 = NIN_SELECT + 7;
const SINGLE_INSTANCE_DATA: usize = 1542;
const MAIN_CLICK_GUARD_MS: u128 = 400;
const CONFIRM_WINDOW_MS: u32 = 3000;
const WHEEL_STEP: f32 = 100.0;
const SCROLLBAR_W: f32 = 8.0;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn post(hwnd: HWND, msg: u32, wp: usize, lp: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), msg, WPARAM(wp), LPARAM(lp));
    }
}

struct App {
    core: Core,
    ui: Ui,
    gfx: Gfx,
    frame: Frame,
    main: HWND,
    tray: HWND,
    edits: [HWND; 4],
    edit_font: HFONT,
    tooltip: HWND,
    tips: Vec<(R, String)>,
    dpi: u32,
    visible: bool,
    clock: WallClock,
    last_snapshot: TimerSnapshot,
    tray_state: Option<(TrayLook, u32, bool)>,
    tray_tip: String,
    light: bool,
    ticks: u32,
    autostart: bool,
    tracking: bool,
    last_main_click: Option<Instant>,
    viewport: f32,
    drag: Option<(f32, f32)>,
    size: (f32, f32),
    pinned: bool,
    hover_pending: bool,
    hover_block: bool,
    hidden_at: u64,
    outside_since: Option<u64>,
}

fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn cursor_in(r: Option<RECT>) -> bool {
    let (x, y) = sys::cursor();
    r.is_some_and(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
}

impl App {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn model(&self) -> (TimerSnapshot, Vec<Preset>, Option<Preset>) {
        (
            self.core.snapshot(),
            self.core.presets.all().to_vec(),
            self.core.quick_start_preset().cloned(),
        )
    }

    /// Lays out the window again, fits it to the content and repaints.
    fn refresh(&mut self) {
        let focused = unsafe { GetFocus() };
        self.ui.focused_field = self.edits.iter().position(|e| *e == focused);
        if let Some(i) = self.ui.focused_field {
            self.ui.focus = Some(Hit::Field(i));
        }
        let (snapshot, presets, quick) = self.model();
        let model = Model {
            snapshot,
            presets: &presets,
            quick: quick.as_ref(),
            stats: self.core.stats(chrono::Utc::now()),
            settings: self.core.settings.clone(),
            autostart: self.autostart,
            fields: [0, 1, 2, 3].map(|i| ui::FieldView {
                text: self.field_text(i),
                sel: self.field_sel(i),
            }),
        };
        self.animate(&model);
        self.frame = self.ui.layout(&self.gfx, &model, env!("CARGO_PKG_VERSION"));
        if self.ui.anim.moving() {
            unsafe {
                SetTimer(Some(self.main), TIMER_ANIM, 16, None);
            }
        }
        let size = (self.frame.width, self.frame.height.ceil());
        if size != self.size {
            self.size = size;
            if self.visible {
                self.fit(false);
            }
        }
        self.clamp_scroll();
        self.place_edits();
        self.update_tips();
        unsafe {
            let _ = InvalidateRect(Some(self.main), None, false);
        }
    }

    /// Moves the switch thumbs towards the state; while hidden they jump to the end.
    fn animate(&mut self, model: &Model) {
        let anim = &mut self.ui.anim;
        anim.now = std::time::Instant::now();
        let s = &model.settings;
        let switches = [
            s.auto_start_next_focus_after_break,
            s.overtime_tracking_enabled,
            s.notifications_enabled,
            model.autostart,
        ];
        for (t, on) in anim.switches.iter_mut().zip(switches) {
            let v = if on { 1.0 } else { 0.0 };
            if self.visible {
                t.set(v, anim.now);
            } else {
                t.snap(v);
            }
        }
    }

    fn clamp_scroll(&mut self) {
        let max = (self.size.1 - self.viewport).max(0.0);
        self.ui.scroll = self.ui.scroll.clamp(0.0, max);
    }

    /// Tray icon rectangle, or a point at the cursor when the shell does not give one.
    fn anchor_rect(&self) -> Rect {
        match self.icon_rect() {
            Some(r) if r.right > r.left && r.bottom > r.top => Rect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
            _ => {
                let (x, y) = sys::cursor();
                Rect { left: x, top: y, right: x + 1, bottom: y + 1 }
            }
        }
    }

    /// Sizes the popup to its content (at most 640 px and 80% of the usable height) and puts
    /// it next to the tray icon on the desktop side of the taskbar, 12 px away, with the main
    /// button level with the icon (`popup_near_icon`), inside the usable area of the monitor
    /// that holds the icon.
    fn fit(&mut self, show: bool) {
        let icon = self.anchor_rect();
        let screen = sys::screen_at(((icon.left + icon.right) / 2, (icon.top + icon.bottom) / 2));
        let scale = screen.scale;
        let h = clamp_content_height(
            f64::from(self.size.1),
            Some(f64::from(screen.usable.height()) / scale),
        );
        self.viewport = h as f32;
        let w = (f64::from(self.size.0) * scale).round() as i32;
        let hh = (h * scale).round() as i32;
        let margin = (POPUP_MARGIN * scale).round() as i32;
        let edge = icon_edge(icon, screen.usable, sys::taskbar_edge());
        let focus = match self.frame.target(Hit::Main) {
            Some(t) if self.ui.view == View::Popup => (
                (f64::from(t.r.l + t.r.w() / 2.0) * scale).round() as i32,
                (f64::from(t.r.t + t.r.h() / 2.0) * scale).round() as i32,
            ),
            _ => (w / 2, hh / 2),
        };
        let (x, y) = popup_near_icon(icon, edge, screen.usable, (w, hh), focus, margin);
        unsafe {
            let _ = SetWindowPos(
                self.main,
                Some(HWND_TOPMOST),
                x,
                y,
                w,
                hh,
                if show { SWP_SHOWWINDOW } else { SWP_NOACTIVATE },
            );
            let real = GetDpiForWindow(self.main);
            if real != 0 && real != self.dpi {
                self.set_dpi(real);
            }
        }
        self.clamp_scroll();
        self.place_edits();
    }

    fn icon_rect(&self) -> Option<RECT> {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.tray,
            uID: TRAY_ID,
            ..Default::default()
        };
        unsafe { Shell_NotifyIconGetRect(&id).ok() }
    }

    fn over_icon(&self) -> bool {
        cursor_in(self.icon_rect())
    }

    fn over_panel(&self) -> bool {
        let mut r = RECT::default();
        self.visible && unsafe { GetWindowRect(self.main, &mut r).is_ok() } && cursor_in(Some(r))
    }

    /// The strip between the icon and the popup (their bounding box), so the way from one to
    /// the other never counts as leaving.
    fn over_bridge(&self) -> bool {
        let mut r = RECT::default();
        if !self.visible || unsafe { GetWindowRect(self.main, &mut r).is_err() } {
            return false;
        }
        let i = self.anchor_rect();
        cursor_in(Some(RECT {
            left: r.left.min(i.left),
            top: r.top.min(i.top),
            right: r.right.max(i.right),
            bottom: r.bottom.max(i.bottom),
        }))
    }

    /// Runs every 100 ms while the popup is open from a hover (or while the cursor is still
    /// on the icon after a close): closes it 300 ms after the cursor left icon and popup.
    fn hover_tick(&mut self) {
        if !self.visible {
            if !self.over_icon() {
                self.hover_block = false;
                unsafe {
                    let _ = KillTimer(Some(self.main), TIMER_LEAVE);
                }
            }
            return;
        }
        if self.pinned || self.over_icon() || self.over_panel() || self.over_bridge() {
            self.outside_since = None;
            return;
        }
        let now = tick_ms();
        let since = *self.outside_since.get_or_insert(now);
        if now - since >= HOVER_CLOSE_MS {
            self.hide();
        }
    }

    fn pin(&mut self) {
        if self.visible && !self.pinned {
            self.pinned = true;
            unsafe {
                let _ = KillTimer(Some(self.main), TIMER_LEAVE);
                let _ = SetForegroundWindow(self.main);
            }
        }
    }

    /// Left click on the icon: pins a hover popup, closes a pinned one, opens a pinned one
    /// (unless it just closed because this same click took the focus away from it).
    fn tray_click(&mut self) {
        self.hover_pending = false;
        unsafe {
            let _ = KillTimer(Some(self.main), TIMER_HOVER);
        }
        if self.visible && !self.pinned {
            self.pin();
        } else if self.visible {
            self.hide();
        } else if tick_ms().saturating_sub(self.hidden_at) > 400 {
            self.show(View::Popup, true);
        }
    }

    fn tray_hover(&mut self) {
        if !self.visible && !self.hover_pending && !self.hover_block {
            self.hover_pending = true;
            unsafe {
                SetTimer(Some(self.main), TIMER_HOVER, HOVER_OPEN_MS, None);
            }
        }
    }

    fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        unsafe {
            if !self.edit_font.is_invalid() {
                let _ = DeleteObject(self.edit_font.into());
            }
            self.edit_font = CreateFontW(
                -((14.0 * self.scale()).round() as i32),
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                FF_DONTCARE.0 as u32,
                w!("Segoe UI Variable Text"),
            );
            for e in self.edits {
                SendMessageW(e, WM_SETFONT, Some(WPARAM(self.edit_font.0 as usize)), Some(LPARAM(1)));
            }
        }
    }

    /// The EDIT controls hold the text, selection, undo and clipboard of the form; GDI
    /// cannot draw on the acrylic backdrop, so they sit outside the client area (still
    /// focusable) and the panel draws their content.
    fn place_edits(&mut self) {
        for (i, e) in self.edits.iter().enumerate() {
            unsafe {
                if self.visible && self.frame.target(Hit::Field(i)).is_some() {
                    let _ = SetWindowPos(*e, None, -4000, 0, 400, 20, SWP_NOZORDER | SWP_NOACTIVATE);
                    let _ = ShowWindow(*e, SW_SHOWNA);
                } else {
                    if GetFocus() == *e {
                        SetFocus(Some(self.main)).ok();
                    }
                    let _ = ShowWindow(*e, SW_HIDE);
                }
            }
        }
    }

    /// One tooltip tool per target with a title, like the `title` attributes of the page.
    fn update_tips(&mut self) {
        let s = self.scale();
        let scroll = self.ui.scroll;
        let tips: Vec<(R, String)> = self
            .frame
            .targets
            .iter()
            .filter_map(|t| t.tip.clone().map(|tip| (t.r.offset(-scroll), tip)))
            .collect();
        if tips == self.tips {
            return;
        }
        unsafe {
            for i in 0..self.tips.len() {
                let ti = TTTOOLINFOW {
                    cbSize: size_of::<TTTOOLINFOW>() as u32,
                    hwnd: self.main,
                    uId: i + 1,
                    ..Default::default()
                };
                SendMessageW(self.tooltip, TTM_DELTOOLW, None, Some(LPARAM(&ti as *const _ as isize)));
            }
            for (i, (r, tip)) in tips.iter().enumerate() {
                let mut text = wide(tip);
                let ti = TTTOOLINFOW {
                    cbSize: size_of::<TTTOOLINFOW>() as u32,
                    uFlags: TTF_SUBCLASS,
                    hwnd: self.main,
                    uId: i + 1,
                    rect: RECT {
                        left: (r.l * s) as i32,
                        top: (r.t * s) as i32,
                        right: (r.r * s) as i32,
                        bottom: (r.b * s) as i32,
                    },
                    lpszText: windows::core::PWSTR(text.as_mut_ptr()),
                    ..Default::default()
                };
                SendMessageW(self.tooltip, TTM_ADDTOOLW, None, Some(LPARAM(&ti as *const _ as isize)));
            }
        }
        self.tips = tips;
    }

    fn paint(&mut self) {
        if !self.visible {
            return;
        }
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.main, &mut rc);
        }
        let size = D2D_SIZE_U {
            width: (rc.right - rc.left).max(1) as u32,
            height: (rc.bottom - rc.top).max(1) as u32,
        };
        let overlay = self.scrollbar();
        let _ = self.gfx.draw(
            self.main,
            size,
            self.dpi as f32,
            ui::TINT,
            &self.frame.prims,
            self.ui.scroll,
            &overlay,
        );
    }

    fn scrollbar_rect(&self) -> Option<R> {
        let (width, height) = self.size;
        if height <= self.viewport + 0.5 {
            return None;
        }
        let track = self.viewport - 4.0;
        let len = (track * self.viewport / height).max(24.0);
        let top = 2.0 + (track - len) * self.ui.scroll / (height - self.viewport);
        Some(R::new(width - SCROLLBAR_W - 2.0, top, SCROLLBAR_W, len))
    }

    fn scrollbar(&self) -> Vec<Prim> {
        self.scrollbar_rect()
            .map(|r| {
                let active = self.drag.is_some();
                vec![Prim::Rect {
                    r: R::new(r.l + 2.0, r.t, r.w() - 4.0, r.h()),
                    radius: 2.0,
                    fill: Some(gfx::alpha(ui::G1, if active { 0.45 } else { 0.28 })),
                    stroke: None,
                }]
            })
            .unwrap_or_default()
    }

    fn update_tray(&mut self, force: bool) {
        let snap = self.core.snapshot();
        let size = tray_icon_size(sys::primary_screen().scale);
        let look = tray_look(&snap, self.light);
        let state = (look, size, self.light);
        let tip = tray_tooltip(&snap);
        if !force && self.tray_state == Some(state) && self.tray_tip == tip {
            return;
        }
        let new_icon = force || self.tray_state != Some(state);
        self.tray_state = Some(state);
        self.tray_tip = tip.clone();
        tray_icon(self.tray, if force { NIM_ADD } else { NIM_MODIFY }, new_icon.then(|| {
            sys::icon_from_rgba(&render_icon(look, self.light, size), size)
        }), &tip);
    }

    fn tick(&mut self) {
        let elapsed = self.clock.advance(SystemTime::now());
        if let Some(copy) = self.core.tick(elapsed) {
            let _ = sys::toast(&copy);
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(8) {
            let light = sys::light_taskbar();
            if light != self.light {
                self.light = light;
                self.update_tray(false);
            }
        }
        let snap = self.core.snapshot();
        if snap != self.last_snapshot {
            self.last_snapshot = snap;
            self.update_tray(false);
            if self.visible {
                self.refresh();
            }
        }
    }

    /// After any change of the timer or the presets: tray and window follow.
    fn changed(&mut self) {
        self.last_snapshot = self.core.snapshot();
        self.update_tray(false);
        self.refresh();
    }

    fn show_view(&mut self, view: View) {
        if self.ui.view != view {
            self.ui.focus = None;
            self.ui.reset_armed = false;
        }
        self.ui.view = view;
        self.ui.scroll = 0.0;
        self.refresh();
    }

    /// Opens the popup on `view`; a pinned popup stays until a click outside, Esc or a click
    /// on the icon, a hover popup closes when the cursor leaves.
    fn show(&mut self, view: View, pinned: bool) {
        self.pinned = pinned;
        self.outside_since = None;
        self.hover_pending = false;
        self.visible = true;
        self.ui.hover = None;
        self.show_view(view);
        self.fit(true);
        unsafe {
            let _ = SetForegroundWindow(self.main);
            if !pinned {
                SetTimer(Some(self.main), TIMER_LEAVE, 100, None);
            }
        }
        self.refresh();
        self.paint();
    }

    fn hide(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.pinned = false;
        self.hidden_at = tick_ms();
        self.ui.hover = None;
        self.ui.pressed = None;
        self.ui.reset_armed = false;
        self.ui.confirming.clear();
        unsafe {
            let _ = KillTimer(Some(self.main), TIMER_LEAVE);
            let _ = KillTimer(Some(self.main), TIMER_DISARM);
            let _ = ShowWindow(self.main, SW_HIDE);
            if self.over_icon() {
                self.hover_block = true;
                SetTimer(Some(self.main), TIMER_LEAVE, 100, None);
            }
        }
        self.place_edits();
        self.gfx.release();
        sys::trim_memory();
    }

    fn field_text(&self, i: usize) -> String {
        unsafe {
            let len = GetWindowTextLengthW(self.edits[i]);
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(self.edits[i], &mut buf);
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }

    fn field_sel(&self, i: usize) -> (usize, usize) {
        let (mut a, mut b) = (0u32, 0u32);
        unsafe {
            SendMessageW(
                self.edits[i],
                EM_GETSEL,
                Some(WPARAM(&mut a as *mut u32 as usize)),
                Some(LPARAM(&mut b as *mut u32 as isize)),
            );
        }
        (a as usize, b as usize)
    }

    fn set_field(&self, i: usize, text: &str) {
        let t = wide(text);
        unsafe {
            let _ = SetWindowTextW(self.edits[i], PCWSTR(t.as_ptr()));
        }
    }

    /// Closes the form and resets it to New preset with 25 / 5 / 1.
    fn close_form(&mut self) {
        self.reset_form();
        self.ui.form_open = false;
    }

    /// `form.reset()`: back to New preset with 25 / 5 / 1.
    fn reset_form(&mut self) {
        for (i, v) in ["", "25", "5", "1"].iter().enumerate() {
            self.set_field(i, v);
        }
        self.ui.editing = None;
        self.ui.form_error.clear();
    }

    fn submit(&mut self) {
        let id = self.ui.editing.as_ref().map(|p| p.id);
        let parsed = view::parse_preset_form(
            id,
            &self.field_text(ui::NAME),
            &self.field_text(ui::FOCUS_MIN),
            &self.field_text(ui::BREAK_MIN),
            &self.field_text(ui::CYCLES),
        );
        match parsed {
            Err(e) => self.ui.form_error = e,
            Ok(input) => {
                if self.core.save_preset(input).is_err() {
                    return;
                }
                self.close_form();
                self.ui.confirming.clear();
            }
        }
        self.changed();
    }

    fn command(&mut self, c: Command) {
        match c {
            Command::QuickStart => {
                let _ = self.core.quick_start();
            }
            Command::Pause => self.core.pause(),
            Command::Resume => self.core.resume(),
            Command::SkipBreak => self.core.skip_break(),
            Command::Stop => self.core.stop(),
        }
        self.changed();
    }

    fn activate(&mut self, hit: Hit) {
        match hit {
            Hit::Gear => {
                let v = if self.ui.view == View::Settings {
                    View::Popup
                } else {
                    View::Settings
                };
                self.show_view(v);
                return;
            }
            Hit::Back => {
                self.show_view(View::Popup);
                return;
            }
            Hit::Main => {
                let now = Instant::now();
                if self
                    .last_main_click
                    .is_some_and(|t| now.duration_since(t).as_millis() < MAIN_CLICK_GUARD_MS)
                {
                    return;
                }
                self.last_main_click = Some(now);
                let snap = self.core.snapshot();
                if let Some(a) = view::main_action_for(&snap, self.core.quick_start_preset()) {
                    self.command(a.command);
                }
                return;
            }
            Hit::Stop => self.core.end_session(),
            Hit::Select(id) => {
                let _ = self.core.select_preset(id);
            }
            Hit::Toggle(i) => match i {
                ui::AUTO_START => {
                    let v = !self.core.settings.auto_start_next_focus_after_break;
                    self.core.set_auto_start_next_focus_after_break(v);
                }
                ui::OVERTIME => {
                    let v = !self.core.settings.overtime_tracking_enabled;
                    self.core.set_overtime_tracking_enabled(v);
                }
                ui::NOTIFICATIONS => {
                    let v = !self.core.settings.notifications_enabled;
                    self.core.set_notifications_enabled(v);
                }
                _ => {
                    let _ = sys::set_autostart(!self.autostart);
                    self.autostart = sys::autostart_enabled();
                }
            },
            Hit::Reset => {
                unsafe {
                    let _ = KillTimer(Some(self.main), TIMER_DISARM);
                }
                if self.ui.reset_armed {
                    self.ui.reset_armed = false;
                    self.core.reset_history();
                } else {
                    self.ui.reset_armed = true;
                    unsafe {
                        SetTimer(Some(self.main), TIMER_DISARM, CONFIRM_WINDOW_MS, None);
                    }
                }
            }
            Hit::AddPreset => {
                self.reset_form();
                self.ui.form_open = true;
                self.refresh();
                self.focus_field(ui::NAME, false);
                return;
            }
            Hit::Edit(id) => {
                if let Some(p) = self.core.presets.get(id).cloned() {
                    self.set_field(ui::NAME, &p.name);
                    self.set_field(ui::FOCUS_MIN, &p.focus_minutes.to_string());
                    self.set_field(ui::BREAK_MIN, &p.break_minutes.to_string());
                    self.set_field(ui::CYCLES, &p.cycles.to_string());
                    self.ui.editing = Some(p);
                    self.ui.form_open = true;
                    self.ui.form_error.clear();
                    self.refresh();
                    self.focus_field(ui::NAME, false);
                    unsafe {
                        SendMessageW(self.edits[ui::NAME], EM_SETSEL, Some(WPARAM(usize::MAX >> 1)), Some(LPARAM(-1)));
                    }
                    self.refresh();
                }
                return;
            }
            Hit::Delete(id) => {
                self.ui.confirming.insert(id);
            }
            Hit::CancelDelete(id) => {
                self.ui.confirming.remove(&id);
            }
            Hit::ConfirmDelete(id) => match self.core.delete_preset(id) {
                Ok(()) => {
                    self.ui.confirming.clear();
                    if self.ui.editing.as_ref().is_some_and(|p| p.id == id) {
                        self.close_form();
                    }
                }
                Err(e) => self.ui.form_error = e,
            },
            Hit::Submit => {
                self.submit();
                return;
            }
            Hit::CancelEdit => self.close_form(),
            Hit::Field(i) => self.focus_field(i, false),
            Hit::Streak => {}
        }
        self.changed();
    }

    /// Puts the caret of a field where it was clicked.
    fn click_field(&mut self, i: usize, x: f32) {
        self.focus_field(i, false);
        let Some(r) = self.frame.target(Hit::Field(i)).map(|t| t.r) else {
            return;
        };
        let text: Vec<u16> = self.field_text(i).encode_utf16().collect();
        let dx = x - (r.l + 10.0);
        let font = gfx::font(14, 400);
        let mut best = (0usize, f32::MAX);
        for n in 0..=text.len() {
            let w = self.gfx.measure(font, &String::from_utf16_lossy(&text[..n]));
            let d = (w - dx).abs();
            if d < best.1 {
                best = (n, d);
            }
        }
        unsafe {
            SendMessageW(self.edits[i], EM_SETSEL, Some(WPARAM(best.0)), Some(LPARAM(best.0 as isize)));
        }
        self.refresh();
    }

    fn focus_field(&mut self, i: usize, select: bool) {
        unsafe {
            let _ = SetFocus(Some(self.edits[i]));
            if select {
                SendMessageW(self.edits[i], EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        }
        self.ui.focus = Some(Hit::Field(i));
        self.ensure_visible(Hit::Field(i));
        self.refresh();
    }

    fn ensure_visible(&mut self, hit: Hit) {
        if let Some(t) = self.frame.target(hit) {
            if t.r.t < self.ui.scroll {
                self.ui.scroll = t.r.t - 8.0;
            } else if t.r.b > self.ui.scroll + self.viewport {
                self.ui.scroll = t.r.b - self.viewport + 8.0;
            }
            self.clamp_scroll();
        }
    }

    /// Tab / Shift+Tab through the controls in page order.
    fn move_focus(&mut self, back: bool) {
        let order = self.frame.order.clone();
        if order.is_empty() {
            return;
        }
        let pos = self.ui.focus.and_then(|f| order.iter().position(|h| *h == f));
        let next = match (pos, back) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(p), false) => (p + 1) % order.len(),
            (Some(p), true) => (p + order.len() - 1) % order.len(),
        };
        let hit = order[next];
        self.ui.focus_visible = true;
        if let Hit::Field(i) = hit {
            self.focus_field(i, true);
            return;
        }
        unsafe {
            let _ = SetFocus(Some(self.main));
        }
        self.ui.focus = Some(hit);
        self.ensure_visible(hit);
        self.refresh();
    }

    fn key(&mut self, vk: u16, shift: bool) {
        match vk {
            v if v == VK_TAB.0 => self.move_focus(shift),
            v if v == VK_ESCAPE.0 => {
                if self.ui.view == View::Settings {
                    self.show_view(View::Popup);
                } else {
                    self.hide();
                }
            }
            v if v == VK_RETURN.0 || v == VK_SPACE.0 => {
                if let Some(h) = self.ui.focus {
                    let toggle = matches!(h, Hit::Toggle(_));
                    if h.active() && !(toggle && v == VK_RETURN.0) {
                        self.activate(h);
                    }
                }
            }
            _ => {}
        }
    }

    fn mouse_pos(&self, lp: LPARAM) -> (f32, f32) {
        let s = self.scale();
        let x = (lp.0 & 0xffff) as i16 as f32 / s;
        let y = ((lp.0 >> 16) & 0xffff) as i16 as f32 / s;
        (x, y)
    }

    fn mouse_move(&mut self, lp: LPARAM) {
        let (x, y) = self.mouse_pos(lp);
        if let Some((start_y, start_scroll)) = self.drag {
            let track = self.viewport - 4.0;
            let len = (track * self.viewport / self.size.1).max(24.0);
            let k = (self.size.1 - self.viewport) / (track - len).max(1.0);
            self.ui.scroll = start_scroll + (y - start_y) * k;
            self.clamp_scroll();
            self.place_edits();
            self.update_tips();
            unsafe {
                let _ = InvalidateRect(Some(self.main), None, false);
            }
            return;
        }
        if !self.tracking {
            self.tracking = true;
            unsafe {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.main,
                    dwHoverTime: 0,
                });
            }
        }
        let hover = self.frame.hit_at(x, y + self.ui.scroll);
        if hover != self.ui.hover {
            self.ui.hover = hover;
            self.refresh();
        }
    }

    fn mouse_down(&mut self, lp: LPARAM) {
        let (x, y) = self.mouse_pos(lp);
        if let Some(r) = self.scrollbar_rect() {
            if x >= r.l - 2.0 {
                if !r.contains(x, y) {
                    let page = if y < r.t { -self.viewport } else { self.viewport };
                    self.ui.scroll += page * 0.9;
                    self.clamp_scroll();
                    self.refresh();
                    return;
                }
                self.drag = Some((y, self.ui.scroll));
                unsafe {
                    SetCapture(self.main);
                }
                self.refresh();
                return;
            }
        }
        let cy = y + self.ui.scroll;
        let hit = self.frame.active_at(x, cy).or_else(|| {
            self.frame
                .hit_at(x, cy)
                .filter(|h| matches!(h, Hit::Field(_)))
        });
        self.ui.focus_visible = false;
        match hit {
            Some(Hit::Field(i)) => {
                self.click_field(i, x);
                return;
            }
            Some(h) => {
                self.ui.pressed = Some(h);
                self.ui.focus = Some(h);
                unsafe {
                    SetCapture(self.main);
                }
            }
            None => self.ui.focus = None,
        }
        unsafe {
            let _ = SetFocus(Some(self.main));
        }
        self.refresh();
    }

    fn mouse_up(&mut self, lp: LPARAM) {
        unsafe {
            let _ = ReleaseCapture();
        }
        if self.drag.take().is_some() {
            self.refresh();
            return;
        }
        let (x, y) = self.mouse_pos(lp);
        let pressed = self.ui.pressed.take();
        let under = self.frame.active_at(x, y + self.ui.scroll);
        if pressed.is_some() && pressed == under {
            self.activate(pressed.unwrap_or(Hit::Streak));
        } else {
            self.refresh();
        }
    }

    fn wheel(&mut self, wp: WPARAM) {
        let delta = ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0;
        self.ui.scroll -= delta * WHEEL_STEP;
        self.clamp_scroll();
        self.refresh();
    }

    /// Up/Down on a number field steps it, never below 1 (as `<input type=number min=1>`).
    fn step_field(&mut self, i: usize, up: bool) {
        let text = self.field_text(i);
        let v: i64 = text.trim().parse::<f64>().map_or(0, |n| n.floor() as i64);
        let next = if text.trim().is_empty() {
            1
        } else if up {
            (v + 1).max(1)
        } else {
            (v - 1).max(1)
        };
        self.set_field(i, &next.to_string());
        unsafe {
            SendMessageW(self.edits[i], EM_SETSEL, Some(WPARAM(usize::MAX >> 1)), Some(LPARAM(-1)));
        }
    }

    fn edit_key(&mut self, vk: u16, field: usize, shift: bool) {
        match vk {
            v if v == VK_RETURN.0 => self.submit(),
            v if v == VK_UP.0 || v == VK_DOWN.0 => self.step_field(field, v == VK_UP.0),
            _ => self.key(vk, shift),
        }
    }
}

fn tray_icon(hwnd: HWND, op: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE, icon: Option<HICON>, tip: &str) {
    unsafe {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ID,
            uFlags: NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            ..Default::default()
        };
        if let Some(icon) = icon {
            nid.uFlags |= NIF_ICON;
            nid.hIcon = icon;
        }
        for (d, s) in nid.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *d = s;
        }
        if op == NIM_DELETE {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            return;
        }
        if !Shell_NotifyIconW(op, &nid).as_bool() && op == NIM_MODIFY {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
        if op == NIM_ADD {
            nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
        }
        if let Some(icon) = icon {
            let _ = DestroyIcon(icon);
        }
    }
}

/// Native popup menu, anchored inside the usable area, returning the chosen action id.
fn popup_menu(owner: HWND, nodes: &[Node]) -> Option<String> {
    fn build(nodes: &[Node], ids: &mut Vec<String>) -> HMENU {
        unsafe {
            let menu = CreatePopupMenu().unwrap_or_default();
            for node in nodes {
                match node {
                    Node::Action { id, label, checked } => {
                        ids.push(id.clone());
                        let t = wide(label);
                        let flags = if *checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                        let _ = AppendMenuW(menu, flags, ids.len(), PCWSTR(t.as_ptr()));
                    }
                    Node::Separator => {
                        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    }
                    Node::Submenu { label, items } => {
                        let sub = build(items, ids);
                        let t = wide(label);
                        let _ = AppendMenuW(menu, MF_POPUP | MF_STRING, sub.0 as usize, PCWSTR(t.as_ptr()));
                    }
                }
            }
            menu
        }
    }
    let mut ids = Vec::new();
    let menu = build(nodes, &mut ids);
    let screen = sys::screen_under_cursor();
    let anchor = popup_anchor(sys::cursor(), screen.usable);
    let mut flags = TPM_RETURNCMD | TPM_NONOTIFY;
    flags |= if anchor.above { TPM_BOTTOMALIGN } else { TPM_TOPALIGN };
    flags |= if anchor.left_of { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
    let cmd = unsafe {
        let _ = SetForegroundWindow(owner);
        let cmd = TrackPopupMenuEx(menu, flags.0, anchor.x, anchor.y, owner, None);
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        cmd.0
    };
    (cmd > 0).then(|| ids.get(cmd as usize - 1).cloned()).flatten()
}

fn tray_action(id: &str) {
    match id {
        "exit" => quit(),
        "settings" => {
            with_app(|a| a.show(View::Settings, true));
        }
        "pause" => {
            with_app(|a| a.command(Command::Pause));
        }
        "resume" => {
            with_app(|a| a.command(Command::Resume));
        }
        "stop" => {
            with_app(|a| a.command(Command::Stop));
        }
        "skip_break" => {
            with_app(|a| a.command(Command::SkipBreak));
        }
        "quick_start" => {
            with_app(|a| a.command(Command::QuickStart));
        }
        s => {
            if let Some(Ok(id)) = s.strip_prefix("preset:").map(uuid::Uuid::parse_str) {
                with_app(|a| {
                    let _ = a.core.start_preset(id);
                    a.changed();
                });
            }
        }
    }
}

fn quit() {
    let windows = with_app(|a| {
        a.hide();
        tray_icon(a.tray, NIM_DELETE, None, "");
        (a.main, a.tray)
    });
    if let Some((main, tray)) = windows {
        unsafe {
            let _ = DestroyWindow(main);
            let _ = DestroyWindow(tray);
        }
    }
    unsafe { PostQuitMessage(0) };
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match (lp.0 & 0xffff) as u32 {
                NIN_SELECT | NIN_KEYSELECT => {
                    with_app(App::tray_click);
                }
                WM_MOUSEMOVE => {
                    with_app(App::tray_hover);
                }
                NIN_POPUPCLOSE => {
                    with_app(|a| {
                        if a.hover_pending && !a.over_icon() {
                            a.hover_pending = false;
                            let _ = KillTimer(Some(a.main), TIMER_HOVER);
                        }
                    });
                }
                WM_CONTEXTMENU => {
                    let nodes = with_app(|a| {
                        a.hide();
                        a.hover_pending = false;
                        let _ = KillTimer(Some(a.main), TIMER_HOVER);
                        let (snap, presets, quick) = a.model();
                        menu_model(&snap, &presets, quick.as_ref())
                    });
                    if let Some(nodes) = nodes {
                        if let Some(id) = popup_menu(hwnd, &nodes) {
                            tray_action(&id);
                        }
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_TICK => {
            with_app(App::tick);
            LRESULT(0)
        }
        WM_CLOSE => {
            quit();
            LRESULT(0)
        }
        WM_ENDSESSION => {
            if wp.0 != 0 {
                with_app(|a| tray_icon(a.tray, NIM_DELETE, None, ""));
            }
            LRESULT(0)
        }
        m if m != 0 && m == TASKBAR_CREATED.with(|c| c.get()) => {
            with_app(|a| a.update_tray(true));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn single_instance_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if msg == WM_COPYDATA {
        let cds = &*(lp.0 as *const COPYDATASTRUCT);
        if cds.dwData == SINGLE_INSTANCE_DATA {
            with_app(|a| post(a.main, WM_SHOW_MAIN, 0, 0));
        }
        return LRESULT(1);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    field: usize,
) -> LRESULT {
    let parent = |vk: u16| {
        let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
        let main = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
        post(main, WM_EDIT_KEY, vk as usize, (field | (usize::from(shift) << 8)) as isize);
    };
    match msg {
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            if vk == VK_TAB.0 || vk == VK_RETURN.0 || vk == VK_ESCAPE.0 {
                parent(vk);
                return LRESULT(0);
            }
            if (vk == VK_UP.0 || vk == VK_DOWN.0) && field != ui::NAME {
                parent(vk);
                return LRESULT(0);
            }
            if vk == u16::from(b'A') && (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
                SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                return LRESULT(0);
            }
        }
        WM_CHAR => {
            let c = wp.0 as u32;
            if matches!(c, 0x09 | 0x0d | 0x1b | 0x01) {
                return LRESULT(0);
            }
            // A number field takes what `<input type=number>` takes; other keys do nothing.
            if field != ui::NAME && c >= 0x20 {
                let ok = char::from_u32(c)
                    .is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, '.' | 'e' | 'E' | '-' | '+'));
                if !ok {
                    return LRESULT(0);
                }
            }
        }
        WM_CONTEXTMENU => return LRESULT(0),
        _ => {}
    }
    let r = DefSubclassProc(hwnd, msg, wp, lp);
    // The panel draws the text, caret and selection: repaint after every edit or caret move.
    if matches!(msg, WM_KEYDOWN | WM_CHAR | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO) || msg == EM_SETSEL {
        let main = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
        post(main, WM_REFRESH, 0, 0);
    }
    r
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let done = |r: Option<()>| r.map(|_| LRESULT(0));
    let result: Option<LRESULT> = match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut ps);
            with_app(App::paint);
            let _ = EndPaint(hwnd, &ps);
            Some(LRESULT(0))
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_CLOSE => done(with_app(App::hide)),
        WM_COMMAND => {
            let code = ((wp.0 >> 16) & 0xffff) as u32;
            // EN_SETFOCUS / EN_KILLFOCUS: the input border follows the focus.
            if code == 0x0100 || code == 0x0200 {
                post(hwnd, WM_REFRESH, 0, 0);
            }
            Some(LRESULT(0))
        }
        WM_REFRESH => done(with_app(App::refresh)),
        WM_SHOW_MAIN => done(with_app(|a| a.show(View::Popup, true))),
        WM_REFIT => done(with_app(|a| {
            if a.visible {
                a.fit(false);
                a.refresh();
            }
        })),
        WM_DPICHANGED => {
            post(hwnd, WM_REFIT, 0, 0);
            Some(LRESULT(0))
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xffff) != 0 {
                post(hwnd, WM_REFRESH, 0, 0);
            } else {
                // Click outside: a pinned popup closes, a hover popup closes unless the
                // cursor is still on it or on the icon.
                with_app(|a| {
                    if a.pinned || !(a.over_icon() || a.over_panel()) {
                        a.hide();
                    }
                });
            }
            None
        }
        WM_SETFOCUS => {
            let field = with_app(|a| a.ui.focused_field.or(match a.ui.focus {
                Some(Hit::Field(i)) => Some(i),
                _ => None,
            }).map(|i| a.edits[i]));
            if let Some(Some(edit)) = field {
                let _ = SetFocus(Some(edit));
            }
            Some(LRESULT(0))
        }

        WM_MOUSEMOVE => done(with_app(|a| a.mouse_move(lp))),
        0x02a3 => done(with_app(|a| {
            a.tracking = false;
            if a.ui.hover.take().is_some() {
                a.refresh();
            }
        })),
        WM_LBUTTONDOWN => done(with_app(|a| {
            a.pin();
            a.mouse_down(lp);
        })),
        WM_LBUTTONUP => done(with_app(|a| a.mouse_up(lp))),
        WM_MOUSEWHEEL => done(with_app(|a| a.wheel(wp))),
        WM_CONTEXTMENU => Some(LRESULT(0)),
        WM_SETCURSOR if (lp.0 & 0xffff) as u32 == HTCLIENT => {
            let hand = with_app(|a| {
                let (x, y) = sys::cursor();
                let mut pt = windows::Win32::Foundation::POINT { x, y };
                let _ = ScreenToClient(a.main, &mut pt);
                let s = a.scale();
                a.frame
                    .active_at(pt.x as f32 / s, pt.y as f32 / s + a.ui.scroll)
                    .is_some()
            })
            .unwrap_or(false);
            let _ = SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok());
            Some(LRESULT(1))
        }
        WM_KEYDOWN => {
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            done(with_app(|a| a.key(wp.0 as u16, shift)))
        }
        WM_EDIT_KEY => done(with_app(|a| {
            a.edit_key(wp.0 as u16, (lp.0 & 0xff) as usize, (lp.0 >> 8) & 1 == 1)
        })),
        WM_TIMER if wp.0 == TIMER_ANIM => done(with_app(|a| {
            a.refresh();
            if !a.ui.anim.moving() {
                let _ = KillTimer(Some(a.main), TIMER_ANIM);
            }
        })),
        WM_TIMER if wp.0 == TIMER_HOVER => done(with_app(|a| {
            let _ = KillTimer(Some(a.main), TIMER_HOVER);
            a.hover_pending = false;
            if !a.visible && !a.hover_block && a.over_icon() {
                a.show(View::Popup, false);
            }
        })),
        WM_TIMER if wp.0 == TIMER_LEAVE => done(with_app(App::hover_tick)),
        WM_TIMER if wp.0 == TIMER_DISARM => done(with_app(|a| {
            let _ = KillTimer(Some(a.main), TIMER_DISARM);
            a.ui.reset_armed = false;
            a.refresh();
        })),
        WM_DESTROY => Some(LRESULT(0)),
        _ => None,
    };
    result.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp))
}

/// Glance's window look: dark, rounded corners, transient acrylic backdrop under a client
/// area that is all glass, so the Direct2D tint is drawn over the blur.
fn acrylic(hwnd: HWND) {
    fn set<T>(hwnd: HWND, attr: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE, v: T) {
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd, attr, (&v as *const T).cast(), size_of::<T>() as u32);
        }
    }
    set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, 1i32);
    set(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW);
    set(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, 1i32);
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(
            hwnd,
            &MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            },
        );
    }
}

/// Lets the native popup menu follow the dark system theme (uxtheme SetPreferredAppMode).
unsafe fn allow_dark_menus() {
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    if let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) {
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, SetPreferredAppMode>(f)(1);
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, FlushMenuThemes>(f)();
        }
    }
}

/// Name of the single-instance objects: the Tauri identifier, or `FOCUSDOT_INSTANCE` when set
/// (tests run next to the installed app without handing over to it).
fn instance_id() -> String {
    match std::env::var("FOCUSDOT_INSTANCE") {
        Ok(v) if !v.is_empty() => format!("{IDENTIFIER}-{v}"),
        _ => IDENTIFIER.to_string(),
    }
}

/// Hands the launch to a running focusdot (this build or the Tauri one, which use the same
/// mutex and window names) and returns true when the caller must exit.
fn hand_over_to_running_instance() -> bool {
    let id = instance_id();
    let mutex = wide(&format!("{id}-sim"));
    unsafe {
        let _ = CreateMutexW(None, true, PCWSTR(mutex.as_ptr()));
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let class = wide(&format!("{id}-sic"));
        let name = wide(&format!("{id}-siw"));
        let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR(name.as_ptr())) else {
            return false;
        };
        let cwd = std::env::current_dir().unwrap_or_default();
        let args = std::env::args().collect::<Vec<_>>().join("|");
        let data = format!("{}|{args}\0", cwd.display());
        let cds = COPYDATASTRUCT {
            dwData: SINGLE_INSTANCE_DATA,
            cbData: data.len() as u32,
            lpData: data.as_ptr() as *mut _,
        };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        SendMessageW(hwnd, WM_COPYDATA, None, Some(LPARAM(&cds as *const _ as isize)));
        true
    }
}

unsafe fn register(class: &[u16], proc_: windows::Win32::UI::WindowsAndMessaging::WNDPROC, brush: HBRUSH, icon: HICON) {
    let hinst = GetModuleHandleW(None).unwrap_or_default();
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: proc_,
        hInstance: hinst.into(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: brush,
        hIcon: icon,
        hIconSm: icon,
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    };
    RegisterClassExW(&wc);
}

pub fn run() {
    if hand_over_to_running_instance() {
        return;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        allow_dark_menus();
        sys::register_aumid();
        TASKBAR_CREATED.with(|c| c.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        let hinst = GetModuleHandleW(None).unwrap_or_default();

        let dir = data_dir(std::env::var_os("FOCUSDOT_DATA_DIR"), &sys::roaming_app_data());
        let core = Core::load(&dir);

        let id = instance_id();
        let si_class = wide(&format!("{id}-sic"));
        let si_name = wide(&format!("{id}-siw"));
        register(&si_class, Some(single_instance_proc), HBRUSH::default(), HICON::default());
        register(&wide("FocusdotTray"), Some(tray_proc), HBRUSH::default(), HICON::default());
        let main_class = wide("FocusdotWindow");
        register(&main_class, Some(main_proc), HBRUSH::default(), HICON::default());

        let _ = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            PCWSTR(si_class.as_ptr()),
            PCWSTR(si_name.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        );
        let Ok(tray) = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("FocusdotTray"),
            w!("focusdot tray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        let Ok(main) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(main_class.as_ptr()),
            w!("focusdot"),
            WINDOW_STYLE(WS_POPUP.0 | WS_CLIPCHILDREN.0),
            0,
            0,
            248,
            96,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        acrylic(main);

        let mut edits = [HWND::default(); 4];
        for (i, e) in edits.iter_mut().enumerate() {
            *e = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                PCWSTR::null(),
                WINDOW_STYLE(WS_CHILD.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32),
                0,
                0,
                10,
                10,
                Some(main),
                Some(HMENU((100 + i) as *mut _)),
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();
            let _ = SetWindowSubclass(*e, Some(edit_proc), 1, i);
        }

        let tooltip = CreateWindowExW(
            windows::Win32::UI::WindowsAndMessaging::WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            Some(main),
            None,
            Some(hinst.into()),
            None,
        )
        .unwrap_or_default();
        SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(400)));

        let gfx = match Gfx::new() {
            Ok(g) => g,
            Err(_) => return,
        };
        let snapshot = core.snapshot();
        let mut app = App {
            core,
            ui: Ui::default(),
            gfx,
            frame: Frame::default(),
            main,
            tray,
            edits,
            edit_font: HFONT::default(),
            tooltip,
            tips: Vec::new(),
            dpi: GetDpiForWindow(main).max(96),
            visible: false,
            clock: WallClock::new(SystemTime::now()),
            last_snapshot: snapshot,
            tray_state: None,
            tray_tip: String::new(),
            light: sys::light_taskbar(),
            ticks: 0,
            autostart: sys::autostart_enabled(),
            tracking: false,
            last_main_click: None,
            viewport: 96.0,
            drag: None,
            size: (0.0, 0.0),
            pinned: false,
            hover_pending: false,
            hover_block: false,
            hidden_at: 0,
            outside_since: None,
        };
        let dpi = app.dpi;
        app.set_dpi(dpi);
        app.reset_form();
        app.update_tray(true);
        app.refresh();
        APP.with(|a| *a.borrow_mut() = Some(app));
        SetTimer(Some(tray), TIMER_TICK, 250, None);
        sys::trim_memory();

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Drop the Direct2D and DirectWrite objects while COM is still up, not in the
        // thread-local destructors after `run` returns.
        drop(APP.with(|a| a.borrow_mut().take()));
    }
}

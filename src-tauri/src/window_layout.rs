//! Place the main window in the monitor work area bottom-right (above taskbar on Windows).

use tauri::{LogicalSize, PhysicalPosition, Position, Runtime, WebviewWindow};

/// Physical rectangle in screen pixels: `left,top` inclusive, `right,bottom` exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    fn width(self) -> i32 {
        self.right - self.left
    }

    fn height(self) -> i32 {
        self.bottom - self.top
    }

    fn contains_point(self, x: f64, y: f64) -> bool {
        x >= f64::from(self.left)
            && x < f64::from(self.right)
            && y >= f64::from(self.top)
            && y < f64::from(self.bottom)
    }

    fn overlaps(self, other: Rect) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

/// Side of the screen the taskbar sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// Where the shell keeps the taskbar, even when it is hidden behind auto-hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taskbar {
    pub edge: Edge,
    pub rect: Rect,
}

/// Gap kept between the window and the edge of the usable area.
const EDGE_MARGIN: i32 = 8;

/// Space the window may use: the work area, or the monitor minus a hidden taskbar.
///
/// A taskbar set to auto-hide reserves nothing, so Windows reports a work area as large as
/// the monitor and the bar slides over whatever touches that edge. In that case the taskbar
/// thickness reported by the shell is subtracted, so the window never sits under it.
pub fn usable_area(monitor: Rect, work: Rect, taskbar: Option<Taskbar>) -> Rect {
    if work.width() < monitor.width() || work.height() < monitor.height() {
        return work;
    }
    let Some(tb) = taskbar.filter(|tb| tb.rect.overlaps(monitor)) else {
        return work;
    };
    match tb.edge {
        Edge::Bottom => Rect {
            bottom: (monitor.bottom - tb.rect.height()).max(monitor.top),
            ..monitor
        },
        Edge::Top => Rect {
            top: (monitor.top + tb.rect.height()).min(monitor.bottom),
            ..monitor
        },
        Edge::Left => Rect {
            left: (monitor.left + tb.rect.width()).min(monitor.right),
            ..monitor
        },
        Edge::Right => Rect {
            right: (monitor.right - tb.rect.width()).max(monitor.left),
            ..monitor
        },
    }
}

/// Top-left corner for a `width` x `height` window in the bottom-right of `usable`.
///
/// A window taller or wider than the usable area keeps its top-left inside it, so the visible
/// part is the beginning of the window and the overflow is cut at the screen edge.
pub fn anchor_bottom_right(usable: Rect, width: i32, height: i32) -> (i32, i32) {
    let right = usable.right - EDGE_MARGIN;
    let bottom = usable.bottom - EDGE_MARGIN;
    let x = (right - width).max(usable.left);
    let y = (bottom - height).max(usable.top);
    (x, y)
}

/// Corner of a popup fixed at a point, plus the directions it grows in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopupAnchor {
    pub x: i32,
    pub y: i32,
    /// The popup grows upwards from `y` instead of downwards.
    pub above: bool,
    /// The popup grows to the left of `x` instead of to the right.
    pub left_of: bool,
}

/// Anchor for a popup opened at `cursor` that must stay inside `usable`.
///
/// A tray icon lives in the taskbar, so its menu would grow over the bar or past the screen
/// edge: it opens towards the middle of the area instead, and the anchor point itself is pulled
/// back inside the usable area when the cursor is on the taskbar.
pub fn popup_anchor(cursor: (i32, i32), usable: Rect) -> PopupAnchor {
    let above = cursor.1 > usable.top + usable.height() / 2;
    let left_of = cursor.0 > usable.left + usable.width() / 2;
    let x = if left_of {
        cursor.0.min(usable.right - EDGE_MARGIN)
    } else {
        cursor.0.max(usable.left + EDGE_MARGIN)
    };
    let y = if above {
        cursor.1.min(usable.bottom - EDGE_MARGIN)
    } else {
        cursor.1.max(usable.top + EDGE_MARGIN)
    };
    PopupAnchor {
        x,
        y,
        above,
        left_of,
    }
}

fn rect_of(position: &tauri::PhysicalPosition<i32>, size: &tauri::PhysicalSize<u32>) -> Rect {
    Rect {
        left: position.x,
        top: position.y,
        right: position.x + size.width as i32,
        bottom: position.y + size.height as i32,
    }
}

fn monitor_rect(monitor: &tauri::Monitor) -> Rect {
    rect_of(monitor.position(), monitor.size())
}

fn work_area_rect(monitor: &tauri::Monitor) -> Rect {
    let area = monitor.work_area();
    rect_of(&area.position, &area.size)
}

/// Taskbar position as reported by the shell, when the shell answers.
#[cfg(target_os = "windows")]
fn shell_taskbar() -> Option<Taskbar> {
    use std::mem::size_of;

    const ABM_GETTASKBARPOS: u32 = 5;
    const ABE_LEFT: u32 = 0;
    const ABE_TOP: u32 = 1;
    const ABE_RIGHT: u32 = 2;

    #[repr(C)]
    #[derive(Default)]
    struct AppBarData {
        cb_size: u32,
        h_wnd: isize,
        callback_message: u32,
        edge: u32,
        rc: WinRect,
        l_param: isize,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHAppBarMessage(message: u32, data: *mut AppBarData) -> usize;
    }

    let mut data = AppBarData {
        cb_size: size_of::<AppBarData>() as u32,
        ..AppBarData::default()
    };
    // SAFETY: the struct is a plain `APPBARDATA` with the size the API expects.
    let answered = unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } != 0;
    if !answered {
        return None;
    }
    let rect = Rect {
        left: data.rc.left,
        top: data.rc.top,
        right: data.rc.right,
        bottom: data.rc.bottom,
    };
    if rect.width() <= 0 || rect.height() <= 0 {
        return None;
    }
    let edge = match data.edge {
        ABE_LEFT => Edge::Left,
        ABE_TOP => Edge::Top,
        ABE_RIGHT => Edge::Right,
        _ => Edge::Bottom,
    };
    Some(Taskbar { edge, rect })
}

#[cfg(not(target_os = "windows"))]
fn shell_taskbar() -> Option<Taskbar> {
    None
}

/// Usable rectangle of a monitor, taskbar included.
fn usable_area_of(monitor: &tauri::Monitor) -> Rect {
    usable_area(
        monitor_rect(monitor),
        work_area_rect(monitor),
        shell_taskbar(),
    )
}

/// Usable area of the monitor the cursor is on: the one holding the tray icon.
pub fn usable_area_under_cursor<R: Runtime>(window: &WebviewWindow<R>) -> Option<Rect> {
    pick_monitor(window).map(|monitor| usable_area_of(&monitor))
}

/// Prefer the monitor under the cursor (e.g. tray); else primary; else current.
fn pick_monitor<R: Runtime>(window: &WebviewWindow<R>) -> Option<tauri::Monitor> {
    if let Ok(cursor) = window.cursor_position() {
        if let Ok(monitors) = window.available_monitors() {
            // The cursor over the taskbar is outside the work area but still on its monitor.
            let under_usable = monitors
                .iter()
                .find(|m| usable_area_of(m).contains_point(cursor.x, cursor.y));
            let under_monitor = monitors
                .iter()
                .find(|m| monitor_rect(m).contains_point(cursor.x, cursor.y));
            if let Some(m) = under_usable.or(under_monitor) {
                return Some(m.clone());
            }
        }
    }
    window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten())
}

/// Border and title bar around the client area, in physical pixels.
fn frame_extras<R: Runtime>(window: &WebviewWindow<R>) -> (i32, i32) {
    match (window.outer_size(), window.inner_size()) {
        (Ok(outer), Ok(inner)) => (
            (outer.width as i32 - inner.width as i32).max(0),
            (outer.height as i32 - inner.height as i32).max(0),
        ),
        _ => (0, 0),
    }
}

/// Moves the window so a `width` x `height` outer rect sits at the bottom-right of the monitor.
fn place<R: Runtime>(window: &WebviewWindow<R>, monitor: &tauri::Monitor, width: i32, height: i32) {
    let (x, y) = anchor_bottom_right(usable_area_of(monitor), width, height);
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

/// Unminimize, snap above the taskbar, show, focus.
pub fn show_main_window_bottom_right<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.unminimize();
    if let (Some(monitor), Ok(outer)) = (pick_monitor(window), window.outer_size()) {
        place(window, &monitor, outer.width as i32, outer.height as i32);
    }
    let _ = window.show();
    let _ = window.set_focus();
}

/// Fixed window width in logical pixels (matches tauri.conf.json).
const WINDOW_WIDTH: f64 = 420.0;
/// Upper bound for the auto height; past it the page scrolls.
const MAX_WINDOW_HEIGHT: f64 = 640.0;

/// Content height clamped to 640 px and to 80% of the work area (logical pixels).
pub fn clamp_content_height(content: f64, work_area_height: Option<f64>) -> f64 {
    let cap = work_area_height.map_or(MAX_WINDOW_HEIGHT, |h| (h * 0.8).min(MAX_WINDOW_HEIGHT));
    content.clamp(1.0, cap.max(1.0)).ceil()
}

/// Sizes the window to its content and, when it is showing, keeps the bottom edge above the
/// taskbar so the window grows upwards instead of sinking under the bar.
pub fn fit_main_window_height<R: Runtime>(window: &WebviewWindow<R>, content_height: f64) {
    let monitor = pick_monitor(window);
    let usable = monitor.as_ref().map(usable_area_of);
    let scale = monitor.as_ref().map_or(1.0, |m| m.scale_factor());
    let height = clamp_content_height(
        content_height,
        usable.map(|r| f64::from(r.height()) / scale),
    );
    let (frame_width, frame_height) = frame_extras(window);
    let _ = window.set_size(LogicalSize::new(WINDOW_WIDTH, height));
    if window.is_visible().unwrap_or(false) {
        if let Some(m) = monitor.as_ref() {
            // The new outer size is computed here: right after set_size the window still
            // reports the old one, and a bottom-right placement would sink by the delta.
            let outer_width = (WINDOW_WIDTH * scale).round() as i32 + frame_width;
            let outer_height = (height * scale).round() as i32 + frame_height;
            place(window, m, outer_width, outer_height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        anchor_bottom_right, clamp_content_height, popup_anchor, usable_area, Edge, PopupAnchor,
        Rect, Taskbar,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn height_follows_content_up_to_the_cap() {
        assert_eq!(clamp_content_height(317.2, Some(1000.0)), 318.0);
        assert_eq!(clamp_content_height(900.0, Some(1000.0)), 640.0);
        assert_eq!(clamp_content_height(600.0, Some(600.0)), 480.0);
        assert_eq!(clamp_content_height(500.0, None), 500.0);
    }

    #[test]
    fn a_reserved_taskbar_is_already_out_of_the_work_area() {
        let monitor = rect(0, 0, 1920, 1200);
        let work = rect(0, 0, 1920, 1140);
        let taskbar = Taskbar {
            edge: Edge::Bottom,
            rect: rect(0, 1140, 1920, 1200),
        };
        assert_eq!(usable_area(monitor, work, Some(taskbar)), work);
    }

    #[test]
    fn an_auto_hidden_taskbar_is_taken_out_of_the_monitor() {
        let monitor = rect(0, 0, 1920, 1200);
        let taskbar = Taskbar {
            edge: Edge::Bottom,
            rect: rect(0, 1140, 1920, 1200),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(taskbar)),
            rect(0, 0, 1920, 1140)
        );
        let left = Taskbar {
            edge: Edge::Left,
            rect: rect(0, 0, 60, 1200),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(left)),
            rect(60, 0, 1920, 1200)
        );
        let top = Taskbar {
            edge: Edge::Top,
            rect: rect(0, 0, 1920, 40),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(top)),
            rect(0, 40, 1920, 1200)
        );
        let right = Taskbar {
            edge: Edge::Right,
            rect: rect(1860, 0, 1920, 1200),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(right)),
            rect(0, 0, 1860, 1200)
        );
    }

    #[test]
    fn a_taskbar_from_another_monitor_is_ignored() {
        let monitor = rect(-1920, 0, 0, 1200);
        let taskbar = Taskbar {
            edge: Edge::Bottom,
            rect: rect(0, 1140, 1920, 1200),
        };
        assert_eq!(usable_area(monitor, monitor, Some(taskbar)), monitor);
        assert_eq!(usable_area(monitor, monitor, None), monitor);
    }

    #[test]
    fn the_window_sits_in_its_own_monitor_with_a_margin() {
        let primary = rect(0, 0, 1920, 1140);
        assert_eq!(
            anchor_bottom_right(primary, 543, 442),
            (1920 - 8 - 543, 1140 - 8 - 442)
        );

        let secondary = rect(-1920, 0, 0, 1140);
        assert_eq!(
            anchor_bottom_right(secondary, 543, 442),
            (-1920 + 1920 - 8 - 543, 1140 - 8 - 442)
        );
    }

    #[test]
    fn a_window_taller_than_the_usable_area_keeps_its_top_inside() {
        let usable = rect(0, 0, 1920, 560);
        assert_eq!(anchor_bottom_right(usable, 543, 800), (1920 - 8 - 543, 0));
        assert_eq!(anchor_bottom_right(usable, 2000, 800), (0, 0));
    }

    #[test]
    fn a_tray_menu_on_the_bottom_bar_opens_upwards_above_the_bar() {
        // Cursor on the tray icon of an auto-hidden bar: 35 px into the bar itself.
        let usable = rect(0, 0, 1920, 1140);
        let anchor = popup_anchor((1870, 1175), usable);
        assert!(anchor.above);
        assert!(anchor.left_of);
        assert_eq!(anchor.y, 1140 - 8);
        assert_eq!(anchor.x, 1870);
    }

    #[test]
    fn a_tray_menu_on_the_top_bar_opens_downwards() {
        let usable = rect(0, 40, 1920, 1200);
        let anchor = popup_anchor((1870, 20), usable);
        assert!(!anchor.above);
        assert!(anchor.left_of);
        assert_eq!(anchor.y, 40 + 8);
        assert_eq!(anchor.x, 1870);
    }

    #[test]
    fn a_tray_menu_on_a_side_bar_opens_towards_the_desktop() {
        let left_bar = rect(60, 0, 1920, 1200);
        let anchor = popup_anchor((30, 12), left_bar);
        assert!(!anchor.left_of);
        assert!(!anchor.above);
        assert_eq!(anchor.x, 60 + 8);
        assert_eq!(anchor.y, 12);

        let right_bar = rect(0, 0, 1860, 1200);
        let anchor = popup_anchor((1890, 1188), right_bar);
        assert!(anchor.left_of);
        assert!(anchor.above);
        assert_eq!(anchor.x, 1860 - 8);
        assert_eq!(anchor.y, 1188);
    }

    #[test]
    fn a_cursor_inside_the_area_is_used_as_it_is() {
        let usable = rect(0, 0, 1920, 1140);
        assert_eq!(
            popup_anchor((300, 200), usable),
            PopupAnchor {
                x: 300,
                y: 200,
                above: false,
                left_of: false
            }
        );
        assert_eq!(
            popup_anchor((1600, 900), usable),
            PopupAnchor {
                x: 1600,
                y: 900,
                above: true,
                left_of: true
            }
        );
    }

    #[test]
    fn a_second_monitor_keeps_the_menu_in_its_own_area() {
        let secondary = rect(-1920, 0, 0, 1140);
        let anchor = popup_anchor((-30, 1175), secondary);
        assert_eq!(anchor.x, -30);
        assert_eq!(anchor.y, 1140 - 8);
        assert!(anchor.above);
        assert!(anchor.left_of);
    }
}

//! Layout and look of the tray popup (prototype P, `docs/ui-minimal-mockup-v3`): a 248 x 96
//! panel with the time and two or three icon buttons, and the settings in the same panel,
//! 300 px wide. Colours, sizes and strokes follow Glance (`glance/src/ui.rs`): Windows 11
//! transient acrylic, Segoe UI Variable, 32 x 32 icon buttons with 4 px corners.

use std::collections::HashSet;
use std::time::Instant;

use uuid::Uuid;

use focusdot::presets::Preset;
use focusdot::settings::AppSettings;
use focusdot::stats::Stats;
use focusdot::timer::{Phase, TimerSnapshot};
use focusdot::view::{self, Glyph};

use super::gfx::{alpha, display_font, font, rgb, Align, Color, Font, Gfx, Icon, Prim, R};

/// A value moving towards its target over `dur` seconds, like a CSS transition.
#[derive(Clone, Copy)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Option<Instant>,
    dur: f32,
}

impl Tween {
    const fn new(dur: f32) -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            start: None,
            dur,
        }
    }

    fn progress(&self, now: Instant) -> f32 {
        match self.start {
            Some(s) => (now.duration_since(s).as_secs_f32() / self.dur).min(1.0),
            None => 1.0,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let t = self.progress(now);
        self.from + (self.to - self.from) * ease(t)
    }

    /// Starts moving to `to` from wherever the value is now.
    pub fn set(&mut self, to: f32, now: Instant) {
        if to != self.to {
            self.from = self.value(now);
            self.to = to;
            self.start = Some(now);
        }
    }

    pub fn snap(&mut self, to: f32) {
        self.from = to;
        self.to = to;
        self.start = None;
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.progress(now) < 1.0
    }
}

/// CSS `ease`, cubic-bezier(0.25, 0.1, 0.25, 1).
fn ease(t: f32) -> f32 {
    let bez = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        if bez(0.25, 0.25, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(0.1, 1.0, (lo + hi) / 2.0)
}

/// Switch thumbs slide in 0.2 s.
pub struct Anim {
    pub now: Instant,
    pub switches: [Tween; 4],
}

impl Anim {
    pub fn moving(&self) -> bool {
        self.switches.iter().any(|t| t.moving(self.now))
    }
}

impl Default for Anim {
    fn default() -> Self {
        Self {
            now: Instant::now(),
            switches: [Tween::new(0.2); 4],
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

const fn white(a: f32) -> Color {
    [1.0, 1.0, 1.0, a]
}

pub const POPUP_W: f32 = 248.0;
pub const POPUP_H: f32 = 96.0;
pub const SETTINGS_W: f32 = 300.0;
const PAD: f32 = 16.0;
const ROW: f32 = 36.0;

/// Translucent tint over the acrylic backdrop (Glance's TINT): reads as #353536 on a dark
/// desktop, like the mockup.
pub const TINT: Color = [0.11, 0.11, 0.115, 0.55];
pub const G1: Color = white(1.0);
const G2: Color = white(0.79);
const G3: Color = white(0.54);
const G4: Color = white(0.36);
const STROKE: Color = white(0.08);
const HOVER: Color = white(0.07);
const PRESS: Color = white(0.10);
const PRESS_HOT: Color = white(0.14);
const INPUT: Color = white(0.06);
const ACCENT: Color = rgb(0x60cdff);
const NOW: Color = rgb(0xff8a80);
const BLACK: Color = rgb(0x000000);

const F14: Font = font(14, 400);
const F14_600: Font = font(14, 600);
const F12: Font = font(12, 400);
const F12_600: Font = font(12, 600);
const CLOCK: Font = display_font(40, 300);
const STAT: Font = display_font(16, 400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Popup,
    Settings,
}

/// Index of a settings switch.
pub const AUTO_START: usize = 0;
pub const OVERTIME: usize = 1;
pub const NOTIFICATIONS: usize = 2;

/// Index of a preset form field (and of its hidden EDIT control).
pub const NAME: usize = 0;
pub const FOCUS_MIN: usize = 1;
pub const BREAK_MIN: usize = 2;
pub const CYCLES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hit {
    Gear,
    Main,
    Stop,
    Back,
    Toggle(usize),
    Reset,
    Select(Uuid),
    Edit(Uuid),
    Delete(Uuid),
    ConfirmDelete(Uuid),
    CancelDelete(Uuid),
    AddPreset,
    Field(usize),
    Submit,
    CancelEdit,
    /// Areas that only carry a tooltip.
    Streak,
}

impl Hit {
    /// Whether a click on it does something (pointer cursor, focusable).
    pub fn active(self) -> bool {
        !matches!(self, Hit::Streak | Hit::Field(_))
    }
}

/// Text and selection (UTF-16 offsets) of a preset form field; the EDIT control holds the
/// real state and the panel draws it.
#[derive(Clone, Default)]
pub struct FieldView {
    pub text: String,
    pub sel: (usize, usize),
}

/// Everything the panel shows, gathered before each layout.
pub struct Model<'a> {
    pub snapshot: TimerSnapshot,
    pub presets: &'a [Preset],
    pub quick: Option<&'a Preset>,
    pub stats: Stats,
    pub settings: AppSettings,
    pub autostart: bool,
    pub fields: [FieldView; 4],
}

/// View state that lives only in the panel.
pub struct Ui {
    pub view: View,
    pub form_open: bool,
    pub editing: Option<Preset>,
    pub confirming: HashSet<Uuid>,
    pub reset_armed: bool,
    pub form_error: String,
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    pub focus: Option<Hit>,
    pub focus_visible: bool,
    pub focused_field: Option<usize>,
    pub scroll: f32,
    pub anim: Anim,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            view: View::Popup,
            form_open: false,
            editing: None,
            confirming: HashSet::new(),
            reset_armed: false,
            form_error: String::new(),
            hover: None,
            pressed: None,
            focus: None,
            focus_visible: false,
            focused_field: None,
            scroll: 0.0,
            anim: Anim::default(),
        }
    }
}

pub struct Target {
    pub hit: Hit,
    pub r: R,
    pub radius: f32,
    pub tip: Option<String>,
}

/// Result of a layout pass: what to draw, where the targets are, how big the panel is.
#[derive(Default)]
pub struct Frame {
    pub prims: Vec<Prim>,
    pub targets: Vec<Target>,
    pub width: f32,
    pub height: f32,
    pub order: Vec<Hit>,
}

impl Frame {
    pub fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.targets
            .iter()
            .rev()
            .find(|t| t.r.contains(x, y))
            .map(|t| t.hit)
    }

    /// Topmost clickable target under the point.
    pub fn active_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.targets
            .iter()
            .rev()
            .filter(|t| t.hit.active())
            .find(|t| t.r.contains(x, y))
            .map(|t| t.hit)
    }

    pub fn target(&self, hit: Hit) -> Option<&Target> {
        self.targets.iter().find(|t| t.hit == hit)
    }

    fn add(&mut self, hit: Hit, r: R, radius: f32, tip: Option<String>) {
        if hit.active() || matches!(hit, Hit::Field(_)) {
            self.order.push(hit);
        }
        self.targets.push(Target {
            hit,
            r,
            radius,
            tip,
        });
    }

    fn rect(&mut self, r: R, radius: f32, fill: Option<Color>, stroke: Option<Color>) {
        self.prims.push(Prim::Rect {
            r,
            radius,
            fill,
            stroke,
        });
    }

    fn text(&mut self, r: R, text: &str, font: Font, color: Color, align: Align) {
        self.prims.push(Prim::Text {
            r,
            text: text.to_string(),
            font,
            color,
            align,
            tabular: false,
        });
    }

    fn nums(&mut self, r: R, text: &str, font: Font, color: Color, align: Align) {
        self.prims.push(Prim::Text {
            r,
            text: text.to_string(),
            font,
            color,
            align,
            tabular: true,
        });
    }

    fn icon(&mut self, icon: Icon, r: R, color: Color) {
        self.prims.push(Prim::Icon {
            icon,
            r,
            color,
            rotate: 0.0,
        });
    }

    fn line(&mut self, y: f32, w: f32) {
        self.rect(R::new(0.0, y, w, 1.0), 0.0, Some(STROKE), None);
    }
}

fn glyph_icon(g: Glyph) -> Icon {
    match g {
        Glyph::Play => Icon::Play,
        Glyph::Pause => Icon::Pause,
        Glyph::Skip => Icon::Skip,
        Glyph::Check => Icon::Check,
    }
}

/// Splits `text` into lines no wider than `w`.
fn wrap(gfx: &Gfx, font: Font, text: &str, w: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let next = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if !cur.is_empty() && gfx.measure(font, &next) > w {
            lines.push(std::mem::replace(&mut cur, word.to_string()));
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Prefix of `text` up to a UTF-16 offset.
fn prefix16(text: &str, n: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(n).collect::<Vec<_>>())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The state's main action: filled square.
    Primary,
    Normal,
    /// The gear: always last, greyer.
    Quiet,
    Disabled,
}

impl Ui {
    fn hovered(&self, h: Hit) -> bool {
        self.hover == Some(h)
    }

    fn down(&self, h: Hit) -> bool {
        self.pressed == Some(h) && self.hover == Some(h)
    }

    pub fn layout(&self, gfx: &Gfx, m: &Model, version: &str) -> Frame {
        let mut f = Frame::default();
        match self.view {
            View::Popup => self.popup(gfx, m, &mut f),
            View::Settings => self.settings(gfx, m, &mut f, version),
        }
        if self.focus_visible {
            if let Some(t) = self.focus.and_then(|h| f.target(h)) {
                if !matches!(t.hit, Hit::Field(_)) {
                    f.prims.push(Prim::Rect {
                        r: t.r.inset(-1.0),
                        radius: t.radius + 1.0,
                        fill: None,
                        stroke: Some(G1),
                    });
                }
            }
        }
        f
    }

    fn icon_button(&self, f: &mut Frame, hit: Hit, r: R, icon: Icon, kind: Kind, tip: &str) {
        let hot = self.hovered(hit) && kind != Kind::Disabled;
        let bg = match kind {
            Kind::Primary if hot || self.down(hit) => Some(PRESS_HOT),
            Kind::Primary => Some(PRESS),
            _ if self.down(hit) => Some(PRESS),
            _ if hot => Some(HOVER),
            _ => None,
        };
        if bg.is_some() {
            f.rect(r, 4.0, bg, None);
        }
        let color = match kind {
            Kind::Primary => G1,
            Kind::Normal => G2,
            Kind::Quiet if hot => G2,
            Kind::Quiet => G3,
            Kind::Disabled => G4,
        };
        let s = 16.0;
        f.icon(
            icon,
            R::new(r.l + (r.w() - s) / 2.0, r.t + (r.h() - s) / 2.0, s, s),
            color,
        );
        f.add(hit, r, 4.0, Some(tip.to_string()));
    }

    /// The 248 x 96 popup: one word, the digits, the buttons for the state and the gear.
    fn popup(&self, _gfx: &Gfx, m: &Model, f: &mut Frame) {
        let snap = &m.snapshot;
        f.width = POPUP_W;
        f.height = POPUP_H;
        let label_color = if snap.phase == Phase::Overtime { NOW } else { G3 };
        f.text(
            R::new(PAD, 14.0, POPUP_W - PAD - 12.0, 16.0),
            &view::popup_label(snap, m.quick),
            F12_600,
            label_color,
            Align::Left,
        );
        let paused = snap.phase == Phase::Focus && !snap.running;
        f.nums(
            R::new(PAD - 1.0, 32.0, 140.0, 48.0),
            &view::popup_digits(snap, m.quick),
            CLOCK,
            if paused { G3 } else { G1 },
            Align::Left,
        );
        let mut buttons: Vec<(Hit, Icon, Kind, String)> = Vec::new();
        match view::main_action_for(snap, m.quick) {
            Some(a) => buttons.push((Hit::Main, glyph_icon(a.glyph), Kind::Primary, a.label)),
            None => buttons.push((
                Hit::Main,
                Icon::Play,
                Kind::Disabled,
                view::MAIN_DISABLED_TITLE.to_string(),
            )),
        }
        if view::popup_shows_stop(snap) {
            let tip = if snap.phase == Phase::Overtime {
                "Stop: log this focus and skip the break"
            } else {
                "Stop"
            };
            buttons.push((Hit::Stop, Icon::Stop, Kind::Normal, tip.to_string()));
        }
        buttons.push((Hit::Gear, Icon::Gear, Kind::Quiet, "Settings".to_string()));
        let mut x = POPUP_W - 12.0 - buttons.len() as f32 * 34.0 + 2.0;
        for (hit, icon, kind, tip) in buttons {
            self.icon_button(f, hit, R::new(x, 40.0, 32.0, 32.0), icon, kind, &tip);
            x += 34.0;
        }
    }

    fn section(f: &mut Frame, y: f32, title: &str) -> f32 {
        f.text(R::new(PAD, y + 10.0, 200.0, 16.0), title, F12_600, G3, Align::Left);
        y + 30.0
    }

    fn settings(&self, gfx: &Gfx, m: &Model, f: &mut Frame, version: &str) {
        let snap = &m.snapshot;
        let w = SETTINGS_W;
        f.width = w;
        let r_edge = w - PAD;

        self.icon_button(f, Hit::Back, R::new(6.0, 5.0, 32.0, 32.0), Icon::Back, Kind::Normal, "Back (Esc)");
        f.text(R::new(42.0, 0.0, 120.0, 42.0), "Settings", F14_600, G1, Align::Left);
        match view::settings_timer(snap, m.quick) {
            Some(t) => f.nums(R::new(r_edge - 130.0, 0.0, 130.0, 42.0), &t, F12, G3, Align::Right),
            None => f.text(
                R::new(r_edge - 130.0, 0.0, 130.0, 42.0),
                &format!("focusdot v{version}"),
                F12,
                G4,
                Align::Right,
            ),
        }
        let mut y = 42.0;

        // Focus history.
        y = Self::section(f, y, "Focus history");
        let col = (w - 2.0 * PAD) / 4.0;
        let stats = [
            (view::stat_focus_today_value(m.stats.focus_minutes_today), "Today"),
            (view::stat_period_minutes_value(m.stats.focus_minutes_this_week), "Week"),
            (view::stat_period_minutes_value(m.stats.focus_minutes_this_month), "Month"),
            (view::stat_streak_value(m.stats.current_streak_days), "Streak"),
        ];
        for (i, (value, label)) in stats.iter().enumerate() {
            let x = PAD + i as f32 * col;
            f.nums(R::new(x, y + 4.0, col, 22.0), value, STAT, G1, Align::Left);
            f.text(R::new(x, y + 26.0, col, 16.0), label, F12, G3, Align::Left);
        }
        f.add(
            Hit::Streak,
            R::new(PAD + 3.0 * col, y + 4.0, col, 38.0),
            0.0,
            Some("Consecutive days with at least one focus session".to_string()),
        );
        y += 48.0;
        let row = R::new(8.0, y, w - 16.0, ROW);
        let armed = self.reset_armed;
        if armed {
            f.rect(row, 4.0, Some(alpha(NOW, 0.16)), None);
        } else if self.hovered(Hit::Reset) {
            f.rect(row, 4.0, Some(HOVER), None);
        }
        let (left, right, lc, rc) = if armed {
            ("Delete all history?", "Delete", NOW, NOW)
        } else {
            ("Reset history", "Reset", G3, G2)
        };
        f.text(R::new(PAD, y, 200.0, ROW), left, F14, lc, Align::Left);
        f.text(R::new(r_edge - 80.0, y, 80.0, ROW), right, F12_600, rc, Align::Right);
        let tip = if armed {
            "Click again to delete all focus history"
        } else {
            "Deletes every logged session."
        };
        f.add(Hit::Reset, row, 4.0, Some(tip.to_string()));
        y += ROW + 8.0;
        f.line(y, w);
        y += 1.0;

        // Presets.
        y = Self::section(f, y, "Presets");
        for p in m.presets {
            y = self.preset_row(gfx, m, f, p, y);
        }
        if self.form_open {
            y = self.form(gfx, m, f, y);
        } else {
            let row = R::new(8.0, y, w - 16.0, ROW);
            if self.hovered(Hit::AddPreset) {
                f.rect(row, 4.0, Some(HOVER), None);
            }
            let c = if self.hovered(Hit::AddPreset) { G2 } else { G3 };
            f.icon(Icon::Plus, R::new(PAD, y + 11.0, 14.0, 14.0), c);
            f.text(R::new(PAD + 24.0, y, 200.0, ROW), "Add preset", F14, c, Align::Left);
            f.add(Hit::AddPreset, row, 4.0, None);
            y += ROW;
        }
        if !self.form_open && !self.form_error.is_empty() {
            for line in wrap(gfx, F12, &self.form_error, w - 2.0 * PAD) {
                f.text(R::new(PAD, y, w - 2.0 * PAD, 16.0), &line, F12, NOW, Align::Left);
                y += 16.0;
            }
        }
        y += 8.0;
        f.line(y, w);
        y += 1.0;

        // Behavior.
        y = Self::section(f, y, "Behavior");
        let rows: [(&str, Option<&str>, bool); 4] = [
            (
                "Auto-start next focus",
                Some("Start the next focus when a break ends"),
                m.settings.auto_start_next_focus_after_break,
            ),
            (
                "Overtime tracking",
                Some("Keep counting after 0:00 until you press Finish focus."),
                m.settings.overtime_tracking_enabled,
            ),
            ("Notifications", None, m.settings.notifications_enabled),
            ("Launch at startup", Some("Launch on Windows startup"), m.autostart),
        ];
        for (i, (label, tip, _)) in rows.iter().enumerate() {
            let row = R::new(8.0, y, w - 16.0, ROW);
            if self.hovered(Hit::Toggle(i)) {
                f.rect(row, 4.0, Some(HOVER), None);
            }
            f.text(R::new(PAD, y, 200.0, ROW), label, F14, G1, Align::Left);
            let t = self.anim.switches[i].value(self.anim.now);
            Self::switch(f, R::new(r_edge - 40.0, y + 8.0, 40.0, 20.0), t);
            f.add(Hit::Toggle(i), row, 4.0, tip.map(str::to_string));
            y += ROW;
        }
        f.height = y + 8.0;
    }

    /// Windows 11 toggle: an outlined track with a small thumb when off, an accent track
    /// with a larger black thumb when on.
    fn switch(f: &mut Frame, r: R, t: f32) {
        let fill = alpha(ACCENT, t);
        f.rect(r, 10.0, Some(fill), Some(mix(G2, ACCENT, t)));
        let radius = 6.0 + t;
        f.prims.push(Prim::Circle {
            cx: r.l + 9.0 + 20.0 * t,
            cy: r.t + 10.0,
            radius,
            fill: mix(G2, BLACK, t),
        });
    }

    fn preset_row(&self, gfx: &Gfx, m: &Model, f: &mut Frame, p: &Preset, y: f32) -> f32 {
        let w = SETTINGS_W;
        let r_edge = w - PAD;
        let row = R::new(8.0, y, w - 16.0, ROW);
        if self.confirming.contains(&p.id) {
            let q = format!("Delete \"{}\"?", p.name);
            let cancel_w = gfx.measure(F12_600, "Cancel") + 16.0;
            let del_w = gfx.measure(F12_600, "Delete") + 16.0;
            let cancel = R::new(r_edge - cancel_w + 8.0, y + 4.0, cancel_w, 28.0);
            let del = R::new(cancel.l - del_w, y + 4.0, del_w, 28.0);
            f.text(R::new(PAD, y, del.l - PAD - 4.0, ROW), &q, F14, NOW, Align::Left);
            for (hit, r, label, c) in [
                (Hit::ConfirmDelete(p.id), del, "Delete", NOW),
                (Hit::CancelDelete(p.id), cancel, "Cancel", G2),
            ] {
                if self.hovered(hit) {
                    f.rect(r, 4.0, Some(HOVER), None);
                }
                f.text(r, label, F12_600, c, Align::Center);
                f.add(hit, r, 4.0, None);
            }
            return y + ROW;
        }
        let editing = self.editing.as_ref().is_some_and(|e| e.id == p.id);
        let row_hot = [Hit::Select(p.id), Hit::Edit(p.id), Hit::Delete(p.id)]
            .iter()
            .any(|h| self.hovered(*h));
        if row_hot {
            f.rect(row, 4.0, Some(HOVER), None);
        }
        let selected = m.quick.is_some_and(|q| q.id == p.id);
        if selected {
            f.icon(Icon::Tick, R::new(PAD, y + 11.0, 14.0, 14.0), G2);
        }
        f.text(
            R::new(PAD + 24.0, y, 150.0, ROW),
            &p.name,
            F14,
            if editing { ACCENT } else { G1 },
            Align::Left,
        );
        f.add(
            Hit::Select(p.id),
            row,
            4.0,
            Some(format!("Use {}: {}m focus / {}m break", p.name, p.focus_minutes, p.break_minutes)),
        );
        if row_hot || self.focus.is_some_and(|h| h == Hit::Edit(p.id) || h == Hit::Delete(p.id)) {
            let del = R::new(r_edge - 28.0 + 4.0, y + 4.0, 28.0, 28.0);
            let edit = R::new(del.l - 30.0, y + 4.0, 28.0, 28.0);
            self.icon_button(f, Hit::Edit(p.id), edit, Icon::Edit, Kind::Normal, "Edit preset");
            self.icon_button(f, Hit::Delete(p.id), del, Icon::Delete, Kind::Normal, "Delete preset");
        } else {
            f.nums(
                R::new(r_edge - 110.0, y, 110.0, ROW),
                &view::preset_lengths(p),
                F12,
                G3,
                Align::Right,
            );
        }
        y + ROW
    }

    /// A labelled text box; `at` gives its left, top and width.
    fn input(&self, gfx: &Gfx, m: &Model, f: &mut Frame, idx: usize, label: &str, at: R) {
        let (x, y, w) = (at.l, at.t, at.w());
        f.text(R::new(x, y, w, 16.0), label, F12, G3, Align::Left);
        let r = R::new(x, y + 20.0, w, 32.0);
        let focused = self.focused_field == Some(idx);
        let hot = self.hovered(Hit::Field(idx));
        f.rect(r, 4.0, Some(if hot && !focused { HOVER } else { INPUT }), Some(STROKE));
        if focused {
            f.rect(R::new(r.l + 1.0, r.b - 2.0, r.w() - 2.0, 2.0), 1.0, Some(ACCENT), None);
        }
        let field = &m.fields[idx];
        let tx = r.l + 10.0;
        let tw = r.w() - 20.0;
        if focused && field.sel.0 != field.sel.1 {
            let (a, b) = (field.sel.0.min(field.sel.1), field.sel.0.max(field.sel.1));
            let xa = gfx.measure(F14, &prefix16(&field.text, a));
            let xb = gfx.measure(F14, &prefix16(&field.text, b));
            let (xa, xb) = (xa.min(tw), xb.min(tw));
            f.rect(R::new(tx + xa, r.t + 7.0, (xb - xa).max(1.0), 18.0), 0.0, Some(alpha(ACCENT, 0.4)), None);
        }
        if field.text.is_empty() && idx == NAME {
            f.text(R::new(tx, r.t, tw, 32.0), "Deep work", F14, G4, Align::Left);
        } else {
            f.text(R::new(tx, r.t, tw, 32.0), &field.text, F14, G1, Align::Left);
        }
        if focused {
            let cx = gfx.measure(F14, &prefix16(&field.text, field.sel.1)).min(tw);
            f.rect(R::new(tx + cx, r.t + 7.0, 1.0, 18.0), 0.0, Some(G1), None);
        }
        f.add(Hit::Field(idx), r, 4.0, None);
    }

    /// New preset or Edit <name>: name, three numbers, Save and Cancel, the error below.
    fn form(&self, gfx: &Gfx, m: &Model, f: &mut Frame, top: f32) -> f32 {
        let (l, r) = (PAD, SETTINGS_W - PAD);
        let mut y = top + 4.0;
        let title = match &self.editing {
            Some(p) => format!("Edit {}", p.name),
            None => "New preset".to_string(),
        };
        f.text(R::new(l, y, r - l, 20.0), &title, F14_600, G1, Align::Left);
        y += 26.0;
        self.input(gfx, m, f, NAME, "Name", R::new(l, y, r - l, 0.0));
        y += 60.0;
        let col = (r - l - 16.0) / 3.0;
        for (i, (idx, label)) in [(FOCUS_MIN, "Focus (min)"), (BREAK_MIN, "Break (min)"), (CYCLES, "Cycles")]
            .iter()
            .enumerate()
        {
            self.input(gfx, m, f, *idx, label, R::new(l + i as f32 * (col + 8.0), y, col, 0.0));
        }
        y += 62.0;
        let bw = (r - l - 8.0) / 2.0;
        let save = R::new(l, y, bw, 32.0);
        let cancel = R::new(l + bw + 8.0, y, bw, 32.0);
        let save_fill = if self.hovered(Hit::Submit) || self.down(Hit::Submit) {
            mix(ACCENT, G1, 0.12)
        } else {
            ACCENT
        };
        f.rect(save, 4.0, Some(save_fill), None);
        let label = if self.editing.is_some() { "Save" } else { "Save preset" };
        f.text(save, label, F14_600, BLACK, Align::Center);
        f.add(Hit::Submit, save, 4.0, None);
        let cfill = if self.hovered(Hit::CancelEdit) { PRESS_HOT } else { PRESS };
        f.rect(cancel, 4.0, Some(cfill), None);
        f.text(cancel, "Cancel", F14, G1, Align::Center);
        f.add(Hit::CancelEdit, cancel, 4.0, None);
        y += 40.0;
        if !self.form_error.is_empty() {
            for line in wrap(gfx, F12, &self.form_error, r - l) {
                f.text(R::new(l, y, r - l, 16.0), &line, F12, NOW, Align::Left);
                y += 16.0;
            }
            y += 4.0;
        }
        y
    }
}

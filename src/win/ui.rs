//! Layout and look of the window, following `index.html` and `styles.css` of the Tauri build
//! (sizes in logical px, measured against the WebView with UI Automation).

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
    linear: bool,
}

impl Tween {
    const fn new(dur: f32, linear: bool) -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            start: None,
            dur,
            linear,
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
        let k = if self.linear { t } else { ease(t) };
        self.from + (self.to - self.from) * k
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

/// The transitions of `styles.css`: switch thumb and track .2s ease, chevron .2s ease,
/// rail width .4s linear.
pub struct Anim {
    pub now: Instant,
    pub switches: [Tween; 4],
    pub chevron: Tween,
    pub rail: Tween,
}

impl Anim {
    pub fn moving(&self) -> bool {
        self.switches.iter().any(|t| t.moving(self.now))
            || self.chevron.moving(self.now)
            || self.rail.moving(self.now)
    }
}

impl Default for Anim {
    fn default() -> Self {
        Self {
            now: Instant::now(),
            switches: [Tween::new(0.2, false); 4],
            chevron: Tween::new(0.2, false),
            rail: Tween::new(0.4, true),
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub const WIDTH: f32 = 420.0;
const PAD: f32 = 16.0;
const GAP: f32 = 12.0;
const L14: f32 = 18.0;
const L12: f32 = 16.0;

pub const BG: Color = rgb(0x101214);
const SURFACE: Color = rgb(0x16191b);
const SURFACE2: Color = rgb(0x1c1e21);
const SURFACE3: Color = rgb(0x242729);
const LINE: Color = rgb(0x313336);
const LINE_SOFT: Color = rgb(0x27292c);
pub const TEXT: Color = rgb(0xeceff2);
const MUTED: Color = rgb(0x8f9296);
const DIM: Color = rgb(0x616467);
// WebView2 colour-manages CSS colours to the display profile, a plain D2D target does not.
// These are the values the v0.1.11 window actually shows on screen (measured), so the
// native window looks the same. Greys are unaffected by the profile.
const DANGER: Color = rgb(0xd67b7a);
const FOCUS: Color = rgb(0x58b473);
const BREAK: Color = rgb(0x608fe0);
const ON_FOCUS: Color = rgb(0x06100a);
const ON_BREAK: Color = rgb(0x040e1a);
const RAIL: Color = rgb(0x202224);
const TOGGLE_BG: Color = rgb(0x141618);
const TRACK: Color = rgb(0x2c2e30);
const CHIP_SMALL_FOCUS: Color = rgb(0x50956f);
const CHIP_SMALL_BREAK: Color = rgb(0x577fb0);
/// Input background while focused (`oklch(0.18 0.005 250)`, same as the page).
pub const INPUT_FOCUS_BG: Color = BG;
pub const INPUT_BG: Color = SURFACE2;

const F14: Font = font(14, 400);
const F14_500: Font = font(14, 500);
const F14_600: Font = font(14, 600);
const F13: Font = font(13, 400);
const F12: Font = font(12, 400);
const F12_500: Font = font(12, 500);
const F12_600: Font = font(12, 600);
const DIGITS: Font = display_font(56, 600);
const STAT: Font = display_font(18, 600);
const HEAD_TIMER: Font = display_font(14, 600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Dashboard,
    Settings,
}

/// Index of a settings switch.
pub const AUTO_START: usize = 0;
pub const OVERTIME: usize = 1;
pub const NOTIFICATIONS: usize = 2;

/// Index of a preset form field (and of its child EDIT control).
pub const NAME: usize = 0;
pub const FOCUS_MIN: usize = 1;
pub const BREAK_MIN: usize = 2;
pub const CYCLES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hit {
    Gear,
    Main,
    Stop,
    Chip(Uuid),
    Back,
    Toggle(usize),
    Reset,
    ResetRow,
    PresetsHeader,
    Row(Uuid),
    Edit(Uuid),
    Delete(Uuid),
    ConfirmDelete(Uuid),
    CancelDelete(Uuid),
    Field(usize),
    Submit,
    CancelEdit,
    /// Areas that only carry a tooltip.
    Streak,
}

impl Hit {
    /// Whether a click on it does something (pointer cursor, focusable).
    pub fn active(self) -> bool {
        !matches!(
            self,
            Hit::Row(_) | Hit::Streak | Hit::Field(_) | Hit::ResetRow
        )
    }
}

/// Everything the window shows, gathered before each layout.
pub struct Model<'a> {
    pub snapshot: TimerSnapshot,
    pub presets: &'a [Preset],
    pub quick: Option<&'a Preset>,
    pub stats: Stats,
    pub settings: AppSettings,
    pub autostart: bool,
}

/// View state that lives only in the window (the DOM state of the old page).
pub struct Ui {
    pub view: View,
    pub presets_open: bool,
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
            view: View::Dashboard,
            presets_open: false,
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

/// Result of a layout pass: what to draw, where the targets and fields are, how tall it is.
#[derive(Default)]
pub struct Frame {
    pub prims: Vec<Prim>,
    pub targets: Vec<Target>,
    /// Input boxes of the preset form (content coordinates), when shown.
    pub fields: [Option<R>; 4],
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
}

fn accent(snapshot: &TimerSnapshot) -> (Color, Color, Color) {
    if snapshot.phase == Phase::Break {
        (BREAK, ON_BREAK, CHIP_SMALL_BREAK)
    } else {
        (FOCUS, ON_FOCUS, CHIP_SMALL_FOCUS)
    }
}

fn brighten(c: Color, k: f32) -> Color {
    [
        (c[0] * k).min(1.0),
        (c[1] * k).min(1.0),
        (c[2] * k).min(1.0),
        c[3],
    ]
}

fn glyph_icon(g: Glyph) -> Icon {
    match g {
        Glyph::Play => Icon::Play,
        Glyph::Pause => Icon::Pause,
        Glyph::Skip => Icon::Skip,
        Glyph::Check => Icon::Check,
    }
}

fn centered(cx: f32, w: f32) -> f32 {
    cx - w / 2.0
}

impl Ui {
    fn hovered(&self, h: Hit) -> bool {
        self.hover == Some(h)
    }

    fn down(&self, h: Hit) -> f32 {
        if self.pressed == Some(h) && self.hover == Some(h) {
            1.0
        } else {
            0.0
        }
    }

    pub fn layout(&self, gfx: &Gfx, m: &Model, version: &str) -> Frame {
        let mut f = Frame::default();
        let bottom = match self.view {
            View::Dashboard => self.dashboard(gfx, m, &mut f),
            View::Settings => self.settings(gfx, m, &mut f, version),
        };
        f.height = bottom + PAD;
        if self.focus_visible {
            if let Some(t) = self.focus.and_then(|h| f.target(h)) {
                if !matches!(t.hit, Hit::Field(_)) {
                    let (acc, _, _) = accent(&m.snapshot);
                    let r = t.r.inset(-2.0);
                    let radius = t.radius + 2.0;
                    f.prims.push(Prim::Rect {
                        r,
                        radius,
                        fill: None,
                        stroke: Some(alpha(acc, 0.55)),
                    });
                    f.prims.push(Prim::Rect {
                        r: r.inset(1.0),
                        radius: radius - 1.0,
                        fill: None,
                        stroke: Some(alpha(acc, 0.55)),
                    });
                }
            }
        }
        f
    }

    fn icon_button(&self, f: &mut Frame, hit: Hit, r: R, icon: Icon, tip: &str) {
        let hot = self.hovered(hit);
        if hot {
            f.rect(r, 4.0, Some(SURFACE3), None);
        }
        let s = 16.0;
        f.icon(
            icon,
            R::new(r.l + (r.w() - s) / 2.0, r.t + (r.h() - s) / 2.0, s, s),
            if hot { TEXT } else { MUTED },
        );
        f.add(hit, r, 4.0, Some(tip.to_string()));
    }

    fn dashboard(&self, gfx: &Gfx, m: &Model, f: &mut Frame) -> f32 {
        let snap = &m.snapshot;
        let (acc, on_acc, chip_small) = accent(snap);
        let idle = snap.phase == Phase::Idle;
        let dim = if idle || snap.running { 1.0 } else { 0.4 };

        let card_top = PAD;
        let cx = WIDTH / 2.0;
        let (il, ir) = (PAD + 17.0, WIDTH - PAD - 17.0);
        let mut y = card_top + 17.0;
        let mut body = Vec::new();
        std::mem::swap(&mut body, &mut f.prims);

        let phase = view::phase_label(snap);
        f.text(R::new(il, y, ir - il, 20.0), &phase, F14, MUTED, Align::Center);
        y += 20.0 + GAP;

        let digits = view::digits(snap, m.quick);
        let color = if snap.phase == Phase::Overtime { acc } else { TEXT };
        f.nums(
            R::new(il, y - 6.0, ir - il, 68.0),
            &digits,
            DIGITS,
            alpha(color, dim),
            Align::Center,
        );
        y += 56.0 + GAP;

        f.rect(R::new(il, y, ir - il, 4.0), 2.0, Some(RAIL), None);
        let pct = self.anim.rail.value(self.anim.now);
        if pct > 0.0 {
            f.rect(
                R::new(il, y, (ir - il) * pct, 4.0),
                2.0,
                Some(alpha(acc, dim)),
                None,
            );
        }
        y += 4.0 + GAP + 4.0;

        let action = view::main_action_for(snap, m.quick);
        let (label, tip, glyph, enabled) = match &action {
            Some(a) => (a.label.clone(), a.title.clone(), a.glyph, true),
            None => (
                view::MAIN_DISABLED_LABEL.to_string(),
                view::MAIN_DISABLED_TITLE.to_string(),
                Glyph::Play,
                false,
            ),
        };
        let lw = gfx.measure(F14_600, &label);
        let bw = (lw + 48.0).clamp(176.0, ir - il);
        let shift = if enabled { self.down(Hit::Main) } else { 0.0 };
        let br = R::new(centered(cx, bw), y + shift, bw, 32.0);
        let mut fill = acc;
        if enabled && self.hovered(Hit::Main) {
            fill = brighten(fill, 1.08);
        }
        let op = if enabled { 1.0 } else { 0.5 };
        f.rect(br, 8.0, Some(alpha(fill, op)), None);
        let content_w = (14.0 + 8.0 + lw).min(bw - 26.0);
        let gx = centered(cx, content_w);
        f.icon(
            glyph_icon(glyph),
            R::new(gx, br.t + 9.0, 14.0, 14.0),
            alpha(on_acc, op),
        );
        f.text(
            R::new(gx + 22.0, br.t, content_w - 22.0, 32.0),
            &label,
            F14_600,
            alpha(on_acc, op),
            Align::Left,
        );
        if enabled {
            f.add(Hit::Main, R::new(br.l, y, bw, 32.0), 8.0, Some(tip));
        } else {
            f.targets.push(Target {
                hit: Hit::Streak,
                r: R::new(br.l, y, bw, 32.0),
                radius: 8.0,
                tip: Some(tip),
            });
        }
        y += 32.0;

        if view::shows_stop(snap) {
            y += 4.0;
            let sw = gfx.measure(F14, "Stop") + 24.0;
            let sr = R::new(centered(cx, sw), y + self.down(Hit::Stop), sw, 32.0);
            let hot = self.hovered(Hit::Stop);
            if hot {
                f.rect(sr, 8.0, Some(SURFACE3), None);
            }
            f.text(sr, "Stop", F14, if hot { TEXT } else { MUTED }, Align::Center);
            f.add(Hit::Stop, R::new(sr.l, y, sw, 32.0), 8.0, None);
            y += 32.0;
        }

        if idle && !m.presets.is_empty() {
            y += GAP;
            let chips: Vec<(Uuid, String, String, f32, bool)> = m
                .presets
                .iter()
                .map(|p| {
                    let (label, detail) = view::chip_label(p);
                    let active = Some(p.id) == m.quick.map(|q| q.id);
                    let lf = if active { F12_500 } else { F12 };
                    let mut w = 26.0 + gfx.measure(lf, &label);
                    if !detail.is_empty() {
                        w += 6.0 + gfx.measure_nums(F12, &detail);
                    }
                    (p.id, label, detail, w.min(ir - il), active)
                })
                .collect();
            let mut rows: Vec<Vec<usize>> = vec![vec![]];
            let mut used = 0.0;
            for (i, c) in chips.iter().enumerate() {
                let extra = if rows.last().is_some_and(|r| !r.is_empty()) {
                    6.0
                } else {
                    0.0
                };
                if used + extra + c.3 > ir - il && !rows.last().unwrap().is_empty() {
                    rows.push(vec![]);
                    used = 0.0;
                }
                let extra = if rows.last().unwrap().is_empty() { 0.0 } else { 6.0 };
                used += extra + c.3;
                rows.last_mut().unwrap().push(i);
            }
            for (ri, row) in rows.iter().enumerate() {
                let total: f32 =
                    row.iter().map(|&i| chips[i].3).sum::<f32>() + 6.0 * (row.len() - 1) as f32;
                let mut x = centered(cx, total);
                let ry = y + ri as f32 * 34.0;
                for &i in row {
                    let (id, label, detail, w, active) = &chips[i];
                    let hit = Hit::Chip(*id);
                    let r = R::new(x, ry, *w, 28.0);
                    let hot = self.hovered(hit);
                    let (bg, border, fg, small) = if *active {
                        (Some(alpha(acc, 0.12)), alpha(acc, 0.55), acc, chip_small)
                    } else if hot {
                        (Some(SURFACE3), LINE, TEXT, DIM)
                    } else {
                        (None, LINE, MUTED, DIM)
                    };
                    f.rect(r, 14.0, bg, Some(border));
                    let lf = if *active { F12_500 } else { F12 };
                    let lw = gfx.measure(lf, label);
                    f.text(R::new(x + 13.0, ry, lw + 1.0, 28.0), label, lf, fg, Align::Left);
                    if !detail.is_empty() {
                        f.nums(
                            R::new(x + 13.0 + lw + 6.0, ry, w - lw - 32.0 + 1.0, 28.0),
                            detail,
                            F12,
                            small,
                            Align::Left,
                        );
                    }
                    let p = m.presets.iter().find(|p| p.id == *id);
                    f.add(hit, r, 14.0, p.map(view::chip_title));
                    x += w + 6.0;
                }
            }
            y += rows.len() as f32 * 34.0 - 6.0;
        }

        let card_bottom = y + 17.0;
        let card = R {
            l: PAD,
            t: card_top,
            r: WIDTH - PAD,
            b: card_bottom,
        };
        let mut card_prims = vec![Prim::Rect {
            r: card,
            radius: 12.0,
            fill: Some(SURFACE),
            stroke: Some(LINE_SOFT),
        }];
        card_prims.append(&mut f.prims);
        body.append(&mut card_prims);
        f.prims = body;
        self.icon_button(
            f,
            Hit::Gear,
            R::new(WIDTH - PAD - 1.0 - 8.0 - 32.0, card_top + 1.0 + 8.0, 32.0, 32.0),
            Icon::Gear,
            "Settings",
        );

        let sy = card_bottom + GAP;
        let col = (WIDTH - 2.0 * PAD) / 4.0;
        let values = [
            (view::stat_focus_today_value(m.stats.focus_minutes_today), "Today"),
            (
                view::stat_period_minutes_value(m.stats.focus_minutes_this_week),
                "Week",
            ),
            (
                view::stat_period_minutes_value(m.stats.focus_minutes_this_month),
                "Month",
            ),
            (view::stat_streak_value(m.stats.current_streak_days), "Streak"),
        ];
        for (i, (value, label)) in values.iter().enumerate() {
            let x = PAD + col * i as f32;
            if i > 0 {
                f.rect(R::new(x, sy, 1.0, 24.0 + 2.0 + L12), 0.0, Some(LINE_SOFT), None);
            }
            f.nums(R::new(x + 16.0, sy, col - 32.0, 24.0), value, STAT, TEXT, Align::Left);
            f.text(R::new(x + 16.0, sy + 26.0, col - 32.0, L12), label, F12, DIM, Align::Left);
        }
        f.targets.push(Target {
            hit: Hit::Streak,
            r: R::new(PAD + col * 3.0, sy, col, 24.0 + 2.0 + L12),
            radius: 0.0,
            tip: Some("Consecutive days with at least one focus session".to_string()),
        });
        sy + 24.0 + 2.0 + L12 + 4.0
    }

    fn switch(&self, f: &mut Frame, r: R, t: f32, acc: Color, on_acc: Color) {
        f.rect(r, 10.0, Some(mix(TRACK, acc, t)), Some(mix(LINE, acc, t)));
        f.prims.push(Prim::Circle {
            cx: r.l + 3.0 + 20.0 * t + 7.0,
            cy: r.t + 10.0,
            radius: 7.0,
            fill: mix(TEXT, on_acc, t),
        });
    }

    fn settings(&self, gfx: &Gfx, m: &Model, f: &mut Frame, version: &str) -> f32 {
        let snap = &m.snapshot;
        let (acc, on_acc, _) = accent(snap);
        let (l, r) = (PAD, WIDTH - PAD);
        let mut y = PAD;

        self.icon_button(f, Hit::Back, R::new(l, y, 32.0, 32.0), Icon::Back, "Back (Esc)");
        f.text(R::new(l + 40.0, y, 200.0, 32.0), "Settings", F14_600, TEXT, Align::Left);
        if let Some(t) = view::settings_timer(snap, m.quick) {
            f.nums(R::new(r - 200.0, y, 200.0, 32.0), &t, HEAD_TIMER, MUTED, Align::Right);
        }
        y += 32.0 + GAP;

        let rows: [(&str, Option<&str>, bool); 4] = [
            (
                "Auto-start next focus after break",
                None,
                m.settings.auto_start_next_focus_after_break,
            ),
            (
                "Overtime tracking",
                Some("Keep counting after 0:00 until you press Finish focus."),
                m.settings.overtime_tracking_enabled,
            ),
            ("Notifications", None, m.settings.notifications_enabled),
            ("Launch on Windows startup", None, m.autostart),
        ];
        let heights: Vec<f32> = rows
            .iter()
            .enumerate()
            .map(|(i, (_, hint, _))| {
                let content = 24.0 + L14 + hint.map_or(0.0, |_| 2.0 + L12);
                let border = if i < rows.len() - 1 { 1.0 } else { 0.0 };
                (content + border).max(48.0)
            })
            .collect();
        let list_h = 2.0 + heights.iter().sum::<f32>();
        let list = R::new(l, y, r - l, list_h);
        f.rect(list, 8.0, Some(TOGGLE_BG), None);
        let mut ry = y + 1.0;
        for (i, ((label, hint, _), h)) in rows.iter().zip(&heights).enumerate() {
            let hit = Hit::Toggle(i);
            let row = R::new(l + 1.0, ry, r - l - 2.0, *h);
            if self.hovered(hit) {
                let radius = if i == 0 || i == rows.len() - 1 { 7.0 } else { 0.0 };
                f.rect(row, radius, Some(SURFACE2), None);
                if radius > 0.0 {
                    let half = if i == 0 {
                        R::new(row.l, row.t + h / 2.0, row.w(), h / 2.0)
                    } else {
                        R::new(row.l, row.t, row.w(), h / 2.0)
                    };
                    f.rect(half, 0.0, Some(SURFACE2), None);
                }
            }
            let text_h = L14 + hint.map_or(0.0, |_| 2.0 + L12);
            let border = if i < rows.len() - 1 { 1.0 } else { 0.0 };
            let ty = ry + (h - border - text_h) / 2.0;
            f.text(R::new(l + 17.0, ty, 290.0, L14), label, F14, TEXT, Align::Left);
            if let Some(hint) = hint {
                f.text(R::new(l + 17.0, ty + L14 + 2.0, 300.0, L12), hint, F12, MUTED, Align::Left);
            }
            let sr = R::new(r - 1.0 - 16.0 - 40.0, ry + (h - border - 20.0) / 2.0, 40.0, 20.0);
            self.switch(f, sr, self.anim.switches[i].value(self.anim.now), acc, on_acc);
            if border > 0.0 {
                f.rect(R::new(l + 1.0, ry + h - 1.0, r - l - 2.0, 1.0), 0.0, Some(LINE_SOFT), None);
            }
            f.add(hit, row, if i == 0 || i == 3 { 7.0 } else { 0.0 }, None);
            ry += h;
        }
        f.rect(list, 8.0, None, Some(LINE_SOFT));
        y += list_h + GAP;

        let row_h = 24.0 + L14 + 2.0 + L12;
        let list2 = R::new(l, y, r - l, row_h + 2.0);
        f.rect(list2, 8.0, Some(TOGGLE_BG), None);
        let reset_row = R::new(l + 1.0, y + 1.0, r - l - 2.0, row_h);
        f.targets.push(Target {
            hit: Hit::ResetRow,
            r: reset_row,
            radius: 7.0,
            tip: None,
        });
        if matches!(self.hover, Some(Hit::Reset | Hit::ResetRow)) {
            f.rect(reset_row, 7.0, Some(SURFACE2), None);
        }
        let ty = y + 1.0 + 12.0;
        f.text(R::new(l + 17.0, ty, 250.0, L14), "Reset focus history", F14, TEXT, Align::Left);
        f.text(
            R::new(l + 17.0, ty + L14 + 2.0, 250.0, L12),
            "Deletes every logged session.",
            F12,
            MUTED,
            Align::Left,
        );
        let (reset_label, reset_tip) = if self.reset_armed {
            ("Delete all history?", "Click again to delete all focus history")
        } else {
            ("Reset", "Delete all focus history")
        };
        let rw = gfx.measure(F14, reset_label) + 16.0;
        let rh = 12.0 + L14;
        let rr = R::new(
            r - 1.0 - 16.0 - rw,
            y + 1.0 + (row_h - rh) / 2.0 + self.down(Hit::Reset),
            rw,
            rh,
        );
        if self.reset_armed {
            f.rect(rr, 4.0, Some(alpha(DANGER, 0.15)), None);
        }
        f.text(rr, reset_label, F14, DANGER, Align::Center);
        f.add(
            Hit::Reset,
            R::new(rr.l, rr.t - self.down(Hit::Reset), rw, rh),
            4.0,
            Some(reset_tip.to_string()),
        );
        f.rect(list2, 8.0, None, Some(LINE_SOFT));
        y += row_h + 2.0 + GAP;

        y = self.presets_card(gfx, m, f, y, acc, on_acc);
        y += GAP;
        f.text(R::new(l, y, r - l, L12 + 0.8), &format!("focusdot v{version}"), F12, DIM, Align::Center);
        y + L12 + 0.8
    }

    fn presets_card(&self, gfx: &Gfx, m: &Model, f: &mut Frame, top: f32, acc: Color, on_acc: Color) -> f32 {
        let (l, r) = (PAD, WIDTH - PAD);
        let head_h = if self.presets_open { 37.6 } else { 41.6 };
        let card_index = f.prims.len();
        let head = R::new(l + 1.0, top + 1.0, r - l - 2.0, head_h);
        if self.hovered(Hit::PresetsHeader) {
            f.rect(head, 11.0, Some(SURFACE2), None);
            if self.presets_open {
                f.rect(R::new(head.l, head.t + 12.0, head.w(), head_h - 12.0), 0.0, Some(SURFACE2), None);
            }
        }
        f.text(R::new(l + 17.0, top + 1.0 + 12.0, 200.0, 17.6), "Presets", F12_600, MUTED, Align::Left);
        f.prims.push(Prim::Icon {
            icon: Icon::Chevron,
            r: R::new(r - 1.0 - 16.0 - 14.0, top + 1.0 + 12.0 + 1.8, 14.0, 14.0),
            color: MUTED,
            rotate: 180.0 * self.anim.chevron.value(self.anim.now),
        });
        f.add(Hit::PresetsHeader, head, 11.0, None);
        let mut y = top + 1.0 + head_h;

        if self.presets_open {
            let (bl, br) = (l + 1.0 + 16.0, r - 1.0 - 16.0);
            for (i, p) in m.presets.iter().enumerate() {
                y = self.preset_row(gfx, f, p, bl, br, y, i + 1 == m.presets.len(), acc);
            }
            if !m.presets.is_empty() {
                y += GAP;
            }
            y = self.form(gfx, f, bl, br, y, acc, on_acc);
            if !self.form_error.is_empty() {
                y += GAP + 4.0;
                f.text(R::new(bl, y, br - bl, L12), &self.form_error, F12, DANGER, Align::Left);
                y += L12;
            }
            y += 16.0;
        }
        let bottom = y + 1.0;
        f.prims.insert(
            card_index,
            Prim::Rect {
                r: R::new(l, top, r - l, bottom - top),
                radius: 12.0,
                fill: Some(SURFACE),
                stroke: Some(LINE_SOFT),
            },
        );
        bottom
    }

    #[allow(clippy::too_many_arguments)]
    fn preset_row(&self, gfx: &Gfx, f: &mut Frame, p: &Preset, l: f32, r: f32, top: f32, last: bool, acc: Color) -> f32 {
        let confirming = self.confirming.contains(&p.id);
        let editing = self.editing.as_ref().is_some_and(|e| e.id == p.id);
        let meta_h = L14 + 2.0 + L12;
        let line_h = if confirming { meta_h + 4.0 + 25.0 } else { meta_h.max(32.0) };
        let h = (16.0 + line_h).max(48.0);
        let border = if last { 0.0 } else { 1.0 };
        let row = R::new(l, top, r - l, h + border);
        f.targets.push(Target {
            hit: Hit::Row(p.id),
            r: row,
            radius: 0.0,
            tip: None,
        });
        let hot = self.hover.is_some_and(|hv| match hv {
            Hit::Row(id) | Hit::Edit(id) | Hit::Delete(id) | Hit::ConfirmDelete(id) | Hit::CancelDelete(id) => id == p.id,
            _ => false,
        });
        let focus_within = self.focus.is_some_and(|fh| match fh {
            Hit::Edit(id) | Hit::Delete(id) | Hit::ConfirmDelete(id) | Hit::CancelDelete(id) => id == p.id,
            _ => false,
        });
        let meta_top = top + 8.0 + if confirming { 0.0 } else { (line_h - meta_h) / 2.0 };
        f.text(
            R::new(l + 4.0, meta_top, r - l - 4.0 - if confirming { 0.0 } else { 80.0 }, L14),
            &p.name,
            F14_500,
            if editing { acc } else { TEXT },
            Align::Left,
        );
        f.text(
            R::new(l + 4.0, meta_top + L14 + 2.0, r - l - 84.0, L12),
            &view::preset_detail(p),
            F12,
            MUTED,
            Align::Left,
        );
        if confirming {
            let ay = top + 8.0 + meta_h + 4.0;
            let cancel_w = gfx.measure(F13, "Cancel");
            let del_w = gfx.measure(F13, "Delete") + 12.0;
            let q = format!("Delete \"{}\"?", p.name);
            let q_w = gfx.measure(F13, &q).min(r - l - cancel_w - del_w - 24.0);
            let cx = r - cancel_w;
            let dx = cx - 8.0 - del_w;
            let qx = dx - 8.0 - q_w;
            f.text(R::new(qx, ay, q_w, 25.0), &q, F13, MUTED, Align::Left);
            let dr = R::new(dx, ay + self.down(Hit::ConfirmDelete(p.id)), del_w, 25.0);
            f.text(dr, "Delete", F13, DANGER, Align::Center);
            f.add(Hit::ConfirmDelete(p.id), R::new(dx, ay, del_w, 25.0), 4.0, None);
            let c_hot = self.hovered(Hit::CancelDelete(p.id));
            f.text(R::new(cx, ay, cancel_w, 25.0), "Cancel", F13, if c_hot { TEXT } else { MUTED }, Align::Left);
            f.add(Hit::CancelDelete(p.id), R::new(cx, ay, cancel_w, 25.0), 0.0, None);
        } else {
            let op = if hot || editing || focus_within { 1.0 } else { 0.6 };
            let by = top + 8.0 + (line_h - 32.0) / 2.0;
            let er = R::new(r - 68.0, by, 32.0, 32.0);
            let dr = R::new(r - 32.0, by, 32.0, 32.0);
            for (hit, br, icon, tip) in [
                (Hit::Edit(p.id), er, Icon::Edit, "Edit preset"),
                (Hit::Delete(p.id), dr, Icon::Delete, "Delete preset"),
            ] {
                let bh = self.hovered(hit);
                let color = match (bh, icon) {
                    (true, Icon::Delete) => {
                        f.rect(br, 4.0, Some(alpha(DANGER, 0.15 * op)), None);
                        DANGER
                    }
                    (true, _) => {
                        f.rect(br, 4.0, Some(alpha(SURFACE3, op)), None);
                        TEXT
                    }
                    _ => MUTED,
                };
                f.icon(icon, R::new(br.l + 9.0, br.t + 9.0, 14.0, 14.0), alpha(color, op));
                f.add(hit, br, 4.0, Some(tip.to_string()));
            }
        }
        if !last {
            f.rect(R::new(l, top + h, r - l, 1.0), 0.0, Some(LINE_SOFT), None);
        }
        top + h + border
    }

    #[allow(clippy::too_many_arguments)]
    fn form(&self, gfx: &Gfx, f: &mut Frame, l: f32, r: f32, top: f32, acc: Color, on_acc: Color) -> f32 {
        let box_r = |y: f32, h: f32| R::new(l, y, r - l, h);
        let inner_l = l + 13.0;
        let inner_r = r - 13.0;
        let mut y = top + 13.0;
        let title = match &self.editing {
            Some(p) => format!("Edit {}", p.name),
            None => "New preset".to_string(),
        };
        f.text(R::new(inner_l, y, inner_r - inner_l, L12), &title, F12_600, MUTED, Align::Left);
        y += L12 + 8.0;
        let field = |f: &mut Frame, idx: usize, label: &str, x: f32, w: f32, y: f32| {
            f.text(R::new(x, y, w, L12), label, F12_500, MUTED, Align::Left);
            let ir = R::new(x, y + L12 + 4.0, w, 32.0);
            let focused = self.focused_field == Some(idx);
            let hot = self.hovered(Hit::Field(idx));
            let border = if focused {
                alpha(acc, 0.6)
            } else if hot {
                LINE
            } else {
                LINE_SOFT
            };
            let bg = if focused { INPUT_FOCUS_BG } else { INPUT_BG };
            f.rect(ir, 4.0, Some(bg), Some(border));
            f.fields[idx] = Some(ir);
            f.add(Hit::Field(idx), ir, 4.0, None);
        };
        field(f, NAME, "Name", inner_l, inner_r - inner_l, y);
        y += L12 + 4.0 + 32.0 + 8.0;
        let col = (inner_r - inner_l - 24.0) / 3.0;
        for (i, (idx, label)) in [(FOCUS_MIN, "Focus (min)"), (BREAK_MIN, "Break (min)"), (CYCLES, "Cycles")]
            .iter()
            .enumerate()
        {
            field(f, *idx, label, inner_l + i as f32 * (col + 12.0), col, y);
        }
        y += L12 + 4.0 + 32.0 + 8.0 + 4.0;

        let submit = if self.editing.is_some() { "Save" } else { "Save preset" };
        let sw = gfx.measure(F14_600, submit) + 26.0;
        let mut x = inner_r;
        if self.editing.is_some() {
            let cw = gfx.measure(F14_500, "Cancel");
            x -= cw;
            let hot = self.hovered(Hit::CancelEdit);
            let cr = R::new(x, y + self.down(Hit::CancelEdit), cw, 32.0);
            f.text(cr, "Cancel", F14_500, if hot { TEXT } else { MUTED }, Align::Left);
            f.add(Hit::CancelEdit, R::new(x, y, cw, 32.0), 4.0, None);
            x -= 8.0;
        }
        x -= sw;
        let sr = R::new(x, y + self.down(Hit::Submit), sw, 32.0);
        let fill = if self.hovered(Hit::Submit) { brighten(acc, 1.08) } else { acc };
        f.rect(sr, 8.0, Some(fill), None);
        f.text(sr, submit, F14_600, on_acc, Align::Center);
        // The submit button sits before Cancel in the tab order, as in the DOM.
        let cancel_pos = f.order.iter().position(|h| *h == Hit::CancelEdit);
        f.add(Hit::Submit, R::new(x, y, sw, 32.0), 8.0, None);
        if let Some(pos) = cancel_pos {
            let submit = f.order.pop().unwrap_or(Hit::Submit);
            f.order.insert(pos, submit);
        }
        y += 32.0 + 13.0;
        f.rect(box_r(top, y - top), 8.0, None, Some(LINE_SOFT));
        y
    }
}

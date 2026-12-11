//! Text and state of the window, ported from `src/main.ts`, `src/presets.ts` and `src/stats.ts`
//! of the Tauri build. Pure functions: the window code only draws what they return.

use uuid::Uuid;

use crate::presets::{Preset, PresetInput};
use crate::timer::{Phase, TimerSnapshot};

/// Glyph drawn inside the main button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Play,
    Pause,
    Skip,
    Check,
}

/// What the main button does when clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    QuickStart,
    Pause,
    Resume,
    SkipBreak,
    Stop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MainAction {
    pub label: String,
    pub title: String,
    pub glyph: Glyph,
    pub command: Command,
}

fn main_action(label: &str, title: &str, glyph: Glyph, command: Command) -> MainAction {
    MainAction {
        label: label.to_string(),
        title: title.to_string(),
        glyph,
        command,
    }
}

/// The single primary action for the current state. Breaks cannot be paused and overtime has
/// a single exit (finish and log), so the timer card never needs more than this plus Stop.
pub fn main_action_for(snapshot: &TimerSnapshot, quick: Option<&Preset>) -> Option<MainAction> {
    match snapshot.phase {
        Phase::Idle => quick.map(|q| MainAction {
            label: format!("Start {}", preset_label(q)),
            title: format!("{}m focus / {}m break", q.focus_minutes, q.break_minutes),
            glyph: Glyph::Play,
            command: Command::QuickStart,
        }),
        Phase::Focus if snapshot.running => Some(main_action(
            "Pause",
            "Pause and keep the remaining time",
            Glyph::Pause,
            Command::Pause,
        )),
        Phase::Focus => Some(main_action(
            "Resume",
            "Continue the focus block",
            Glyph::Play,
            Command::Resume,
        )),
        Phase::Break if snapshot.break_continues_to_focus() => Some(main_action(
            "Start focus now",
            "Skip the rest of the break",
            Glyph::Skip,
            Command::SkipBreak,
        )),
        Phase::Break => Some(main_action(
            "End break",
            "End the break and the session",
            Glyph::Check,
            Command::SkipBreak,
        )),
        Phase::Overtime => Some(main_action(
            "Finish focus",
            "Log this focus (including overtime) and start the break",
            Glyph::Check,
            Command::Stop,
        )),
    }
}

/// Label and tooltip of the main button when there is nothing to start.
pub const MAIN_DISABLED_LABEL: &str = "Start";
pub const MAIN_DISABLED_TITLE: &str = "Create a preset first";

/// Stop is offered only where it differs from the main action.
pub fn shows_stop(snapshot: &TimerSnapshot) -> bool {
    snapshot.phase == Phase::Focus
        || (snapshot.phase == Phase::Break && snapshot.break_continues_to_focus())
}

/// A preset named like "25/5" already reads as a duration; showing both would print two
/// numbers. Same rule as `/^\s*\d+\s*(?:[/:x×]\s*\d+)?\s*$/i`.
pub fn is_duration_like(name: &str) -> bool {
    let s = name.trim();
    let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    if digits(s) {
        return true;
    }
    for sep in ['/', ':', 'x', 'X', '×'] {
        if let Some((a, b)) = s.split_once(sep) {
            if digits(a.trim_end()) && digits(b.trim_start()) {
                return true;
            }
        }
    }
    false
}

/// Name used in the UI: the preset's own name, or the real lengths when the name is one.
pub fn preset_label(p: &Preset) -> String {
    if is_duration_like(&p.name) {
        format!("{}/{}", p.focus_minutes, p.break_minutes)
    } else {
        p.name.clone()
    }
}

/// Chip text: the label, plus the lengths when the name does not already carry them.
pub fn chip_label(p: &Preset) -> (String, String) {
    let durations = format!("{}/{}", p.focus_minutes, p.break_minutes);
    if is_duration_like(&p.name) {
        (durations, String::new())
    } else {
        (p.name.clone(), durations)
    }
}

pub fn chip_title(p: &Preset) -> String {
    format!(
        "Start {}: {}m focus / {}m break",
        p.name, p.focus_minutes, p.break_minutes
    )
}

/// Second line of a preset row in Settings.
pub fn preset_detail(p: &Preset) -> String {
    let cycles = if p.cycles > 1 {
        format!(" · {} cycles", p.cycles)
    } else {
        String::new()
    };
    format!(
        "{}m focus · {}m break{cycles}",
        p.focus_minutes, p.break_minutes
    )
}

pub fn format_mm_ss(total_seconds: u32) -> String {
    format!("{:02}:{:02}", total_seconds / 60, total_seconds % 60)
}

/// Phase line above the digits; idle needs no label.
pub fn phase_label(snapshot: &TimerSnapshot) -> String {
    let mut label = match snapshot.phase {
        Phase::Idle => return String::new(),
        Phase::Focus => "Focus".to_string(),
        Phase::Overtime => "Overtime".to_string(),
        Phase::Break => "Break".to_string(),
    };
    if snapshot.total_cycles > 1 {
        label = format!(
            "{label} · {} of {}",
            snapshot.total_cycles - snapshot.cycles_remaining,
            snapshot.total_cycles
        );
    }
    if !snapshot.running {
        label.push_str(" (paused)");
    }
    label
}

/// The big digits: the quick start length while idle, the countdown, or `+MM:SS` in overtime.
pub fn digits(snapshot: &TimerSnapshot, quick: Option<&Preset>) -> String {
    match snapshot.phase {
        Phase::Idle => quick.map_or_else(
            || "--:--".to_string(),
            |q| format_mm_ss(q.focus_minutes * 60),
        ),
        Phase::Overtime => format!("+{}", format_mm_ss(snapshot.overtime_seconds)),
        Phase::Focus | Phase::Break => format_mm_ss(snapshot.remaining_seconds),
    }
}

/// The one word above the popup digits: the quick start preset while idle, then the phase
/// (`Paused` for a paused focus), with ` · N of M` for a multi-cycle preset.
pub fn popup_label(snapshot: &TimerSnapshot, quick: Option<&Preset>) -> String {
    let mut label = match snapshot.phase {
        Phase::Idle => return quick.map_or_else(|| "No preset".to_string(), |q| q.name.clone()),
        Phase::Focus if snapshot.running => "Focus".to_string(),
        Phase::Focus => "Paused".to_string(),
        Phase::Overtime => "Overtime".to_string(),
        Phase::Break => "Break".to_string(),
    };
    if snapshot.total_cycles > 1 {
        label = format!(
            "{label} · {} of {}",
            snapshot.total_cycles - snapshot.cycles_remaining,
            snapshot.total_cycles
        );
    }
    label
}

/// Popup digits: as [`digits`], except overtime reads `+m:ss`.
pub fn popup_digits(snapshot: &TimerSnapshot, quick: Option<&Preset>) -> String {
    if snapshot.phase == Phase::Overtime {
        let s = snapshot.overtime_seconds;
        return format!("+{}:{:02}", s / 60, s % 60);
    }
    digits(snapshot, quick)
}

/// Whether the popup shows a Stop button next to the main one: whenever there is a session
/// to end other than by the main button (in overtime Stop also logs the focus).
pub fn popup_shows_stop(snapshot: &TimerSnapshot) -> bool {
    match snapshot.phase {
        Phase::Idle => false,
        Phase::Focus | Phase::Overtime => true,
        Phase::Break => snapshot.break_continues_to_focus(),
    }
}

/// Lengths of a preset in the settings list: `25 / 5`, plus ` · 2x` for more cycles.
pub fn preset_lengths(p: &Preset) -> String {
    let base = format!("{} / {}", p.focus_minutes, p.break_minutes);
    if p.cycles > 1 {
        format!("{base} · {}x", p.cycles)
    } else {
        base
    }
}

/// Countdown in the Settings header, hidden while idle.
pub fn settings_timer(snapshot: &TimerSnapshot, quick: Option<&Preset>) -> Option<String> {
    if snapshot.phase == Phase::Idle {
        return None;
    }
    let paused = if snapshot.running { "" } else { " · paused" };
    Some(format!("{}{paused}", digits(snapshot, quick)))
}

/// Share of the phase already elapsed, 0..=1.
pub fn progress(snapshot: &TimerSnapshot) -> f32 {
    let total = match snapshot.phase {
        Phase::Idle => return 0.0,
        Phase::Overtime => return 1.0,
        Phase::Focus => snapshot.focus_minutes * 60,
        Phase::Break => snapshot.break_minutes * 60,
    };
    if total == 0 {
        return 0.0;
    }
    let elapsed = total as f32 - snapshot.remaining_seconds as f32;
    (elapsed / total as f32).clamp(0.0, 1.0)
}

/// Focus minutes today: `45m`, `1h 5m`.
pub fn stat_focus_today_value(minutes: u32) -> String {
    if minutes < 60 {
        return format!("{minutes}m");
    }
    format!("{}h {}m", minutes / 60, minutes % 60)
}

/// Streak in days, e.g. `4d`.
pub fn stat_streak_value(days: u32) -> String {
    format!("{days}d")
}

/// Focus minutes over a period (week, month, year); minutes are dropped from 10h up.
pub fn stat_period_minutes_value(minutes: u32) -> String {
    let hours = minutes / 60;
    if hours >= 10 {
        return format!("{hours}h");
    }
    format!("{hours}h {}m", minutes % 60)
}

pub const PRESET_FORM_ERROR: &str =
    "Name, focus minutes, break minutes, and cycles (≥1) are required.";

/// Same rule as `Number(value)` followed by `Number.isInteger` in the old form.
fn parse_whole(raw: &str) -> Option<u32> {
    let t = raw.trim();
    let n: f64 = if t.is_empty() { 0.0 } else { t.parse().ok()? };
    (n.fract() == 0.0 && n >= 1.0 && n <= f64::from(u32::MAX)).then_some(n as u32)
}

/// Validates the preset form fields. An empty Cycles field means one cycle.
pub fn parse_preset_form(
    id: Option<Uuid>,
    name: &str,
    focus: &str,
    brk: &str,
    cycles: &str,
) -> Result<PresetInput, String> {
    let name = name.trim();
    let cycles = if cycles.is_empty() {
        Some(1)
    } else {
        parse_whole(cycles)
    };
    match (name.is_empty(), parse_whole(focus), parse_whole(brk), cycles) {
        (false, Some(focus_minutes), Some(break_minutes), Some(cycles)) => Ok(PresetInput {
            id,
            name: name.to_string(),
            focus_minutes,
            break_minutes,
            cycles,
        }),
        _ => Err(PRESET_FORM_ERROR.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timer::Timer;

    fn preset(name: &str, focus: u32, brk: u32, cycles: u32) -> Preset {
        Preset {
            id: Uuid::new_v4(),
            name: name.to_string(),
            focus_minutes: focus,
            break_minutes: brk,
            cycles,
        }
    }

    #[test]
    fn idle_main_button_starts_the_last_preset() {
        let quick = preset("Deep work", 50, 10, 1);
        let action = main_action_for(&Timer::new().snapshot(), Some(&quick)).unwrap();
        assert_eq!(action.label, "Start Deep work");
        assert_eq!(action.title, "50m focus / 10m break");
        assert_eq!(action.command, Command::QuickStart);
        assert!(main_action_for(&Timer::new().snapshot(), None).is_none());
    }

    #[test]
    fn main_button_is_the_only_action_that_changes_per_state() {
        let focus = Timer::new().start_focus(25, 5, 2, false, true).unwrap();
        let label = |t: &Timer| main_action_for(&t.snapshot(), None).unwrap().label;
        assert_eq!(label(&focus), "Pause");
        assert_eq!(label(&focus.clone().pause().unwrap()), "Resume");
        let brk = Timer::new()
            .start_focus(1, 1, 2, false, false)
            .unwrap()
            .tick(60)
            .timer;
        assert_eq!(label(&brk), "Start focus now");
        let last = Timer::new()
            .start_focus(1, 1, 1, false, false)
            .unwrap()
            .tick(60)
            .timer;
        assert_eq!(label(&last), "End break");
        let overtime = focus.tick(25 * 60).timer;
        let action = main_action_for(&overtime.snapshot(), None).unwrap();
        assert_eq!(action.label, "Finish focus");
        assert_eq!(action.command, Command::Stop);
    }

    #[test]
    fn stop_shows_only_where_it_differs_from_the_main_action() {
        assert!(!shows_stop(&Timer::new().snapshot()));
        let focus = Timer::new().start_focus(1, 1, 2, false, true).unwrap();
        assert!(shows_stop(&focus.snapshot()));
        let brk = Timer::new()
            .start_focus(1, 1, 2, false, false)
            .unwrap()
            .tick(60)
            .timer;
        assert!(shows_stop(&brk.snapshot()));
        let last = Timer::new()
            .start_focus(1, 1, 1, false, false)
            .unwrap()
            .tick(60)
            .timer;
        assert!(!shows_stop(&last.snapshot()));
        assert!(!shows_stop(&focus.tick(60).timer.snapshot()));
    }

    #[test]
    fn a_preset_named_like_a_duration_shows_its_real_lengths_once() {
        for name in ["25/5", " 25 / 5 ", "25", "25:5", "25x5", "25X5", "25×5"] {
            assert!(is_duration_like(name), "{name}");
        }
        for name in ["Deep work", "25/5 deep", "/5", "25/", ""] {
            assert!(!is_duration_like(name), "{name}");
        }
        let p = preset("25/5", 25, 3, 99);
        assert_eq!(preset_label(&p), "25/3");
        assert_eq!(chip_label(&p), ("25/3".to_string(), String::new()));
        let d = preset("Deep", 50, 10, 1);
        assert_eq!(chip_label(&d), ("Deep".to_string(), "50/10".to_string()));
        assert_eq!(chip_title(&d), "Start Deep: 50m focus / 10m break");
    }

    #[test]
    fn preset_rows_name_cycles_only_when_more_than_one() {
        assert_eq!(
            preset_detail(&preset("A", 25, 5, 1)),
            "25m focus · 5m break"
        );
        assert_eq!(
            preset_detail(&preset("A", 25, 5, 4)),
            "25m focus · 5m break · 4 cycles"
        );
    }

    #[test]
    fn phase_label_shows_cycle_and_pause() {
        assert_eq!(phase_label(&Timer::new().snapshot()), "");
        let t = Timer::new().start_focus(25, 5, 4, false, false).unwrap();
        assert_eq!(phase_label(&t.snapshot()), "Focus · 1 of 4");
        assert_eq!(
            phase_label(&t.clone().pause().unwrap().snapshot()),
            "Focus · 1 of 4 (paused)"
        );
        let single = Timer::new().start_focus(25, 5, 1, false, false).unwrap();
        assert_eq!(phase_label(&single.snapshot()), "Focus");
        let brk = t.tick(25 * 60).timer;
        assert_eq!(phase_label(&brk.snapshot()), "Break · 1 of 4");
    }

    #[test]
    fn digits_and_settings_countdown() {
        let quick = preset("Deep", 50, 10, 1);
        assert_eq!(digits(&Timer::new().snapshot(), Some(&quick)), "50:00");
        assert_eq!(digits(&Timer::new().snapshot(), None), "--:--");
        assert_eq!(settings_timer(&Timer::new().snapshot(), Some(&quick)), None);
        let t = Timer::new()
            .start_focus(25, 5, 1, false, true)
            .unwrap()
            .tick(3)
            .timer;
        assert_eq!(digits(&t.snapshot(), None), "24:57");
        assert_eq!(
            settings_timer(&t.clone().pause().unwrap().snapshot(), None).as_deref(),
            Some("24:57 · paused")
        );
        let over = t.tick(25 * 60).timer.tick(62).timer;
        assert_eq!(digits(&over.snapshot(), None), "+01:02");
        assert_eq!(format_mm_ss(120 * 60), "120:00");
    }

    #[test]
    fn progress_follows_the_phase() {
        assert_eq!(progress(&Timer::new().snapshot()), 0.0);
        let t = Timer::new()
            .start_focus(10, 5, 1, false, true)
            .unwrap()
            .tick(150)
            .timer;
        assert!((progress(&t.snapshot()) - 0.25).abs() < 1e-6);
        assert_eq!(progress(&t.tick(600).timer.snapshot()), 1.0);
    }

    #[test]
    fn stat_values() {
        assert_eq!(stat_focus_today_value(45), "45m");
        assert_eq!(stat_focus_today_value(65), "1h 5m");
        assert_eq!(stat_period_minutes_value(0), "0h 0m");
        assert_eq!(stat_period_minutes_value(599), "9h 59m");
        assert_eq!(stat_period_minutes_value(3660), "61h");
        assert_eq!(stat_streak_value(0), "0d");
    }

    #[test]
    fn preset_form_rules() {
        let ok = parse_preset_form(None, " Deep ", "50", "10", "").unwrap();
        assert_eq!(
            (
                ok.name.as_str(),
                ok.focus_minutes,
                ok.break_minutes,
                ok.cycles
            ),
            ("Deep", 50, 10, 1)
        );
        assert_eq!(parse_preset_form(None, "A", "25.0", "5", "2").unwrap().focus_minutes, 25);
        for (name, f, b, c) in [
            ("", "25", "5", "1"),
            ("A", "", "5", "1"),
            ("A", "0", "5", "1"),
            ("A", "2.5", "5", "1"),
            ("A", "25", "5", "0"),
            ("A", "25", "x", "1"),
        ] {
            assert_eq!(
                parse_preset_form(None, name, f, b, c).unwrap_err(),
                PRESET_FORM_ERROR
            );
        }
    }

    #[test]
    fn popup_label_digits_and_stop() {
        let p = preset("Pomodoro", 25, 5, 1);
        let idle = Timer::new().snapshot();
        assert_eq!(popup_label(&idle, Some(&p)), "Pomodoro");
        assert_eq!(popup_label(&idle, None), "No preset");
        assert_eq!(popup_digits(&idle, Some(&p)), "25:00");
        assert!(!popup_shows_stop(&idle));

        let focus = Timer::new().start_focus(1, 1, 1, false, true).unwrap();
        assert_eq!(popup_label(&focus.snapshot(), Some(&p)), "Focus");
        assert!(popup_shows_stop(&focus.snapshot()));
        let paused = focus.clone().pause().unwrap();
        assert_eq!(popup_label(&paused.snapshot(), Some(&p)), "Paused");

        let over = focus.tick(60).timer.tick(192).timer;
        assert_eq!(popup_label(&over.snapshot(), Some(&p)), "Overtime");
        assert_eq!(popup_digits(&over.snapshot(), Some(&p)), "+3:12");
        assert!(popup_shows_stop(&over.snapshot()));

        let last_break = Timer::new().start_focus(1, 1, 1, false, false).unwrap().tick(60).timer;
        assert_eq!(popup_label(&last_break.snapshot(), Some(&p)), "Break");
        assert!(!popup_shows_stop(&last_break.snapshot()));

        let multi = Timer::new().start_focus(1, 1, 3, false, false).unwrap().tick(60).timer;
        assert_eq!(popup_label(&multi.snapshot(), Some(&p)), "Break · 1 of 3");
        assert!(popup_shows_stop(&multi.snapshot()));
    }

    #[test]
    fn preset_lengths_show_cycles_only_when_more_than_one() {
        assert_eq!(preset_lengths(&preset("A", 25, 5, 1)), "25 / 5");
        assert_eq!(preset_lengths(&preset("B", 50, 10, 2)), "50 / 10 · 2x");
    }
}

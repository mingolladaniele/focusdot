//! Application state and every action on it, without any window code: the Tauri commands of
//! the old build (`src-tauri/src/lib.rs`) and the timer loop, as plain methods.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::history::{FocusSession, History};
use crate::notifications::{
    break_complete_message, focus_complete_message, overtime_started_message, NotificationCopy,
};
use crate::presets::{Preset, PresetInput, PresetStore};
use crate::settings::AppSettings;
use crate::stats::{calculate_stats, Stats};
use crate::storage::{load_or_preserve, save_json};
use crate::timer::{total_focus_duration_minutes, Phase, Timer, TimerSnapshot};

/// Data folder: `FOCUSDOT_DATA_DIR` when set (throwaway profile for testing), otherwise the
/// folder the Tauri build used, `<roaming AppData>\com.focusdot.desktop\FocusDot`.
pub fn data_dir(env_override: Option<std::ffi::OsString>, roaming_app_data: &Path) -> PathBuf {
    match env_override.filter(|d| !d.is_empty()) {
        Some(dir) => dir.into(),
        None => roaming_app_data
            .join("com.focusdot.desktop")
            .join("FocusDot"),
    }
}

/// Converts wall-clock readings into whole elapsed seconds, carrying the sub-second remainder.
pub struct WallClock {
    last: SystemTime,
    carry_ms: u128,
}

impl WallClock {
    pub fn new(now: SystemTime) -> Self {
        Self {
            last: now,
            carry_ms: 0,
        }
    }

    /// Whole seconds elapsed since the previous call. A clock that moves backwards counts as 0.
    pub fn advance(&mut self, now: SystemTime) -> u32 {
        let delta = now.duration_since(self.last).unwrap_or_default();
        self.last = now;
        self.carry_ms += delta.as_millis();
        let secs = self.carry_ms / 1000;
        self.carry_ms %= 1000;
        u32::try_from(secs).unwrap_or(u32::MAX)
    }
}

pub struct Core {
    pub timer: Timer,
    pub history: History,
    pub presets: PresetStore,
    pub settings: AppSettings,
    pub focus_started_at: Option<DateTime<Utc>>,
    history_path: PathBuf,
    presets_path: PathBuf,
    settings_path: PathBuf,
}

impl Core {
    /// Loads the three JSON files from `dir`. A first launch (no `presets.json`) seeds and saves
    /// the default Pomodoro preset.
    pub fn load(dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        let stamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let history_path = dir.join("history.json");
        let presets_path = dir.join("presets.json");
        let settings_path = dir.join("settings.json");
        let history = load_or_preserve::<History>(&history_path, &stamp);
        let presets = if presets_path.exists() {
            load_or_preserve::<PresetStore>(&presets_path, &stamp)
        } else {
            let seeded = PresetStore::with_defaults();
            let _ = save_json(&presets_path, &seeded);
            seeded
        };
        let settings = load_or_preserve::<AppSettings>(&settings_path, &stamp);
        Self {
            timer: Timer::new(),
            history,
            presets,
            settings,
            focus_started_at: None,
            history_path,
            presets_path,
            settings_path,
        }
    }

    pub fn snapshot(&self) -> TimerSnapshot {
        self.timer.snapshot()
    }

    pub fn quick_start_preset(&self) -> Option<&Preset> {
        self.presets.quick_start()
    }

    pub fn stats(&self, now: DateTime<Utc>) -> Stats {
        calculate_stats(&self.history, now)
    }

    fn save_history(&self) {
        let _ = save_json(&self.history_path, &self.history);
    }

    fn save_presets(&self) -> Result<(), String> {
        save_json(&self.presets_path, &self.presets).map_err(|e| e.to_string())
    }

    fn save_settings(&self) {
        let _ = save_json(&self.settings_path, &self.settings);
    }

    /// Starts a focus session from a preset (replacing any current session) and remembers it
    /// as the quick-start preset.
    pub fn start_preset(&mut self, id: Uuid) -> Result<(), String> {
        let preset = self
            .presets
            .get(id)
            .cloned()
            .ok_or_else(|| "preset not found".to_string())?;
        let timer = self
            .timer
            .clone()
            .stop()
            .start_focus(
                preset.focus_minutes,
                preset.break_minutes,
                preset.cycles,
                self.settings.auto_start_next_focus_after_break,
                self.settings.overtime_tracking_enabled,
            )
            .map_err(|e| e.to_string())?;
        self.timer = timer;
        self.focus_started_at = Some(Utc::now());
        self.presets.mark_used(id);
        let _ = self.save_presets();
        Ok(())
    }

    /// Makes a preset the quick start one without starting it (the check in Settings).
    pub fn select_preset(&mut self, id: Uuid) -> Result<(), String> {
        if self.presets.get(id).is_none() {
            return Err("preset not found".to_string());
        }
        self.presets.mark_used(id);
        self.save_presets()
    }

    pub fn quick_start(&mut self) -> Result<(), String> {
        let id = self
            .presets
            .quick_start()
            .map(|p| p.id)
            .ok_or_else(|| "no presets".to_string())?;
        self.start_preset(id)
    }

    pub fn pause(&mut self) {
        if let Ok(t) = self.timer.clone().pause() {
            self.timer = t;
        }
    }

    pub fn resume(&mut self) {
        if let Ok(t) = self.timer.clone().resume() {
            self.timer = t;
        }
    }

    /// Stop; in overtime this is Finish focus: the session is logged and the break starts.
    pub fn stop(&mut self) {
        if self.timer.phase() == Phase::Overtime {
            self.finalize_overtime_session();
        } else {
            self.timer = self.timer.clone().stop();
            self.focus_started_at = None;
        }
    }

    /// Stop button of the popup: like [`Core::stop`], but in overtime the focus is logged and
    /// the session ends without a break.
    pub fn end_session(&mut self) {
        if self.timer.phase() == Phase::Overtime {
            self.finalize_overtime_session();
        }
        self.timer = self.timer.clone().stop();
        self.focus_started_at = None;
    }

    fn finalize_overtime_session(&mut self) {
        let snap = self.timer.snapshot();
        let started = self.focus_started_at.unwrap_or_else(Utc::now);
        let duration = total_focus_duration_minutes(snap.focus_minutes, snap.overtime_seconds);
        self.history.sessions.push(FocusSession {
            started_at: started,
            duration_minutes: duration,
        });
        self.save_history();
        self.focus_started_at = None;
        if let Ok(t) = self.timer.clone().end_overtime_start_break() {
            self.timer = t;
        }
    }

    pub fn skip_break(&mut self) {
        if let Ok(t) = self.timer.clone().skip_break() {
            self.timer = t;
            match self.timer.phase() {
                Phase::Focus => self.focus_started_at = Some(Utc::now()),
                Phase::Idle => self.focus_started_at = None,
                Phase::Break | Phase::Overtime => {}
            }
        }
    }

    pub fn save_preset(&mut self, input: PresetInput) -> Result<Preset, String> {
        let p = self.presets.upsert(input).map_err(|e| e.to_string())?;
        self.save_presets()?;
        Ok(p)
    }

    pub fn delete_preset(&mut self, id: Uuid) -> Result<(), String> {
        self.presets.remove(id);
        self.save_presets()
    }

    pub fn reset_history(&mut self) {
        self.history = History::default();
        self.save_history();
    }

    pub fn set_auto_start_next_focus_after_break(&mut self, enabled: bool) {
        self.settings.auto_start_next_focus_after_break = enabled;
        self.save_settings();
        self.timer = self.timer.clone().with_auto_start_next(enabled);
    }

    pub fn set_notifications_enabled(&mut self, enabled: bool) {
        self.settings.notifications_enabled = enabled;
        self.save_settings();
    }

    pub fn set_overtime_tracking_enabled(&mut self, enabled: bool) {
        self.settings.overtime_tracking_enabled = enabled;
        self.save_settings();
        self.timer = self.timer.clone().with_overtime_enabled(enabled);
    }

    /// Advances the timer by `elapsed` seconds, logs a completed focus and returns the toast
    /// to show, if any (only when notifications are on).
    pub fn tick(&mut self, elapsed: u32) -> Option<NotificationCopy> {
        if elapsed == 0 {
            return None;
        }
        let old_phase = self.timer.phase();
        let result = self.timer.clone().tick(elapsed);
        self.timer = result.timer;
        let notify = self.settings.notifications_enabled;

        if let Some(ev) = result.event {
            if ev.entered_overtime {
                return notify.then(overtime_started_message);
            }
            if let Some(mins) = ev.completed_focus_minutes {
                let started = self.focus_started_at.unwrap_or_else(Utc::now);
                self.history.sessions.push(FocusSession {
                    started_at: started,
                    duration_minutes: mins,
                });
                self.save_history();
                self.focus_started_at = None;
                let break_minutes = ev
                    .timer
                    .snapshot()
                    .remaining_seconds
                    .saturating_div(60)
                    .max(1);
                return notify.then(|| focus_complete_message(break_minutes));
            }
        }

        let new_phase = self.timer.phase();
        if old_phase == Phase::Break && new_phase == Phase::Idle {
            return notify.then(break_complete_message);
        }
        if old_phase == Phase::Break && new_phase == Phase::Focus {
            self.focus_started_at = Some(Utc::now());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> (assert_fs::TempDir, Core) {
        let dir = assert_fs::TempDir::new().unwrap();
        let core = Core::load(dir.path());
        (dir, core)
    }

    #[test]
    fn data_dir_matches_the_tauri_build() {
        let roaming = Path::new(r"C:\Users\x\AppData\Roaming");
        assert_eq!(
            data_dir(None, roaming),
            PathBuf::from(r"C:\Users\x\AppData\Roaming\com.focusdot.desktop\FocusDot")
        );
        assert_eq!(
            data_dir(Some("".into()), roaming),
            PathBuf::from(r"C:\Users\x\AppData\Roaming\com.focusdot.desktop\FocusDot")
        );
        assert_eq!(
            data_dir(Some(r"D:\t".into()), roaming),
            PathBuf::from(r"D:\t")
        );
    }

    #[test]
    fn first_launch_seeds_and_saves_pomodoro() {
        let (dir, core) = core();
        assert_eq!(core.presets.all().len(), 1);
        assert_eq!(core.presets.all()[0].name, "Pomodoro");
        assert!(dir.path().join("presets.json").exists());
        assert!(!dir.path().join("history.json").exists());
    }

    #[test]
    fn ending_the_session_in_overtime_logs_it_and_goes_idle() {
        let (_dir, mut core) = core();
        core.set_overtime_tracking_enabled(true);
        core.quick_start().unwrap();
        core.tick(25 * 60);
        core.tick(61);
        assert_eq!(core.snapshot().phase, Phase::Overtime);
        core.end_session();
        assert_eq!(core.snapshot().phase, Phase::Idle);
        assert_eq!(core.history.sessions.len(), 1);
        assert_eq!(core.history.sessions[0].duration_minutes, 27);
    }

    #[test]
    fn selecting_a_preset_changes_the_quick_start_without_starting() {
        let (dir, mut core) = core();
        let deep = core
            .save_preset(PresetInput {
                id: None,
                name: "Deep".to_string(),
                focus_minutes: 50,
                break_minutes: 10,
                cycles: 1,
            })
            .unwrap();
        core.select_preset(deep.id).unwrap();
        assert_eq!(core.quick_start_preset().unwrap().name, "Deep");
        assert_eq!(core.snapshot().phase, crate::timer::Phase::Idle);
        let saved = std::fs::read_to_string(dir.path().join("presets.json")).unwrap();
        assert!(saved.contains(&deep.id.to_string()));
        assert!(core.select_preset(Uuid::new_v4()).is_err());
    }

    #[test]
    fn focus_end_logs_once_and_notifies_the_break() {
        let (dir, mut core) = core();
        core.set_notifications_enabled(true);
        core.quick_start().unwrap();
        assert_eq!(core.tick(24 * 60), None);
        let toast = core.tick(60).unwrap();
        assert_eq!(toast.title, "Focus done");
        assert_eq!(toast.body, "5 min break.");
        assert_eq!(core.history.sessions.len(), 1);
        assert_eq!(core.history.sessions[0].duration_minutes, 25);
        let saved = std::fs::read_to_string(dir.path().join("history.json")).unwrap();
        assert!(saved.contains("\"durationMinutes\": 25"));
        let toast = core.tick(5 * 60).unwrap();
        assert_eq!(toast.title, "Break over");
        assert_eq!(core.snapshot().phase, Phase::Idle);
    }

    #[test]
    fn no_toast_when_notifications_are_off() {
        let (_dir, mut core) = core();
        core.set_notifications_enabled(false);
        core.quick_start().unwrap();
        assert_eq!(core.tick(25 * 60), None);
        assert_eq!(core.history.sessions.len(), 1);
    }

    #[test]
    fn overtime_finish_logs_focus_plus_rounded_overtime() {
        let (_dir, mut core) = core();
        core.set_overtime_tracking_enabled(true);
        core.quick_start().unwrap();
        let toast = core.tick(25 * 60).unwrap();
        assert_eq!(toast.title, "Overtime");
        core.tick(61);
        core.stop();
        assert_eq!(core.history.sessions[0].duration_minutes, 27);
        assert_eq!(core.snapshot().phase, Phase::Break);
    }

    #[test]
    fn auto_start_break_end_starts_focus_without_toast() {
        let (_dir, mut core) = core();
        core.set_auto_start_next_focus_after_break(true);
        core.quick_start().unwrap();
        core.tick(25 * 60);
        core.focus_started_at = None;
        assert_eq!(core.tick(5 * 60), None);
        assert_eq!(core.snapshot().phase, Phase::Focus);
        assert!(core.focus_started_at.is_some());
    }

    #[test]
    fn stop_logs_nothing_and_start_marks_last_used() {
        let (_dir, mut core) = core();
        let second = core
            .save_preset(PresetInput {
                id: None,
                name: "Deep".into(),
                focus_minutes: 50,
                break_minutes: 10,
                cycles: 1,
            })
            .unwrap();
        core.start_preset(second.id).unwrap();
        assert_eq!(core.quick_start_preset().unwrap().id, second.id);
        core.tick(60);
        core.stop();
        assert!(core.history.sessions.is_empty());
        assert_eq!(core.snapshot().phase, Phase::Idle);
    }

    #[test]
    fn a_corrupt_file_is_kept_aside_not_overwritten() {
        let dir = assert_fs::TempDir::new().unwrap();
        std::fs::write(dir.path().join("history.json"), "{ not json").unwrap();
        let mut core = Core::load(dir.path());
        assert!(core.history.sessions.is_empty());
        core.reset_history();
        let kept: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("history.json.corrupt-"))
            .collect();
        assert_eq!(kept.len(), 1);
        let content = std::fs::read_to_string(dir.path().join(&kept[0])).unwrap();
        assert_eq!(content, "{ not json");
    }

    #[test]
    fn real_files_round_trip_byte_for_byte() {
        let dir = assert_fs::TempDir::new().unwrap();
        let presets = "{\n  \"presets\": [\n    {\n      \"id\": \"4d2b387d-1ba5-4f15-bf41-29b019c881d4\",\n      \"name\": \"25/5\",\n      \"focusMinutes\": 25,\n      \"breakMinutes\": 3,\n      \"cycles\": 99\n    }\n  ],\n  \"lastUsedId\": \"4d2b387d-1ba5-4f15-bf41-29b019c881d4\"\n}";
        let settings = "{\n  \"autoStartNextFocusAfterBreak\": true,\n  \"notificationsEnabled\": false,\n  \"overtimeTrackingEnabled\": true\n}";
        let history = "{\n  \"sessions\": [\n    {\n      \"startedAt\": \"2026-06-13T10:39:38.211836900Z\",\n      \"durationMinutes\": 61\n    }\n  ]\n}";
        std::fs::write(dir.path().join("presets.json"), presets).unwrap();
        std::fs::write(dir.path().join("settings.json"), settings).unwrap();
        std::fs::write(dir.path().join("history.json"), history).unwrap();
        let core = Core::load(dir.path());
        assert!(core.settings.overtime_tracking_enabled);
        core.save_presets().unwrap();
        core.save_settings();
        core.save_history();
        let read = |n: &str| std::fs::read_to_string(dir.path().join(n)).unwrap();
        assert_eq!(read("presets.json"), presets);
        assert_eq!(read("settings.json"), settings);
        assert_eq!(read("history.json"), history);
    }
}

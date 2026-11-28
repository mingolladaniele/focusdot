pub mod autostart;
pub mod history;
pub mod notifications;
pub mod presets;
pub mod settings;
mod state;
pub mod stats;
pub mod storage;
pub mod timer;
mod tray;
mod window_layout;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

use chrono::Utc;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager};

use crate::history::{FocusSession, History};
use crate::notifications::{notify_break_complete, notify_focus_complete, notify_overtime_started};
use crate::presets::{Preset, PresetInput};
use crate::state::AppState;
use crate::stats::Stats;
use crate::storage::save_json;
use crate::timer::{should_emit_periodic_timer_tick, total_focus_duration_minutes, Phase, TimerSnapshot};
use crate::tray::{
    install_tray, refresh_tray_menu, set_tray_icon_phase, set_tray_tooltip, tray_tooltip,
    window_title_icon,
};
use crate::window_layout::{fit_main_window_height, show_main_window_bottom_right};

/// `FOCUSDOT_DATA_DIR` points the app at a throwaway profile (manual testing without
/// touching real stats); otherwise data lives under AppData.
fn data_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    if let Some(dir) = std::env::var_os("FOCUSDOT_DATA_DIR").filter(|d| !d.is_empty()) {
        return Ok(dir.into());
    }
    app.path()
        .resolve("FocusDot", BaseDirectory::AppData)
        .map_err(|e| e.to_string())
}

pub(crate) fn finalize_overtime_session(core: &mut crate::state::Core) -> TimerSnapshot {
    let snap = core.timer.snapshot();
    let started = core.focus_started_at.unwrap_or_else(Utc::now);
    let duration = total_focus_duration_minutes(snap.focus_minutes, snap.overtime_seconds);
    core.history.sessions.push(FocusSession {
        started_at: started,
        duration_minutes: duration,
    });
    let _ = save_json(&core.history_path, &core.history);
    core.focus_started_at = None;
    core.timer = core
        .timer
        .clone()
        .end_overtime_start_break()
        .expect("overtime -> break");
    core.timer.snapshot()
}

/// Starts a focus session from a preset (replacing any current session) and remembers it
/// as the quick-start preset.
pub(crate) fn start_preset_in_core(
    core: &mut crate::state::Core,
    id: uuid::Uuid,
) -> Result<TimerSnapshot, String> {
    let preset = core
        .presets
        .get(id)
        .cloned()
        .ok_or_else(|| "preset not found".to_string())?;
    let timer = core
        .timer
        .clone()
        .stop()
        .start_focus(
            preset.focus_minutes,
            preset.break_minutes,
            preset.cycles,
            core.settings.auto_start_next_focus_after_break,
            core.settings.overtime_tracking_enabled,
        )
        .map_err(|e| e.to_string())?;
    core.timer = timer;
    core.focus_started_at = Some(Utc::now());
    core.presets.mark_used(id);
    let _ = save_json(&core.presets_path, &core.presets);
    Ok(core.timer.snapshot())
}

pub(crate) fn quick_start_in_core(core: &mut crate::state::Core) -> Result<TimerSnapshot, String> {
    let id = core
        .presets
        .quick_start()
        .map(|p| p.id)
        .ok_or_else(|| "no presets".to_string())?;
    start_preset_in_core(core, id)
}

#[tauri::command]
fn list_presets(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<Preset>, String> {
    let core = state.inner.lock().map_err(|e| e.to_string())?;
    Ok(core.presets.all().to_vec())
}

#[tauri::command]
fn save_preset(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    input: PresetInput,
) -> Result<Preset, String> {
    let preset = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        let p = core.presets.upsert(input).map_err(|e| e.to_string())?;
        save_json(&core.presets_path, &core.presets).map_err(|e| e.to_string())?;
        p
    };
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    Ok(preset)
}

#[tauri::command]
fn delete_preset(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    id: uuid::Uuid,
) -> Result<(), String> {
    {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        core.presets.remove(id);
        save_json(&core.presets_path, &core.presets).map_err(|e| e.to_string())?;
    }
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_stats(state: tauri::State<'_, Arc<AppState>>) -> Result<Stats, String> {
    let core = state.inner.lock().map_err(|e| e.to_string())?;
    Ok(crate::stats::calculate_stats(&core.history, Utc::now()))
}

#[tauri::command]
fn reset_history(state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    let mut core = state.inner.lock().map_err(|e| e.to_string())?;
    core.history = History::default();
    save_json(&core.history_path, &core.history).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn get_timer(state: tauri::State<'_, Arc<AppState>>) -> Result<TimerSnapshot, String> {
    let core = state.inner.lock().map_err(|e| e.to_string())?;
    Ok(core.timer.snapshot())
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AppSettingsDto {
    auto_start_next_focus_after_break: bool,
    notifications_enabled: bool,
    overtime_tracking_enabled: bool,
}

#[tauri::command]
fn get_app_settings(state: tauri::State<'_, Arc<AppState>>) -> Result<AppSettingsDto, String> {
    let core = state.inner.lock().map_err(|e| e.to_string())?;
    Ok(AppSettingsDto {
        auto_start_next_focus_after_break: core.settings.auto_start_next_focus_after_break,
        notifications_enabled: core.settings.notifications_enabled,
        overtime_tracking_enabled: core.settings.overtime_tracking_enabled,
    })
}

#[tauri::command]
fn set_auto_start_next_focus_after_break(
    state: tauri::State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<(), String> {
    let snapshot = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        core.settings.auto_start_next_focus_after_break = enabled;
        save_json(&core.settings_path, &core.settings).map_err(|e| e.to_string())?;
        core.timer = core.timer.clone().with_auto_start_next(enabled);
        core.timer.snapshot()
    };
    let _ = state.app.emit("timer-tick", &snapshot);
    Ok(())
}

#[tauri::command]
fn set_notifications_enabled(
    state: tauri::State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<(), String> {
    let mut core = state.inner.lock().map_err(|e| e.to_string())?;
    core.settings.notifications_enabled = enabled;
    save_json(&core.settings_path, &core.settings).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn set_overtime_tracking_enabled(
    state: tauri::State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<(), String> {
    let mut core = state.inner.lock().map_err(|e| e.to_string())?;
    core.settings.overtime_tracking_enabled = enabled;
    save_json(&core.settings_path, &core.settings).map_err(|e| e.to_string())?;
    core.timer = core.timer.clone().with_overtime_enabled(enabled);
    Ok(())
}

#[tauri::command]
fn get_quick_start_preset(state: tauri::State<'_, Arc<AppState>>) -> Result<Option<Preset>, String> {
    let core = state.inner.lock().map_err(|e| e.to_string())?;
    Ok(core.presets.quick_start().cloned())
}

#[tauri::command]
fn start_preset(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    id: uuid::Uuid,
) -> Result<TimerSnapshot, String> {
    let snapshot = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        start_preset_in_core(&mut core, id)?
    };
    set_tray_icon_phase(&app, Phase::Focus).map_err(|e| e.to_string())?;
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    let _ = app.emit("timer-tick", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn quick_start(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<TimerSnapshot, String> {
    let snapshot = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        quick_start_in_core(&mut core)?
    };
    set_tray_icon_phase(&app, Phase::Focus).map_err(|e| e.to_string())?;
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    let _ = app.emit("timer-tick", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn pause_timer(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<TimerSnapshot, String> {
    let snapshot = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        let timer = core.timer.clone().pause().map_err(|e| e.to_string())?;
        core.timer = timer;
        core.timer.snapshot()
    };
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    let _ = app.emit("timer-tick", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn resume_timer(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<TimerSnapshot, String> {
    let snapshot = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        let timer = core.timer.clone().resume().map_err(|e| e.to_string())?;
        core.timer = timer;
        core.timer.snapshot()
    };
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    let _ = app.emit("timer-tick", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn stop_timer(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<TimerSnapshot, String> {
    let snapshot = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        if core.timer.phase() == Phase::Overtime {
            finalize_overtime_session(&mut core)
        } else {
            core.timer = core.timer.clone().stop();
            core.focus_started_at = None;
            core.timer.snapshot()
        }
    };
    let phase = snapshot.phase;
    set_tray_icon_phase(&app, phase).map_err(|e| e.to_string())?;
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    let _ = app.emit("timer-tick", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
fn skip_break(
    app: AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<TimerSnapshot, String> {
    let snapshot = {
        let mut core = state.inner.lock().map_err(|e| e.to_string())?;
        let timer = core
            .timer
            .clone()
            .skip_break()
            .map_err(|e| e.to_string())?;
        core.timer = timer;
        match core.timer.phase() {
            Phase::Focus => core.focus_started_at = Some(Utc::now()),
            Phase::Idle => core.focus_started_at = None,
            Phase::Break | Phase::Overtime => {}
        }
        core.timer.snapshot()
    };
    set_tray_icon_phase(&app, snapshot.phase).map_err(|e| e.to_string())?;
    refresh_tray_menu(&app, &*state).map_err(|e| e.to_string())?;
    let _ = app.emit("timer-tick", &snapshot);
    Ok(snapshot)
}

/// The dashboard reports its content height after every layout change; the window follows it.
#[tauri::command]
fn fit_window(window: tauri::WebviewWindow, height: f64) {
    fit_main_window_height(&window, height);
}

/// Converts wall-clock readings into whole elapsed seconds, carrying the sub-second remainder.
pub struct WallClock {
    last: SystemTime,
    carry_ms: u128,
}

impl WallClock {
    pub fn new(now: SystemTime) -> Self {
        Self { last: now, carry_ms: 0 }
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

fn spawn_timer_loop(state: Arc<AppState>) {
    // Elapsed time comes from the wall clock rather than counting sleeps, so the countdown
    // neither drifts nor stalls while Windows is suspended.
    let mut clock = WallClock::new(SystemTime::now());
    let mut last_tooltip = String::new();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(250));
        let elapsed = clock.advance(SystemTime::now());
        if elapsed == 0 {
            continue;
        }
        let mut core = match state.inner.lock() {
            Ok(g) => g,
            Err(_) => continue,
        };
        let old_phase = core.timer.phase();
        let tick_result = core.timer.clone().tick(elapsed);
        core.timer = tick_result.timer;
        let snapshot = core.timer.snapshot();

        if let Some(ev) = tick_result.event {
            if ev.entered_overtime {
                let notifications_enabled = core.settings.notifications_enabled;
                let app = state.app.clone();
                drop(core);
                if notifications_enabled {
                    let _ = notify_overtime_started(&app);
                }
                let _ = set_tray_icon_phase(&app, Phase::Overtime);
                let _ = refresh_tray_menu(&app, &state);
                let _ = app.emit("timer-tick", &snapshot);
                continue;
            }
            if let Some(mins) = ev.completed_focus_minutes {
                let started = core.focus_started_at.unwrap_or_else(Utc::now);
                core.history.sessions.push(FocusSession {
                    started_at: started,
                    duration_minutes: mins,
                });
                let _ = save_json(&core.history_path, &core.history);
                core.focus_started_at = None;
                let bm = ev
                    .timer
                    .snapshot()
                    .remaining_seconds
                    .saturating_div(60)
                    .max(1);
                let stats = crate::stats::calculate_stats(&core.history, Utc::now());
                let notifications_enabled = core.settings.notifications_enabled;
                let app = state.app.clone();
                drop(core);
                if notifications_enabled {
                    let _ = notify_focus_complete(&app, &stats, bm);
                }
                let _ = set_tray_icon_phase(&app, Phase::Break);
                let _ = refresh_tray_menu(&app, &state);
                let _ = app.emit("timer-tick", &snapshot);
                continue;
            }
        }

        if old_phase == Phase::Break && core.timer.phase() == Phase::Idle {
            let stats = crate::stats::calculate_stats(&core.history, Utc::now());
            let notifications_enabled = core.settings.notifications_enabled;
            let app = state.app.clone();
            drop(core);
            if notifications_enabled {
                let _ = notify_break_complete(&app, &stats);
            }
            let _ = set_tray_icon_phase(&app, Phase::Idle);
            let _ = refresh_tray_menu(&app, &state);
            let _ = app.emit("timer-tick", &snapshot);
            continue;
        }

        let new_phase = core.timer.phase();
        if old_phase == Phase::Break && new_phase == Phase::Focus {
            core.focus_started_at = Some(Utc::now());
        }
        drop(core);
        if new_phase != old_phase {
            let _ = set_tray_icon_phase(&state.app, new_phase);
            let _ = refresh_tray_menu(&state.app, &state);
        }
        if should_emit_periodic_timer_tick(&snapshot) {
            let _ = state.app.emit("timer-tick", &snapshot);
        }
        let tooltip = tray_tooltip(&snapshot);
        if tooltip != last_tooltip {
            let _ = set_tray_tooltip(&state.app, &tooltip);
            last_tooltip = tooltip;
        }
    });
}

pub fn run() {
    // Single-instance must be the first plugin so a second launch exits and
    // delegates here instead of starting another process (tray/timer/state).
    #[cfg_attr(
        not(any(
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )),
        allow(unused_mut)
    )]
    let mut builder = tauri::Builder::default();
    #[cfg(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "linux"
    ))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                show_main_window_bottom_right(&w);
            }
        }));
    }

    let app = builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let dir = data_dir(&handle).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            std::fs::create_dir_all(&dir).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            let history_path = dir.join("history.json");
            let presets_path = dir.join("presets.json");
            let settings_path = dir.join("settings.json");

            let state = Arc::new(AppState::new(
                handle.clone(),
                history_path,
                presets_path,
                settings_path,
            ));
            app.manage(state.clone());

            install_tray(app, state.clone()).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            spawn_timer_loop(state);

            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_icon(window_title_icon());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_presets,
            save_preset,
            delete_preset,
            get_stats,
            reset_history,
            get_timer,
            get_app_settings,
            set_auto_start_next_focus_after_break,
            set_notifications_enabled,
            set_overtime_tracking_enabled,
            start_preset,
            get_quick_start_preset,
            quick_start,
            pause_timer,
            resume_timer,
            stop_timer,
            skip_break,
            fit_window,
            autostart::is_autostart_enabled,
            autostart::set_autostart_enabled
        ])
        .build(tauri::generate_context!())
        .expect("failed to build focusdot");

    app.run(|handle, event| {
        if let tauri::RunEvent::WindowEvent { label, event: win_event, .. } = event {
            if label == "main" {
                match win_event {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        if let Some(w) = handle.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                    tauri::WindowEvent::Resized(_) => {
                        if let Some(w) = handle.get_webview_window("main") {
                            if w.is_minimized().unwrap_or(false) {
                                let _ = w.unminimize();
                                let _ = w.hide();
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    });
}

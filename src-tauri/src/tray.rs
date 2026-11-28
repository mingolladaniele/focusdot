use std::sync::Arc;

use chrono::Utc;
use tauri::image::Image;
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use uuid::Uuid;

use crate::presets::Preset;
use crate::state::AppState;
use crate::timer::{Phase, TimerSnapshot};
use crate::window_layout::show_main_window_bottom_right;

/// Logical size of a small (tray) icon on Windows: SM_CXSMICON at 96 DPI.
const TRAY_ICON_LOGICAL_SIZE: f64 = 16.0;

const WHITE: Rgb = (255, 255, 255);
const NEAR_BLACK: Rgb = (28, 28, 28);
const FOCUS_GREEN: Rgb = (43, 182, 115);
const BREAK_BLUE: Rgb = (74, 144, 226);

type Rgb = (u8, u8, u8);

/// What the tray icon shows: a filled disk while time runs, a ring while nothing runs
/// (idle, paused).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayLook {
    pub color: Rgb,
    pub ring: bool,
}

pub fn tray_look(snapshot: &TimerSnapshot, light_taskbar: bool) -> TrayLook {
    match snapshot.phase {
        Phase::Idle => TrayLook {
            color: if light_taskbar { NEAR_BLACK } else { WHITE },
            ring: true,
        },
        Phase::Focus | Phase::Overtime => TrayLook {
            color: FOCUS_GREEN,
            ring: !snapshot.running,
        },
        Phase::Break => TrayLook {
            color: BREAK_BLUE,
            ring: false,
        },
    }
}

/// Anti-aliased coverage (0..=1) of a disk of `radius` at distance `dist` from its centre.
fn disk_coverage(dist: f32, radius: f32) -> f32 {
    (radius - dist + 0.5).clamp(0.0, 1.0)
}

fn darken(c: Rgb, factor: f32) -> Rgb {
    let f = |v: u8| (f32::from(v) * factor).round() as u8;
    (f(c.0), f(c.1), f(c.2))
}

/// RGBA icon drawn at its final pixel size, so Windows does not rescale (and blur) it.
/// A ring is about 1/8 of the size thick; on a light taskbar filled disks get a 1 px darker
/// edge so they do not bleed into the background.
fn render_icon(look: TrayLook, light_taskbar: bool, size: u32) -> Image<'static> {
    let n = size as usize;
    let radius = size as f32 / 2.0 - 0.5;
    let centre = (size as f32 - 1.0) / 2.0;
    let stroke = (size as f32 / 8.0).max(1.5);
    let edge = darken(look.color, 0.7);
    let mut buf = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let dx = x as f32 - centre;
            let dy = y as f32 - centre;
            let dist = (dx * dx + dy * dy).sqrt();
            let outer = disk_coverage(dist, radius);
            let (rgb, alpha) = if look.ring {
                (look.color, outer - disk_coverage(dist, radius - stroke))
            } else if light_taskbar {
                let core = disk_coverage(dist, radius - 1.0);
                let mix = |a: u8, b: u8| {
                    (f32::from(a) * core + f32::from(b) * (1.0 - core)).round() as u8
                };
                let rgb = (
                    mix(look.color.0, edge.0),
                    mix(look.color.1, edge.1),
                    mix(look.color.2, edge.2),
                );
                (rgb, outer)
            } else {
                (look.color, outer)
            };
            let i = (y * n + x) * 4;
            buf[i] = rgb.0;
            buf[i + 1] = rgb.1;
            buf[i + 2] = rgb.2;
            buf[i + 3] = (alpha * 255.0).round() as u8;
        }
    }
    Image::new_owned(buf, size, size)
}

/// Large idle dot for the window/taskbar icon (Windows scales small tray assets poorly).
pub fn window_title_icon() -> Image<'static> {
    render_icon(
        TrayLook {
            color: WHITE,
            ring: false,
        },
        false,
        256,
    )
}

/// Physical pixel size of a tray icon on the primary monitor (16 px at 100%, 20 px at 125%).
fn tray_icon_size<R: Runtime>(app: &AppHandle<R>) -> u32 {
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);
    (TRAY_ICON_LOGICAL_SIZE * scale).round().max(16.0) as u32
}

/// Whether the Windows taskbar uses the light theme (`SystemUsesLightTheme`).
#[cfg(windows)]
pub fn light_taskbar() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme"))
        .map(|v| v != 0)
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn light_taskbar() -> bool {
    false
}

pub fn icon_for_snapshot<R: Runtime>(
    app: &AppHandle<R>,
    snapshot: &TimerSnapshot,
) -> Image<'static> {
    let light = light_taskbar();
    render_icon(tray_look(snapshot, light), light, tray_icon_size(app))
}

/// Tooltip shown when hovering the tray icon (Windows / macOS; Linux unsupported by tray-icon),
/// e.g. `focusdot · Focus · 12 min left · 2/4`.
pub fn tray_tooltip(snapshot: &TimerSnapshot) -> String {
    let mut parts = vec!["focusdot".to_string()];
    match snapshot.phase {
        Phase::Idle => parts.push("Idle".to_string()),
        Phase::Focus | Phase::Break => {
            let label = if snapshot.phase == Phase::Focus {
                "Focus"
            } else {
                "Break"
            };
            parts.push(label.to_string());
            parts.push(format!(
                "{} min left",
                snapshot.remaining_seconds.div_ceil(60)
            ));
        }
        Phase::Overtime => {
            parts.push("Overtime".to_string());
            parts.push(format!("+{} min", snapshot.overtime_seconds / 60));
        }
    }
    if snapshot.phase != Phase::Idle && snapshot.total_cycles > 1 {
        let current = snapshot.total_cycles - snapshot.cycles_remaining;
        parts.push(format!("{}/{}", current, snapshot.total_cycles));
    }
    if snapshot.phase != Phase::Idle && !snapshot.running {
        parts.push("paused".to_string());
    }
    parts.join(" · ")
}

/// Session controls for the tray menu, mirroring the dashboard: the primary action for the
/// current state first, then Stop where it means something different from the primary.
/// Breaks cannot be paused and overtime has a single exit, so neither offers Pause.
pub fn session_menu_items(snapshot: &TimerSnapshot) -> Vec<(&'static str, &'static str)> {
    match snapshot.phase {
        Phase::Idle => vec![],
        Phase::Focus if snapshot.running => vec![("pause", "Pause"), ("stop", "Stop")],
        Phase::Focus => vec![("resume", "Resume"), ("stop", "Stop")],
        Phase::Break if snapshot.break_continues_to_focus() => {
            vec![("skip_break", "Start focus now"), ("stop", "Stop")]
        }
        Phase::Break => vec![("skip_break", "End break")],
        Phase::Overtime => vec![("stop", "Finish focus")],
    }
}

/// Root menu label for the preset the tray starts with: one duration format everywhere.
pub fn quick_start_label(name: &str, focus_minutes: u32, break_minutes: u32) -> String {
    format!("Start {name} · {focus_minutes}/{break_minutes}")
}

/// Label of a preset inside the "Other presets" submenu.
pub fn preset_menu_label(name: &str, focus_minutes: u32, break_minutes: u32) -> String {
    format!("{name} · {focus_minutes}/{break_minutes}")
}

/// Presets listed under "Other presets": the quick start preset would be there twice.
pub fn other_presets(presets: &[Preset], quick_id: Option<Uuid>) -> Vec<&Preset> {
    presets
        .iter()
        .filter(|p| Some(p.id) != quick_id)
        .collect()
}

/// Build root tray menu (presets submenu + controls).
pub fn build_root_menu<R: Runtime>(
    handle: &AppHandle<R>,
    state: &Arc<AppState>,
) -> tauri::Result<Menu<R>> {
    let core = state.inner.lock().expect("state mutex poisoned");
    let snapshot = core.timer.snapshot();
    let phase = snapshot.phase;
    let presets_snapshot = core.presets.all().to_vec();
    let quick = core.presets.quick_start().cloned();
    drop(core);

    let mut items: Vec<Box<dyn IsMenuItem<R>>> = Vec::new();

    if phase == Phase::Idle {
        if let Some(p) = &quick {
            let text = quick_start_label(&p.name, p.focus_minutes, p.break_minutes);
            let start = MenuItem::with_id(handle, "quick_start", text, true, None::<&str>)?;
            items.push(Box::new(start));
        }
        let others = other_presets(&presets_snapshot, quick.as_ref().map(|p| p.id));
        if !others.is_empty() {
            let preset_items: Vec<MenuItem<R>> = others
                .iter()
                .map(|p| {
                    let id = format!("preset:{}", p.id);
                    let text = preset_menu_label(&p.name, p.focus_minutes, p.break_minutes);
                    MenuItem::with_id(handle, id, text, true, None::<&str>)
                })
                .collect::<tauri::Result<_>>()?;
            let preset_refs: Vec<&dyn IsMenuItem<R>> = preset_items
                .iter()
                .map(|i| i as &dyn IsMenuItem<R>)
                .collect();
            let presets = Submenu::with_items(handle, "Other presets", true, &preset_refs)?;
            items.push(Box::new(presets));
        }
    }

    for (id, label) in session_menu_items(&snapshot) {
        items.push(Box::new(MenuItem::with_id(
            handle,
            id,
            label,
            true,
            None::<&str>,
        )?));
    }

    let sep = PredefinedMenuItem::separator(handle)?;
    items.push(Box::new(sep));
    let open = MenuItem::with_id(handle, "dashboard", "Open focusdot", true, None::<&str>)?;
    items.push(Box::new(open));
    let settings = MenuItem::with_id(handle, "settings", "Settings", true, None::<&str>)?;
    items.push(Box::new(settings));

    let sep = PredefinedMenuItem::separator(handle)?;
    items.push(Box::new(sep));

    let quit = MenuItem::with_id(handle, "exit", "Quit", true, None::<&str>)?;
    items.push(Box::new(quit));

    let refs: Vec<&dyn IsMenuItem<R>> = items.iter().map(|b| b.as_ref()).collect();
    Menu::with_items(handle, &refs)
}

pub fn handle_menu_event<R: Runtime>(
    app: &AppHandle<R>,
    state: &Arc<AppState>,
    event: &tauri::menu::MenuEvent,
) {
    let id = event.id().as_ref();
    match id {
        "exit" => app.exit(0),
        "dashboard" => show_view(app, "dashboard"),
        "settings" => show_view(app, "settings"),
        "pause" => {
            if let Ok(mut c) = state.inner.lock() {
                if let Ok(t) = c.timer.clone().pause() {
                    c.timer = t;
                }
            }
            let _ = refresh_tray_menu(app, state);
            if let Ok(c) = state.inner.lock() {
                let snap = c.timer.snapshot();
                drop(c);
                let _ = app.emit("timer-tick", &snap);
            }
        }
        "resume" => {
            if let Ok(mut c) = state.inner.lock() {
                if let Ok(t) = c.timer.clone().resume() {
                    c.timer = t;
                }
            }
            let _ = refresh_tray_menu(app, state);
            if let Ok(c) = state.inner.lock() {
                let snap = c.timer.snapshot();
                drop(c);
                let _ = app.emit("timer-tick", &snap);
            }
        }
        "stop" => {
            {
                let mut c = match state.inner.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                if c.timer.phase() == Phase::Overtime {
                    crate::finalize_overtime_session(&mut c);
                } else {
                    c.timer = c.timer.clone().stop();
                    c.focus_started_at = None;
                }
            }
            let _ = refresh_tray_menu(app, state);
            if let Ok(c) = state.inner.lock() {
                let snap = c.timer.snapshot();
                drop(c);
                let _ = app.emit("timer-tick", &snap);
            }
        }
        "skip_break" => {
            {
                let mut c = match state.inner.lock() {
                    Ok(g) => g,
                    Err(_) => return,
                };
                match c.timer.clone().skip_break() {
                    Ok(t) => {
                        c.timer = t;
                        match c.timer.phase() {
                            Phase::Focus => c.focus_started_at = Some(Utc::now()),
                            Phase::Idle => c.focus_started_at = None,
                            Phase::Break | Phase::Overtime => {}
                        }
                    }
                    Err(_) => return,
                }
            }
            let _ = refresh_tray_menu(app, state);
            if let Ok(c) = state.inner.lock() {
                let snap = c.timer.snapshot();
                drop(c);
                let _ = app.emit("timer-tick", &snap);
            }
        }
        "quick_start" => {
            start_and_notify(app, state, crate::quick_start_in_core);
        }
        s if s.starts_with("preset:") => {
            if let Ok(uid) = Uuid::parse_str(s.trim_start_matches("preset:")) {
                start_and_notify(app, state, |core| crate::start_preset_in_core(core, uid));
            }
        }
        _ => {}
    }
}

/// Shows the dashboard window on `view` ("dashboard" or "settings"; see `showView` in main.ts).
fn show_view<R: Runtime>(app: &AppHandle<R>, view: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit("show-view", view);
        show_main_window_bottom_right(&window);
    }
}

fn start_and_notify<R: Runtime>(
    app: &AppHandle<R>,
    state: &Arc<AppState>,
    start: impl FnOnce(&mut crate::state::Core) -> Result<TimerSnapshot, String>,
) {
    let snap = {
        let mut c = match state.inner.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        match start(&mut c) {
            Ok(snap) => snap,
            Err(_) => return,
        }
    };
    let _ = refresh_tray_menu(app, state);
    let _ = app.emit("timer-tick", &snap);
}

/// First tray install (setup).
pub fn install_tray<R: Runtime>(
    app: &mut tauri::App<R>,
    state: Arc<AppState>,
) -> tauri::Result<()> {
    let handle = app.handle().clone();
    let menu = build_root_menu(&handle, &state)?;
    let snapshot = {
        let core = state.inner.lock().expect("state mutex poisoned");
        core.timer.snapshot()
    };
    let icon = icon_for_snapshot(&handle, &snapshot);

    let state_for_menu = state.clone();
    TrayIconBuilder::with_id("focusdot_tray")
        .icon(icon)
        .tooltip(tray_tooltip(&snapshot))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_view(tray.app_handle(), "dashboard");
            }
        })
        .on_menu_event(move |app, event| {
            handle_menu_event(app, &state_for_menu, &event);
        })
        .build(app)?;

    Ok(())
}

pub fn refresh_tray_menu<R: Runtime>(
    app: &AppHandle<R>,
    state: &Arc<AppState>,
) -> tauri::Result<()> {
    let menu = build_root_menu(app, state)?;
    let snapshot = state
        .inner
        .lock()
        .expect("state mutex poisoned")
        .timer
        .snapshot();
    if let Some(tray) = app.tray_by_id("focusdot_tray") {
        tray.set_menu(Some(menu))?;
        let _ = tray.set_tooltip(Some(tray_tooltip(&snapshot)));
        let _ = tray.set_icon(Some(icon_for_snapshot(app, &snapshot)));
    }
    Ok(())
}

/// Redraws the tray icon from the current timer state (after a taskbar theme change).
pub fn refresh_tray_icon<R: Runtime>(
    app: &AppHandle<R>,
    state: &Arc<AppState>,
) -> tauri::Result<()> {
    let snapshot = state
        .inner
        .lock()
        .expect("state mutex poisoned")
        .timer
        .snapshot();
    if let Some(tray) = app.tray_by_id("focusdot_tray") {
        tray.set_icon(Some(icon_for_snapshot(app, &snapshot)))?;
    }
    Ok(())
}

pub fn set_tray_tooltip<R: Runtime>(app: &AppHandle<R>, text: &str) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("focusdot_tray") {
        tray.set_tooltip(Some(text))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        other_presets, preset_menu_label, quick_start_label, render_icon, session_menu_items,
        tray_look, tray_tooltip, TrayLook, BREAK_BLUE, FOCUS_GREEN, NEAR_BLACK, WHITE,
    };
    use crate::presets::Preset;
    use crate::timer::Timer;
    use uuid::Uuid;

    fn pixel(img: &tauri::image::Image<'_>, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width() + x) * 4) as usize;
        img.rgba()[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn idle_is_a_ring_that_follows_the_taskbar_theme() {
        let idle = Timer::new().snapshot();
        assert_eq!(
            tray_look(&idle, false),
            TrayLook {
                color: WHITE,
                ring: true
            }
        );
        assert_eq!(
            tray_look(&idle, true),
            TrayLook {
                color: NEAR_BLACK,
                ring: true
            }
        );
    }

    #[test]
    fn paused_focus_is_a_ring_running_focus_and_break_are_disks() {
        let focus = Timer::new().start_focus(25, 5, 2, false, false).unwrap();
        assert_eq!(
            tray_look(&focus.snapshot(), false),
            TrayLook {
                color: FOCUS_GREEN,
                ring: false
            }
        );
        let paused = focus.clone().pause().unwrap();
        assert_eq!(
            tray_look(&paused.snapshot(), false),
            TrayLook {
                color: FOCUS_GREEN,
                ring: true
            }
        );
        let brk = focus.tick(25 * 60).timer;
        assert_eq!(
            tray_look(&brk.snapshot(), true),
            TrayLook {
                color: BREAK_BLUE,
                ring: false
            }
        );
    }

    #[test]
    fn ring_has_a_transparent_centre_and_disk_is_filled() {
        for size in [16, 20, 24, 32] {
            let ring = render_icon(
                TrayLook {
                    color: WHITE,
                    ring: true,
                },
                false,
                size,
            );
            assert_eq!(ring.width(), size);
            assert_eq!(pixel(&ring, size / 2, size / 2)[3], 0);
            assert_eq!(pixel(&ring, size / 2, 1)[3], 255);
            assert_eq!(pixel(&ring, 0, 0)[3], 0);

            let disk = render_icon(
                TrayLook {
                    color: FOCUS_GREEN,
                    ring: false,
                },
                false,
                size,
            );
            assert_eq!(pixel(&disk, size / 2, size / 2), [43, 182, 115, 255]);
        }
    }

    #[test]
    fn disk_gets_a_darker_edge_only_on_a_light_taskbar() {
        let look = TrayLook {
            color: FOCUS_GREEN,
            ring: false,
        };
        let dark = render_icon(look, false, 20);
        let light = render_icon(look, true, 20);
        assert_eq!(pixel(&dark, 10, 0)[..3], [43, 182, 115]);
        assert!(pixel(&light, 10, 0)[1] < 182);
        assert_eq!(pixel(&light, 10, 10), [43, 182, 115, 255]);
    }

    fn ids(t: &Timer) -> Vec<&'static str> {
        session_menu_items(&t.snapshot())
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    #[test]
    fn menu_offers_one_primary_action_per_state() {
        let idle = Timer::new();
        assert!(ids(&idle).is_empty());

        let focus = Timer::new().start_focus(1, 1, 2, false, true).unwrap();
        assert_eq!(ids(&focus), ["pause", "stop"]);
        assert_eq!(ids(&focus.clone().pause().unwrap()), ["resume", "stop"]);

        let brk = Timer::new()
            .start_focus(1, 1, 2, false, false)
            .unwrap()
            .tick(60)
            .timer;
        assert_eq!(ids(&brk), ["skip_break", "stop"]);

        let last_break = Timer::new()
            .start_focus(1, 1, 1, false, false)
            .unwrap()
            .tick(60)
            .timer;
        assert_eq!(
            session_menu_items(&last_break.snapshot()),
            [("skip_break", "End break")]
        );

        let overtime = focus.tick(60).timer;
        assert_eq!(
            session_menu_items(&overtime.snapshot()),
            [("stop", "Finish focus")]
        );
    }

    #[test]
    fn tooltip_idle() {
        assert_eq!(tray_tooltip(&Timer::new().snapshot()), "focusdot · Idle");
    }

    #[test]
    fn tooltip_shows_minutes_left_rounded_up() {
        let t = Timer::new()
            .start_focus(25, 5, 1, false, false)
            .unwrap()
            .tick(30)
            .timer;
        assert_eq!(
            tray_tooltip(&t.snapshot()),
            "focusdot · Focus · 25 min left"
        );
        let t = t.tick(31).timer;
        assert_eq!(
            tray_tooltip(&t.snapshot()),
            "focusdot · Focus · 24 min left"
        );
    }

    #[test]
    fn tooltip_shows_cycle_and_pause() {
        let t = Timer::new()
            .start_focus(25, 5, 4, false, false)
            .unwrap()
            .pause()
            .unwrap();
        assert_eq!(
            tray_tooltip(&t.snapshot()),
            "focusdot · Focus · 25 min left · 1/4 · paused"
        );
    }

    #[test]
    fn tooltip_overtime() {
        let t = Timer::new()
            .start_focus(1, 5, 1, false, true)
            .unwrap()
            .tick(60)
            .timer
            .tick(125)
            .timer;
        assert_eq!(tray_tooltip(&t.snapshot()), "focusdot · Overtime · +2 min");
    }

    fn preset(name: &str, focus_minutes: u32, break_minutes: u32) -> Preset {
        Preset {
            id: Uuid::new_v4(),
            name: name.to_string(),
            focus_minutes,
            break_minutes,
            cycles: 1,
        }
    }

    #[test]
    fn quick_start_row_shows_name_and_durations() {
        assert_eq!(quick_start_label("Pomodoro", 25, 5), "Start Pomodoro · 25/5");
    }

    #[test]
    fn preset_rows_use_the_same_duration_format() {
        assert_eq!(preset_menu_label("Deep work", 50, 10), "Deep work · 50/10");
    }

    #[test]
    fn other_presets_leave_the_quick_start_one_out() {
        let pomodoro = preset("Pomodoro", 25, 5);
        let deep = preset("Deep work", 50, 10);
        let presets = vec![pomodoro.clone(), deep.clone()];

        let others = other_presets(&presets, Some(pomodoro.id));
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].name, "Deep work");

        assert!(other_presets(std::slice::from_ref(&pomodoro), Some(pomodoro.id)).is_empty());
        assert_eq!(other_presets(&presets, None).len(), 2);
    }
}

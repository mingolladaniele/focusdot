//! What the tray shows: icon look and pixels, tooltip, and the popup menu model.

use uuid::Uuid;

use crate::presets::Preset;
use crate::timer::{Phase, TimerSnapshot};

/// Logical size of a small (tray) icon on Windows: SM_CXSMICON at 96 DPI.
pub const TRAY_ICON_LOGICAL_SIZE: f64 = 16.0;

pub const WHITE: Rgb = (255, 255, 255);
pub const NEAR_BLACK: Rgb = (28, 28, 28);
pub const FOCUS_GREEN: Rgb = (43, 182, 115);
pub const BREAK_BLUE: Rgb = (74, 144, 226);

pub type Rgb = (u8, u8, u8);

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

/// Straight (not premultiplied) RGBA icon of `size` x `size` pixels, drawn at its final size
/// so Windows does not rescale (and blur) it. A ring is about 1/8 of the size thick; on a
/// light taskbar filled disks get a 1 px darker edge so they do not bleed into the background.
pub fn render_icon(look: TrayLook, light_taskbar: bool, size: u32) -> Vec<u8> {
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
    buf
}

/// Large idle dot for the window/taskbar icon (Windows scales small tray assets poorly).
pub fn window_title_icon() -> Vec<u8> {
    render_icon(
        TrayLook {
            color: WHITE,
            ring: false,
        },
        false,
        256,
    )
}

/// Physical pixel size of a tray icon for a monitor scale (16 px at 100%, 20 px at 125%).
pub fn tray_icon_size(scale: f64) -> u32 {
    (TRAY_ICON_LOGICAL_SIZE * scale).round().max(16.0) as u32
}

/// Tooltip shown when hovering the tray icon, e.g. `focusdot · Focus · 12 min left · 2/4`.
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
    presets.iter().filter(|p| Some(p.id) != quick_id).collect()
}

/// One row of the tray menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Action { id: String, label: String },
    Separator,
    Submenu { label: String, items: Vec<Node> },
}

fn action(id: &str, label: String) -> Node {
    Node::Action {
        id: id.to_string(),
        label,
    }
}

/// Tray menu for a timer state: the quick start preset and the other presets while idle,
/// then the session controls, then the window actions and Quit.
pub fn menu_model(
    snapshot: &TimerSnapshot,
    presets: &[Preset],
    quick: Option<&Preset>,
) -> Vec<Node> {
    let mut nodes = Vec::new();
    if snapshot.phase == Phase::Idle {
        if let Some(p) = quick {
            nodes.push(action(
                "quick_start",
                quick_start_label(&p.name, p.focus_minutes, p.break_minutes),
            ));
        }
        let others = other_presets(presets, quick.map(|p| p.id));
        if !others.is_empty() {
            nodes.push(Node::Submenu {
                label: "Other presets".to_string(),
                items: others
                    .iter()
                    .map(|p| {
                        action(
                            &format!("preset:{}", p.id),
                            preset_menu_label(&p.name, p.focus_minutes, p.break_minutes),
                        )
                    })
                    .collect(),
            });
        }
    }
    for (id, label) in session_menu_items(snapshot) {
        nodes.push(action(id, label.to_string()));
    }
    nodes.push(Node::Separator);
    nodes.push(action("dashboard", "Open focusdot".to_string()));
    nodes.push(action("settings", "Settings".to_string()));
    nodes.push(Node::Separator);
    nodes.push(action("exit", "Quit".to_string()));
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timer::Timer;

    fn pixel(img: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        img[i..i + 4].try_into().unwrap()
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
            let look = TrayLook {
                color: WHITE,
                ring: true,
            };
            let ring = render_icon(look, false, size);
            assert_eq!(ring.len(), (size * size * 4) as usize);
            assert_eq!(pixel(&ring, size, size / 2, size / 2)[3], 0);
            assert_eq!(pixel(&ring, size, size / 2, 1)[3], 255);
            assert_eq!(pixel(&ring, size, 0, 0)[3], 0);

            let disk = render_icon(
                TrayLook {
                    color: FOCUS_GREEN,
                    ring: false,
                },
                false,
                size,
            );
            assert_eq!(pixel(&disk, size, size / 2, size / 2), [43, 182, 115, 255]);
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
        assert_eq!(pixel(&dark, 20, 10, 0)[..3], [43, 182, 115]);
        assert!(pixel(&light, 20, 10, 0)[1] < 182);
        assert_eq!(pixel(&light, 20, 10, 10), [43, 182, 115, 255]);
    }

    #[test]
    fn tray_icon_follows_the_monitor_scale() {
        assert_eq!(tray_icon_size(1.0), 16);
        assert_eq!(tray_icon_size(1.25), 20);
        assert_eq!(tray_icon_size(1.5), 24);
        assert_eq!(tray_icon_size(0.5), 16);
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

    fn preset(name: &str, focus_minutes: u32, break_minutes: u32, cycles: u32) -> Preset {
        Preset {
            id: Uuid::new_v4(),
            name: name.to_string(),
            focus_minutes,
            break_minutes,
            cycles,
        }
    }

    #[test]
    fn quick_start_row_shows_name_and_durations() {
        assert_eq!(
            quick_start_label("Pomodoro", 25, 5),
            "Start Pomodoro · 25/5"
        );
    }

    #[test]
    fn preset_rows_use_the_same_duration_format() {
        assert_eq!(preset_menu_label("Deep work", 50, 10), "Deep work · 50/10");
    }

    #[test]
    fn other_presets_leave_the_quick_start_one_out() {
        let pomodoro = preset("Pomodoro", 25, 5, 1);
        let deep = preset("Deep work", 50, 10, 1);
        let presets = vec![pomodoro.clone(), deep.clone()];

        let others = other_presets(&presets, Some(pomodoro.id));
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].name, "Deep work");

        assert!(other_presets(std::slice::from_ref(&pomodoro), Some(pomodoro.id)).is_empty());
        assert_eq!(other_presets(&presets, None).len(), 2);
    }

    fn labels(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .map(|n| match n {
                Node::Action { label, .. } => label.clone(),
                Node::Separator => "-".to_string(),
                Node::Submenu { label, .. } => format!("{label}>"),
            })
            .collect()
    }

    #[test]
    fn idle_offers_the_quick_start_and_the_other_presets() {
        let presets = vec![preset("25/5", 25, 3, 99), preset("50/8", 50, 8, 99)];
        let quick = presets[0].clone();
        let nodes = menu_model(&Timer::new().snapshot(), &presets, Some(&quick));
        assert_eq!(
            labels(&nodes),
            vec![
                "Start 25/5 · 25/3",
                "Other presets>",
                "-",
                "Open focusdot",
                "Settings",
                "-",
                "Quit"
            ]
        );
        let Node::Submenu { items, .. } = &nodes[1] else {
            panic!("expected the presets submenu");
        };
        let Node::Action { id, label } = &items[0] else {
            panic!("expected a preset row");
        };
        assert_eq!(id, &format!("preset:{}", presets[1].id));
        assert_eq!(label, "50/8 · 50/8");
    }

    #[test]
    fn running_shows_the_session_controls_where_the_presets_were() {
        let presets = vec![preset("25/5", 25, 3, 99), preset("50/8", 50, 8, 99)];
        let quick = presets[0].clone();
        let timer = Timer::new()
            .start_focus(25, 3, 99, false, false)
            .expect("valid timer");
        let nodes = menu_model(&timer.snapshot(), &presets, Some(&quick));
        assert_eq!(
            labels(&nodes),
            vec![
                "Pause",
                "Stop",
                "-",
                "Open focusdot",
                "Settings",
                "-",
                "Quit"
            ]
        );
    }

    #[test]
    fn a_single_preset_leaves_out_the_submenu() {
        let presets = vec![preset("Solo", 10, 5, 99)];
        let quick = presets[0].clone();
        let nodes = menu_model(&Timer::new().snapshot(), &presets, Some(&quick));
        let labels = labels(&nodes);
        assert_eq!(labels[0], "Start Solo · 10/5");
        assert!(!labels.iter().any(|l| l.ends_with('>')));
    }
}

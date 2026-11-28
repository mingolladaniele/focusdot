//! Tray menu: one platform-neutral model, drawn by the app on Windows so it can be placed
//! inside the usable area instead of under the taskbar.

use crate::presets::Preset;
use crate::timer::{Phase, TimerSnapshot};
use crate::tray::{other_presets, preset_menu_label, quick_start_label, session_menu_items};

/// One row of the tray menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Action {
        id: String,
        label: String,
        enabled: bool,
    },
    Separator,
    Submenu {
        label: String,
        items: Vec<Node>,
    },
}

fn action(id: &str, label: String) -> Node {
    Node::Action {
        id: id.to_string(),
        label,
        enabled: true,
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

#[cfg(not(windows))]
pub use tauri_menu::to_menu;

#[cfg(not(windows))]
mod tauri_menu {
    use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
    use tauri::{AppHandle, Runtime};

    use super::Node;

    fn items<R: Runtime>(
        handle: &AppHandle<R>,
        nodes: &[Node],
    ) -> tauri::Result<Vec<Box<dyn IsMenuItem<R>>>> {
        let mut items: Vec<Box<dyn IsMenuItem<R>>> = Vec::new();
        for node in nodes {
            match node {
                Node::Action { id, label, enabled } => items.push(Box::new(MenuItem::with_id(
                    handle,
                    id,
                    label,
                    *enabled,
                    None::<&str>,
                )?)),
                Node::Separator => items.push(Box::new(PredefinedMenuItem::separator(handle)?)),
                Node::Submenu {
                    label,
                    items: children,
                } => {
                    let children = items(handle, children)?;
                    let refs: Vec<&dyn IsMenuItem<R>> =
                        children.iter().map(|i| i.as_ref()).collect();
                    items.push(Box::new(Submenu::with_items(handle, label, true, &refs)?));
                }
            }
        }
        Ok(items)
    }

    /// Native tray menu for platforms that do not place it themselves.
    pub fn to_menu<R: Runtime>(handle: &AppHandle<R>, nodes: &[Node]) -> tauri::Result<Menu<R>> {
        let items = items(handle, nodes)?;
        let refs: Vec<&dyn IsMenuItem<R>> = items.iter().map(|i| i.as_ref()).collect();
        Menu::with_items(handle, &refs)
    }
}

#[cfg(windows)]
pub use popup::show;

/// Popup the menu at `anchor` and return the id of the clicked row.
///
/// The menu is drawn by the app because the native tray menu is anchored at the cursor with
/// its bottom aligned to it: over the taskbar that puts the last rows under the bar.
#[cfg(windows)]
mod popup {
    use std::ffi::c_void;

    use super::Node;
    use crate::window_layout::PopupAnchor;

    const MF_STRING: u32 = 0x0000;
    const MF_GRAYED: u32 = 0x0000_0001;
    const MF_POPUP: u32 = 0x0010;
    const MF_SEPARATOR: u32 = 0x0000_0800;

    const TPM_TOPALIGN: u32 = 0x0000;
    const TPM_LEFTALIGN: u32 = 0x0000;
    const TPM_RIGHTALIGN: u32 = 0x0008;
    const TPM_BOTTOMALIGN: u32 = 0x0020;
    const TPM_NONOTIFY: u32 = 0x0080;
    const TPM_RETURNCMD: u32 = 0x0100;

    const WM_NULL: u32 = 0x0000;

    #[link(name = "user32")]
    extern "system" {
        fn CreatePopupMenu() -> isize;
        fn DestroyMenu(menu: isize) -> i32;
        fn AppendMenuW(menu: isize, flags: u32, item: usize, text: *const u16) -> i32;
        fn TrackPopupMenuEx(
            menu: isize,
            flags: u32,
            x: i32,
            y: i32,
            owner: isize,
            params: *const c_void,
        ) -> i32;
        fn SetForegroundWindow(window: isize) -> i32;
        fn PostMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> i32;
        fn FindWindowExW(parent: isize, after: isize, class: *const u16, name: *const u16)
            -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Command ids handed to Windows, in the order the rows were added.
    #[derive(Default)]
    struct Commands {
        ids: Vec<String>,
    }

    impl Commands {
        fn next(&mut self, id: &str) -> usize {
            self.ids.push(id.to_string());
            self.ids.len()
        }
    }

    fn build(nodes: &[Node], commands: &mut Commands) -> isize {
        // SAFETY: every handle is created here and destroyed by the caller of `show`.
        unsafe {
            let menu = CreatePopupMenu();
            for node in nodes {
                match node {
                    Node::Action { id, label, enabled } => {
                        let command = commands.next(id);
                        let text = wide(label);
                        let flags = MF_STRING | if *enabled { 0 } else { MF_GRAYED };
                        AppendMenuW(menu, flags, command, text.as_ptr());
                    }
                    Node::Separator => {
                        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                    }
                    Node::Submenu { label, items } => {
                        let submenu = build(items, commands);
                        let text = wide(label);
                        AppendMenuW(menu, MF_POPUP | MF_STRING, submenu as usize, text.as_ptr());
                    }
                }
            }
            menu
        }
    }

    /// Window the menu belongs to: the tray icon's hidden window of this process, so the menu
    /// closes when the user clicks elsewhere.
    fn owner() -> isize {
        let class = wide("tray_icon_app");
        let pid = std::process::id();
        let mut after = 0;
        loop {
            // SAFETY: the class name is a NUL terminated UTF-16 string; the loop walks the
            // windows of that class and stops at the first one owned by this process.
            let window = unsafe { FindWindowExW(0, after, class.as_ptr(), std::ptr::null()) };
            if window == 0 {
                return 0;
            }
            let mut window_pid = 0u32;
            unsafe { GetWindowThreadProcessId(window, &mut window_pid) };
            if window_pid == pid {
                return window;
            }
            after = window;
        }
    }

    /// Show the menu anchored to the tray icon corner and return the chosen action id.
    pub fn show(nodes: &[Node], anchor: PopupAnchor) -> Option<String> {
        if nodes.is_empty() {
            return None;
        }
        let mut commands = Commands::default();
        let menu = build(nodes, &mut commands);
        if menu == 0 {
            return None;
        }
        let mut flags = TPM_RETURNCMD | TPM_NONOTIFY;
        flags |= if anchor.above {
            TPM_BOTTOMALIGN
        } else {
            TPM_TOPALIGN
        };
        flags |= if anchor.left_of {
            TPM_RIGHTALIGN
        } else {
            TPM_LEFTALIGN
        };
        let owner = owner();
        // SAFETY: the menu is valid until DestroyMenu below and the owner window outlives it.
        let command = unsafe {
            SetForegroundWindow(owner);
            let command =
                TrackPopupMenuEx(menu, flags, anchor.x, anchor.y, owner, std::ptr::null());
            PostMessageW(owner, WM_NULL, 0, 0);
            DestroyMenu(menu);
            command
        };
        if command <= 0 {
            return None;
        }
        commands.ids.get(command as usize - 1).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::{menu_model, Node};
    use crate::presets::Preset;
    use crate::timer::Timer;
    use uuid::Uuid;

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

    fn preset(name: &str, focus_minutes: u32, break_minutes: u32) -> Preset {
        Preset {
            id: Uuid::new_v4(),
            name: name.to_string(),
            focus_minutes,
            break_minutes,
            cycles: 99,
        }
    }

    #[test]
    fn idle_offers_the_quick_start_and_the_other_presets() {
        let presets = vec![preset("25/5", 25, 3), preset("50/8", 50, 8)];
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
        let Node::Action { id, label, .. } = &items[0] else {
            panic!("expected a preset row");
        };
        assert_eq!(id, &format!("preset:{}", presets[1].id));
        assert_eq!(label, "50/8 · 50/8");
    }

    #[test]
    fn running_shows_the_session_controls_where_the_presets_were() {
        let presets = vec![preset("25/5", 25, 3), preset("50/8", 50, 8)];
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
        let presets = vec![preset("Solo", 10, 5)];
        let quick = presets[0].clone();
        let nodes = menu_model(&Timer::new().snapshot(), &presets, Some(&quick));
        let labels = labels(&nodes);
        assert_eq!(labels[0], "Start Solo · 10/5");
        assert!(!labels.iter().any(|l| l.ends_with('>')));
    }
}

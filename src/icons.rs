//! Icon paths copied from `index.html` and `src/main.ts` of the Tauri build (24 x 24 viewBox).

/// Gear (stroked, width 1.8, round caps): circle r 3 plus this outline.
pub const GEAR: &str = "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.6 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.6a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z";
/// Gear centre circle as a path.
pub const GEAR_HUB: &str = "M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z";
/// Back arrow, polyline `15 18 9 12 15 6` (stroked).
pub const BACK: &str = "M15 18L9 12L15 6";
/// Chevron, polyline `6 9 12 15 18 9` (stroked).
pub const CHEVRON: &str = "M6 9L12 15L18 9";
/// Filled glyphs of the buttons.
pub const PAUSE: &str = "M7 5h3.5v14H7zm6.5 0H17v14h-3.5z";
pub const SKIP: &str = "M5 5v14l9-7zm10 0h3v14h-3z";
pub const CHECK: &str = "M9 16.2 4.8 12l-1.4 1.4L9 19 21 7l-1.4-1.4z";
pub const PLAY: &str = "M8 5v14l11-7z";
pub const EDIT: &str = "M3 17.25V21h3.75L17.81 9.94l-3.75-3.75L3 17.25zM20.71 7.04a1 1 0 0 0 0-1.41l-2.34-2.34a1 1 0 0 0-1.41 0l-1.83 1.83 3.75 3.75 1.83-1.83z";
pub const DELETE: &str = "M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zm2.46-9h1.64l.41 6h-2.46l.41-6zm4.54 0h1.64l.41 6h-2.46l.41-6zM15.5 4l-1-1h-5l-1 1H5v2h14V4h-3.5z";

pub const ALL: [&str; 10] = [
    GEAR, GEAR_HUB, BACK, CHEVRON, PAUSE, SKIP, CHECK, PLAY, EDIT, DELETE,
];

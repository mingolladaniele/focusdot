//! Icon paths in a 24 x 24 viewBox. The thin stroked glyphs of the tray popup come from the
//! prototype P mockup (16 x 16 symbols scaled by 1.5), the rest from the Tauri build.

/// Gear (stroked, round caps): circle r 3 plus this outline.
pub const GEAR: &str = "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.6 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.6a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z";
/// Gear centre circle as a path.
pub const GEAR_HUB: &str = "M15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0z";
/// Thin stroked glyphs of the popup (`#pplay`, `#ppause`, ... in the mockup).
pub const PLAY: &str = "M7.5 4.8V19.2L18.6 12Z";
pub const PAUSE: &str = "M8.25 5.25V18.75M15.75 5.25V18.75";
pub const STOP: &str = "M8.25 6H15.75A2.25 2.25 0 0 1 18 8.25V15.75A2.25 2.25 0 0 1 15.75 18H8.25A2.25 2.25 0 0 1 6 15.75V8.25A2.25 2.25 0 0 1 8.25 6Z";
pub const CHECK: &str = "M4.8 12.6L9.3 17.1L19.2 6.6";
pub const SKIP: &str = "M5.25 5.25L15 12L5.25 18.75ZM18.75 5.25V18.75";
pub const BACK: &str = "M14.25 5.25L7.5 12L14.25 18.75";
pub const PLUS: &str = "M12 4.5V19.5M4.5 12H19.5";
/// Pencil and bin, stroked, for the preset rows.
pub const EDIT: &str = "M15.5 4.5L19.5 8.5L8.5 19.5H4.5V15.5Z";
pub const DELETE: &str = "M5 7H19M9.5 7V5H14.5V7M7 7L8 19.5H16L17 7";

pub const ALL: [&str; 11] = [
    GEAR, GEAR_HUB, PLAY, PAUSE, STOP, CHECK, SKIP, BACK, PLUS, EDIT, DELETE,
];

//! focusdot: tray-first Pomodoro for Windows. The library holds everything that does not need
//! a window (timer, data files, statistics, texts, tray model, placement); `main.rs` and the
//! `win` modules draw it with Win32 and Direct2D.

pub mod core;
pub mod history;
pub mod icons;
pub mod layout;
pub mod notifications;
pub mod presets;
pub mod settings;
pub mod stats;
pub mod storage;
pub mod svg;
pub mod timer;
pub mod tray_model;
pub mod view;

pub use crate::core::WallClock;

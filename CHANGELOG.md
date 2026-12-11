# Changelog

All notable changes to focusdot are documented here. Releases follow [Semantic Versioning](https://semver.org/).

## [0.2.1] - 2026-12-11

### Added

- **Installer**: `focusdot-setup-0.2.1.exe`, per user, no admin rights. focusdot now has a Start menu shortcut, so Windows search finds it, and an uninstall entry in Settings > Apps. Uninstalling keeps your presets, sessions and settings.
- **Toasts keep their name and icon**: the Start menu shortcut carries the same notification identity (`com.focusdot.desktop`).

### Changed

- Installing over 0.2.0 removes the old `%LOCALAPPDATA%\Programs\focusdot-rs` copy and points "Launch at startup" at the new exe. `install.ps1` is gone.

## [0.2.0] - 2026-12-11

Complete rewrite. Presets, sessions and settings from 0.1.x are read and kept as they are.

### Changed

- **Native Rust, no webview**: one exe on Win32, Direct2D and DirectWrite instead of Tauri and WebView2. Memory drops from about 145-180 MB of private bytes (seven processes) to about 2 MB in one process.
- **New tray popup**: hover or click the tray icon and a small acrylic popup opens next to it, on any taskbar edge, with the timer and one main button.
- **Statistics in Settings**: today, sessions, streak, week, month and year.
- **Thinner tray icon**: 12 px ring with a 1 px stroke at 100%, a filled dot while a block runs.
- **Notifications without dependencies**: the notification identity is registered under HKCU, so toasts work without the MSI Start menu shortcut.
- **Install without admin**: `install.ps1` from the release zip; `uninstall-legacy.ps1` removes the old MSI and keeps the data. The exe needs no Visual C++ Redistributable.

### Fixed

- **No silent data loss**: a data file that cannot be read is kept as `<name>.corrupt-<time>` instead of being overwritten, and every save goes through a temp file.
- **No crash on exit** when Quit is chosen with the popup open.

## [0.1.11] - 2026-11-28

### Added

- **Tray icon follows the state**: idle is a ring, drawn white on a dark taskbar and near-black on a light one, so it no longer disappears on the light Windows 11 bar. Paused focus is a green ring; running focus, overtime and break stay filled disks. The icon is drawn at the tray size of the primary monitor, so it stays sharp at 125% and 150%.
- **Four-column statistics**: today, sessions, streak and the running cycle on one row, week, month and year underneath.

### Changed

- **Design tokens**: one phase colour shared by the timer, the tray icon and the accents, Segoe UI Variable, and spacing on a 4/8 px scale.
- **Layout D**: the header carries the view title and the gear/back controls, and the timer card sits on the same grid instead of a stack of unrelated boxes.
- **Presets live in Settings**, as flat rows with an explicit edit mode; the dashboard keeps the one-click chips and loses the duplicate list.
- **The window follows its content**: 420 px wide, height from 360 to 640 px, always inside the work area above the taskbar.
- Settings explain only what the label cannot, and the notification title says what ended while the body says the next step.

### Fixed

- **Preset chips** named a preset differently from the Start button; a duration-like name is normalised in one place.
- **The window no longer ends up behind the taskbar**: it is placed inside the shell work area, taken from the shell app bar, for any taskbar side and scaling.
- **Deleting a preset** asked for a second click that expired after 3 s while the row click submitted the form and failed validation; the confirmation is now inline in the row with its own buttons.
- **Right click in the window** no longer opens the WebView context menu, and browser shortcuts (reload, print, devtools, view source) are suppressed.
- **The tray menu no longer hides Quit under the taskbar**: on Windows the app draws its own popup and anchors it inside the work area, flipping above the cursor and growing left near the edges.

0.1.7 to 0.1.10 were local test builds of this same batch and are not documented separately.

## [0.1.6] - 2026-10-11

### Changed

- **Settings behind a gear icon**: the gear in the header opens Settings in the same window, replacing the dashboard. The back arrow, the gear again or Esc return to the timer. The dashboard now shows only the timer, statistics and Manage presets.
- Settings show the running countdown (e.g. `24:57 · paused`) and the app version.
- Tray menu: **Open focusdot** shows the timer and **Settings** opens Settings directly. Clicking the tray icon always shows the timer.

## [0.1.5] - 2026-10-11

### Added

- **Start without setup**: on first launch a **Pomodoro** preset (25 min focus / 5 min break) is created, so a timer can start right away.
- **One-button timer card**: a single primary button changes with the state, always in the same place: **Start <last preset>**, **Pause** / **Resume**, **Start focus now** (or **End break** on the last break), **Finish focus** in overtime. A small **Stop** link appears only where it means something different.
- **Preset chips**: when idle, every other preset is a one-click chip under the timer, plus **+ New preset**.
- **Quick start in the tray**: the first tray entry starts the last preset you used. The tray menu shows one primary action per state.
- **Live tray tooltip**: shows minutes left, current cycle and paused state, e.g. `focusdot · Focus · 12 min left · 2/4 · paused`.
- Multi-cycle sessions show the current cycle (`Focus session · 2 of 4`).
- `FOCUSDOT_DATA_DIR` environment variable to run focusdot on a throwaway profile for testing.

### Changed

- **Compact statistics**: today's focus, sessions and day streak on one line; week, month and year in one row underneath. Totals of 10 hours or more drop the minutes (`61h`).
- **Reset** history moved into Settings (**Focus history**). Reset and deleting a preset need a second click within 3 seconds.
- **Presets** section renamed **Manage presets** (edit and delete); starting a preset happens from the chips or the tray.
- Breaks can no longer be paused. Skipping a break does what the end of the break would do, so a single-cycle preset with auto-start keeps repeating.
- New preset form is prefilled with 25 / 5.
- Statistics reload when the dashboard window regains focus.

### Fixed

- Day streak no longer shows 0 in the morning before the first session of the day.
- Timer no longer drifts over long sessions and keeps counting while Windows is suspended.

## [0.1.4] - 2026-06-12

### Added

- **This month** stat tile — total focus minutes in the current calendar month (local timezone).
- **This year** stat tile — total focus minutes in the current calendar year (local timezone).
- Backend fields `focusMinutesThisMonth` and `focusMinutesThisYear` on `get_stats` (no new API).

### Changed

- Statistics card uses a **3×2 grid** (six tiles): sessions today, focus today, streak; then week, month, year.
- Shared `statPeriodMinutesValue()` formatter for week/month/year display (`Xh Ym`).

## [0.1.3] - 2026-06-12

### Added

- **Overtime tracking** (optional): after focus hits 0:00, keep counting in an overtime phase until Stop; full session is logged and break starts.
- Collapsible **Settings** and **Presets** sections (collapsed by default).
- Statistics card moved directly below the timer.

### Changed

- Renamed **App** section to **Settings**; tray menu entry **Settings & dashboard**.
- Settings window scrolls and resizes; overtime toggle applies to an active focus session.

## [0.1.2] - 2026-05-02

Earlier release — preset and dashboard improvements.

## [0.1.1] - 2026-05-01

Earlier release — stability and UI fixes.

## [0.1.0] - 2026-04-30

Initial public release — system tray Pomodoro timer with presets, stats, and local history.

[0.1.6]: https://github.com/mingolladaniele/focusdot/releases/tag/v0.1.6
[0.1.5]: https://github.com/mingolladaniele/focusdot/releases/tag/v0.1.5
[0.1.4]: https://github.com/mingolladaniele/focusdot/releases/tag/v0.1.4
[0.1.3]: https://github.com/mingolladaniele/focusdot/releases/tag/v0.1.3
[0.1.2]: https://github.com/mingolladaniele/focusdot/releases/tag/v0.1.2
[0.1.1]: https://github.com/mingolladaniele/focusdot/releases/tag/v0.1.1
[0.1.0]: https://github.com/mingolladaniele/focusdot/releases/tag/v0.1.0

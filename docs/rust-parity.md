# focusdot: parity checklist v0.1.11 (Tauri) -> native Rust

Source read: `src-tauri/src/*.rs`, `src/main.ts`, `src/presets.ts`, `src/stats.ts`, `src/styles.css`,
`index.html`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, the plugin sources
in the cargo registry (tauri-plugin-notification 2.3.3, notify-rust 4.16.1,
tauri-winrt-notification 0.7.2, tauri-plugin-autostart 2.5.1, auto-launch 0.5.0) and the installed
app (`C:\Program Files\focusdot\focusdot.exe`, 0.1.11).

Each item is checked only when verified; the note says how.
T = automated test (`cargo test`), M = manual check on the real build with mouse or keyboard
(scripted through UI Automation / SendInput and screenshots), R = code review against the old source.

## 1. Process, startup, window

- [ ] P1 Single instance: a second launch does not start a new process, it shows the main window (bottom right, view unchanged).
- [ ] P2 Starts hidden: tray icon only, no window, no taskbar button.
- [ ] P3 Main window: title `focusdot`, standard title bar, minimize enabled, maximize disabled (the window never maximizes, double click on the title does nothing), not resizable.
- [ ] P4 Window icon (title bar and taskbar): white filled disk drawn at 256 px.
- [ ] P5 Close (X, Alt+F4) hides the window, the app keeps running in the tray.
- [ ] P6 Minimize hides the window (no minimized taskbar button left behind).
- [ ] P7 Width 420 logical px; height follows the content, from content height up to min(640, 80% of the usable height); past that the page scrolls.
- [ ] P8 Placement: bottom right of the usable area of the monitor under the cursor (else primary), 8 px margin; usable area = work area, or monitor minus an auto-hidden taskbar (SHAppBarMessage ABM_GETTASKBARPOS); a window larger than the area keeps its top-left inside.
- [ ] P9 When the content height changes while visible, the window grows upwards keeping its bottom edge above the taskbar.
- [ ] P10 Title bar theme follows Windows (dark title bar on dark mode).
- [ ] P11 Right click in the window opens no context menu (also on the text fields); no browser shortcuts (F5, F12, Ctrl+P/R/U, Ctrl+Shift+C/I/J do nothing); Ctrl+C/V/X/A keep working in the text fields.
- [ ] P12 Quit (tray menu) removes the tray icon and ends the process.
- [ ] P13 Tray icon is restored after Explorer restarts (TaskbarCreated).

## 2. Data files (same path, same format)

- [ ] D1 Folder: `%APPDATA%\com.focusdot.desktop\FocusDot\`, created if missing; `FOCUSDOT_DATA_DIR` (non empty) overrides it.
- [ ] D2 `history.json`: `{"sessions":[{"startedAt":"<RFC 3339 UTC>","durationMinutes":N}]}`, pretty printed (2 spaces); snake_case keys `started_at`/`duration_minutes` also accepted on read.
- [ ] D3 `presets.json`: `{"presets":[{"id":uuid,"name","focusMinutes","breakMinutes","cycles"}],"lastUsedId":uuid}`; `cycles` defaults to 1 when missing; `lastUsedId` omitted when none.
- [ ] D4 `settings.json`: `{"autoStartNextFocusAfterBreak":bool,"notificationsEnabled":bool,"overtimeTrackingEnabled":bool}`; missing fields default to false / true / false.
- [ ] D5 First launch (no `presets.json`): one preset `Pomodoro` 25/5, 1 cycle, saved immediately.
- [ ] D6 Missing `history.json` / `settings.json` = empty history / default settings.
- [ ] D7 The Rust build reads the real data of the installed app and writes it back byte compatible (same serde structs, same pretty printer).
- [ ] D8 Never lose data: a file that cannot be parsed is renamed `<name>.corrupt-<timestamp>` before defaults are used (the old build silently overwrote it on the next save); writes go to a temp file and are renamed over the original.

## 3. Timer behaviour

- [ ] T1 Phases Idle, Focus, Overtime, Break; start from a preset sets focus/break minutes, cycles, auto-start and overtime from the settings.
- [ ] T2 Starting a preset replaces any running session and marks it as last used (`lastUsedId`, saved).
- [ ] T3 Countdown from the wall clock (250 ms poll, whole seconds with carried remainder): no drift, keeps counting across suspend; a clock going backwards counts 0.
- [ ] T4 Focus end without overtime: one history entry (`startedAt` = focus start, `durationMinutes` = focus minutes), break starts.
- [ ] T5 Focus end with overtime on: Overtime phase counts up until Finish focus; Finish logs focus + ceil(overtime / 60) minutes and starts the break.
- [ ] T6 Break end: next focus when auto-start is on and cycles remain, or when auto-start is on with a 1-cycle preset (repeats forever); otherwise Idle.
- [ ] T7 Skip break (Start focus now / End break) does what the break end would do; with cycles left it goes to focus even with auto-start off.
- [ ] T8 Pause / Resume only in Focus (and Overtime from the API); breaks cannot be paused from the UI.
- [ ] T9 Stop: back to Idle, nothing logged (in Overtime, Stop = Finish focus, logged).
- [ ] T10 Changing auto-start applies to the running session; changing overtime applies to a running Focus.

## 4. Notifications and sounds

- [ ] N1 Windows toast, AUMID `com.focusdot.desktop`, template ToastGeneric, `duration="short"`, silent (`<audio silent="true"/>`): no sound anywhere in the app.
- [ ] N2 Focus done (only when the focus countdown ends into the break, not on Finish focus): title `Focus done`, body `<N> min break.` with N = break seconds / 60, at least 1.
- [ ] N3 Overtime started: `Overtime` / `Press Finish focus when you are done.`
- [ ] N4 Break over (break end into Idle only, not into the next focus): `Break over` / `Start the next focus when you are ready.`
- [ ] N5 No toast when the Notifications setting is off.

## 5. Tray

- [ ] Y1 Icon drawn at 16 logical px x primary monitor scale (min 16): Idle = ring, white on a dark taskbar, near black (28,28,28) on a light one; running Focus/Overtime = green disk (43,182,115); paused Focus = green ring; Break = blue disk (74,144,226); disks get a 1 px darker edge on a light taskbar.
- [ ] Y2 Taskbar theme (`SystemUsesLightTheme`) polled every 2 s, icon redrawn when it changes.
- [ ] Y3 Tooltip: `focusdot · Idle`; `focusdot · Focus · 12 min left` (minutes rounded up); `focusdot · Overtime · +2 min`; `· 2/4` for multi-cycle; `· paused`.
- [ ] Y4 Left click: shows the window on the timer view.
- [ ] Y5 Right click: popup menu anchored inside the usable area (opens above/left of the cursor when it is in the lower/right half, clamped 8 px inside).
- [ ] Y6 Menu while Idle: `Start <name> · F/B` (quick start preset), `Other presets >` submenu with `<name> · F/B` for each other preset (omitted when none).
- [ ] Y7 Session rows: Focus running `Pause`, `Stop`; paused `Resume`, `Stop`; Break with a next focus `Start focus now`, `Stop`; last Break `End break`; Overtime `Finish focus`.
- [ ] Y8 Then separator, `Open focusdot` (timer view), `Settings` (settings view), separator, `Quit`.

## 6. Dashboard (timer view)

- [ ] U1 Timer card: gear button top right (tooltip `Settings`), phase label, big digits (56 px semibold, tabular), progress rail, main button, Stop link, preset chips.
- [ ] U2 Phase label: empty when idle; `Focus` / `Overtime` / `Break`; ` · N of M` for multi-cycle; ` (paused)` when paused.
- [ ] U3 Digits: idle = quick start preset focus length `MM:SS` or `--:--` without presets; Focus/Break `MM:SS`; Overtime `+MM:SS` in the phase colour; paused = digits and rail at 40% opacity.
- [ ] U4 Rail: elapsed share of the phase, 100% in Overtime, 0 when idle; accent colour (green, blue in break).
- [ ] U5 Main button (one place, label changes): Idle `Start <label>` (tooltip `F m focus / B m break`); Focus `Pause` / `Resume`; Break `Start focus now` (skip icon) or `End break` (check icon); Overtime `Finish focus`; disabled `Start` (tooltip `Create a preset first`) without presets; a second click within 400 ms is ignored.
- [ ] U6 Stop link only in Focus and in a Break that continues to focus.
- [ ] U7 Chips (idle only): every preset in list order, label = name + small `F/B`, or just `F/B` when the name looks like a duration (`25/5`, `25`, `25:5`, `25x5`); the quick start one highlighted; tooltip `Start <name>: Fm focus / Bm break`; one click starts it.
- [ ] U8 Preset label rule: a duration-like name is replaced by the real `F/B` on the main button.
- [ ] U9 Stats row (four columns): Today (`45m`, `1h 5m`), Week, Month (`Xh Ym`, `Xh` from 10 h), Streak `Nd` (tooltip `Consecutive days with at least one focus session`); local time, ISO week; the streak survives until the end of today.
- [ ] U10 Stats refresh when a focus is logged, after Reset, and when the window is activated (day change).

## 7. Settings view

- [ ] S1 Gear toggles timer/settings in the same window; back button (tooltip `Back (Esc)`) and Esc return to the timer; a view switch scrolls to the top.
- [ ] S2 Header `Settings` with the running countdown on the right (`24:57`, `24:57 · paused`, `+01:02`), hidden when idle.
- [ ] S3 Toggles with switch: `Auto-start next focus after break`; `Overtime tracking` + hint `Keep counting after 0:00 until you press Finish focus.`; `Notifications`; `Launch on Windows startup`. The whole row is clickable.
- [ ] S4 Launch on Windows startup: HKCU `...\CurrentVersion\Run` value `focusdot` = `<exe path> ` (trailing space, as auto-launch writes it), plus `StartupApproved\Run` `focusdot` = 02 00.. (12 bytes) when the key exists; off deletes the Run value only; shown on when Run exists and StartupApproved is missing or has its last 8 bytes zero.
- [ ] S5 `Reset focus history` + hint `Deletes every logged session.` + `Reset` link: first click arms it (`Delete all history?`, red background, tooltip `Click again to delete all focus history`), second click within 3 s deletes all history; otherwise it disarms after 3 s.
- [ ] S6 `Presets` collapsible card, closed at launch, chevron rotates when open, stays open across view switches.
- [ ] S7 Preset rows: name, `Fm focus · Bm break` + ` · N cycles` when N > 1; edit and delete icon buttons (tooltips `Edit preset`, `Delete preset`), quieter until the row is hovered.
- [ ] S8 Edit: fills the form, title `Edit <name>`, submit `Save`, `Cancel` shown, the row name in the accent colour, focus in Name.
- [ ] S9 Delete: inline `Delete "<name>"?` + `Delete` + `Cancel` on its own line; Delete removes it (and clears last used if it was), Cancel restores the icons; errors shown under the form.
- [ ] S10 Form: `New preset`; Name (placeholder `Deep work`), Focus (min) 25, Break (min) 5, Cycles 1; `Save preset`; Enter in any field submits; empty Cycles = 1; invalid input shows `Name, focus minutes, break minutes, and cycles (≥1) are required.`; after saving the form resets to New preset 25/5/1.
- [ ] S11 Number fields accept digits only and step with Up/Down (minimum 1), as the HTML number inputs did.
- [ ] S12 Tab / Shift+Tab move through the controls, Enter/Space activate the focused one, a focus ring shows where the keyboard is.
- [ ] S13 Footer `focusdot v<version>`.
- [ ] S14 Saving or deleting a preset refreshes chips, quick start and the tray menu.

## 8. Look

- [ ] L1 Colours from `styles.css` (oklch converted to sRGB): bg #101214, surface #16191b, surface-2 #1c1e21, surface-3 #242729, line #313336, line-soft #27292c, text #eceff2, muted #8f9296, dim #616467, danger #e47b79, focus #2bb673, break #4a90e2.
- [ ] L2 Fonts Segoe UI Variable Text 14/12 px, Display for digits and stats; 4/8 px spacing; radii 12/8/4.
- [ ] L3 Hover states on buttons, chips, rows, toggles, collapsible header.
- [ ] L4 CSS transitions (switch slide 0.2 s, rail width 0.4 s, chevron 0.2 s).

## 9. Not carried over (no user-visible function)

- WebView2, Vite dev server, `get_stats` fields not shown (sessions today, year minutes): computed in `stats.rs` but not displayed, as before.
- Non-Windows code paths (`#[cfg(not(windows))]` tray menu): focusdot ships only for Windows.

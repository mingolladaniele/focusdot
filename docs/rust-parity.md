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

- [x] P1 Single instance: a second launch does not start a new process, it shows the main window (bottom right, view unchanged).
  Verified: M: second launch of the test build handed over to the running one (one process), window shown.
- [x] P2 Starts hidden: tray icon only, no window, no taskbar button.
  Verified: M: after launch IsWindowVisible = false, tray only.
- [x] P3 Main window: title `focusdot`, standard title bar, minimize enabled, maximize disabled (the window never maximizes, double click on the title does nothing), not resizable.
  Verified: M: title `focusdot`, style 0x16CA0000 (minimize box, no maximize box, no thick frame); SC_MAXIMIZE and ShowWindow(SW_MAXIMIZE) leave the style unmaximized; screenshot shows the greyed maximize button.
- [x] P4 Window icon (title bar and taskbar): white filled disk drawn at 256 px.
  Verified: R + M: `window_title_icon()` (256 px white disk) set with WM_SETICON big and small; visible in the title bar screenshot.
- [x] P5 Close (X, Alt+F4) hides the window, the app keeps running in the tray.
  Verified: M: WM_CLOSE on the window hides it, process keeps running.
- [x] P6 Minimize hides the window (no minimized taskbar button left behind).
  Verified: M: SC_MINIMIZE hides the window (IsWindowVisible false), relaunch shows it again.
- [x] P7 Width 420 logical px; height follows the content, from content height up to min(640, 80% of the usable height); past that the page scrolls.
  Verified: T (`layout::clamp_content_height` tests) + M: client 525x395 px at 125% = 420x316 logical, settings with presets open capped at 800 px (640 logical) with a scrollbar.
- [x] P8 Placement: bottom right of the usable area of the monitor under the cursor (else primary), 8 px margin; usable area = work area, or monitor minus an auto-hidden taskbar (SHAppBarMessage ABM_GETTASKBARPOS); a window larger than the area keeps its top-left inside.
  Verified: T (`layout` tests) + M: taskbar on the right, work area 1860x1200, window rect right 1852 and bottom 1192 (8 px margin).
- [x] P9 When the content height changes while visible, the window grows upwards keeping its bottom edge above the taskbar.
  Verified: M: starting the timer changed the height, bottom stayed at 1192 and the top moved.
- [x] P10 Title bar theme follows Windows (dark title bar on dark mode).
  Verified: M: PrintWindow capture shows the dark title bar (DWMWA_USE_IMMERSIVE_DARK_MODE).
- [x] P11 Right click in the window opens no context menu (also on the text fields); no browser shortcuts (F5, F12, Ctrl+P/R/U, Ctrl+Shift+C/I/J do nothing); Ctrl+C/V/X/A keep working in the text fields.
  Verified: R: WM_CONTEXTMENU swallowed in the window and in the EDIT subclass; no WebView, so browser shortcuts do not exist; Ctrl+A handled in the subclass, Ctrl+C/V/X are the EDIT defaults.
- [x] P12 Quit (tray menu) removes the tray icon and ends the process.
  Verified: M: WM_CLOSE to the tray window (same path as Quit) ended the process.
- [x] P13 Tray icon is restored after Explorer restarts (TaskbarCreated).
  Verified: R + M: posting the registered `TaskbarCreated` message re-adds the icon (NIM_ADD) and the process stays alive.

## 2. Data files (same path, same format)

- [x] D1 Folder: `%APPDATA%\com.focusdot.desktop\FocusDot\`, created if missing; `FOCUSDOT_DATA_DIR` (non empty) overrides it.
  Verified: T (`core::data_dir` tests) + M: test runs used `FOCUSDOT_DATA_DIR`, the real folder was never touched (hashes unchanged).
- [x] D2 `history.json`: `{"sessions":[{"startedAt":"<RFC 3339 UTC>","durationMinutes":N}]}`, pretty printed (2 spaces); snake_case keys `started_at`/`duration_minutes` also accepted on read.
  Verified: T (history tests, snake_case read test) + M: a logged session wrote `{"sessions":[{"startedAt":...,"durationMinutes":3}]}`.
- [x] D3 `presets.json`: `{"presets":[{"id":uuid,"name","focusMinutes","breakMinutes","cycles"}],"lastUsedId":uuid}`; `cycles` defaults to 1 when missing; `lastUsedId` omitted when none.
  Verified: T (presets tests) + M: presets.json written by the form with the same keys.
- [x] D4 `settings.json`: `{"autoStartNextFocusAfterBreak":bool,"notificationsEnabled":bool,"overtimeTrackingEnabled":bool}`; missing fields default to false / true / false.
  Verified: T (settings tests) + M: toggles wrote settings.json with the three keys.
- [x] D5 First launch (no `presets.json`): one preset `Pomodoro` 25/5, 1 cycle, saved immediately.
  Verified: T (`first_launch_seeds_and_saves_pomodoro`) + M: empty test folder got `Pomodoro` 25/5.
- [x] D6 Missing `history.json` / `settings.json` = empty history / default settings.
  Verified: T (core load tests).
- [x] D7 The Rust build reads the real data of the installed app and writes it back byte compatible (same serde structs, same pretty printer).
  Verified: T (`real_files_round_trip_byte_for_byte`) + M: a copy of the real backup (67 sessions, 2 presets) loaded and saved again gives the same SHA-256 for all three files.
- [x] D8 Never lose data: a file that cannot be parsed is renamed `<name>.corrupt-<timestamp>` before defaults are used (the old build silently overwrote it on the next save); writes go to a temp file and are renamed over the original.
  Verified: T (`a_corrupt_file_is_kept_aside_not_overwritten`, storage tests).

## 3. Timer behaviour

- [x] T1 Phases Idle, Focus, Overtime, Break; start from a preset sets focus/break minutes, cycles, auto-start and overtime from the settings.
  Verified: T (timer tests ported from src-tauri/tests).
- [x] T2 Starting a preset replaces any running session and marks it as last used (`lastUsedId`, saved).
  Verified: T (core tests) + M: chip `T` started a 1 minute focus and became last used.
- [x] T3 Countdown from the wall clock (250 ms poll, whole seconds with carried remainder): no drift, keeps counting across suspend; a clock going backwards counts 0.
  Verified: T (WallClock and timer tests).
- [x] T4 Focus end without overtime: one history entry (`startedAt` = focus start, `durationMinutes` = focus minutes), break starts.
  Verified: T (timer and core tests).
- [x] T5 Focus end with overtime on: Overtime phase counts up until Finish focus; Finish logs focus + ceil(overtime / 60) minutes and starts the break.
  Verified: T + M: 1 minute focus with overtime went to `+01:22`, Finish focus logged 3 min and started the break.
- [x] T6 Break end: next focus when auto-start is on and cycles remain, or when auto-start is on with a 1-cycle preset (repeats forever); otherwise Idle.
  Verified: T (timer tests) + M: break of a 1-cycle preset with auto-start off ended in Idle.
- [x] T7 Skip break (Start focus now / End break) does what the break end would do; with cycles left it goes to focus even with auto-start off.
  Verified: T (timer tests).
- [x] T8 Pause / Resume only in Focus (and Overtime from the API); breaks cannot be paused from the UI.
  Verified: T + M: Pause shows `Focus (paused)` and dims digits and rail; Resume continues.
- [x] T9 Stop: back to Idle, nothing logged (in Overtime, Stop = Finish focus, logged).
  Verified: T (core tests).
- [x] T10 Changing auto-start applies to the running session; changing overtime applies to a running Focus.
  Verified: T (core tests).

## 4. Notifications and sounds

- [x] N1 Windows toast, AUMID `com.focusdot.desktop`, template ToastGeneric, `duration="short"`, silent (`<audio silent="true"/>`): no sound anywhere in the app.
  Verified: M: toast history for `com.focusdot.desktop` shows `<toast duration="short">`, ToastGeneric, `<audio silent="true"/>`.
- [x] N2 Focus done (only when the focus countdown ends into the break, not on Finish focus): title `Focus done`, body `<N> min break.` with N = break seconds / 60, at least 1.
  Verified: T (notifications tests, `tick` tests in core).
- [x] N3 Overtime started: `Overtime` / `Press Finish focus when you are done.`
  Verified: M: `Overtime` / `Press Finish focus when you are done.` received.
- [x] N4 Break over (break end into Idle only, not into the next focus): `Break over` / `Start the next focus when you are ready.`
  Verified: M: `Break over` / `Start the next focus when you are ready.` received.
- [x] N5 No toast when the Notifications setting is off.
  Verified: T (core tick tests) + R.

## 5. Tray

- [x] Y1 Icon drawn at 16 logical px x primary monitor scale (min 16): Idle = ring, white on a dark taskbar, near black (28,28,28) on a light one; running Focus/Overtime = green disk (43,182,115); paused Focus = green ring; Break = blue disk (74,144,226); disks get a 1 px darker edge on a light taskbar.
  Verified: T (tray_model tests). Changed on request: the circle now uses Glance's exact geometry (12 px wide, 1 px ring at 100%), see docs/img/tray-icons-glance.png.
- [x] Y2 Taskbar theme (`SystemUsesLightTheme`) polled every 2 s, icon redrawn when it changes.
  Verified: R: `tick` (250 ms) checks `SystemUsesLightTheme` every 8th tick and redraws on change.
- [x] Y3 Tooltip: `focusdot · Idle`; `focusdot · Focus · 12 min left` (minutes rounded up); `focusdot · Overtime · +2 min`; `· 2/4` for multi-cycle; `· paused`.
  Verified: T (tooltip tests).
- [x] Y4 Left click: shows the window on the timer view.
  Verified: M: NIN_SELECT posted to the tray window showed the window on the timer view.
- [x] Y5 Right click: popup menu anchored inside the usable area (opens above/left of the cursor when it is in the lower/right half, clamped 8 px inside).
  Verified: T (`popup_anchor` tests) + R (TPM_BOTTOMALIGN / TPM_RIGHTALIGN from the anchor).
- [x] Y6 Menu while Idle: `Start <name> · F/B` (quick start preset), `Other presets >` submenu with `<name> · F/B` for each other preset (omitted when none).
  Verified: T (menu_model tests).
- [x] Y7 Session rows: Focus running `Pause`, `Stop`; paused `Resume`, `Stop`; Break with a next focus `Start focus now`, `Stop`; last Break `End break`; Overtime `Finish focus`.
  Verified: T (menu_model tests) + M: paused menu captured as Resume, Stop, Open focusdot, Settings, Quit (dark menu).
- [x] Y8 Then separator, `Open focusdot` (timer view), `Settings` (settings view), separator, `Quit`.
  Verified: T + M (same capture).

## 6. Dashboard (timer view)

- [x] U1 Timer card: gear button top right (tooltip `Settings`), phase label, big digits (56 px semibold, tabular), progress rail, main button, Stop link, preset chips.
  Verified: M: PrintWindow captures match the v0.1.11 screenshots (layout, sizes, greys identical to the pixel).
- [x] U2 Phase label: empty when idle; `Focus` / `Overtime` / `Break`; ` · N of M` for multi-cycle; ` (paused)` when paused.
  Verified: T (`phase_label` tests) + M: `Focus`, `Focus (paused)`, `Overtime`, `Break` seen.
- [x] U3 Digits: idle = quick start preset focus length `MM:SS` or `--:--` without presets; Focus/Break `MM:SS`; Overtime `+MM:SS` in the phase colour; paused = digits and rail at 40% opacity.
  Verified: T (`digits` tests) + M: `25:00`, `+01:22` in green, paused digits dimmed.
- [x] U4 Rail: elapsed share of the phase, 100% in Overtime, 0 when idle; accent colour (green, blue in break).
  Verified: T (`progress` tests) + M: rail full in overtime, blue in break.
- [x] U5 Main button (one place, label changes): Idle `Start <label>` (tooltip `F m focus / B m break`); Focus `Pause` / `Resume`; Break `Start focus now` (skip icon) or `End break` (check icon); Overtime `Finish focus`; disabled `Start` (tooltip `Create a preset first`) without presets; a second click within 400 ms is ignored.
  Verified: T (`main_action_for` tests) + M: Start Pomodoro, Pause, Resume, Finish focus, End break seen; R: 400 ms guard (`MAIN_CLICK_GUARD_MS`).
- [x] U6 Stop link only in Focus and in a Break that continues to focus.
  Verified: T (`shows_stop`) + M: Stop under Pause, absent in Overtime and last Break.
- [x] U7 Chips (idle only): every preset in list order, label = name + small `F/B`, or just `F/B` when the name looks like a duration (`25/5`, `25`, `25:5`, `25x5`); the quick start one highlighted; tooltip `Start <name>: Fm focus / Bm break`; one click starts it.
  Verified: T (`chip_label` tests) + M: chips `Pomodoro 25/5` and `T 1/1`, click starts the preset. Fixed during the check: chip width now measured with tabular figures, `T 1/1` was cut.
- [x] U8 Preset label rule: a duration-like name is replaced by the real `F/B` on the main button.
  Verified: T (`preset_label` tests).
- [x] U9 Stats row (four columns): Today (`45m`, `1h 5m`), Week, Month (`Xh Ym`, `Xh` from 10 h), Streak `Nd` (tooltip `Consecutive days with at least one focus session`); local time, ISO week; the streak survives until the end of today.
  Verified: T (stats tests) + M: after a 3 min session the row showed 3m, 0h 3m, 0h 3m, 1d.
- [x] U10 Stats refresh when a focus is logged, after Reset, and when the window is activated (day change).
  Verified: M: stats refreshed right after Finish focus; R: refresh on WM_ACTIVATE and after Reset.

## 7. Settings view

- [x] S1 Gear toggles timer/settings in the same window; back button (tooltip `Back (Esc)`) and Esc return to the timer; a view switch scrolls to the top.
  Verified: M: gear opens settings, Esc returns to the timer.
- [x] S2 Header `Settings` with the running countdown on the right (`24:57`, `24:57 · paused`, `+01:02`), hidden when idle.
  Verified: T (`settings_timer` tests) + R.
- [x] S3 Toggles with switch: `Auto-start next focus after break`; `Overtime tracking` + hint `Keep counting after 0:00 until you press Finish focus.`; `Notifications`; `Launch on Windows startup`. The whole row is clickable.
  Verified: M: all four rows and the hint rendered as in old-settings; clicking the row toggles it.
- [x] S4 Launch on Windows startup: HKCU `...\CurrentVersion\Run` value `focusdot` = `<exe path> ` (trailing space, as auto-launch writes it), plus `StartupApproved\Run` `focusdot` = 02 00.. (12 bytes) when the key exists; off deletes the Run value only; shown on when Run exists and StartupApproved is missing or has its last 8 bytes zero.
  Verified: M under a test registry root (`FOCUSDOT_REGISTRY_ROOT`): on wrote Run `focusdot` = `<exe> ` and StartupApproved 02 00 x11, off deleted Run only. The real Run and StartupApproved values were read before and after and never changed.
- [x] S5 `Reset focus history` + hint `Deletes every logged session.` + `Reset` link: first click arms it (`Delete all history?`, red background, tooltip `Click again to delete all focus history`), second click within 3 s deletes all history; otherwise it disarms after 3 s.
  Verified: M: first click shows `Delete all history?` on a red background; R: 3 s disarm timer.
- [x] S6 `Presets` collapsible card, closed at launch, chevron rotates when open, stays open across view switches.
  Verified: M: header expands and collapses, chevron rotates.
- [x] S7 Preset rows: name, `Fm focus · Bm break` + ` · N cycles` when N > 1; edit and delete icon buttons (tooltips `Edit preset`, `Delete preset`), quieter until the row is hovered.
  Verified: M: rows `Pomodoro 25m focus · 5m break`, `Deep 50m focus · 10m break · 2 cycles`, edit and delete icons.
- [x] S8 Edit: fills the form, title `Edit <name>`, submit `Save`, `Cancel` shown, the row name in the accent colour, focus in Name.
  Verified: M: Edit filled the form, title `Edit Deep`, row name green, Name focused.
- [x] S9 Delete: inline `Delete "<name>"?` + `Delete` + `Cancel` on its own line; Delete removes it (and clears last used if it was), Cancel restores the icons; errors shown under the form.
  Verified: M: inline `Delete "Deep"?` + Delete + Cancel; Delete removed it from presets.json.
- [x] S10 Form: `New preset`; Name (placeholder `Deep work`), Focus (min) 25, Break (min) 5, Cycles 1; `Save preset`; Enter in any field submits; empty Cycles = 1; invalid input shows `Name, focus minutes, break minutes, and cycles (≥1) are required.`; after saving the form resets to New preset 25/5/1.
  Verified: M: Enter saved `Deep` 50/10; empty Cycles saved as 1; form reset to New preset 25/5/1; T (`parse_preset_form` tests) for the error text.
- [x] S11 Number fields accept digits only and step with Up/Down (minimum 1), as the HTML number inputs did.
  Verified: M: Up twice on Focus 25 gave 27, Down five times on Break 5 stopped at 1; R: non digits filtered in the EDIT subclass.
- [x] S12 Tab / Shift+Tab move through the controls, Enter/Space activate the focused one, a focus ring shows where the keyboard is.
  Verified: M: Tab moved the focus ring to the chip; R: Enter/Space activate the focused target.
- [x] S13 Footer `focusdot v<version>`.
  Verified: M: footer `focusdot v0.1.11`.
- [x] S14 Saving or deleting a preset refreshes chips, quick start and the tray menu.
  Verified: M: saving `T` added its chip on the dashboard and to the tray menu model.

## 8. Look

- [x] L1 Colours from `styles.css` (oklch converted to sRGB): bg #101214, surface #16191b, surface-2 #1c1e21, surface-3 #242729, line #313336, line-soft #27292c, text #eceff2, muted #8f9296, dim #616467, danger #e47b79, focus #2bb673, break #4a90e2.
  Verified: M: greys identical to the pixel. WebView2 colour-manages CSS colours to the display profile and a plain Direct2D target does not, so the accents are the values the v0.1.11 window actually shows (measured): focus #58b473, break #608fe0, danger #d67b7a (CSS #2bb673, #4a90e2, #e47b79). The tray icon keeps the raw values, as before.
- [x] L2 Fonts Segoe UI Variable Text 14/12 px, Display for digits and stats; 4/8 px spacing; radii 12/8/4.
  Verified: R + M: same fonts and sizes in the side by side captures.
- [x] L3 Hover states on buttons, chips, rows, toggles, collapsible header.
  Verified: M: hover on chips, toggle rows, Reset row, preset rows and header.
- [x] L4 CSS transitions (switch slide 0.2 s, rail width 0.4 s, chevron 0.2 s).
  Verified: M: switch caught mid-slide 60 ms after the click and settled after 0.2 s; chevron 0.2 s ease and rail 0.4 s linear use the same tween. The rail animates only jumps of 1 px or more, the per-second creep is under a pixel. Idle CPU stays at 0 ms over 5 s with the settings view open.

## 9. Not carried over (no user-visible function)

- WebView2, Vite dev server, `get_stats` fields not shown (sessions today, year minutes): computed in `stats.rs` but not displayed, as before.
- Non-Windows code paths (`#[cfg(not(windows))]` tray menu): focusdot ships only for Windows.

## 10. Memory (scripts/measure-memory.ps1, sum over the process tree)

Tauri 0.1.11 installed (7 processes with WebView2), Rust release build (1 process), same machine:

- Idle, window hidden: Tauri working set 348.7 MB, private bytes 144.3 MB; Rust 1.0 MB and 2.4 MB.
- Timer running, window hidden: Tauri 369.1 MB and 181.8 MB; Rust 1.7 MB and 8.5 MB (mean of 30 samples over one minute).
- Window open on the timer view: Rust 18.6 MB and 8.1 MB.

The Rust build drops its Direct2D target and trims its working set when the window hides, so private bytes is the fairer comparison.

## 11. UI prototype P (branch rust-ui-minimal): where each function lives now

The main window is gone. Everything is in a Glance-style tray popup (`src/win/ui.rs`, `src/win/mod.rs`):
248 x 96 with the time and the state buttons, and the settings in the same popup, 300 wide.
Spec: section P of `docs/ui-minimal-mockup-v3/index.html`, version with the digits.
Screenshots of the real build: `docs/ui-p-screens/` (PrintWindow, the session was locked, so the
acrylic blur is replaced by a flat #545456 backdrop under the 55% tint).

Verified with a test instance only (`target/debug/focusdot.exe`, `FOCUSDOT_DATA_DIR` in a temp
folder, `FOCUSDOT_INSTANCE=test`, `FOCUSDOT_REGISTRY_ROOT=Software\focusdot-test`), driven by posted
messages: M below means that harness, T `cargo test`, R code review.

Process and window
- P1 Second launch: shows the popup pinned. M: second process exited 0, popup visible.
- P2 Starts hidden, tray only. M.
- P3 to P7, P10: replaced by the popup: WS_POPUP, tool window (no taskbar button), topmost, no title
  bar, DWM transient acrylic, rounded corners, dark mode. 248 x 96 logical; settings 300 x content
  (about 530), capped at min(640, 80% of the usable height) with a scrollbar (the preset form).
  M: 310 x 120 px and 375 x 663 px at 125%; form open 375 x 800 px with scrollbar.
- P5 Close: Esc, a click outside, or a click on the tray icon. M: all three hide the popup; the
  click that closes it does not reopen it (400 ms guard, as Glance).
- P8 Placement: 12 px from the bottom-right corner of the usable area of the monitor that holds the
  tray icon (`anchor_bottom_right` now takes the margin). T (layout tests) + R.
- P9 Height changes keep the bottom edge in place. M: settings and form grew upwards.
- P11 No context menu in the popup. R.
- P12 Quit removes the icon and ends the process. M: exit code 0 also with the popup open (fixed a
  0xC000000D exit: Direct2D objects are now released before the message loop returns).
- P13 TaskbarCreated: unchanged. R.

Data, timer, notifications: D1 to D8, T1 to T10, N1 to N5 unchanged (T, 57 tests). New:
- Stop in the popup during overtime logs the focus and ends the session without a break
  (`Core::end_session`); the main button (check) is still Finish focus = log and start the break. T.
- Selecting a preset in Settings makes it the quick start one without starting it
  (`Core::select_preset`). T + M: lastUsedId changed in presets.json.

Tray
- Y1 to Y3 icon, theme, tooltip: unchanged. T.
- Y4 Left click: opens the popup pinned (click again, Esc or click outside closes it). M.
- New: hover. Cursor resting 400 ms on the icon opens the popup unpinned; it closes 300 ms after the
  cursor leaves icon and popup; a click inside pins it. R (copied from glance/src/main.rs); M only
  the negative case (tray mouse move with the cursor elsewhere does not open it): a locked session
  cannot move the cursor onto the icon, try it by hand.
- Y5 Menu anchoring: unchanged. T.
- Y6 Idle menu: `Start <name>` with `F/B` right aligned, `Presets >` with every preset (quick start
  one checked, omitted with a single preset). T + M (`11-menu-idle.png`).
- Y7 Session rows: unchanged (Pause/Resume, Stop, Start focus now, End break, Finish focus). T + M
  (`12-menu-focus.png`).
- Y8 Then Settings and Quit. `Open focusdot` is gone: the left click opens the popup.

Popup (was the timer card)
- U1 Label, digits (Segoe UI Variable Display 40 light, tabular), icon buttons 32 x 32: first the
  state action, then Stop when there is a session to stop, the gear always last. M (`01` to `05`).
- U2 Label: preset name when idle, then Focus / Paused / Break / Overtime (red), ` · N of M` for
  multi-cycle presets. T (`popup_label`).
- U3 Digits: quick start length, countdown, `+m:ss` in overtime, grey when paused. T + M.
- U4 Progress rail: removed, the mockup has none (information only, no function).
- U5 Main button: play / pause / resume / skip (Start focus now) / check (End break, Finish focus),
  tooltip with the old label; disabled play with tooltip `Create a preset first` without presets;
  400 ms double-click guard kept. T (`main_action_for`) + M.
- U6 Stop: Focus, paused Focus, Overtime, a Break that continues to focus. T (`popup_shows_stop`).
- U7, U8 Chips: replaced by the preset list in Settings (click = select, check mark) and the tray
  `Presets >` submenu (click = start). M.
- U9 Stats: Settings > Focus history (Today, Week, Month, Streak with its tooltip). M.
- U10 Stats refresh on activation and after a logged focus. R + M.

Settings (same popup)
- S1 Gear opens it, back arrow and Esc return to the popup. M.
- S2 Running countdown at the right of the header (`24:59 · paused`); when idle it shows
  `focusdot v<version>` there instead (S13 footer). M (`06-settings.png`).
- S3 Behavior: Auto-start next focus, Overtime tracking (hint as tooltip), Notifications, Launch at
  startup; Windows 11 toggles, whole row clickable, 0.2 s slide. M.
- S4 Launch at startup: same registry code (`sys::set_autostart`), not exercised in this round. R.
- S5 Reset history: first click arms (`Delete all history?`, red row, 3 s), second deletes. M
  (`10-settings-reset-armed.png`).
- S6 Presets section always expanded (no collapsible card any more).
- S7 Rows: check on the quick start preset, name, `25 / 5` (` · 2x` for cycles); hovering shows edit
  and delete. M.
- S8 Edit: opens the form filled, title `Edit <name>`, name in the accent colour. R.
- S9 Delete: inline `Delete "<name>"?` with Delete and Cancel. M (`09-settings-delete-confirm.png`).
- S10 `+ Add preset` opens the form (Name, Focus, Break, Cycles, Save preset, Cancel); Enter saves;
  errors under the form. M: typed `Reading`, Enter, presets.json gained `Reading` 25/5/1
  (`08-settings-add-preset.png`).
- S11, S12 Number fields Up/Down, digits only; Tab order and Enter/Space: unchanged code. R.
  The EDIT controls now sit outside the client area (GDI cannot paint on acrylic) and the popup
  draws their text, caret and selection; a click places the caret.
- S14 Saving or deleting a preset refreshes the list, the popup and the tray menu. M.

Look: Glance palette (white at 100/79/54/36%, hover 7%, pressed 10%, accent #60cdff, overtime
#ff8a80), Segoe UI Variable, 1.4 px stroked icons. L4: only the switch transition is left.

Memory (`scripts/measure-memory.ps1`, release builds, test instance, mean of 20 samples):
- Idle, hidden: rust-rewrite 1.1 MB working set / 2.2 MB private; UI P 0.9 MB / 1.9 MB.
- Timer running, hidden: rust-rewrite 5.2 MB / 2.7 MB; UI P 5.0 MB / 2.2 MB.
- Timer running, window or popup open: rust-rewrite 20.4 MB / 8.9 MB; UI P 18.3 MB / 5.9 MB.

install.ps1 and rollback.ps1 do not depend on the UI (exe name, data folder, Run value, single
instance lock are unchanged). They were not run here, since both stop every running focusdot.

### Installed build check (2026-12-11)

`scripts/install.ps1` over the real install (Tauri 0.1.11), real data: the native build started,
Settings showed the real history (Month 11h = 698 min, Today, Week and Streak 0, as computed from
history.json). Session locked, so driven with posted messages and PrintWindow
(`docs/ui-p-screens/live/`): temporary preset 1/1, start, pause, resume, stop, overtime with the
`Overtime` toast received (toast history), Finish logged 2 min, break, tray menu, preset deleted.
The data files were then restored from the backup taken before; `scripts/rollback.ps1` brought
back the Tauri app with the same SHA-256 for all three files and Run / StartupApproved identical
to before; `install.ps1` again: only the Run value `focusdot` now points at the native exe.
Memory of the installed build: idle 0.6 MB working set / 1.9 MB private, timer running hidden
4.8 / 2.1 MB, popup open 18.2 / 5.9 MB.

### Popup next to the tray icon, toasts without the MSI (2026-12-11)

- The popup opens beside the real icon rectangle (`Shell_NotifyIconGetRect`) on the desktop side of
  the taskbar, 12 px away, with the main button level with the icon: left of it on a right bar,
  right on a left bar, above on a bottom bar, below on a top bar; clamped to the usable area of the
  monitor holding the icon; no icon rectangle (overflow) falls back to the cursor. The taskbar side
  comes from where the icon sits outside the usable area, else from `ABM_GETTASKBARPOS`.
  T (`icon_edge`, `popup_near_icon` tests for the four edges) + M on the real right-side taskbar:
  icon 1860..1920 x 939..979, popup 1535..1845 x 889..1009, play button centre at y 959 = icon centre
  (`docs/ui-p-screens/live/popup-next-to-icon.png`). The strip between icon and popup counts as
  inside for the 300 ms close: M, cursor moved from the icon to the play button, popup stayed open,
  closed 0.3 to 0.65 s after leaving.
- N1: toasts no longer need the MSI Start menu shortcut. The exe registers its AUMID under
  `HKCU\Software\Classes\AppUserModelId\<aumid>` (DisplayName, IconUri) at every start and
  install.ps1 does the same. M: test instance with `FOCUSDOT_AUMID=com.focusdot.toasttest` (no
  shortcut anywhere, `Get-StartApps` empty for it) received `Focus done / 1 min break.` in its toast
  history; the test key was removed afterwards.
- `scripts/uninstall-legacy.ps1` (run only after approval, `-DryRun` first) removes the MSI and its
  leftovers and keeps the data folder.

<p align="center"><img src="assets/readme-hero.svg" alt="focusdot" width="264" /></p>

# focusdot

Tray-first Pomodoro for Windows. Start a focus block, close the window, and keep working. No browser tab to babysit, no account, no sync.

## See it in action

<p align="center">
  <a href="https://youtu.be/ObeQnt2jrzQ" title="Watch focusdot demo on YouTube">
    <img src="assets/thumb.png" alt="Watch the focusdot demo on YouTube" width="560" />
  </a>
</p>

---

## Who it’s for

- **Developers and makers** who want a native timer that respects deep work and does not hijack the taskbar.
- **Knowledge workers on Windows** who already use the tray for tools they trust and want Pomodoro to behave the same way.
- **Anyone allergic to “another dashboard”**: presets, stats, and settings are there when you open them; the default mode is quiet.

---

## Why focusdot (instead of a web timer or heavy app)

| You want… | focusdot |
|-----------|----------|
| State at a glance | Tray icon color shows phase without opening a window |
| Fast preset starts | Right-click tray: pick a preset or use the dashboard |
| Motivation, not nagging | Short Windows toasts plus daily stats (minutes, sessions, streak) |
| Your data, your machine | Everything under `%AppData%\com.focusdot.desktop\FocusDot\` as JSON (local only) |

---

## What you get

- **Presets**: custom focus/break lengths, repeat cycles, optional auto-start of the next focus after break.
- **Statistics**: sessions today, focus minutes today, streak, weekly totals (updates as you complete focus blocks).
- **Tray-first UX**: left-click opens the dashboard; right-click has Settings, presets, and timer controls.
- **Native Windows app**: one small Rust exe (Win32, Direct2D, DirectWrite), no WebView, a few MB of memory.

---

## Install

1. Open **[Releases](https://github.com/mingolladaniele/focusdot/releases)** — all versions live at `https://github.com/mingolladaniele/focusdot/releases`. For the newest installer only, use **[Latest release](https://github.com/mingolladaniele/focusdot/releases/latest)**.
2. Download **`focusdot_<version>_x64_en-US.msi`** (Windows x64).
3. Run the MSI. focusdot starts in the tray only; look for the circle icon.
4. Optional: **Settings** in the tray menu, then *Launch on Windows startup*.

---

## Developers

Requires [Rust](https://rustup.rs/) stable with the MSVC toolchain (Visual Studio Build Tools).

| Goal | Command |
|------|---------|
| Run a debug build | `cargo run` |
| Release exe | `cargo build --release` → `targeteleaseocusdot.exe` |
| Tests and lint | `cargo test` and `cargo clippy --all-targets` |
| Memory of the running app | `scripts\measure-memory.ps1` |

`src/` holds the platform independent logic (timer, presets, history, stats, tray and view models, all unit tested); `src/win/` is the Windows shell (tray, window, Direct2D drawing, registry, toasts). `docs/rust-parity.md` lists every behaviour carried over from the Tauri build 0.1.11.

### Trying the native build on a machine with the MSI installed

`scripts\install.ps1` builds the release exe, backs up the data folder to `Documentsackups`, copies the exe to `%LOCALAPPDATA%\Programsocusdot-rs`, stops the running focusdot and starts the new one. It changes the startup entry only if *Launch on Windows startup* is on, and saves the old value. `scriptsollback.ps1` restores that value and starts the MSI build again. Both builds use the same data files. Keep the MSI installed: its Start menu shortcut is what lets Windows show focusdot notifications.

### Testing with a throwaway profile

Set `FOCUSDOT_DATA_DIR` to keep test sessions out of your real stats. focusdot then reads and writes `history.json`, `presets.json` and `settings.json` in that folder instead of AppData. Quit the running focusdot first, because single-instance mode hands a second launch over to the instance that is already open.

```powershell
$env:FOCUSDOT_DATA_DIR = "$env:TEMPocusdot-test"
cargo run
```

---

## License

**MIT.** See [`LICENSE`](LICENSE) for the full text.

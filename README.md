<p align="center"><img src="assets/readme-hero.svg" alt="focusdot" width="264" /></p>

# focusdot

Tray-first Pomodoro for Windows. Start a focus block from the tray and keep working. No browser tab, no account, no sync.

focusdot is a single native exe (Rust, Win32, Direct2D): about 0.5 MB on disk and about 2 MB of private memory while running.

<p align="center"><img src="docs/img/popup.png" alt="focusdot popup next to the tray icon" width="360" /></p>

## Install

1. Download `focusdot-v0.2.0-windows-x64.zip` from the [latest release](https://github.com/mingolladaniele/focusdot/releases/latest) and extract it.
2. In the extracted folder run `powershell -ExecutionPolicy Bypass -File install.ps1`.

The script copies `focusdot.exe` and `icon.ico` to `%LOCALAPPDATA%\Programs\focusdot-rs`, registers the notification identity under `HKCU`, backs up your data to `Documents\backups\focusdot-<time>` and starts the app. No admin rights and no Visual C++ Redistributable are needed. You can also run `focusdot.exe` directly from any folder.

Coming from the old MSI version (0.1.x)? After installing, run `powershell -ExecutionPolicy Bypass -File uninstall-legacy.ps1` to remove it. Your presets, sessions and settings are kept and used by the new version.

## Use

- Hover or click the tray icon: a small popup opens next to it with the phase, the remaining time and one main button (start, pause, resume, next). Click to keep it open; it hides when you click elsewhere or press Esc.
- The gear in the popup opens Settings: presets, auto-start of the next focus, overtime tracking, notifications, launch at startup and the statistics (today, streak, week, month, year).
- Right-click the tray icon for the menu: start focus or break, pick a preset, Settings, Quit.
- The tray icon shows the state: a ring when idle or paused, a filled dot while focus, overtime or break run.
- A Windows notification tells you when a block ends.

Data lives in `%APPDATA%\com.focusdot.desktop\FocusDot` (JSON files, same format as 0.1.x).

## Build from source

Requires Rust stable with the MSVC toolchain on Windows.

```
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
```

The exe is `target\release\focusdot.exe`, linked with the static C runtime (`.cargo/config.toml`). `scripts/install.ps1 -SkipBuild` installs the local build; `scripts/measure-memory.ps1` reports its memory use.

## License

MIT, see [LICENSE](LICENSE).

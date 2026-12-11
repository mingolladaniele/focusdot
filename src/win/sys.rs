//! Small Windows services: data folder, registry (autostart, theme), icons, toasts, monitors.

use std::path::PathBuf;

use windows::core::{HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Foundation::{ERROR_SUCCESS, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetMonitorInfoW, MonitorFromPoint, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteKeyValueW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY,
    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_BINARY, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::UI::Shell::{
    FOLDERID_RoamingAppData, SHAppBarMessage, SHGetKnownFolderPath, ABM_GETTASKBARPOS,
    APPBARDATA, KF_FLAG_DEFAULT,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetCursorPos, HICON, ICONINFO};

use focusdot::layout::{usable_area, Edge, Rect, Taskbar};
use focusdot::notifications::{toast_xml, NotificationCopy};

/// Identifier of the Tauri build: AUMID of the Start menu shortcut the MSI installs, prefix of
/// the single-instance objects and name of the AppData folder.
pub const IDENTIFIER: &str = "com.focusdot.desktop";
/// Value name under `Run` and `StartupApproved\Run`, as tauri-plugin-autostart wrote it.
const AUTOSTART_VALUE: &str = "focusdot";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Run and StartupApproved keys; `FOCUSDOT_REGISTRY_ROOT` (an HKCU subkey) moves both under it,
/// so tests never touch the real startup entries.
fn autostart_keys() -> (Vec<u16>, Vec<u16>) {
    match std::env::var("FOCUSDOT_REGISTRY_ROOT") {
        Ok(root) if !root.is_empty() => (
            wide(&format!(r"{root}\Run")),
            wide(&format!(r"{root}\StartupApproved\Run")),
        ),
        _ => (wide(RUN_KEY), wide(APPROVED_KEY)),
    }
}
const APPROVED_ENABLED: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// `%APPDATA%` (FOLDERID_RoamingAppData), the base the Tauri build resolved `AppData` from.
pub fn roaming_app_data() -> PathBuf {
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None) {
            let path = PathBuf::from(p.to_string().unwrap_or_default());
            CoTaskMemFree(Some(p.0 as *const _));
            if !path.as_os_str().is_empty() {
                return path;
            }
        }
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn reg_dword(key: &str, value: &str) -> Option<u32> {
    let (k, v) = (wide(key), wide(value));
    let mut data = 0u32;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(k.as_ptr()),
            PCWSTR(v.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    (r == ERROR_SUCCESS).then_some(data)
}

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// Whether the taskbar uses the light theme (`SystemUsesLightTheme`).
pub fn light_taskbar() -> bool {
    reg_dword(PERSONALIZE, "SystemUsesLightTheme").is_some_and(|v| v != 0)
}

/// Autostart as tauri-plugin-autostart (auto-launch 0.5) saw it: the Run value exists and Task
/// Manager has not disabled it (StartupApproved missing or its last 8 bytes zero).
pub fn autostart_enabled() -> bool {
    let ((run, approved), name) = (autostart_keys(), wide(AUTOSTART_VALUE));
    unsafe {
        let exists = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(run.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        ) == ERROR_SUCCESS;
        if !exists {
            return false;
        }
        let mut data = [0u8; 64];
        let mut size = data.len() as u32;
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(approved.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        );
        if r != ERROR_SUCCESS || size < 8 {
            return true;
        }
        data[..size as usize].iter().rev().take(8).all(|b| *b == 0)
    }
}

/// Same registry writes as auto-launch 0.5: on sets `Run\focusdot` to `"<exe> "` (path, a space,
/// no arguments) and marks it enabled in `StartupApproved\Run` when that key exists; off deletes
/// the Run value only.
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let ((run, approved), name) = (autostart_keys(), wide(AUTOSTART_VALUE));
    unsafe {
        if !enabled {
            let r = RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(run.as_ptr()),
                PCWSTR(name.as_ptr()),
            );
            return if r == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("delete Run value: {}", r.0))
            };
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd: Vec<u16> = wide(&format!("{} ", exe.display()));
        let r = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(run.as_ptr()),
            PCWSTR(name.as_ptr()),
            REG_SZ.0,
            Some(cmd.as_ptr().cast()),
            (cmd.len() * 2) as u32,
        );
        if r != ERROR_SUCCESS {
            return Err(format!("set Run value: {}", r.0));
        }
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(approved.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut key,
        ) == ERROR_SUCCESS
        {
            let _ = RegCloseKey(key);
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(approved.as_ptr()),
                PCWSTR(name.as_ptr()),
                REG_BINARY.0,
                Some(APPROVED_ENABLED.as_ptr().cast()),
                APPROVED_ENABLED.len() as u32,
            );
        }
        Ok(())
    }
}

/// HICON from straight RGBA pixels (the caller destroys it).
pub fn icon_from_rgba(rgba: &[u8], size: u32) -> HICON {
    let size = size as i32;
    unsafe {
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(color) = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return HICON::default();
        };
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
        for (p, c) in px.iter_mut().zip(rgba.as_chunks::<4>().0) {
            *p = (u32::from(c[3]) << 24)
                | (u32::from(c[0]) << 16)
                | (u32::from(c[1]) << 8)
                | u32::from(c[2]);
        }
        let mask_bits = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(mask_bits.as_ptr().cast()));
        let info = ICONINFO {
            fIcon: true.into(),
            hbmMask: mask,
            hbmColor: color,
            ..Default::default()
        };
        let icon = CreateIconIndirect(&info).unwrap_or_default();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

/// Shows a toast under the focusdot AUMID, with the XML the Tauri build used.
pub fn toast(copy: &NotificationCopy) -> windows::core::Result<()> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(toast_xml(copy)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(aumid()))?.Show(&toast)
}

/// AppUserModelID the toasts are sent under: the Tauri identifier, or `FOCUSDOT_AUMID` when set
/// (a test instance proves the registration below without the MSI shortcut).
pub fn aumid() -> String {
    match std::env::var("FOCUSDOT_AUMID") {
        Ok(v) if !v.is_empty() => v,
        _ => IDENTIFIER.to_string(),
    }
}

/// Registers the AUMID for toasts under `HKCU\Software\Classes\AppUserModelId\<aumid>`
/// (DisplayName, plus IconUri when `icon.ico` sits next to the exe), so notifications work
/// without the Start menu shortcut of the old MSI. Writes only what differs.
pub fn register_aumid() {
    let key = wide(&format!(r"Software\Classes\AppUserModelId\{}", aumid()));
    let mut values = vec![("DisplayName", "focusdot".to_string())];
    if let Some(ico) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("icon.ico")))
        .filter(|p| p.exists())
    {
        values.push(("IconUri", ico.display().to_string()));
    }
    for (name, value) in values {
        if reg_string(&key, name).as_deref() == Some(value.as_str()) {
            continue;
        }
        let (n, v) = (wide(name), wide(&value));
        unsafe {
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(n.as_ptr()),
                REG_SZ.0,
                Some(v.as_ptr().cast()),
                (v.len() * 2) as u32,
            );
        }
    }
}

fn reg_string(key: &[u16], name: &str) -> Option<String> {
    let n = wide(name);
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

pub fn trim_memory() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

pub fn cursor() -> (i32, i32) {
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

fn rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Taskbar position as reported by the shell, when the shell answers.
fn shell_taskbar() -> Option<Taskbar> {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } == 0 {
        return None;
    }
    let r = rect(data.rc);
    if r.width() <= 0 || r.height() <= 0 {
        return None;
    }
    let edge = match data.uEdge {
        0 => Edge::Left,
        1 => Edge::Top,
        2 => Edge::Right,
        _ => Edge::Bottom,
    };
    Some(Taskbar { edge, rect: r })
}

/// Taskbar edge reported by the shell (bottom when it does not answer).
pub fn taskbar_edge() -> Edge {
    shell_taskbar().map_or(Edge::Bottom, |t| t.edge)
}

/// A monitor with its usable area (taskbar excluded) and its scale.
#[derive(Clone, Copy)]
pub struct Screen {
    pub usable: Rect,
    pub scale: f64,
}

fn screen_of(mon: HMONITOR) -> Screen {
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dx, mut dy) = (96u32, 96u32);
    unsafe {
        let _ = GetMonitorInfoW(mon, &mut mi);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    let monitor = rect(mi.rcMonitor);
    Screen {
        usable: usable_area(monitor, rect(mi.rcWork), shell_taskbar()),
        scale: f64::from(dx) / 96.0,
    }
}

/// The monitor under the cursor (the one holding the tray icon).
pub fn screen_under_cursor() -> Screen {
    screen_at(cursor())
}

/// The monitor holding a screen point.
pub fn screen_at((x, y): (i32, i32)) -> Screen {
    screen_of(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}

pub fn primary_screen() -> Screen {
    screen_of(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) })
}

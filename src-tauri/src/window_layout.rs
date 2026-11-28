//! Place the main window in the monitor work area bottom-right (above taskbar on Windows).

use tauri::{LogicalSize, PhysicalPosition, Position, Runtime, WebviewWindow};

/// Prefer the monitor whose work area contains the cursor (e.g. tray); else primary; else current.
fn pick_monitor<R: Runtime>(window: &WebviewWindow<R>) -> Option<tauri::Monitor> {
    if let Ok(cursor) = window.cursor_position() {
        let cx = cursor.x;
        let cy = cursor.y;
        if let Ok(monitors) = window.available_monitors() {
            for m in monitors {
                let wa = m.work_area();
                let left = wa.position.x as f64;
                let top = wa.position.y as f64;
                let right = left + f64::from(wa.size.width);
                let bottom = top + f64::from(wa.size.height);
                if cx >= left && cx < right && cy >= top && cy < bottom {
                    return Some(m);
                }
            }
        }
    }
    window.primary_monitor().ok().flatten().or_else(|| window.current_monitor().ok().flatten())
}

/// Top-left `PhysicalPosition` so the window's outer rect sits in the work area bottom-right.
fn bottom_right_in_work_area<R: Runtime>(window: &WebviewWindow<R>, monitor: &tauri::Monitor) -> Option<PhysicalPosition<i32>> {
    let outer = window.outer_size().ok()?;
    let w = outer.width as i32;
    let h = outer.height as i32;
    let wa = monitor.work_area();
    let x = wa.position.x + wa.size.width as i32 - w;
    let y = wa.position.y + wa.size.height as i32 - h;
    let x = x.max(wa.position.x);
    let y = y.max(wa.position.y);
    Some(PhysicalPosition::new(x, y))
}

/// Unminimize, snap to work-area bottom-right (near tray on typical Windows setups), show, focus.
pub fn show_main_window_bottom_right<R: Runtime>(window: &WebviewWindow<R>) {
    let _ = window.unminimize();
    if let Some(m) = pick_monitor(window) {
        if let Some(pos) = bottom_right_in_work_area(window, &m) {
            let _ = window.set_position(Position::Physical(pos));
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
}

/// Fixed window width in logical pixels (matches tauri.conf.json).
const WINDOW_WIDTH: f64 = 420.0;
/// Upper bound for the auto height; past it the page scrolls.
const MAX_WINDOW_HEIGHT: f64 = 640.0;

/// Content height clamped to 640 px and to 80% of the work area (logical pixels).
pub fn clamp_content_height(content: f64, work_area_height: Option<f64>) -> f64 {
    let cap = work_area_height.map_or(MAX_WINDOW_HEIGHT, |h| (h * 0.8).min(MAX_WINDOW_HEIGHT));
    content.clamp(1.0, cap.max(1.0)).ceil()
}

/// Sizes the window to its content and, when it is showing, keeps the bottom edge
/// above the taskbar so the window grows upwards.
pub fn fit_main_window_height<R: Runtime>(window: &WebviewWindow<R>, content_height: f64) {
    let monitor = pick_monitor(window);
    let work_area = monitor
        .as_ref()
        .map(|m| f64::from(m.work_area().size.height) / m.scale_factor());
    let height = clamp_content_height(content_height, work_area);
    let _ = window.set_size(LogicalSize::new(WINDOW_WIDTH, height));
    if window.is_visible().unwrap_or(false) {
        if let Some(m) = monitor {
            if let Some(pos) = bottom_right_in_work_area(window, &m) {
                let _ = window.set_position(Position::Physical(pos));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_content_height;

    #[test]
    fn height_follows_content_up_to_the_cap() {
        assert_eq!(clamp_content_height(317.2, Some(1000.0)), 318.0);
        assert_eq!(clamp_content_height(900.0, Some(1000.0)), 640.0);
        assert_eq!(clamp_content_height(600.0, Some(600.0)), 480.0);
        assert_eq!(clamp_content_height(500.0, None), 500.0);
    }
}

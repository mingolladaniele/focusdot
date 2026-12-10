//! Window and popup placement inside the usable area of a monitor (pure geometry).

/// Physical rectangle in screen pixels: `left,top` inclusive, `right,bottom` exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub fn contains_point(self, x: f64, y: f64) -> bool {
        x >= f64::from(self.left)
            && x < f64::from(self.right)
            && y >= f64::from(self.top)
            && y < f64::from(self.bottom)
    }

    fn overlaps(self, other: Rect) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

/// Side of the screen the taskbar sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// Where the shell keeps the taskbar, even when it is hidden behind auto-hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taskbar {
    pub edge: Edge,
    pub rect: Rect,
}

/// Gap kept between the window and the edge of the usable area.
const EDGE_MARGIN: i32 = 8;

/// Space the window may use: the work area, or the monitor minus a hidden taskbar.
///
/// A taskbar set to auto-hide reserves nothing, so Windows reports a work area as large as
/// the monitor and the bar slides over whatever touches that edge. In that case the taskbar
/// thickness reported by the shell is subtracted, so the window never sits under it.
pub fn usable_area(monitor: Rect, work: Rect, taskbar: Option<Taskbar>) -> Rect {
    if work.width() < monitor.width() || work.height() < monitor.height() {
        return work;
    }
    let Some(tb) = taskbar.filter(|tb| tb.rect.overlaps(monitor)) else {
        return work;
    };
    match tb.edge {
        Edge::Bottom => Rect {
            bottom: (monitor.bottom - tb.rect.height()).max(monitor.top),
            ..monitor
        },
        Edge::Top => Rect {
            top: (monitor.top + tb.rect.height()).min(monitor.bottom),
            ..monitor
        },
        Edge::Left => Rect {
            left: (monitor.left + tb.rect.width()).min(monitor.right),
            ..monitor
        },
        Edge::Right => Rect {
            right: (monitor.right - tb.rect.width()).max(monitor.left),
            ..monitor
        },
    }
}

/// Top-left corner for a `width` x `height` window in the bottom-right of `usable`.
///
/// A window taller or wider than the usable area keeps its top-left inside it, so the visible
/// part is the beginning of the window and the overflow is cut at the screen edge.
/// `margin` is the gap to the usable edges in physical px (the tray popup uses 12 logical px,
/// as Glance does).
pub fn anchor_bottom_right(usable: Rect, width: i32, height: i32, margin: i32) -> (i32, i32) {
    let right = usable.right - margin;
    let bottom = usable.bottom - margin;
    let x = (right - width).max(usable.left);
    let y = (bottom - height).max(usable.top);
    (x, y)
}

/// Corner of a popup fixed at a point, plus the directions it grows in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopupAnchor {
    pub x: i32,
    pub y: i32,
    /// The popup grows upwards from `y` instead of downwards.
    pub above: bool,
    /// The popup grows to the left of `x` instead of to the right.
    pub left_of: bool,
}

/// Anchor for a popup opened at `cursor` that must stay inside `usable`.
///
/// A tray icon lives in the taskbar, so its menu would grow over the bar or past the screen
/// edge: it opens towards the middle of the area instead, and the anchor point itself is pulled
/// back inside the usable area when the cursor is on the taskbar.
pub fn popup_anchor(cursor: (i32, i32), usable: Rect) -> PopupAnchor {
    let above = cursor.1 > usable.top + usable.height() / 2;
    let left_of = cursor.0 > usable.left + usable.width() / 2;
    let x = if left_of {
        cursor.0.min(usable.right - EDGE_MARGIN)
    } else {
        cursor.0.max(usable.left + EDGE_MARGIN)
    };
    let y = if above {
        cursor.1.min(usable.bottom - EDGE_MARGIN)
    } else {
        cursor.1.max(usable.top + EDGE_MARGIN)
    };
    PopupAnchor {
        x,
        y,
        above,
        left_of,
    }
}


/// Fixed window width in logical pixels.
pub const WINDOW_WIDTH: f64 = 420.0;
/// Upper bound for the auto height; past it the page scrolls.
const MAX_WINDOW_HEIGHT: f64 = 640.0;

/// Content height clamped to 640 px and to 80% of the work area (logical pixels).
pub fn clamp_content_height(content: f64, work_area_height: Option<f64>) -> f64 {
    let cap = work_area_height.map_or(MAX_WINDOW_HEIGHT, |h| (h * 0.8).min(MAX_WINDOW_HEIGHT));
    content.clamp(1.0, cap.max(1.0)).ceil()
}

#[cfg(test)]
mod tests {
    use super::{
        anchor_bottom_right, clamp_content_height, popup_anchor, usable_area, Edge, PopupAnchor,
        Rect, Taskbar,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn height_follows_content_up_to_the_cap() {
        assert_eq!(clamp_content_height(317.2, Some(1000.0)), 318.0);
        assert_eq!(clamp_content_height(900.0, Some(1000.0)), 640.0);
        assert_eq!(clamp_content_height(600.0, Some(600.0)), 480.0);
        assert_eq!(clamp_content_height(500.0, None), 500.0);
    }

    #[test]
    fn a_reserved_taskbar_is_already_out_of_the_work_area() {
        let monitor = rect(0, 0, 1920, 1200);
        let work = rect(0, 0, 1920, 1140);
        let taskbar = Taskbar {
            edge: Edge::Bottom,
            rect: rect(0, 1140, 1920, 1200),
        };
        assert_eq!(usable_area(monitor, work, Some(taskbar)), work);
    }

    #[test]
    fn an_auto_hidden_taskbar_is_taken_out_of_the_monitor() {
        let monitor = rect(0, 0, 1920, 1200);
        let taskbar = Taskbar {
            edge: Edge::Bottom,
            rect: rect(0, 1140, 1920, 1200),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(taskbar)),
            rect(0, 0, 1920, 1140)
        );
        let left = Taskbar {
            edge: Edge::Left,
            rect: rect(0, 0, 60, 1200),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(left)),
            rect(60, 0, 1920, 1200)
        );
        let top = Taskbar {
            edge: Edge::Top,
            rect: rect(0, 0, 1920, 40),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(top)),
            rect(0, 40, 1920, 1200)
        );
        let right = Taskbar {
            edge: Edge::Right,
            rect: rect(1860, 0, 1920, 1200),
        };
        assert_eq!(
            usable_area(monitor, monitor, Some(right)),
            rect(0, 0, 1860, 1200)
        );
    }

    #[test]
    fn a_taskbar_from_another_monitor_is_ignored() {
        let monitor = rect(-1920, 0, 0, 1200);
        let taskbar = Taskbar {
            edge: Edge::Bottom,
            rect: rect(0, 1140, 1920, 1200),
        };
        assert_eq!(usable_area(monitor, monitor, Some(taskbar)), monitor);
        assert_eq!(usable_area(monitor, monitor, None), monitor);
    }

    #[test]
    fn the_window_sits_in_its_own_monitor_with_a_margin() {
        let primary = rect(0, 0, 1920, 1140);
        assert_eq!(
            anchor_bottom_right(primary, 543, 442, 8),
            (1920 - 8 - 543, 1140 - 8 - 442)
        );

        let secondary = rect(-1920, 0, 0, 1140);
        assert_eq!(
            anchor_bottom_right(secondary, 543, 442, 8),
            (-1920 + 1920 - 8 - 543, 1140 - 8 - 442)
        );
    }

    #[test]
    fn a_window_taller_than_the_usable_area_keeps_its_top_inside() {
        let usable = rect(0, 0, 1920, 560);
        assert_eq!(anchor_bottom_right(usable, 543, 800, 8), (1920 - 8 - 543, 0));
        assert_eq!(anchor_bottom_right(usable, 2000, 800, 8), (0, 0));
        assert_eq!(anchor_bottom_right(usable, 310, 120, 15), (1920 - 15 - 310, 560 - 15 - 120));
    }

    #[test]
    fn a_tray_menu_on_the_bottom_bar_opens_upwards_above_the_bar() {
        // Cursor on the tray icon of an auto-hidden bar: 35 px into the bar itself.
        let usable = rect(0, 0, 1920, 1140);
        let anchor = popup_anchor((1870, 1175), usable);
        assert!(anchor.above);
        assert!(anchor.left_of);
        assert_eq!(anchor.y, 1140 - 8);
        assert_eq!(anchor.x, 1870);
    }

    #[test]
    fn a_tray_menu_on_the_top_bar_opens_downwards() {
        let usable = rect(0, 40, 1920, 1200);
        let anchor = popup_anchor((1870, 20), usable);
        assert!(!anchor.above);
        assert!(anchor.left_of);
        assert_eq!(anchor.y, 40 + 8);
        assert_eq!(anchor.x, 1870);
    }

    #[test]
    fn a_tray_menu_on_a_side_bar_opens_towards_the_desktop() {
        let left_bar = rect(60, 0, 1920, 1200);
        let anchor = popup_anchor((30, 12), left_bar);
        assert!(!anchor.left_of);
        assert!(!anchor.above);
        assert_eq!(anchor.x, 60 + 8);
        assert_eq!(anchor.y, 12);

        let right_bar = rect(0, 0, 1860, 1200);
        let anchor = popup_anchor((1890, 1188), right_bar);
        assert!(anchor.left_of);
        assert!(anchor.above);
        assert_eq!(anchor.x, 1860 - 8);
        assert_eq!(anchor.y, 1188);
    }

    #[test]
    fn a_cursor_inside_the_area_is_used_as_it_is() {
        let usable = rect(0, 0, 1920, 1140);
        assert_eq!(
            popup_anchor((300, 200), usable),
            PopupAnchor {
                x: 300,
                y: 200,
                above: false,
                left_of: false
            }
        );
        assert_eq!(
            popup_anchor((1600, 900), usable),
            PopupAnchor {
                x: 1600,
                y: 900,
                above: true,
                left_of: true
            }
        );
    }

    #[test]
    fn a_second_monitor_keeps_the_menu_in_its_own_area() {
        let secondary = rect(-1920, 0, 0, 1140);
        let anchor = popup_anchor((-30, 1175), secondary);
        assert_eq!(anchor.x, -30);
        assert_eq!(anchor.y, 1140 - 8);
        assert!(anchor.above);
        assert!(anchor.left_of);
    }
}

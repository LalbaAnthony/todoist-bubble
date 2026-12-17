//! Screen geometry in physical pixels: monitors, snapping and panel anchoring.

/// A rectangle in physical pixels of the virtual desktop. `right` and `bottom` are exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PhysRect {
    pub fn from_origin_size(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn center(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    /// Squared distance from a point to the rectangle, 0 inside.
    fn distance_squared(&self, x: i32, y: i32) -> i64 {
        let dx = i64::from((self.left - x).max(0).max(x - (self.right - 1)));
        let dy = i64::from((self.top - y).max(0).max(y - (self.bottom - 1)));
        dx * dx + dy * dy
    }
}

impl std::fmt::Display for PhysRect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}x{} at ({}, {})",
            self.width(),
            self.height(),
            self.left,
            self.top
        )
    }
}

#[derive(Clone, Debug)]
pub struct Monitor {
    pub name: String,
    pub bounds: PhysRect,
    pub work_area: PhysRect,
    /// OS display scaling, when the platform reports one per monitor.
    pub scale: Option<f32>,
    pub primary: bool,
}

/// The monitor containing the point, or the nearest one.
pub fn monitor_for_point(monitors: &[Monitor], x: i32, y: i32) -> Option<&Monitor> {
    monitors
        .iter()
        .find(|monitor| monitor.bounds.contains(x, y))
        .or_else(|| {
            monitors
                .iter()
                .min_by_key(|monitor| monitor.bounds.distance_squared(x, y))
        })
}

/// Where the disc goes after a drag: against the nearest left or right edge of the work area,
/// keeping its vertical position inside the work area. Returns the disc's new top-left corner.
pub fn snapped_disc_origin(work_area: PhysRect, disc: PhysRect) -> (i32, i32) {
    let (disc_center_x, _) = disc.center();
    let (work_center_x, _) = work_area.center();
    let left = if disc_center_x < work_center_x {
        work_area.left
    } else {
        work_area.right - disc.width()
    };
    let top = disc.top.clamp(
        work_area.top,
        (work_area.bottom - disc.height()).max(work_area.top),
    );
    (left, top)
}

/// Where the visible panel goes: next to the disc, on the side facing the center of the work area,
/// top-aligned with the disc and kept inside the work area. Returns the panel's top-left corner.
pub fn panel_origin(
    work_area: PhysRect,
    disc: PhysRect,
    width: i32,
    height: i32,
    gap: i32,
) -> (i32, i32) {
    let (disc_center_x, _) = disc.center();
    let (work_center_x, _) = work_area.center();
    let left = if disc_center_x >= work_center_x {
        disc.left - gap - width
    } else {
        disc.right + gap
    };
    let left = left.clamp(
        work_area.left,
        (work_area.right - width).max(work_area.left),
    );
    let top = disc.top.clamp(
        work_area.top,
        (work_area.bottom - height).max(work_area.top),
    );
    (left, top)
}

/// Where a disc of `size` goes at startup from its saved offset to the work area's top-left
/// corner, kept inside the work area. Returns the disc's top-left corner.
pub fn saved_disc_origin(work_area: PhysRect, offset: (i32, i32), size: i32) -> (i32, i32) {
    let left = (work_area.left + offset.0)
        .clamp(work_area.left, (work_area.right - size).max(work_area.left));
    let top = (work_area.top + offset.1)
        .clamp(work_area.top, (work_area.bottom - size).max(work_area.top));
    (left, top)
}

/// The disc's top-left corner once its side changes to `size` (lot 9 decision): it keeps the left or
/// right edge on the side of the work area it is on, and its center height, inside the work area.
pub fn resized_disc_origin(work_area: PhysRect, disc: PhysRect, size: i32) -> (i32, i32) {
    let (disc_center_x, disc_center_y) = disc.center();
    let (work_center_x, _) = work_area.center();
    let left = if disc_center_x < work_center_x {
        disc.left
    } else {
        disc.right - size
    };
    let left = left.clamp(work_area.left, (work_area.right - size).max(work_area.left));
    let top = (disc_center_y - size / 2)
        .clamp(work_area.top, (work_area.bottom - size).max(work_area.top));
    (left, top)
}

/// The bottom-right corner of the work area, for a disc of `size` without a saved position.
pub fn bottom_right_disc_origin(work_area: PhysRect, size: i32) -> (i32, i32) {
    (work_area.right - size, work_area.bottom - size)
}

/// Whether the point is on the round disc inscribed in `disc`.
pub fn inside_disc(disc: PhysRect, x: i32, y: i32) -> bool {
    let (center_x, center_y) = disc.center();
    let radius = disc.width() as f32 / 2.0;
    let (dx, dy) = ((x - center_x) as f32, (y - center_y) as f32);
    (dx * dx + dy * dy).sqrt() <= radius
}

/// Points of a window at `pixels_per_point` to physical pixels.
pub fn to_phys(x: f32, y: f32, pixels_per_point: f32) -> (i32, i32) {
    (
        (x * pixels_per_point).round() as i32,
        (y * pixels_per_point).round() as i32,
    )
}

/// A length in points to physical pixels.
pub fn length_to_phys(length: f32, pixels_per_point: f32) -> i32 {
    (length * pixels_per_point).round() as i32
}

/// Physical pixels to points at `pixels_per_point`.
pub fn to_points(origin: (i32, i32), pixels_per_point: f32) -> (f32, f32) {
    (
        origin.0 as f32 / pixels_per_point,
        origin.1 as f32 / pixels_per_point,
    )
}

/// Origin of a window of `size` centered in the work area, kept inside it when larger.
pub fn centered_origin(work_area: PhysRect, size: (i32, i32)) -> (i32, i32) {
    let left = work_area.left + (work_area.width() - size.0) / 2;
    let top = work_area.top + (work_area.height() - size.1) / 2;
    (left.max(work_area.left), top.max(work_area.top))
}

/// Whether `window` covers the whole of `monitor`, as a fullscreen window does.
pub fn covers(window: PhysRect, monitor: PhysRect) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

/// The work area's corner nearest the point: whether it is on the right, whether at the bottom.
pub fn nearest_corner(work_area: PhysRect, x: i32, y: i32) -> (bool, bool) {
    let (center_x, center_y) = work_area.center();
    (x >= center_x, y >= center_y)
}

/// Where a window of `size` goes in the work area's `corner`, as `nearest_corner` gives it, `gap`
/// from its edges and kept inside it. Returns the window's top-left corner.
pub fn corner_origin(
    work_area: PhysRect,
    corner: (bool, bool),
    size: (i32, i32),
    gap: i32,
) -> (i32, i32) {
    let (right, bottom) = corner;
    let left = if right {
        work_area.right - gap - size.0
    } else {
        work_area.left + gap
    };
    let top = if bottom {
        work_area.bottom - gap - size.1
    } else {
        work_area.top + gap
    };
    (
        left.clamp(
            work_area.left,
            (work_area.right - size.0).max(work_area.left),
        ),
        top.clamp(
            work_area.top,
            (work_area.bottom - size.1).max(work_area.top),
        ),
    )
}

/// Where a menu of `size` opens at the pointer: its top-left corner at the point, flipped to the
/// point's left or above it where it would leave the work area, and kept inside it.
pub fn menu_origin(work_area: PhysRect, x: i32, y: i32, size: (i32, i32)) -> (i32, i32) {
    let left = if x + size.0 > work_area.right {
        x - size.0
    } else {
        x
    };
    let top = if y + size.1 > work_area.bottom {
        y - size.1
    } else {
        y
    };
    (
        left.clamp(
            work_area.left,
            (work_area.right - size.0).max(work_area.left),
        ),
        top.clamp(
            work_area.top,
            (work_area.bottom - size.1).max(work_area.top),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, bounds: PhysRect) -> Monitor {
        Monitor {
            name: name.to_owned(),
            bounds,
            work_area: bounds,
            scale: None,
            primary: false,
        }
    }

    const WORK: PhysRect = PhysRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    #[test]
    fn snaps_to_the_nearest_edge_and_keeps_the_height() {
        let disc = PhysRect::from_origin_size(300, 400, 52, 52);
        assert_eq!(snapped_disc_origin(WORK, disc), (0, 400));

        let disc = PhysRect::from_origin_size(1500, 400, 52, 52);
        assert_eq!(snapped_disc_origin(WORK, disc), (1868, 400));
    }

    #[test]
    fn snapping_keeps_the_disc_inside_the_work_area() {
        let disc = PhysRect::from_origin_size(1500, 1030, 52, 52);
        assert_eq!(snapped_disc_origin(WORK, disc), (1868, 988));

        let disc = PhysRect::from_origin_size(10, -30, 52, 52);
        assert_eq!(snapped_disc_origin(WORK, disc), (0, 0));
    }

    #[test]
    fn panel_opens_toward_the_center() {
        let disc_on_right = PhysRect::from_origin_size(1868, 300, 52, 52);
        assert_eq!(panel_origin(WORK, disc_on_right, 380, 560, 8), (1480, 300));

        let disc_on_left = PhysRect::from_origin_size(0, 300, 52, 52);
        assert_eq!(panel_origin(WORK, disc_on_left, 380, 560, 8), (60, 300));
    }

    #[test]
    fn panel_stays_inside_the_work_area() {
        let disc = PhysRect::from_origin_size(1868, 900, 52, 52);
        assert_eq!(panel_origin(WORK, disc, 380, 560, 8), (1480, 480));
    }

    #[test]
    fn a_saved_position_is_kept_inside_the_work_area() {
        let second = PhysRect::from_origin_size(-1920, 100, 1920, 1040);
        assert_eq!(saved_disc_origin(second, (1868, 300), 52), (-52, 400));
        // The resolution went down since the position was saved.
        assert_eq!(saved_disc_origin(WORK, (2508, 1388), 52), (1868, 988));
        assert_eq!(saved_disc_origin(WORK, (-20, -20), 52), (0, 0));
    }

    #[test]
    fn without_a_saved_position_the_disc_goes_bottom_right() {
        assert_eq!(bottom_right_disc_origin(WORK, 65), (1855, 975));
    }

    #[test]
    fn only_the_round_disc_is_inside() {
        let disc = PhysRect::from_origin_size(100, 100, 52, 52);
        assert!(inside_disc(disc, 126, 126));
        assert!(inside_disc(disc, 100, 126));
        assert!(
            !inside_disc(disc, 102, 102),
            "the corner of the square is outside"
        );
    }

    #[test]
    fn centers_a_window_in_the_work_area() {
        assert_eq!(centered_origin(WORK, (500, 340)), (710, 350));
        let second = PhysRect::from_origin_size(-1920, 100, 1920, 1200);
        assert_eq!(centered_origin(second, (500, 340)), (-1210, 530));
    }

    #[test]
    fn a_window_larger_than_the_work_area_starts_at_its_corner() {
        assert_eq!(centered_origin(WORK, (2000, 1200)), (0, 0));
    }

    #[test]
    fn finds_the_monitor_under_a_point_or_the_nearest() {
        let monitors = [
            monitor("left", PhysRect::from_origin_size(-2560, 0, 2560, 1440)),
            monitor("main", PhysRect::from_origin_size(0, 0, 1920, 1080)),
        ];
        let name = |x, y| monitor_for_point(&monitors, x, y).map(|m| m.name.as_str());
        assert_eq!(name(-100, 500), Some("left"));
        assert_eq!(name(100, 500), Some("main"));
        assert_eq!(name(100, 1300), Some("left"));
        assert_eq!(name(2500, 100), Some("main"));
    }

    #[test]
    fn a_window_opens_in_the_corner_nearest_the_pointer() {
        assert_eq!(nearest_corner(WORK, 1900, 1070), (true, true));
        assert_eq!(nearest_corner(WORK, 10, 10), (false, false));
        assert_eq!(
            corner_origin(WORK, (true, true), (380, 560), 8),
            (1920 - 8 - 380, 1040 - 8 - 560)
        );
        assert_eq!(corner_origin(WORK, (false, false), (380, 560), 8), (8, 8));
        assert_eq!(
            corner_origin(WORK, (true, false), (3000, 560), 8),
            (0, 8),
            "a window wider than the work area starts at its left edge"
        );
    }

    #[test]
    fn a_menu_opens_at_the_pointer_and_flips_at_the_edges() {
        let size = (200, 180);
        assert_eq!(menu_origin(WORK, 500, 400, size), (500, 400));
        assert_eq!(
            menu_origin(WORK, 1850, 1000, size),
            (1650, 820),
            "flipped to the left of and above the pointer"
        );
        assert_eq!(
            menu_origin(WORK, 100, 1035, (200, 1100)),
            (100, 0),
            "taller than the work area: kept at its top"
        );
    }
}

#[cfg(test)]
mod cover_tests {
    use super::*;

    #[test]
    fn a_window_covers_a_monitor_only_whole() {
        let monitor = PhysRect::from_origin_size(1920, 0, 2560, 1440);
        assert!(covers(monitor, monitor));
        assert!(covers(
            PhysRect::from_origin_size(1910, -10, 2580, 1460),
            monitor
        ));
        let maximized = PhysRect::from_origin_size(1920, 0, 2560, 1392);
        assert!(!covers(maximized, monitor));
        assert!(!covers(
            PhysRect::from_origin_size(0, 0, 1920, 1080),
            monitor
        ));
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    #[test]
    fn a_resized_disc_keeps_its_edge_and_center_height() {
        let work_area = PhysRect::from_origin_size(0, 0, 1920, 1040);
        let on_the_left = PhysRect::from_origin_size(0, 500, 52, 52);
        assert_eq!(resized_disc_origin(work_area, on_the_left, 64), (0, 494));
        let on_the_right = PhysRect::from_origin_size(1868, 500, 52, 52);
        assert_eq!(
            resized_disc_origin(work_area, on_the_right, 40),
            (1880, 506)
        );
    }

    #[test]
    fn a_resized_disc_stays_in_the_work_area() {
        let work_area = PhysRect::from_origin_size(0, 0, 1920, 1040);
        let in_the_corner = PhysRect::from_origin_size(1868, 988, 52, 52);
        assert_eq!(
            resized_disc_origin(work_area, in_the_corner, 64),
            (1856, 976)
        );
    }
}

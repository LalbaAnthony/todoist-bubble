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
}

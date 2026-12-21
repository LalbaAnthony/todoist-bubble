//! The tray and window icons drawn into pixels by the app (docs/design.md, Icons and Components):
//! the bubble's disc and mark, from the same geometry as `bubble`, and for the tray the status dot
//! in its bottom-right corner, cut out of the disc by a transparent ring. Edges are anti-aliased
//! from the distance of each pixel's center to the shape.

use std::sync::{Arc, OnceLock};

use eframe::egui::{Color32, IconData};

use crate::bubble::{MARK_BOX, MARK_CHECK, MARK_DOT, MARK_DOT_RADIUS, MARK_STROKE};
use crate::theme::{
    Mode, TRAY_ICON_SIZE, TRAY_MARK_RATIO, TRAY_STATUS_DOT_SIZE, TRAY_STATUS_RING_WIDTH,
    WINDOW_ICON_SIZE,
};

/// The colors of one icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconColors {
    pub disc: Color32,
    pub mark: Color32,
    /// The status dot, when one shows.
    pub status: Option<Color32>,
}

/// A square image, row by row, in straight (not premultiplied) RGBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub size: u32,
    pub rgba: Vec<u8>,
}

impl Pixels {
    /// The color of the pixel at column `x`, row `y`.
    #[cfg(test)]
    pub fn at(&self, x: u32, y: u32) -> Color32 {
        let index = ((y * self.size + x) * 4) as usize;
        let [r, g, b, a] = [
            self.rgba[index],
            self.rgba[index + 1],
            self.rgba[index + 2],
            self.rgba[index + 3],
        ];
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}

/// The tray icon, `size` pixels square.
pub fn tray_icon(size: u32, colors: &IconColors) -> Pixels {
    let side = size as f32;
    let scale = side / TRAY_ICON_SIZE;
    let center = [side / 2.0, side / 2.0];
    let disc_radius = side / 2.0;

    let mark_side = side * TRAY_MARK_RATIO;
    let unit = mark_side / MARK_BOX;
    let mark_origin = [center[0] - mark_side / 2.0, center[1] - mark_side / 2.0];
    let mark_point = |[x, y]: [f32; 2]| [mark_origin[0] + x * unit, mark_origin[1] + y * unit];
    let check: Vec<[f32; 2]> = MARK_CHECK.into_iter().map(mark_point).collect();
    let half_stroke = MARK_STROKE * unit / 2.0;
    let mark_dot = mark_point(MARK_DOT);
    let mark_dot_radius = MARK_DOT_RADIUS * unit;

    let dot_radius = TRAY_STATUS_DOT_SIZE * scale / 2.0;
    let dot_center = [side - dot_radius, side - dot_radius];
    let ring = TRAY_STATUS_RING_WIDTH * scale;

    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for row in 0..size {
        for column in 0..size {
            let point = [column as f32 + 0.5, row as f32 + 0.5];
            // Premultiplied color, built layer by layer.
            let mut pixel = [0.0f32; 4];
            over(
                &mut pixel,
                colors.disc,
                coverage(distance(point, center) - disc_radius),
            );
            let mark = check
                .windows(2)
                .map(|segment| segment_distance(point, segment[0], segment[1]) - half_stroke)
                .fold(distance(point, mark_dot) - mark_dot_radius, f32::min);
            over(&mut pixel, colors.mark, coverage(mark));
            if let Some(status) = colors.status {
                let cut = coverage(distance(point, dot_center) - dot_radius - ring);
                for channel in &mut pixel {
                    *channel *= 1.0 - cut;
                }
                over(
                    &mut pixel,
                    status,
                    coverage(distance(point, dot_center) - dot_radius),
                );
            }
            rgba.extend(unpremultiply(pixel));
        }
    }
    Pixels { size, rgba }
}

/// The window icon, `size` pixels square: the tray icon without a status dot, in the colors of
/// `mode`.
pub fn window_pixels(mode: Mode, size: u32) -> Pixels {
    let color = &mode.tokens().color;
    tray_icon(
        size,
        &IconColors {
            disc: color.accent,
            mark: color.on_accent,
            status: None,
        },
    )
}

/// The window icon given to the viewport builders, drawn once per theme: egui compares icons by
/// pointer, so a builder given the same `Arc` again changes nothing, and a theme change sends the
/// new icon.
pub fn window_icon(mode: Mode) -> Arc<IconData> {
    static LIGHT: OnceLock<Arc<IconData>> = OnceLock::new();
    static DARK: OnceLock<Arc<IconData>> = OnceLock::new();
    let cell = match mode {
        Mode::Light => &LIGHT,
        Mode::Dark => &DARK,
    };
    Arc::clone(cell.get_or_init(|| {
        let pixels = window_pixels(mode, WINDOW_ICON_SIZE);
        Arc::new(IconData {
            rgba: pixels.rgba,
            width: pixels.size,
            height: pixels.size,
        })
    }))
}

/// How much of a pixel a shape covers, from the signed distance of the pixel's center to the
/// shape's edge, negative inside.
fn coverage(signed_distance: f32) -> f32 {
    (0.5 - signed_distance).clamp(0.0, 1.0)
}

/// Paints `color`, covering `amount` of the pixel, over the premultiplied `pixel`.
fn over(pixel: &mut [f32; 4], color: Color32, amount: f32) {
    let alpha = f32::from(color.a()) / 255.0 * amount;
    let source = [
        f32::from(color.r()) / 255.0 * alpha,
        f32::from(color.g()) / 255.0 * alpha,
        f32::from(color.b()) / 255.0 * alpha,
        alpha,
    ];
    for (channel, value) in pixel.iter_mut().zip(source) {
        *channel = value + *channel * (1.0 - alpha);
    }
}

fn unpremultiply(pixel: [f32; 4]) -> [u8; 4] {
    let alpha = pixel[3];
    if alpha <= 0.0 {
        return [0, 0, 0, 0];
    }
    let channel = |value: f32| ((value / alpha).clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        channel(pixel[0]),
        channel(pixel[1]),
        channel(pixel[2]),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The distance from `point` to the segment from `a` to `b`.
fn segment_distance(point: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let along = [b[0] - a[0], b[1] - a[1]];
    let to_point = [point[0] - a[0], point[1] - a[1]];
    let length_squared = along[0] * along[0] + along[1] * along[1];
    let t = if length_squared == 0.0 {
        0.0
    } else {
        ((to_point[0] * along[0] + to_point[1] * along[1]) / length_squared).clamp(0.0, 1.0)
    };
    distance(point, [a[0] + along[0] * t, a[1] + along[1] * t])
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISC: Color32 = Color32::from_rgb(0x2B, 0x29, 0x26);
    const MARK: Color32 = Color32::WHITE;
    const DOT: Color32 = Color32::from_rgb(0xC4, 0x6A, 0x0A);

    fn colors(status: Option<Color32>) -> IconColors {
        IconColors {
            disc: DISC,
            mark: MARK,
            status,
        }
    }

    #[test]
    fn the_disc_fills_the_icon_and_leaves_its_corners_transparent() {
        let icon = tray_icon(32, &colors(None));
        assert_eq!(icon.rgba.len(), 32 * 32 * 4);
        assert_eq!(icon.at(0, 0).a(), 0);
        assert_eq!(icon.at(31, 0).a(), 0);
        assert_eq!(icon.at(16, 2), DISC, "inside the disc, above the mark");
        assert_eq!(icon.at(2, 16), DISC, "inside the disc, left of the mark");
    }

    #[test]
    fn the_mark_is_drawn_on_the_disc() {
        let icon = tray_icon(48, &colors(None));
        // The check's middle point, at (10, 16) of the mark's 24-unit box.
        let side = 48.0 * TRAY_MARK_RATIO;
        let x = (24.0 - side / 2.0 + 10.0 * side / MARK_BOX) as u32;
        let y = (24.0 - side / 2.0 + 16.0 * side / MARK_BOX) as u32;
        assert_eq!(icon.at(x, y - 1), MARK);
    }

    #[test]
    fn the_status_dot_sits_in_the_corner_with_a_transparent_ring() {
        let icon = tray_icon(16, &colors(Some(DOT)));
        // A 7 px dot centered at (12.5, 12.5), in a ring 1 px wide.
        assert_eq!(icon.at(12, 12), DOT, "the dot's center");
        assert_eq!(icon.at(15, 15).a(), 0, "outside the dot, the corner");
        // Above the dot, 4 px from its center: the ring is cut out of the disc.
        let ring = icon.at(12, 8);
        assert_eq!(ring.a(), 0, "the ring at (12, 8) is {ring:?}");
        assert_eq!(tray_icon(16, &colors(None)).at(12, 8), DISC);
    }

    #[test]
    fn edges_are_anti_aliased() {
        let icon = tray_icon(32, &colors(None));
        let edge = (0..32)
            .map(|x| icon.at(x, 16).a())
            .find(|alpha| *alpha > 0)
            .expect("the disc crosses the middle row");
        assert!(edge < 255, "the first pixel of the edge is partly covered");
    }

    #[test]
    fn the_window_icon_is_the_disc_and_mark_in_the_theme_colors() {
        for mode in [Mode::Light, Mode::Dark] {
            let color = &mode.tokens().color;
            let icon = window_pixels(mode, 32);
            assert_eq!(icon.at(16, 2), color.accent, "{mode:?} disc");
            assert_eq!(icon.at(0, 0).a(), 0, "{mode:?} corner");
            assert_eq!(icon.at(24, 24), color.accent, "{mode:?}: no status dot");
        }
    }

    #[test]
    fn the_window_icon_is_drawn_once_per_theme() {
        let light = window_icon(Mode::Light);
        assert!(Arc::ptr_eq(&light, &window_icon(Mode::Light)));
        assert!(!Arc::ptr_eq(&light, &window_icon(Mode::Dark)));
        assert_eq!(light.width, WINDOW_ICON_SIZE);
        assert_eq!(
            light.rgba.len(),
            (WINDOW_ICON_SIZE * WINDOW_ICON_SIZE * 4) as usize
        );
    }

    /// The packaged icon (`assets/todoist-bubble.svg`, docs/design.md, Icons) is drawn by hand from
    /// the mark's geometry: it must follow a change of the geometry or of the colors.
    #[test]
    fn the_packaged_icon_follows_the_mark_and_the_light_theme() {
        let svg = include_str!("../assets/todoist-bubble.svg");
        let hex = |color: Color32| format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b());
        let light = &Mode::Light.tokens().color;
        let dark = &Mode::Dark.tokens().color;
        let side = MARK_BOX / TRAY_MARK_RATIO;
        let offset = (side - MARK_BOX) / 2.0;
        let points: Vec<String> = MARK_CHECK.iter().map(|[x, y]| format!("{x},{y}")).collect();
        let [dot_x, dot_y] = MARK_DOT;
        let expected = [
            format!("viewBox=\"0 0 {side} {side}\""),
            format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"",
                side / 2.0,
                side / 2.0,
                side / 2.0
            ),
            format!("fill=\"{}\"", hex(dark.accent)),
            format!("fill=\"{}\"", hex(light.accent)),
            format!("translate({offset} {offset})"),
            format!("stroke=\"{}\"", hex(light.on_accent)),
            format!("stroke-width=\"{MARK_STROKE}\""),
            format!("points=\"{}\"", points.join(" ")),
            format!("<circle cx=\"{dot_x}\" cy=\"{dot_y}\" r=\"{MARK_DOT_RADIUS}\""),
            format!("fill=\"{}\"", hex(light.on_accent)),
        ];
        for part in expected {
            assert!(svg.contains(&part), "the packaged icon lacks {part}");
        }
    }
}

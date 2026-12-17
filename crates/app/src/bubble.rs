//! The bubble's look (docs/specs.md, section 4.2; docs/design.md, Components): the disc and its
//! mark, the badge and the status dot.

use bubble_core::{Auth, BubbleSize, Snapshot};
use eframe::egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

use crate::theme::{
    self, BADGE_HEIGHT_L, BADGE_HEIGHT_M, BADGE_HEIGHT_S, BADGE_OFFSET, BADGE_PADDING_X,
    BUBBLE_DISC_L, BUBBLE_DISC_M, BUBBLE_DISC_S, BUBBLE_MARK_RATIO, BUBBLE_PRESSED_DARKEN,
    MARK_RING_WIDTH, RADIUS_ROUND, STATUS_DOT_OFFSET, STATUS_DOT_SIZE, TYPE_BADGE, Tokens,
};

/// The badge shows at most this number; above, `99+`.
const BADGE_MAX: u32 = 99;

/// The mark in a 24-unit box: the check's three points, the dot's center and radius, and the
/// stroke width.
pub const MARK_CHECK: [[f32; 2]; 3] = [[6.5, 12.5], [10.0, 16.0], [17.0, 8.5]];
pub const MARK_DOT: [f32; 2] = [18.5, 5.0];
pub const MARK_DOT_RADIUS: f32 = 1.8;
pub const MARK_STROKE: f32 = 2.5;
pub const MARK_BOX: f32 = 24.0;

/// The disc diameter of a bubble size, in points.
pub fn disc_diameter(size: BubbleSize) -> f32 {
    match size {
        BubbleSize::S => BUBBLE_DISC_S,
        BubbleSize::M => BUBBLE_DISC_M,
        BubbleSize::L => BUBBLE_DISC_L,
    }
}

fn badge_height(size: BubbleSize) -> f32 {
    match size {
        BubbleSize::S => BADGE_HEIGHT_S,
        BubbleSize::M => BADGE_HEIGHT_M,
        BubbleSize::L => BADGE_HEIGHT_L,
    }
}

/// The badge text for `count` tasks: none at 0, `99+` above 99.
pub fn badge_text(count: u32) -> Option<String> {
    match count {
        0 => None,
        count if count > BADGE_MAX => Some(format!("{BADGE_MAX}+")),
        count => Some(count.to_string()),
    }
}

/// The status dot at the disc's bottom-right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusMark {
    Offline,
    /// Changes failed: it wins over offline (lot 7b decision).
    Failed,
    /// Todoist refuses the token: it wins over the others, in `danger` (lot 8 decision).
    AuthError,
}

impl StatusMark {
    /// The dot for the engine's state: the authentication error first, then failed changes, then
    /// offline.
    pub fn of(snapshot: &Snapshot) -> Option<Self> {
        if snapshot.auth == Auth::Refused {
            Some(Self::AuthError)
        } else if snapshot.failed > 0 {
            Some(Self::Failed)
        } else if snapshot.offline {
            Some(Self::Offline)
        } else {
            None
        }
    }
}

/// What one bubble frame shows.
#[derive(Clone, Debug, PartialEq)]
pub struct BubbleLook {
    pub size: BubbleSize,
    pub badge: Option<String>,
    pub status: Option<StatusMark>,
    pub hovered: bool,
    pub pressed: bool,
}

/// Paints the bubble with its disc centered on `center`.
pub fn paint(painter: &Painter, center: Pos2, look: &BubbleLook, tokens: &Tokens) {
    let diameter = disc_diameter(look.size);
    let disc = Rect::from_center_size(center, Vec2::splat(diameter));
    let shadows = if look.hovered {
        tokens.shadow.bubble_hover
    } else {
        tokens.shadow.bubble
    };
    for shadow in shadows {
        painter.add(shadow.as_shape(disc, CornerRadius::same(RADIUS_ROUND)));
    }
    let fill = if look.pressed {
        theme::darken(tokens.color.accent, BUBBLE_PRESSED_DARKEN)
    } else {
        tokens.color.accent
    };
    painter.circle_filled(center, diameter / 2.0, fill);
    paint_mark(
        painter,
        center,
        diameter * BUBBLE_MARK_RATIO,
        tokens.color.on_accent,
    );
    if let Some(text) = &look.badge {
        paint_badge(painter, disc, badge_height(look.size), text, tokens);
    }
    if let Some(status) = look.status {
        let color = match status {
            StatusMark::Offline => tokens.color.status_offline,
            StatusMark::Failed => tokens.color.status_failed,
            StatusMark::AuthError => tokens.color.danger,
        };
        paint_status_dot(painter, disc, color, tokens);
    }
}

/// The rounded check with its dot, `size` points wide, centered on `center`.
fn paint_mark(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let scale = size / MARK_BOX;
    let origin = center - Vec2::splat(size / 2.0);
    let point = |[x, y]: [f32; 2]| origin + Vec2::new(x, y) * scale;
    let width = MARK_STROKE * scale;
    let points: Vec<Pos2> = MARK_CHECK.into_iter().map(point).collect();
    painter.line(points.clone(), Stroke::new(width, color));
    // Round caps and joins.
    for joint in points {
        painter.circle_filled(joint, width / 2.0, color);
    }
    painter.circle_filled(point(MARK_DOT), MARK_DOT_RADIUS * scale, color);
}

fn paint_badge(painter: &Painter, disc: Rect, height: f32, text: &str, tokens: &Tokens) {
    let galley =
        painter.layout_no_wrap(text.to_owned(), TYPE_BADGE.font_id(), tokens.color.on_badge);
    let width = (galley.size().x + 2.0 * BADGE_PADDING_X).max(height);
    let badge = Rect::from_min_size(
        Pos2::new(
            disc.right() + BADGE_OFFSET - width,
            disc.top() - BADGE_OFFSET,
        ),
        Vec2::new(width, height),
    );
    let corner = CornerRadius::same(RADIUS_ROUND);
    painter.rect_filled(badge, corner, tokens.color.surface);
    painter.rect_filled(badge.shrink(MARK_RING_WIDTH), corner, tokens.color.badge);
    painter.galley(
        Align2::CENTER_CENTER
            .anchor_size(badge.center(), galley.size())
            .min,
        galley,
        tokens.color.on_badge,
    );
}

fn paint_status_dot(painter: &Painter, disc: Rect, color: Color32, tokens: &Tokens) {
    let radius = STATUS_DOT_SIZE / 2.0;
    let center = Pos2::new(
        disc.right() + STATUS_DOT_OFFSET - radius,
        disc.bottom() + STATUS_DOT_OFFSET - radius,
    );
    painter.circle_filled(center, radius, tokens.color.surface);
    painter.circle_filled(center, radius - MARK_RING_WIDTH, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_hides_at_zero_and_caps_at_99() {
        assert_eq!(badge_text(0), None);
        assert_eq!(badge_text(7).as_deref(), Some("7"));
        assert_eq!(badge_text(99).as_deref(), Some("99"));
        assert_eq!(badge_text(100).as_deref(), Some("99+"));
    }

    #[test]
    fn sizes_follow_the_spec() {
        assert_eq!(disc_diameter(BubbleSize::S), 40.0);
        assert_eq!(disc_diameter(BubbleSize::M), 52.0);
        assert_eq!(disc_diameter(BubbleSize::L), 64.0);
    }

    #[test]
    fn the_authentication_error_wins_then_failed_changes_then_offline() {
        let state = |auth, failed, offline| Snapshot {
            auth,
            syncing: false,
            offline,
            last_synced_at: None,
            last_error: None,
            badge_count: 0,
            queued: 0,
            failed,
        };
        let of = |auth, failed, offline| StatusMark::of(&state(auth, failed, offline));
        assert_eq!(of(Auth::SignedIn, 0, false), None);
        assert_eq!(of(Auth::SignedIn, 0, true), Some(StatusMark::Offline));
        assert_eq!(of(Auth::SignedIn, 2, true), Some(StatusMark::Failed));
        assert_eq!(of(Auth::SignedIn, 1, false), Some(StatusMark::Failed));
        assert_eq!(of(Auth::Refused, 1, true), Some(StatusMark::AuthError));
    }
}

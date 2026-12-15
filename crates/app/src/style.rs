//! The few design tokens the spike and the dialog window need, light theme only, copied from
//! docs/design.md until the theme of lot 4b.

use eframe::egui::{Color32, Shadow};

pub const ACCENT: Color32 = Color32::from_rgb(0x2B, 0x29, 0x26);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const SURFACE: Color32 = Color32::from_rgb(0xFD, 0xFC, 0xFB);
pub const HAIRLINE: Color32 = Color32::from_rgb(0xE9, 0xE6, 0xE2);
pub const TEXT: Color32 = Color32::from_rgb(0x1F, 0x1D, 0x1B);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x6E, 0x69, 0x63);

pub const RADIUS_WINDOW: u8 = 10;

/// `shadow_bubble`: `0 1 2 rgba(31,29,27,.20)` + `0 6 16 rgba(31,29,27,.25)`.
pub const SHADOW_BUBBLE: [Shadow; 2] = [shadow(1, 2, 0.20), shadow(6, 16, 0.25)];

/// `shadow_window`: `0 1 2 rgba(31,29,27,.10)` + `0 10 28 rgba(31,29,27,.20)`.
pub const SHADOW_WINDOW: [Shadow; 2] = [shadow(1, 2, 0.10), shadow(10, 28, 0.20)];

/// Bubble size M, in points.
pub const BUBBLE_DISC: f32 = 52.0;
/// Transparent margin around the disc, wide enough for `shadow_bubble`.
pub const BUBBLE_MARGIN: f32 = 24.0;

pub const PANEL_SIZE: [f32; 2] = [380.0, 560.0];
/// Transparent margin around the panel, wide enough for `shadow_window`.
pub const PANEL_MARGIN: f32 = 40.0;
/// Space between the disc and the panel.
pub const PANEL_GAP: f32 = 8.0;

const fn shadow(offset_y: i8, blur: u8, alpha: f32) -> Shadow {
    Shadow {
        offset: [0, offset_y],
        blur,
        spread: 0,
        color: Color32::from_rgba_unmultiplied_const(31, 29, 27, (alpha * 255.0) as u8),
    }
}

/// Width of the dialog window's visible frame, in points.
pub const DIALOG_WIDTH: f32 = 420.0;
/// `space_10`: the first-run window padding.
pub const DIALOG_PADDING: f32 = 24.0;
/// Transparent margin around the dialog window, wide enough for `shadow_window`.
pub const DIALOG_MARGIN: f32 = PANEL_MARGIN;

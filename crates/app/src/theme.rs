//! The design tokens of docs/design.md, light and dark, and the egui style built from them.
//!
//! Every token of docs/design.md exists here under the same name. Colors and shadows have a light
//! and a dark value, in `LIGHT` and `DARK`; type, spacing, radius and the fixed sizes are the same
//! in both. Components use these tokens only, never a raw color, size, radius or shadow.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, RichText, Shadow, Stroke, TextStyle, Visuals,
    style::{Selection, TextCursorStyle, WidgetVisuals, Widgets},
};

use crate::fonts;

/// Light or dark, as resolved from the settings and the OS (docs/specs.md, section 4.13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

impl Mode {
    pub fn tokens(self) -> &'static Tokens {
        match self {
            Self::Light => &LIGHT,
            Self::Dark => &DARK,
        }
    }

    fn egui(self) -> egui::Theme {
        match self {
            Self::Light => egui::Theme::Light,
            Self::Dark => egui::Theme::Dark,
        }
    }
}

/// The tokens that have a light and a dark value.
pub struct Tokens {
    pub mode: Mode,
    pub color: Palette,
    pub shadow: Shadows,
    /// Fill of the p1 to p3 checkboxes: the priority color at this opacity.
    pub checkbox_fill_opacity: f32,
}

impl Tokens {
    /// The tokens of the theme `ui` is drawn in.
    pub fn of(ui: &egui::Ui) -> &'static Self {
        if ui.visuals().dark_mode {
            &DARK
        } else {
            &LIGHT
        }
    }
}

/// The palette of docs/design.md.
pub struct Palette {
    pub surface: Color32,
    pub surface_sunken: Color32,
    pub surface_raised: Color32,
    pub hairline: Color32,
    pub border_control: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub priority_1: Color32,
    pub priority_2: Color32,
    pub priority_3: Color32,
    pub priority_4: Color32,
    pub date_overdue: Color32,
    pub date_today: Color32,
    pub date_tomorrow: Color32,
    pub date_week: Color32,
    pub badge: Color32,
    pub on_badge: Color32,
    pub status_offline: Color32,
    pub status_failed: Color32,
    pub danger: Color32,
}

/// Elevation: each level is a tight and a diffuse shadow, painted in that order.
pub struct Shadows {
    pub window: [Shadow; 2],
    pub overlay: [Shadow; 2],
    pub bubble: [Shadow; 2],
    /// The bubble under the mouse pointer.
    pub bubble_hover: [Shadow; 2],
    pub menu: [Shadow; 2],
}

pub const LIGHT: Tokens = Tokens {
    mode: Mode::Light,
    color: Palette {
        surface: hex(0xFDFCFB),
        surface_sunken: hex(0xF5F3F0),
        surface_raised: hex(0xFDFCFB),
        hairline: hex(0xE9E6E2),
        border_control: hex(0xDCD8D3),
        text: hex(0x1F1D1B),
        text_muted: hex(0x6E6963),
        accent: hex(0x2B2926),
        on_accent: hex(0xFFFFFF),
        priority_1: hex(0xCF3F37),
        priority_2: hex(0xC46A0A),
        priority_3: hex(0x2F6FD6),
        priority_4: hex(0x8A847D),
        date_overdue: hex(0xBF3830),
        date_today: hex(0x187A42),
        date_tomorrow: hex(0xA65808),
        date_week: hex(0x7A4FC9),
        badge: hex(0xCF3F37),
        on_badge: hex(0xFFFFFF),
        status_offline: hex(0x8A847D),
        status_failed: hex(0xC46A0A),
        danger: hex(0xBF3830),
    },
    shadow: Shadows {
        window: [
            shadow(1, 2, TINT_LIGHT, 0.10),
            shadow(10, 28, TINT_LIGHT, 0.20),
        ],
        overlay: [
            shadow(1, 2, TINT_LIGHT, 0.10),
            shadow(16, 40, TINT_LIGHT, 0.24),
        ],
        bubble: [
            shadow(1, 2, TINT_LIGHT, 0.20),
            shadow(6, 16, TINT_LIGHT, 0.25),
        ],
        bubble_hover: [
            shadow(1, 2, TINT_LIGHT, 0.24),
            shadow(8, 20, TINT_LIGHT, 0.32),
        ],
        menu: [
            shadow(1, 2, TINT_LIGHT, 0.10),
            shadow(8, 20, TINT_LIGHT, 0.18),
        ],
    },
    checkbox_fill_opacity: 0.12,
};

pub const DARK: Tokens = Tokens {
    mode: Mode::Dark,
    color: Palette {
        surface: hex(0x1E1C1A),
        surface_sunken: hex(0x171614),
        surface_raised: hex(0x262421),
        hairline: hex(0x34312D),
        border_control: hex(0x4A4642),
        text: hex(0xEEEBE7),
        text_muted: hex(0xA39D96),
        accent: hex(0xE6E2DD),
        on_accent: hex(0x1F1D1B),
        priority_1: hex(0xE8675F),
        priority_2: hex(0xF09A3E),
        priority_3: hex(0x6F9BEA),
        priority_4: hex(0x7D7770),
        date_overdue: hex(0xE8675F),
        date_today: hex(0x4CC07F),
        date_tomorrow: hex(0xE8A04A),
        date_week: hex(0xA78BEA),
        badge: hex(0xCF3F37),
        on_badge: hex(0xFFFFFF),
        status_offline: hex(0x8A847D),
        status_failed: hex(0xC46A0A),
        danger: hex(0xE8675F),
    },
    shadow: Shadows {
        window: [
            shadow(1, 2, TINT_DARK, 0.40),
            shadow(10, 28, TINT_DARK, 0.50),
        ],
        overlay: [
            shadow(1, 2, TINT_DARK, 0.40),
            shadow(16, 40, TINT_DARK, 0.55),
        ],
        bubble: [
            shadow(1, 2, TINT_DARK, 0.45),
            shadow(6, 16, TINT_DARK, 0.45),
        ],
        bubble_hover: [
            shadow(1, 2, TINT_DARK, 0.50),
            shadow(8, 20, TINT_DARK, 0.55),
        ],
        menu: [
            shadow(1, 2, TINT_DARK, 0.40),
            shadow(8, 20, TINT_DARK, 0.50),
        ],
    },
    checkbox_fill_opacity: 0.14,
};

/// Shadows are tinted with the text color in light mode and black in dark mode.
const TINT_LIGHT: [u8; 3] = [31, 29, 27];
const TINT_DARK: [u8; 3] = [0, 0, 0];

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

const fn shadow(offset_y: i8, blur: u8, tint: [u8; 3], alpha: f32) -> Shadow {
    Shadow {
        offset: [0, offset_y],
        blur,
        spread: 0,
        color: Color32::from_rgba_unmultiplied_const(
            tint[0],
            tint[1],
            tint[2],
            (alpha * 255.0 + 0.5) as u8,
        ),
    }
}

// Typography.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Semibold,
}

/// A text style: size and line height in points, and weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeToken {
    pub size: f32,
    pub line_height: f32,
    pub weight: Weight,
}

impl TypeToken {
    pub fn font_id(self) -> FontId {
        let family = match self.weight {
            Weight::Regular => FontFamily::Proportional,
            Weight::Semibold => FontFamily::Name(fonts::SEMIBOLD.into()),
        };
        FontId::new(self.size, family)
    }

    pub fn rich(self, text: impl Into<String>, color: Color32) -> RichText {
        RichText::new(text)
            .font(self.font_id())
            .line_height(Some(self.line_height))
            .color(color)
    }
}

pub const TYPE_WINDOW_TITLE: TypeToken = type_token(16.0, 22.0, Weight::Semibold);
pub const TYPE_QUICK_ADD: TypeToken = type_token(15.0, 22.0, Weight::Regular);
pub const TYPE_TASK: TypeToken = type_token(14.0, 20.0, Weight::Regular);
pub const TYPE_CONTROL: TypeToken = type_token(13.0, 18.0, Weight::Regular);
pub const TYPE_SECTION: TypeToken = type_token(13.0, 18.0, Weight::Semibold);
pub const TYPE_META: TypeToken = type_token(12.0, 16.0, Weight::Regular);
/// The failed changes entry in the footer.
pub const TYPE_META_STRONG: TypeToken = type_token(12.0, 16.0, Weight::Semibold);
/// docs/design.md asks for tabular figures, which egui cannot select: the UI fonts' default
/// figures are used.
pub const TYPE_BADGE: TypeToken = type_token(11.0, 14.0, Weight::Semibold);

const fn type_token(size: f32, line_height: f32, weight: Weight) -> TypeToken {
    TypeToken {
        size,
        line_height,
        weight,
    }
}

// Spacing and fixed sizes, in points.

pub const SPACE_1: f32 = 2.0;
pub const SPACE_2: f32 = 4.0;
pub const SPACE_3: f32 = 6.0;
pub const SPACE_4: f32 = 8.0;
pub const SPACE_5: f32 = 10.0;
pub const SPACE_6: f32 = 12.0;
pub const SPACE_7: f32 = 14.0;
pub const SPACE_8: f32 = 16.0;
pub const SPACE_9: f32 = 20.0;
pub const SPACE_10: f32 = 24.0;

pub const QUICK_ADD_HEIGHT: f32 = 40.0;
pub const QUICK_ADD_HEIGHT_OVERLAY: f32 = 48.0;
pub const TAB_BAR_HEIGHT: f32 = 40.0;
pub const FOOTER_HEIGHT: f32 = 36.0;
/// The failed changes entry in the footer.
pub const FOOTER_BUTTON_HEIGHT: f32 = 26.0;
pub const SETTINGS_ROW_HEIGHT: f32 = 40.0;
pub const BUTTON_HEIGHT: f32 = 32.0;
/// Inline editor and lists.
pub const BUTTON_HEIGHT_COMPACT: f32 = 28.0;
pub const BUTTON_PADDING_X: f32 = SPACE_6;
/// Text fields, closed dropdowns and the inline editor fields.
pub const FIELD_HEIGHT: f32 = 34.0;
pub const FIELD_PADDING_X: f32 = SPACE_5;
pub const CHECKBOX_SIZE: f32 = 18.0;
pub const SWITCH_WIDTH: f32 = 36.0;
pub const SWITCH_HEIGHT: f32 = 20.0;
pub const SWITCH_KNOB: f32 = 16.0;
pub const SEGMENTED_HEIGHT: f32 = 28.0;
/// Space between a segmented control's border and its items.
pub const SEGMENTED_INSET: f32 = 2.0;
pub const MENU_ITEM_HEIGHT: f32 = 28.0;
/// Space between a menu's border and its items.
pub const MENU_INSET: f32 = SPACE_2;
pub const CLOSE_BUTTON_SIZE: f32 = 24.0;

pub const ICON_SIZE: f32 = 16.0;
pub const ICON_SIZE_META: f32 = 13.0;
/// Label, parent and project icons of the meta line.
pub const ICON_SIZE_META_SMALL: f32 = 12.0;
pub const ICON_SIZE_FOOTER: f32 = 14.0;

pub const BORDER_WIDTH: f32 = 1.0;
pub const FOCUS_RING_WIDTH: f32 = 2.0;

// Interaction states.

/// A hovered primary button: its fill mixed this much toward `surface`.
pub const HOVER_MIX: f32 = 0.12;
/// A pressed primary button: its fill mixed this much toward `surface`.
pub const PRESSED_MIX: f32 = 0.20;
/// A disabled control is drawn at this opacity.
pub const DISABLED_OPACITY: f32 = 0.40;
/// The pressed bubble: its disc darkened this much.
pub const BUBBLE_PRESSED_DARKEN: f32 = 0.04;

// Radius.

/// Full: epaint clamps a radius to half the shape's shorter side.
pub const RADIUS_ROUND: u8 = u8::MAX;
pub const RADIUS_WINDOW: u8 = 10;
pub const RADIUS_MENU: u8 = 8;
pub const RADIUS_CONTROL: u8 = 6;
pub const RADIUS_INNER: u8 = 4;

// Window geometry: not tokens, but sizes the windows are built from.

/// Bubble disc diameters for the sizes S, M and L.
pub const BUBBLE_DISC_S: f32 = 40.0;
pub const BUBBLE_DISC_M: f32 = 52.0;
pub const BUBBLE_DISC_L: f32 = 64.0;
/// Transparent margin around the bubble disc, wide enough for `shadow.bubble_hover`.
pub const BUBBLE_MARGIN: f32 = 24.0;
/// The application mark is this fraction of the disc diameter.
pub const BUBBLE_MARK_RATIO: f32 = 0.5;
/// Badge heights for the sizes S, M and L, ring included.
pub const BADGE_HEIGHT_S: f32 = 20.0;
pub const BADGE_HEIGHT_M: f32 = 22.0;
pub const BADGE_HEIGHT_L: f32 = 24.0;
pub const BADGE_PADDING_X: f32 = SPACE_3;
/// How far the badge and the status dot stick out of the disc's bounding square.
pub const BADGE_OFFSET: f32 = 3.0;
pub const STATUS_DOT_OFFSET: f32 = 1.0;
pub const STATUS_DOT_SIZE: f32 = 14.0;
/// The `surface` ring around the badge and the status dot.
pub const MARK_RING_WIDTH: f32 = 2.0;
/// Default panel size (docs/specs.md, section 4.3).
pub const PANEL_SIZE: [f32; 2] = [380.0, 560.0];
pub const PANEL_MIN_SIZE: [f32; 2] = [320.0, 400.0];
/// Width of the band along the panel's edges that resizes it.
pub const RESIZE_BAND: f32 = 5.0;
/// The active tab's underline.
pub const TAB_UNDERLINE: f32 = 2.0;
pub const CHECKBOX_RING_WIDTH: f32 = 1.5;
/// The dashes of a pending task's ring, along the ring.
pub const CHECKBOX_DASH: f32 = 3.0;
pub const CHECKBOX_DASH_GAP: f32 = 2.0;
/// The check drawn in a checkbox: its width, and its stroke when the task is being completed;
/// the hover preview uses `CHECKBOX_RING_WIDTH`.
pub const CHECK_MARK_SIZE: f32 = 10.0;
pub const CHECK_MARK_WIDTH: f32 = 2.0;
/// The border of the selected priority button in the editor.
pub const SELECTED_BORDER_WIDTH: f32 = 1.5;
/// The checkbox of a label in the editor's labels list, and its check.
pub const MENU_CHECKBOX_SIZE: f32 = 14.0;
pub const MENU_CHECK_MARK_SIZE: f32 = 8.0;
/// A list of the editor taller than this scrolls.
pub const MENU_MAX_HEIGHT: f32 = 240.0;
/// The description field grows with its text from the first to the second number of lines,
/// then scrolls.
pub const DESCRIPTION_MIN_LINES: usize = 2;
pub const DESCRIPTION_MAX_LINES: usize = 6;
/// The calendar button at the due date field's right end.
pub const FIELD_BUTTON_SIZE: [f32; 2] = [28.0, 26.0];
/// A day of the date picker's grid; its height is `MENU_ITEM_HEIGHT`.
pub const PICKER_CELL_WIDTH: f32 = 32.0;
/// The weekday row of the date picker.
pub const PICKER_WEEKDAY_HEIGHT: f32 = 20.0;
/// Vertical padding of the empty Today tab.
pub const EMPTY_STATE_PADDING_Y: f32 = 40.0;
/// Transparent margin around the panel and the dialog windows, wide enough for `shadow.window`.
pub const WINDOW_MARGIN: f32 = 40.0;
/// Space between the bubble disc and the panel, and between the work area's edges and a panel
/// opened at the tray corner.
pub const PANEL_GAP: f32 = SPACE_4;
/// Default hotkey overlay size (docs/specs.md, section 4.4).
pub const OVERLAY_SIZE: [f32; 2] = [560.0, 480.0];
pub const OVERLAY_MIN_SIZE: [f32; 2] = [480.0, 320.0];
/// Transparent margin around the hotkey overlay, wide enough for `shadow.overlay`.
pub const OVERLAY_MARGIN: f32 = 56.0;
/// Transparent margin around the bubble menu, wide enough for `shadow.menu`.
pub const MENU_MARGIN: f32 = 28.0;
/// The bubble menu's separator: a hairline with this space above and below.
pub const MENU_SEPARATOR_GAP: f32 = SPACE_2;
/// The tray icon at its design size: the disc fills it, the status dot sits in its bottom-right
/// corner with a transparent ring cut out of the disc. The sizes below are at this size, and
/// scale with the icon.
pub const TRAY_ICON_SIZE: f32 = 16.0;
pub const TRAY_STATUS_DOT_SIZE: f32 = 7.0;
pub const TRAY_STATUS_RING_WIDTH: f32 = 1.0;
/// The application mark is this fraction of the tray icon's disc.
pub const TRAY_MARK_RATIO: f32 = BUBBLE_MARK_RATIO;
/// The window icon given to the viewport builders, in pixels: X11 window managers scale it; on
/// Windows both icon sizes are drawn again at each window's DPI.
pub const WINDOW_ICON_SIZE: u32 = 64;
/// Width of the first-run and error windows' visible frame (docs/specs.md, section 4.11).
pub const DIALOG_WIDTH: f32 = 420.0;
pub const DIALOG_PADDING: f32 = SPACE_10;
/// Width of the settings window's visible frame, and the space inside it (docs/specs.md, section 4.9).
pub const SETTINGS_WIDTH: f32 = 480.0;
pub const SETTINGS_PADDING: f32 = SPACE_9;
/// The settings window's hotkey recorder field and log level dropdown.
pub const HOTKEY_FIELD_WIDTH: f32 = 180.0;
pub const LOG_LEVEL_WIDTH: f32 = 120.0;

// Motion (docs/design.md, Motion), in seconds.

pub const MOTION_OPEN: f32 = 0.120;
pub const MOTION_CLOSE: f32 = 0.080;
/// The panel opens from this scale to 1.
pub const MOTION_OPEN_SCALE: f32 = 0.98;
/// A completed task stays struck through this long, even without animations: it is feedback.
pub const MOTION_COMPLETED: f32 = 1.5;
/// Then its row collapses.
pub const MOTION_COLLAPSE: f32 = 0.120;

/// Mixes `from` toward `to` by `amount`, channel by channel in sRGB, alpha kept from `from`.
pub fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let channel =
        |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        from.a(),
    )
}

/// Darkens `color` toward black by `amount`.
pub fn darken(color: Color32, amount: f32) -> Color32 {
    mix(color, Color32::BLACK, amount)
}

/// Sets the light and dark styles from the tokens and picks `mode`.
pub fn apply(ctx: &egui::Context, mode: Mode) {
    for tokens in [&LIGHT, &DARK] {
        ctx.style_mut_of(tokens.mode.egui(), |style| configure(style, tokens));
    }
    set_mode(ctx, mode);
}

/// Switches every window to `mode`, their icons included.
pub fn set_mode(ctx: &egui::Context, mode: Mode) {
    ctx.set_theme(mode.egui());
    crate::platform::set_icon_mode(mode);
}

/// The mode the windows are drawn in.
pub fn current_mode(ctx: &egui::Context) -> Mode {
    match ctx.theme() {
        egui::Theme::Light => Mode::Light,
        egui::Theme::Dark => Mode::Dark,
    }
}

/// egui's own widgets, scroll bars, selections and tooltips in the tokens.
fn configure(style: &mut egui::Style, tokens: &Tokens) {
    style.visuals = visuals(tokens);
    style.text_styles = [
        (TextStyle::Heading, TYPE_WINDOW_TITLE.font_id()),
        (TextStyle::Body, TYPE_CONTROL.font_id()),
        (TextStyle::Button, TYPE_SECTION.font_id()),
        (TextStyle::Small, TYPE_META.font_id()),
        (TextStyle::Monospace, FontId::monospace(TYPE_META.size)),
    ]
    .into();
    style.interaction.selectable_labels = false;
}

fn visuals(tokens: &Tokens) -> Visuals {
    let color = &tokens.color;
    let mut visuals = match tokens.mode {
        Mode::Light => Visuals::light(),
        Mode::Dark => Visuals::dark(),
    };
    let corner = CornerRadius::same(RADIUS_CONTROL);
    let state = |fill: Color32, stroke: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(BORDER_WIDTH, stroke),
        corner_radius: corner,
        fg_stroke: Stroke::new(1.0, color.text),
        expansion: 0.0,
    };
    visuals.widgets = Widgets {
        noninteractive: WidgetVisuals {
            bg_fill: color.surface,
            weak_bg_fill: color.surface,
            ..state(color.surface, color.hairline)
        },
        inactive: state(color.surface_sunken, color.border_control),
        hovered: state(color.hairline, color.border_control),
        active: state(color.border_control, color.border_control),
        open: state(color.surface_sunken, color.border_control),
    };
    visuals.override_text_color = None;
    visuals.weak_text_color = Some(color.text_muted);
    visuals.selection = Selection {
        bg_fill: color.accent.gamma_multiply(0.25),
        stroke: Stroke::new(FOCUS_RING_WIDTH, color.accent),
    };
    visuals.hyperlink_color = color.text;
    visuals.faint_bg_color = color.surface_sunken;
    visuals.extreme_bg_color = color.surface_sunken;
    visuals.text_edit_bg_color = Some(color.surface_sunken);
    visuals.warn_fg_color = color.status_failed;
    visuals.error_fg_color = color.danger;
    visuals.window_corner_radius = CornerRadius::same(RADIUS_WINDOW);
    visuals.window_shadow = tokens.shadow.window[1];
    visuals.window_fill = color.surface_raised;
    visuals.window_stroke = Stroke::new(BORDER_WIDTH, color.hairline);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_MENU);
    visuals.panel_fill = color.surface;
    visuals.popup_shadow = tokens.shadow.menu[1];
    visuals.text_cursor = TextCursorStyle {
        stroke: Stroke::new(FOCUS_RING_WIDTH, color.text),
        ..visuals.text_cursor
    };
    visuals.disabled_alpha = DISABLED_OPACITY;
    visuals
}

/// The theme the app starts in: the settings' choice, or the OS setting for `system`. When the OS
/// gives no answer, dark (owner decision of 2026-12-16).
pub fn resolve(setting: bubble_core::Theme, os: impl FnOnce() -> Option<Mode>) -> Mode {
    match setting {
        bubble_core::Theme::Light => Mode::Light,
        bubble_core::Theme::Dark => Mode::Dark,
        bubble_core::Theme::System => os().unwrap_or(Mode::Dark),
    }
}

/// The OS light or dark setting: Windows' "apps" mode, or the XDG desktop portal's color scheme on
/// Linux. `None` when the OS gives no answer.
pub fn detect_os_mode() -> Option<Mode> {
    match dark_light::detect() {
        Ok(dark_light::Mode::Light) => Some(Mode::Light),
        Ok(dark_light::Mode::Dark) => Some(Mode::Dark),
        Ok(dark_light::Mode::Unspecified) => {
            tracing::info!("the OS has no light or dark preference");
            None
        }
        Err(err) => {
            tracing::warn!("the OS light or dark setting cannot be read: {err}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f64 {
        let channel = |value: u8| {
            let c = f64::from(value) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// The contrast ratios docs/design.md gives, within rounding.
    #[test]
    fn contrasts_match_the_design() {
        let cases: [(&str, Color32, Color32, f64); 16] = [
            ("text, light", LIGHT.color.text, LIGHT.color.surface, 16.4),
            ("text, dark", DARK.color.text, DARK.color.surface, 14.3),
            (
                "text_muted, light",
                LIGHT.color.text_muted,
                LIGHT.color.surface,
                5.3,
            ),
            (
                "text_muted, dark",
                DARK.color.text_muted,
                DARK.color.surface,
                6.3,
            ),
            (
                "on_accent, light",
                LIGHT.color.on_accent,
                LIGHT.color.accent,
                14.5,
            ),
            (
                "on_accent, dark",
                DARK.color.on_accent,
                DARK.color.accent,
                13.0,
            ),
            (
                "priority_4, light",
                LIGHT.color.priority_4,
                LIGHT.color.surface,
                3.6,
            ),
            (
                "priority_4, dark",
                DARK.color.priority_4,
                DARK.color.surface,
                3.8,
            ),
            (
                "date_overdue, light",
                LIGHT.color.date_overdue,
                LIGHT.color.surface,
                5.35,
            ),
            (
                "date_today, light",
                LIGHT.color.date_today,
                LIGHT.color.surface,
                5.25,
            ),
            (
                "date_today, dark",
                DARK.color.date_today,
                DARK.color.surface,
                7.4,
            ),
            (
                "date_tomorrow, light",
                LIGHT.color.date_tomorrow,
                LIGHT.color.surface,
                5.09,
            ),
            (
                "date_tomorrow, dark",
                DARK.color.date_tomorrow,
                DARK.color.surface,
                7.7,
            ),
            (
                "date_week, light",
                LIGHT.color.date_week,
                LIGHT.color.surface,
                5.4,
            ),
            (
                "date_week, dark",
                DARK.color.date_week,
                DARK.color.surface,
                6.1,
            ),
            ("on_badge", LIGHT.color.on_badge, LIGHT.color.badge, 4.75),
        ];
        for (name, foreground, background, expected) in cases {
            let ratio = contrast(foreground, background);
            assert!(
                (ratio - expected).abs() < 0.05,
                "{name}: {ratio:.2}, design.md says {expected}"
            );
        }
    }

    /// Text drawn on a field, a hovered button or an error line stays readable.
    #[test]
    fn control_text_is_readable() {
        for tokens in [&LIGHT, &DARK] {
            let color = &tokens.color;
            let hover = mix(color.accent, color.surface, HOVER_MIX);
            let pressed = mix(color.accent, color.surface, PRESSED_MIX);
            let cases = [
                (color.text_muted, color.surface_sunken),
                (color.text, color.hairline),
                (color.text, color.border_control),
                (color.on_accent, hover),
                (color.on_accent, pressed),
                (color.danger, color.surface),
            ];
            for (foreground, background) in cases {
                let ratio = contrast(foreground, background);
                assert!(ratio >= 4.5, "{:?}: {ratio:.2}", tokens.mode);
            }
        }
    }

    #[test]
    fn hover_mix_moves_the_accent_toward_the_surface() {
        assert_eq!(
            mix(LIGHT.color.accent, LIGHT.color.surface, HOVER_MIX),
            hex(0x444240)
        );
        assert_eq!(
            mix(DARK.color.accent, DARK.color.surface, HOVER_MIX),
            hex(0xCECAC6)
        );
        assert_eq!(
            mix(LIGHT.color.accent, LIGHT.color.surface, 0.0),
            LIGHT.color.accent
        );
        assert_eq!(
            mix(LIGHT.color.accent, LIGHT.color.surface, 1.0),
            LIGHT.color.surface
        );
    }

    #[test]
    fn shadow_alphas_follow_the_design() {
        assert_eq!(LIGHT.shadow.window[1].color.a(), 51);
        assert_eq!(DARK.shadow.overlay[1].color.a(), 140);
        assert_eq!(LIGHT.shadow.bubble[0].offset, [0, 1]);
        assert_eq!(LIGHT.shadow.menu[1].blur, 20);
    }

    #[test]
    fn the_theme_follows_the_settings_then_the_os() {
        use bubble_core::Theme;
        assert_eq!(resolve(Theme::Light, || Some(Mode::Dark)), Mode::Light);
        assert_eq!(resolve(Theme::Dark, || Some(Mode::Light)), Mode::Dark);
        assert_eq!(resolve(Theme::System, || Some(Mode::Light)), Mode::Light);
        assert_eq!(resolve(Theme::System, || None), Mode::Dark);
    }
}

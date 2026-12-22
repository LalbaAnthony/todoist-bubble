//! The shared widgets of docs/design.md, Components: buttons, text buttons, field, hotkey recorder,
//! switch, segmented control, dropdown, window close button, link, credit line and the text styles
//! of the windows. They draw with the
//! tokens of `theme` only, in the theme of the `Ui` they are added to.
//!
//! Each control has a `paint_*` function that takes its state explicitly, so that the gallery can
//! show every state side by side.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Align2, AsIdSalt, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame,
    Galley, IdSalt, Label, Layout, Margin, OpenUrl, Painter, Popup, Pos2, Rect, Response, RichText,
    Role, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2, Widget, WidgetInfo,
    epaint::RectShape,
};

/// The application's author, named in the credit line.
pub const AUTHOR_NAME: &str = "Anthony Lalba";
/// Where the author's name in the credit line leads.
pub const AUTHOR_URL: &str = "https://anthonylalba.com/";

use crate::fonts;
use crate::theme::{
    self, BORDER_WIDTH, BUTTON_HEIGHT, BUTTON_HEIGHT_COMPACT, BUTTON_PADDING_X, FIELD_HEIGHT,
    FIELD_PADDING_X, FOCUS_RING_WIDTH, HOVER_MIX, ICON_SIZE, MENU_INSET, MENU_ITEM_HEIGHT,
    PRESSED_MIX, RADIUS_CONTROL, RADIUS_INNER, RADIUS_MENU, RADIUS_ROUND, SEGMENTED_HEIGHT,
    SEGMENTED_INSET, SPACE_6, SWITCH_HEIGHT, SWITCH_KNOB, SWITCH_WIDTH, TYPE_CONTROL, TYPE_META,
    TYPE_SECTION, TYPE_WINDOW_TITLE, Tokens,
};

/// The Phosphor icons of docs/design.md, Icons.
pub mod icon {
    pub use egui_phosphor::regular::{
        ARROW_ELBOW_DOWN_RIGHT, ARROWS_CLOCKWISE, CALENDAR_BLANK, CARET_DOWN, CARET_LEFT,
        CARET_RIGHT, CARET_UP, CHECK, CLOCK, CLOUD_CHECK, CLOUD_SLASH, FLAG, HASH, PLUS, REPEAT,
        SLIDERS_HORIZONTAL, TAG, WARNING, X,
    };
}

/// How a control is drawn. Disabled is not a state here: a disabled `Ui` fades everything drawn
/// in it to `theme::DISABLED_OPACITY`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub hovered: bool,
    pub pressed: bool,
    /// Keyboard focus: egui gives buttons the focus through the keyboard only.
    pub focused: bool,
}

impl State {
    pub const REST: Self = Self {
        hovered: false,
        pressed: false,
        focused: false,
    };
    pub const HOVERED: Self = Self {
        hovered: true,
        ..Self::REST
    };
    pub const PRESSED: Self = Self {
        hovered: true,
        pressed: true,
        focused: false,
    };
    pub const FOCUSED: Self = Self {
        focused: true,
        ..Self::REST
    };

    pub fn of(response: &Response) -> Self {
        let enabled = response.enabled();
        Self {
            hovered: enabled && response.hovered(),
            pressed: enabled && response.is_pointer_button_down_on(),
            focused: response.has_focus(),
        }
    }
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(fonts::ICONS.into()))
}

pub fn paint_icon(painter: &Painter, center: Pos2, icon: &str, size: f32, color: Color32) {
    painter.text(center, Align2::CENTER_CENTER, icon, icon_font(size), color);
}

/// An icon in Phosphor's fill weight, such as the flag of a p1 to p3 priority.
pub fn paint_icon_fill(painter: &Painter, center: Pos2, icon: &str, size: f32, color: Color32) {
    let font = FontId::new(size, FontFamily::Name(fonts::ICONS_FILL.into()));
    painter.text(center, Align2::CENTER_CENTER, icon, font, color);
}

/// The 2 px `accent` ring of a control with the keyboard focus, outside `rect`.
pub fn paint_focus_ring(painter: &Painter, rect: Rect, radius: u8, tokens: &Tokens) {
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(FOCUS_RING_WIDTH, tokens.color.accent),
        StrokeKind::Outside,
    );
}

fn layout(ui: &Ui, text: impl Into<String>, font: FontId, color: Color32) -> Arc<Galley> {
    ui.painter().layout_no_wrap(text.into(), font, color)
}

fn paint_centered(painter: &Painter, rect: Rect, galley: Arc<Galley>, color: Color32) {
    let pos = rect.center() - galley.size() / 2.0;
    painter.galley(pos, galley, color);
}

// Buttons.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// `accent` fill: one per window at most.
    Primary,
    /// `surface_sunken` fill with a `border_control` border.
    Secondary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    /// 32 px.
    Regular,
    /// 28 px, for the inline editor and lists.
    Compact,
}

impl ButtonSize {
    fn height(self) -> f32 {
        match self {
            Self::Regular => BUTTON_HEIGHT,
            Self::Compact => BUTTON_HEIGHT_COMPACT,
        }
    }
}

#[derive(Clone)]
pub struct Button {
    label: String,
    kind: ButtonKind,
    size: ButtonSize,
    /// A secondary button on a `surface_sunken` area, such as the editor: `surface` fill.
    on_sunken: bool,
}

impl Button {
    pub fn primary(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            kind: ButtonKind::Primary,
            size: ButtonSize::Regular,
            on_sunken: false,
        }
    }

    pub fn secondary(label: impl Into<String>) -> Self {
        Self {
            kind: ButtonKind::Secondary,
            ..Self::primary(label)
        }
    }

    pub fn compact(mut self) -> Self {
        self.size = ButtonSize::Compact;
        self
    }

    /// On a `surface_sunken` area, a secondary button rests on `surface`.
    pub fn on_sunken(mut self) -> Self {
        self.on_sunken = true;
        self
    }

    fn text_color(&self, tokens: &Tokens) -> Color32 {
        match self.kind {
            ButtonKind::Primary => tokens.color.on_accent,
            ButtonKind::Secondary => tokens.color.text,
        }
    }

    /// The size the button takes in `ui`.
    pub fn desired_size(&self, ui: &Ui) -> Vec2 {
        let galley = layout(
            ui,
            self.label.clone(),
            TYPE_SECTION.font_id(),
            Color32::PLACEHOLDER,
        );
        Vec2::new(galley.size().x + 2.0 * BUTTON_PADDING_X, self.size.height())
    }

    /// Draws the button in `rect`, in `state`.
    pub fn paint(&self, ui: &Ui, rect: Rect, state: State) {
        let tokens = Tokens::of(ui);
        let color = &tokens.color;
        let (fill, stroke) = match self.kind {
            ButtonKind::Primary => {
                let mix = if state.pressed {
                    PRESSED_MIX
                } else if state.hovered {
                    HOVER_MIX
                } else {
                    0.0
                };
                (theme::mix(color.accent, color.surface, mix), Stroke::NONE)
            }
            ButtonKind::Secondary => {
                let fill = if state.pressed {
                    color.border_control
                } else if state.hovered {
                    color.hairline
                } else if self.on_sunken {
                    color.surface
                } else {
                    color.surface_sunken
                };
                (fill, Stroke::new(BORDER_WIDTH, color.border_control))
            }
        };
        let painter = ui.painter();
        let corner = CornerRadius::same(RADIUS_CONTROL);
        painter.rect(rect, corner, fill, stroke, StrokeKind::Inside);
        let text_color = self.text_color(tokens);
        let galley = layout(ui, self.label.clone(), TYPE_SECTION.font_id(), text_color);
        paint_centered(painter, rect, galley, text_color);
        if state.focused {
            paint_focus_ring(painter, rect, RADIUS_CONTROL, tokens);
        }
    }
}

impl Widget for Button {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.desired_size(ui);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &self.label));
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, State::of(&response));
        }
        response
    }
}

// Field.

/// A one-line text field: `surface_sunken`, a `border_control` border that becomes a 2 px
/// `accent` ring while it has the focus, and an optional text button at its right end.
pub struct Field<'a> {
    text: &'a mut String,
    id: IdSalt,
    hint: Option<String>,
    password: bool,
    toggle: Option<String>,
}

pub struct FieldOutput {
    /// The text edit's response.
    pub response: Response,
    pub toggle_clicked: bool,
}

impl<'a> Field<'a> {
    pub fn new(text: &'a mut String, id_salt: impl AsIdSalt) -> Self {
        Self {
            text,
            id: IdSalt::new(id_salt),
            hint: None,
            password: false,
            toggle: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Masks the text.
    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// A text button at the field's right end, such as Show.
    pub fn toggle(mut self, label: impl Into<String>) -> Self {
        self.toggle = Some(label.into());
        self
    }

    /// Takes the width left in `ui`.
    pub fn show(self, ui: &mut Ui) -> FieldOutput {
        let id = ui.scope_id().with_salt(self.id);
        let tokens = Tokens::of(ui);
        let color = &tokens.color;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), FIELD_HEIGHT),
            Sense::hover(),
        );
        let background = ui.painter().add(Shape::Noop);

        let toggle = self.toggle.map(|label| {
            let galley = layout(ui, label.clone(), TYPE_CONTROL.font_id(), color.text_muted);
            let width = galley.size().x + 2.0 * FIELD_PADDING_X;
            let toggle_rect =
                Rect::from_min_max(Pos2::new(rect.right() - width, rect.top()), rect.max);
            (label, toggle_rect)
        });
        let mut text_rect = rect;
        if let Some((_, toggle_rect)) = &toggle {
            text_rect.max.x = toggle_rect.min.x;
        }

        let padding = FIELD_PADDING_X as i8;
        let mut edit = TextEdit::singleline(self.text)
            .id(id)
            .password(self.password)
            .font(TYPE_CONTROL.font_id())
            .text_color(color.text)
            .frame(Frame::NONE.inner_margin(Margin {
                left: padding,
                right: if toggle.is_some() { 0 } else { padding },
                top: 0,
                bottom: 0,
            }))
            .align(Align2::LEFT_CENTER)
            .desired_width(text_rect.width())
            .min_size(text_rect.size());
        if let Some(hint) = self.hint {
            edit = edit.hint_text(TYPE_CONTROL.rich(hint, color.text_muted));
        }
        let response = ui.put(text_rect, edit);
        let focused = response.has_focus();

        // Added after the text, so that the keyboard reaches it after the field.
        let mut toggle_clicked = false;
        if let Some((label, toggle_rect)) = toggle {
            let toggle_response = ui.interact(toggle_rect, id.with("toggle"), Sense::click());
            toggle_response
                .widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
            let state = State::of(&toggle_response);
            let text_color = if state.hovered {
                color.text
            } else {
                color.text_muted
            };
            let galley = layout(ui, label, TYPE_CONTROL.font_id(), text_color);
            paint_centered(ui.painter(), toggle_rect, galley, text_color);
            if state.focused {
                paint_focus_ring(
                    ui.painter(),
                    toggle_rect.shrink(SEGMENTED_INSET * 2.0),
                    RADIUS_INNER,
                    tokens,
                );
            }
            toggle_clicked = toggle_response.clicked();
        }

        ui.painter().set(
            background,
            Shape::rect_filled(
                rect,
                CornerRadius::same(RADIUS_CONTROL),
                color.surface_sunken,
            ),
        );
        paint_field_border(ui.painter(), rect, focused, tokens);
        FieldOutput {
            response,
            toggle_clicked,
        }
    }
}

/// The field's border, or its focus ring in its place.
pub fn paint_field_border(painter: &Painter, rect: Rect, focused: bool, tokens: &Tokens) {
    let stroke = if focused {
        Stroke::new(FOCUS_RING_WIDTH, tokens.color.accent)
    } else {
        Stroke::new(BORDER_WIDTH, tokens.color.border_control)
    };
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        stroke,
        StrokeKind::Inside,
    );
}

/// A field drawn without a text edit, for the gallery: `text` in `text` color, or `hint` in
/// `text_muted` when it is empty.
pub fn paint_field(ui: &Ui, rect: Rect, text: &str, hint: &str, focused: bool) {
    let tokens = Tokens::of(ui);
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        tokens.color.surface_sunken,
    );
    let (shown, color) = if text.is_empty() {
        (hint, tokens.color.text_muted)
    } else {
        (text, tokens.color.text)
    };
    let galley = layout(ui, shown, TYPE_CONTROL.font_id(), color);
    let pos = Pos2::new(
        rect.left() + FIELD_PADDING_X,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(pos, galley, color);
    paint_field_border(painter, rect, focused, tokens);
}

// Switch.

/// An on and off switch: 36×20 track in `priority_4` when off and `accent` when on, 16 px knob in
/// `surface`.
pub struct Switch<'a> {
    on: &'a mut bool,
    /// For screen readers: the switch shows no text.
    label: String,
}

impl<'a> Switch<'a> {
    pub fn new(on: &'a mut bool, label: impl Into<String>) -> Self {
        Self {
            on,
            label: label.into(),
        }
    }
}

impl Widget for Switch<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, mut response) =
            ui.allocate_exact_size(Vec2::new(SWITCH_WIDTH, SWITCH_HEIGHT), Sense::click());
        if response.clicked() {
            *self.on = !*self.on;
            response.mark_changed();
        }
        let on = *self.on;
        response
            .widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), on, &self.label));
        if ui.is_rect_visible(rect) {
            paint_switch(ui, rect, on, State::of(&response));
        }
        response
    }
}

pub fn paint_switch(ui: &Ui, rect: Rect, on: bool, state: State) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    let track = if on { color.accent } else { color.priority_4 };
    painter.rect_filled(rect, CornerRadius::same(RADIUS_ROUND), track);
    let inset = (SWITCH_HEIGHT - SWITCH_KNOB) / 2.0;
    let radius = SWITCH_KNOB / 2.0;
    let x = if on {
        rect.right() - inset - radius
    } else {
        rect.left() + inset + radius
    };
    painter.circle_filled(Pos2::new(x, rect.center().y), radius, color.surface);
    if state.focused {
        paint_focus_ring(painter, rect, RADIUS_ROUND, tokens);
    }
}

// Segmented control.

/// One choice among a few, all visible: items of equal width, the selected one filled with
/// `accent`.
pub struct Segmented<'a, T> {
    id: IdSalt,
    selected: &'a mut T,
    options: &'a [(T, String)],
}

impl<'a, T: Copy + PartialEq> Segmented<'a, T> {
    pub fn new(id_salt: impl AsIdSalt, selected: &'a mut T, options: &'a [(T, String)]) -> Self {
        Self {
            id: IdSalt::new(id_salt),
            selected,
            options,
        }
    }
}

/// The width of each item of a segmented control: the widest label with the button padding.
pub fn segmented_item_width<'l>(ui: &Ui, labels: impl IntoIterator<Item = &'l str>) -> f32 {
    labels
        .into_iter()
        .map(|label| {
            layout(ui, label, TYPE_CONTROL.font_id(), Color32::PLACEHOLDER)
                .size()
                .x
        })
        .fold(0.0, f32::max)
        + 2.0 * SPACE_6
}

impl<T: Copy + PartialEq> Widget for Segmented<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let item_width =
            segmented_item_width(ui, self.options.iter().map(|(_, label)| label.as_str()));
        let size = Vec2::new(
            item_width * self.options.len() as f32 + 2.0 * SEGMENTED_INSET,
            SEGMENTED_HEIGHT,
        );
        let (rect, mut response) = ui.allocate_exact_size(size, Sense::hover());
        let id = ui.scope_id().with_salt(self.id);
        let tokens = Tokens::of(ui);
        paint_segmented_track(ui.painter(), rect, tokens);
        for (index, (value, label)) in self.options.iter().enumerate() {
            let item = segmented_item_rect(rect, item_width, index);
            let item_response = ui.interact(item, id.with(index), Sense::click());
            let selected = *self.selected == *value;
            item_response.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), selected, label)
            });
            if item_response.clicked() && !selected {
                *self.selected = *value;
                response.mark_changed();
            }
            let selected = *self.selected == *value;
            paint_segmented_item(ui, item, label, selected, State::of(&item_response));
        }
        response
    }
}

pub fn segmented_item_rect(track: Rect, item_width: f32, index: usize) -> Rect {
    Rect::from_min_size(
        track.min + Vec2::new(SEGMENTED_INSET + item_width * index as f32, SEGMENTED_INSET),
        Vec2::new(item_width, track.height() - 2.0 * SEGMENTED_INSET),
    )
}

pub fn paint_segmented_track(painter: &Painter, rect: Rect, tokens: &Tokens) {
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        tokens.color.surface_sunken,
        Stroke::new(BORDER_WIDTH, tokens.color.border_control),
        StrokeKind::Inside,
    );
}

pub fn paint_segmented_item(ui: &Ui, item: Rect, label: &str, selected: bool, state: State) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    let corner = CornerRadius::same(RADIUS_INNER);
    let text_color = if selected {
        painter.rect_filled(item, corner, color.accent);
        color.on_accent
    } else {
        if state.hovered {
            painter.rect_filled(item, corner, color.hairline);
        }
        color.text
    };
    let galley = layout(ui, label, TYPE_CONTROL.font_id(), text_color);
    paint_centered(painter, item, galley, text_color);
    if state.focused {
        paint_focus_ring(painter, item, RADIUS_INNER, tokens);
    }
}

// Dropdown.

/// One choice in a list that opens below the control. Closed, it looks like a field with the
/// value and a `CaretDown`; open, it is a `surface_raised` menu with the selected row checked.
pub struct Dropdown<'a, T> {
    id: IdSalt,
    selected: &'a mut T,
    options: &'a [(T, String)],
    width: Option<f32>,
}

impl<'a, T: Copy + PartialEq> Dropdown<'a, T> {
    pub fn new(id_salt: impl AsIdSalt, selected: &'a mut T, options: &'a [(T, String)]) -> Self {
        Self {
            id: IdSalt::new(id_salt),
            selected,
            options,
            width: None,
        }
    }

    /// Defaults to the width left in the `Ui`.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

impl<T: Copy + PartialEq> Widget for Dropdown<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, FIELD_HEIGHT), Sense::hover());
        let mut response = ui.interact(rect, ui.scope_id().with_salt(self.id), Sense::click());
        let current = self
            .options
            .iter()
            .find(|(value, _)| value == self.selected)
            .map(|(_, label)| label.as_str())
            .unwrap_or_default();
        response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), current));
        if ui.is_rect_visible(rect) {
            paint_dropdown(ui, rect, current, State::of(&response));
        }

        let tokens = Tokens::of(ui);
        let mut chosen = None;
        Popup::menu(&response)
            .gap(theme::SPACE_2)
            .frame(Frame::NONE)
            .show(|ui| {
                chosen = menu_ui(ui, tokens, width, self.options, self.selected);
            });
        if let Some(value) = chosen
            && value != *self.selected
        {
            *self.selected = value;
            response.mark_changed();
        }
        response
    }
}

pub fn paint_dropdown(ui: &Ui, rect: Rect, value: &str, state: State) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        color.surface_sunken,
    );
    let galley = layout(ui, value, TYPE_CONTROL.font_id(), color.text);
    let pos = Pos2::new(
        rect.left() + FIELD_PADDING_X,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(pos, galley, color.text);
    paint_icon(
        painter,
        Pos2::new(
            rect.right() - FIELD_PADDING_X - ICON_SIZE / 2.0,
            rect.center().y,
        ),
        icon::CARET_DOWN,
        ICON_SIZE,
        color.text,
    );
    paint_field_border(painter, rect, state.focused, tokens);
}

/// The open list: rows of `MENU_ITEM_HEIGHT`, text aligned with the closed control's text.
/// Returns the clicked value.
fn menu_ui<T: Copy + PartialEq>(
    ui: &mut Ui,
    tokens: &Tokens,
    width: f32,
    options: &[(T, String)],
    selected: &T,
) -> Option<T> {
    let mut chosen = None;
    menu_frame(ui, tokens, width, |ui| {
        for (value, label) in options {
            let (row, response) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), MENU_ITEM_HEIGHT),
                Sense::click(),
            );
            let is_selected = value == selected;
            response.widget_info(|| {
                WidgetInfo::selected(Role::MenuItem, ui.is_enabled(), is_selected, label)
            });
            paint_menu_item(ui, row, label, 0.0, is_selected, State::of(&response));
            if response.clicked() {
                chosen = Some(*value);
            }
        }
    });
    chosen
}

/// A menu or a picker drawn by the app, `width` wide: `surface_raised` with `radius_menu`, its two
/// shadows and a `hairline` border, its content inset by `MENU_INSET`.
pub fn menu_frame<R>(
    ui: &mut Ui,
    tokens: &Tokens,
    width: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let painter = ui.painter().clone();
    let shadows = [painter.add(Shape::Noop), painter.add(Shape::Noop)];
    let background = painter.add(Shape::Noop);
    let inner = Frame::NONE
        .inner_margin(Margin::same(MENU_INSET as i8))
        .show(ui, |ui| {
            ui.set_width(width - 2.0 * MENU_INSET);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            add_contents(ui)
        });
    let frame = inner.response.rect;
    let corner = CornerRadius::same(RADIUS_MENU);
    for (index, shadow) in shadows.into_iter().zip(tokens.shadow.menu) {
        painter.set(index, shadow.as_shape(frame, corner));
    }
    painter.set(
        background,
        RectShape::new(
            frame,
            corner,
            tokens.color.surface_raised,
            Stroke::new(BORDER_WIDTH, tokens.color.hairline),
            StrokeKind::Inside,
        ),
    );
    inner.inner
}

/// A menu row; `indent` shifts its label, such as a subproject's.
pub fn paint_menu_item(ui: &Ui, row: Rect, label: &str, indent: f32, selected: bool, state: State) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    if state.hovered || state.focused {
        painter.rect_filled(row, CornerRadius::same(RADIUS_INNER), color.surface_sunken);
    }
    let padding = FIELD_PADDING_X - MENU_INSET;
    let check_room = if selected { ICON_SIZE + padding } else { 0.0 };
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        TYPE_CONTROL.font_id(),
        color.text,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(
        (row.width() - 2.0 * padding - indent - check_room).max(0.0),
    );
    let galley = painter.layout_job(job);
    let pos = Pos2::new(
        row.left() + padding + indent,
        row.center().y - galley.size().y / 2.0,
    );
    painter.galley(pos, galley, color.text);
    if selected {
        paint_icon(
            painter,
            Pos2::new(row.right() - padding - ICON_SIZE / 2.0, row.center().y),
            icon::CHECK,
            ICON_SIZE,
            color.text,
        );
    }
}

/// The menu's frame and its two shadows around `rect`, for the gallery.
pub fn paint_menu_frame(painter: &Painter, rect: Rect, tokens: &Tokens) {
    let corner = CornerRadius::same(RADIUS_MENU);
    for shadow in tokens.shadow.menu {
        painter.add(shadow.as_shape(rect, corner));
    }
    painter.rect(
        rect,
        corner,
        tokens.color.surface_raised,
        Stroke::new(BORDER_WIDTH, tokens.color.hairline),
        StrokeKind::Inside,
    );
}

// Text button.

/// Its label's color: `danger` for a destructive action such as Sign out, `text` otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextButtonTone {
    Danger,
    Text,
}

/// A button drawn as its label: `type_section` in its tone, 28 px high with half the button
/// padding on each side, `surface_sunken` with `radius_control` and a pointing hand on hover.
#[derive(Clone)]
pub struct TextButton {
    label: String,
    tone: TextButtonTone,
}

impl TextButton {
    pub fn danger(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tone: TextButtonTone::Danger,
        }
    }

    pub fn text(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tone: TextButtonTone::Text,
        }
    }

    /// The size the button takes in `ui`.
    pub fn desired_size(&self, ui: &Ui) -> Vec2 {
        let galley = layout(
            ui,
            self.label.clone(),
            TYPE_SECTION.font_id(),
            Color32::PLACEHOLDER,
        );
        Vec2::new(galley.size().x + BUTTON_PADDING_X, BUTTON_HEIGHT_COMPACT)
    }

    /// Draws the button in `rect`, in `state`.
    pub fn paint(&self, ui: &Ui, rect: Rect, state: State) {
        let tokens = Tokens::of(ui);
        let color = match self.tone {
            TextButtonTone::Danger => tokens.color.danger,
            TextButtonTone::Text => tokens.color.text,
        };
        let painter = ui.painter();
        if state.hovered {
            painter.rect_filled(
                rect,
                CornerRadius::same(RADIUS_CONTROL),
                tokens.color.surface_sunken,
            );
        }
        let galley = layout(ui, self.label.clone(), TYPE_SECTION.font_id(), color);
        paint_centered(painter, rect, galley, color);
        if state.focused {
            paint_focus_ring(painter, rect, RADIUS_CONTROL, tokens);
        }
    }
}

impl Widget for TextButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = self.desired_size(ui);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &self.label));
        let state = State::of(&response);
        if state.hovered && ui.is_enabled() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect, state);
        }
        response
    }
}

// Hotkey recorder.

/// The settings window's hotkey field: the hotkey centered in a field, or, while it records, the
/// prompt in `text_muted` inside the 2 px `accent` ring.
pub fn paint_recorder(ui: &Ui, rect: Rect, text: &str, recording: bool, state: State) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        color.surface_sunken,
    );
    let text_color = if recording {
        color.text_muted
    } else {
        color.text
    };
    let galley = layout(ui, text, TYPE_CONTROL.font_id(), text_color);
    paint_centered(painter, rect, galley, text_color);
    paint_field_border(painter, rect, recording || state.focused, tokens);
}

// Window parts and text.

/// The `X` button of a borderless window, in `rect`. It sits over the window frame, so it takes
/// no room in the layout of `ui`.
pub fn close_button(ui: &mut Ui, rect: Rect, label: &str) -> Response {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    paint_close_button(ui, rect, State::of(&response));
    response
}

pub fn paint_close_button(ui: &Ui, rect: Rect, state: State) {
    let tokens = Tokens::of(ui);
    let painter = ui.painter();
    if state.hovered {
        painter.rect_filled(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            tokens.color.surface_sunken,
        );
    }
    paint_icon(
        painter,
        rect.center(),
        icon::X,
        ICON_SIZE,
        tokens.color.text_muted,
    );
    if state.focused {
        paint_focus_ring(painter, rect, RADIUS_CONTROL, tokens);
    }
}

/// A link: `text` color, always underlined, pointer cursor. Opens `url` in the browser.
pub fn link(ui: &mut Ui, text: &str, url: &str) -> Response {
    let color = Tokens::of(ui).color.text;
    styled_link(ui, TYPE_CONTROL.rich(text, color), text, url)
}

/// The credit line (docs/specs.md, sections 4.9 and 4.11): `text`, a message holding
/// `AUTHOR_NAME`, in `type_meta` and `text_muted`, the name a link to `AUTHOR_URL` in the same
/// type and color. The catalogs' test keeps the name in every credit message; a text without it
/// shows whole, without a link.
pub fn credit(ui: &mut Ui, text: &str) {
    let color = Tokens::of(ui).color.text_muted;
    let Some((before, after)) = text.split_once(AUTHOR_NAME) else {
        ui.add(Label::new(TYPE_META.rich(text, color)).wrap());
        return;
    };
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 0.0),
        Layout::left_to_right(Align::Min).with_main_wrap(true),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if !before.is_empty() {
                ui.add(Label::new(TYPE_META.rich(before, color)));
            }
            styled_link(
                ui,
                TYPE_META.rich(AUTHOR_NAME, color),
                AUTHOR_NAME,
                AUTHOR_URL,
            );
            if !after.is_empty() {
                ui.add(Label::new(TYPE_META.rich(after, color)));
            }
        },
    );
}

/// `rich`, underlined, with a pointer cursor and the link role; opens `url` in the browser.
fn styled_link(ui: &mut Ui, rich: RichText, text: &str, url: &str) -> Response {
    let tokens = Tokens::of(ui);
    let response = ui
        .add(Label::new(rich.underline()).sense(Sense::click()))
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Link, ui.is_enabled(), text));
    if response.has_focus() {
        paint_focus_ring(ui.painter(), response.rect, RADIUS_INNER, tokens);
    }
    if response.clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(url));
    }
    response
}

/// A window heading, in `type_window_title`.
pub fn heading(ui: &mut Ui, text: &str) -> Response {
    let color = Tokens::of(ui).color.text;
    ui.add(Label::new(TYPE_WINDOW_TITLE.rich(text, color)).wrap())
}

/// Body text, in `type_control`.
pub fn paragraph(ui: &mut Ui, text: &str) -> Response {
    let color = Tokens::of(ui).color.text;
    ui.add(Label::new(TYPE_CONTROL.rich(text, color)).wrap())
}

/// An error message under a form, in `danger`.
pub fn error_line(ui: &mut Ui, text: &str) -> Response {
    let color = Tokens::of(ui).color.danger;
    ui.add(Label::new(TYPE_CONTROL.rich(text, color)).wrap())
}

/// The label above a field, in `type_meta` and `text_muted`.
pub fn field_label(ui: &mut Ui, text: &str) -> Response {
    let color = Tokens::of(ui).color.text_muted;
    ui.add(Label::new(TYPE_META.rich(text, color)).wrap())
}

/// The detail of an error, selectable so that it can be copied.
pub fn detail(ui: &mut Ui, text: &str) -> Response {
    let color = Tokens::of(ui).color.text_muted;
    ui.add(
        Label::new(TYPE_META.rich(text, color))
            .wrap()
            .selectable(true),
    )
}

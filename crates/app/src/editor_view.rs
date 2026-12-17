//! The inline editor drawn in place of its row (docs/specs.md, section 4.8; docs/design.md,
//! Components): Title, Description, then Due date and Priority, Project and Labels side by side,
//! and the key hint with Cancel and Save. Its lists and the date picker open in popups placed
//! inside the panel.

use bubble_core::ProjectChoice;
use chrono::{NaiveDate, Weekday};
use eframe::egui::{
    Align2, CornerRadius, CursorIcon, Frame, Id, Key, Margin, Modifiers, Popup, PopupCloseBehavior,
    Pos2, Rect, RectAlign, Response, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit,
    Ui, UiBuilder, Vec2, WidgetInfo,
};
use fluent_bundle::FluentArgs;
use todoist_api::{Priority, ProjectId};

use crate::editor::Editor;
use crate::format;
use crate::i18n::{I18n, Msg};
use crate::picker::{self, PICKER_WIDTH, Picker, PickerContext};
use crate::theme::{
    BORDER_WIDTH, BUTTON_HEIGHT_COMPACT, CHECKBOX_RING_WIDTH, DESCRIPTION_MAX_LINES,
    DESCRIPTION_MIN_LINES, FIELD_BUTTON_SIZE, FIELD_HEIGHT, FIELD_PADDING_X, FOCUS_RING_WIDTH,
    ICON_SIZE, ICON_SIZE_META, ICON_SIZE_META_SMALL, MENU_CHECK_MARK_SIZE, MENU_CHECKBOX_SIZE,
    MENU_INSET, MENU_ITEM_HEIGHT, MENU_MAX_HEIGHT, RADIUS_CONTROL, RADIUS_INNER,
    SELECTED_BORDER_WIDTH, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_5, SPACE_6, SPACE_7,
    TYPE_CONTROL, TYPE_META, TYPE_SECTION, TYPE_TASK, Tokens,
};
use crate::widgets::{self, Button, State, icon};

/// What the editor needs besides its task.
pub struct EditorContext<'a> {
    pub i18n: &'a I18n,
    pub projects: &'a [ProjectChoice],
    /// The personal labels.
    pub labels: &'a [String],
    pub today: NaiveDate,
    pub start_day: Weekday,
    /// The task's project name, shown when its project is not among `projects`.
    pub project_name: Option<&'a str>,
    /// The panel's visible frame: the popups open inside it.
    pub bounds: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorAction {
    Save,
    Cancel,
}

/// The editor's popups: one at most is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PopupKind {
    Picker,
    Projects,
    Labels,
}

impl PopupKind {
    fn id(self, editor: &Editor) -> Id {
        Id::unique(("editor-popup", editor.task.as_str(), self as u8))
    }
}

/// Draws the editor at the next place in `ui`; returns what the user asked for.
pub fn editor_ui(
    ui: &mut Ui,
    editor: &mut Editor,
    context: &EditorContext<'_>,
) -> Option<EditorAction> {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let i18n = context.i18n;
    let mut action = None;
    let frame = Frame::NONE.fill(color.surface_sunken).inner_margin(Margin {
        left: SPACE_7 as i8,
        right: SPACE_7 as i8,
        top: SPACE_6 as i8,
        bottom: SPACE_7 as i8,
    });
    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = Vec2::new(SPACE_5, SPACE_5);
        labelled(ui, &i18n.text(Msg::EditorTitle), |ui| {
            if title_field(ui, editor) {
                action = Some(EditorAction::Save);
            }
        });
        labelled(ui, &i18n.text(Msg::EditorDescription), |ui| {
            if description_field(ui, editor) {
                action = Some(EditorAction::Save);
            }
        });
        let column = (ui.available_width() - SPACE_5) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(SPACE_5, 0.0);
            column_ui(ui, column, &i18n.text(Msg::EditorDue), |ui| {
                if due_field(ui, editor, context) {
                    action = Some(EditorAction::Save);
                }
            });
            column_ui(ui, column, &i18n.text(Msg::EditorPriority), |ui| {
                priority_buttons(ui, editor, i18n);
            });
        });
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(SPACE_5, 0.0);
            column_ui(ui, column, &i18n.text(Msg::EditorProject), |ui| {
                project_dropdown(ui, editor, context);
            });
            column_ui(ui, column, &i18n.text(Msg::EditorLabels), |ui| {
                labels_dropdown(ui, editor, context);
            });
        });
        ui.add_space(SPACE_2);
        if let Some(chosen) = bottom_line(ui, editor.can_save(), i18n) {
            action = Some(chosen);
        }
    });
    let rect = inner.response.rect;
    editor.rect = Some(rect);
    let label = i18n.text(Msg::EditorLabel);
    ui.ctx().accesskit_node_builder(inner.response.id, |node| {
        node.set_role(Role::Form);
        node.set_label(label);
    });
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - BORDER_WIDTH / 2.0,
        Stroke::new(BORDER_WIDTH, color.hairline),
    );
    action
}

/// A label above its control.
fn labelled(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(SPACE_5, SPACE_2);
        widgets::field_label(ui, label);
        add(ui);
    });
}

fn column_ui(ui: &mut Ui, width: f32, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, 0.0),
        eframe::egui::Layout::top_down(eframe::egui::Align::Min),
        |ui| {
            ui.set_width(width);
            labelled(ui, label, add);
        },
    );
}

/// The background and border of an editor field: `surface` on the sunken editor.
fn paint_field_frame(ui: &Ui, rect: Rect, focused: bool) {
    let tokens = Tokens::of(ui);
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        tokens.color.surface,
    );
    widgets::paint_field_border(ui.painter(), rect, focused, tokens);
}

/// Returns whether `Enter` asked to save.
fn title_field(ui: &mut Ui, editor: &mut Editor) -> bool {
    let tokens = Tokens::of(ui);
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FIELD_HEIGHT),
        Sense::hover(),
    );
    let background = ui.painter().add(Shape::Noop);
    let edit = TextEdit::singleline(&mut editor.title)
        .id(Id::unique(("editor-title", editor.task.as_str())))
        .font(TYPE_TASK.font_id())
        .text_color(tokens.color.text)
        .frame(Frame::NONE.inner_margin(Margin::symmetric(FIELD_PADDING_X as i8, 0)))
        .align(Align2::LEFT_CENTER)
        .desired_width(rect.width())
        .min_size(rect.size());
    let response = ui.put(rect, edit);
    if std::mem::take(&mut editor.focus_title) {
        response.request_focus();
    }
    let mut save = false;
    if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
        if editor.can_save() {
            save = true;
        } else {
            response.request_focus();
        }
    }
    let focused = response.has_focus();
    ui.painter()
        .set(background, field_shape(rect, focused, tokens).0);
    ui.painter().add(field_shape(rect, focused, tokens).1);
    save
}

/// The fill and the border of an editor field, as shapes.
fn field_shape(rect: Rect, focused: bool, tokens: &Tokens) -> (Shape, Shape) {
    let stroke = if focused {
        Stroke::new(FOCUS_RING_WIDTH, tokens.color.accent)
    } else {
        Stroke::new(BORDER_WIDTH, tokens.color.border_control)
    };
    let corner = CornerRadius::same(RADIUS_CONTROL);
    (
        Shape::rect_filled(rect, corner, tokens.color.surface),
        Shape::rect_stroke(rect, corner, stroke, StrokeKind::Inside),
    )
}

/// Returns whether `Ctrl+Enter` asked to save.
fn description_field(ui: &mut Ui, editor: &mut Editor) -> bool {
    let tokens = Tokens::of(ui);
    let id = Id::unique(("editor-description", editor.task.as_str()));
    let mut save = false;
    if ui.memory(|memory| memory.has_focus(id))
        && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter))
        && editor.can_save()
    {
        save = true;
    }
    let width = ui.available_width();
    let background = ui.painter().add(Shape::Noop);
    let border = ui.painter().add(Shape::Noop);
    let padding = Vec2::new(FIELD_PADDING_X, SPACE_3);
    let max_text = DESCRIPTION_MAX_LINES as f32 * TYPE_CONTROL.line_height;
    let inner = Frame::NONE
        .inner_margin(Margin::symmetric(padding.x as i8, padding.y as i8))
        .show(ui, |ui| {
            ui.set_width(width - 2.0 * padding.x);
            ScrollArea::vertical()
                .id_salt(("editor-description-scroll", editor.task.as_str()))
                .max_height(max_text)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut editor.description)
                            .id(id)
                            .font(TYPE_CONTROL.font_id())
                            .text_color(tokens.color.text)
                            .frame(Frame::NONE)
                            .desired_rows(DESCRIPTION_MIN_LINES)
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner
        });
    let rect = inner.response.rect;
    let focused = inner.inner.has_focus();
    let (fill, stroke) = field_shape(rect, focused, tokens);
    ui.painter().set(background, fill);
    ui.painter().set(border, stroke);
    save
}

/// The due date text with its calendar button; returns whether `Enter` asked to save.
fn due_field(ui: &mut Ui, editor: &mut Editor, context: &EditorContext<'_>) -> bool {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let i18n = context.i18n;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FIELD_HEIGHT),
        Sense::hover(),
    );
    let background = ui.painter().add(Shape::Noop);
    let button_size = Vec2::from(FIELD_BUTTON_SIZE);
    let inset = (FIELD_HEIGHT - button_size.y) / 2.0;
    let button_rect = Rect::from_min_size(
        Pos2::new(rect.right() - inset - button_size.x, rect.top() + inset),
        button_size,
    );
    let text_rect = Rect::from_min_max(rect.min, Pos2::new(button_rect.left(), rect.bottom()));
    let edit = TextEdit::singleline(&mut editor.due_text)
        .id(Id::unique(("editor-due", editor.task.as_str())))
        .font(TYPE_CONTROL.font_id())
        .text_color(color.text)
        .hint_text(TYPE_CONTROL.rich(i18n.text(Msg::EditorDueEmpty), color.text_muted))
        .frame(Frame::NONE.inner_margin(Margin {
            left: FIELD_PADDING_X as i8,
            right: 0,
            top: 0,
            bottom: 0,
        }))
        .align(Align2::LEFT_CENTER)
        .desired_width(text_rect.width())
        .min_size(text_rect.size());
    let response = ui.put(text_rect, edit);
    let mut save = false;
    if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
        if editor.can_save() {
            save = true;
        } else {
            response.request_focus();
        }
    }

    let button = ui.interact(
        button_rect,
        Id::unique(("editor-pick-date", editor.task.as_str())),
        Sense::click(),
    );
    let label = i18n.text(Msg::EditorPickDate);
    button.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
    paint_icon_button(ui, &button, icon::CALENDAR_BLANK);

    let (fill, stroke) = field_shape(rect, response.has_focus(), tokens);
    ui.painter().set(background, fill);
    ui.painter().add(stroke);

    let popup_id = PopupKind::Picker.id(editor);
    if !Popup::is_id_open(ui.ctx(), popup_id) {
        editor.picker = None;
    }
    let expected = Vec2::new(PICKER_WIDTH, picker_height(editor.recurring));
    let shown = Popup::menu(&button)
        .anchor(rect)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(Frame::NONE)
        .gap(SPACE_2)
        .align(placement(rect, expected, context.bounds, false))
        .align_alternatives(&[])
        .show(|ui| {
            let selected = editor.selected_day();
            let time = editor.selected_time();
            let picker = editor
                .picker
                .get_or_insert_with(|| Picker::new(selected, context.today, time, i18n));
            picker::picker_ui(
                ui,
                picker,
                &PickerContext {
                    i18n,
                    today: context.today,
                    start_day: context.start_day,
                    selected,
                    recurring: editor.recurring,
                },
            )
        });
    if let Some(picked) = shown.and_then(|shown| shown.inner) {
        let text = format::picked_date(i18n, picked.day, picked.time);
        editor.pick(picked, text);
        editor.picker = None;
        Popup::close_id(ui.ctx(), popup_id);
    }
    save
}

/// The picker's height: header, weekdays, six weeks, time, and the warning of a recurring task.
fn picker_height(recurring: bool) -> f32 {
    let warning = if recurring {
        SPACE_4 + 2.0 * TYPE_META.line_height
    } else {
        0.0
    };
    2.0 * MENU_INSET
        + MENU_ITEM_HEIGHT
        + crate::theme::PICKER_WEEKDAY_HEIGHT
        + picker::WEEKS as f32 * MENU_ITEM_HEIGHT
        + SPACE_4
        + TYPE_META.line_height
        + SPACE_2
        + FIELD_HEIGHT
        + warning
        + SPACE_2
}

/// Below the control when the popup fits in the panel there, above otherwise, or on the side with
/// the most room; aligned on the control's right edge when `end`.
fn placement(anchor: Rect, size: Vec2, bounds: Rect, end: bool) -> RectAlign {
    let below = bounds.bottom() - anchor.bottom() - SPACE_2;
    let above = anchor.top() - bounds.top() - SPACE_2;
    let down = below >= size.y || below >= above;
    match (down, end) {
        (true, true) => RectAlign::BOTTOM_END,
        (true, false) => RectAlign::BOTTOM_START,
        (false, true) => RectAlign::TOP_END,
        (false, false) => RectAlign::TOP_START,
    }
}

fn paint_icon_button(ui: &Ui, response: &Response, glyph: &str) {
    let tokens = Tokens::of(ui);
    let state = State::of(response);
    let painter = ui.painter();
    if state.hovered {
        painter.rect_filled(
            response.rect,
            CornerRadius::same(RADIUS_INNER),
            tokens.color.surface_sunken,
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let color = if state.hovered {
        tokens.color.text
    } else {
        tokens.color.text_muted
    };
    widgets::paint_icon(painter, response.rect.center(), glyph, ICON_SIZE, color);
    if state.focused {
        widgets::paint_focus_ring(painter, response.rect, RADIUS_INNER, tokens);
    }
}

fn priority_buttons(ui: &mut Ui, editor: &mut Editor, i18n: &I18n) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, FIELD_HEIGHT), Sense::hover());
    let item = (width - 3.0 * SPACE_2) / 4.0;
    for (index, priority) in [Priority::P1, Priority::P2, Priority::P3, Priority::P4]
        .into_iter()
        .enumerate()
    {
        let button = Rect::from_min_size(
            Pos2::new(rect.left() + index as f32 * (item + SPACE_2), rect.top()),
            Vec2::new(item, FIELD_HEIGHT),
        );
        let response = ui.interact(
            button,
            Id::unique(("editor-priority", editor.task.as_str(), index)),
            Sense::click(),
        );
        let level = index + 1;
        let mut args = FluentArgs::new();
        args.set("level", level);
        let label = i18n.text_args(Msg::EditorPriorityLevel, &args);
        let selected = editor.priority == priority;
        response.widget_info(|| {
            WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), selected, &label)
        });
        let response = response.on_hover_text(&label);
        if response.clicked() {
            editor.priority = priority;
        }
        paint_priority_button(
            ui,
            button,
            priority,
            editor.priority == priority,
            State::of(&response),
        );
    }
}

/// One priority button: its flag, filled for p1 to p3, and its number, in the priority color.
pub fn paint_priority_button(
    ui: &Ui,
    rect: Rect,
    priority: Priority,
    selected: bool,
    state: State,
) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    let corner = CornerRadius::same(RADIUS_CONTROL);
    let fill = if state.hovered {
        color.hairline
    } else {
        color.surface
    };
    let stroke = if selected {
        Stroke::new(SELECTED_BORDER_WIDTH, color.accent)
    } else {
        Stroke::new(BORDER_WIDTH, color.border_control)
    };
    painter.rect(rect, corner, fill, stroke, StrokeKind::Inside);
    if state.hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let (tone, number) = match priority {
        Priority::P1 => (color.priority_1, "1"),
        Priority::P2 => (color.priority_2, "2"),
        Priority::P3 => (color.priority_3, "3"),
        Priority::P4 => (color.text_muted, "4"),
    };
    let font = if selected {
        TYPE_SECTION.font_id()
    } else {
        TYPE_META.font_id()
    };
    let galley = painter.layout_no_wrap(number.to_owned(), font, tone);
    let content = ICON_SIZE_META + SPACE_1 + galley.size().x;
    let left = rect.center().x - content / 2.0;
    let icon_center = Pos2::new(left + ICON_SIZE_META / 2.0, rect.center().y);
    if priority == Priority::P4 {
        widgets::paint_icon(painter, icon_center, icon::FLAG, ICON_SIZE_META, tone);
    } else {
        widgets::paint_icon_fill(painter, icon_center, icon::FLAG, ICON_SIZE_META, tone);
    }
    painter.galley(
        Pos2::new(
            left + ICON_SIZE_META + SPACE_1,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        tone,
    );
    if state.focused {
        widgets::paint_focus_ring(painter, rect, RADIUS_CONTROL, tokens);
    }
}

/// A closed list of the editor: its icon, its value and a caret, in a field.
pub fn paint_list_field(ui: &Ui, rect: Rect, glyph: &str, value: &str, muted: bool, state: State) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    paint_field_frame(ui, rect, state.focused);
    let painter = ui.painter();
    let icon_center = Pos2::new(
        rect.left() + FIELD_PADDING_X + ICON_SIZE_META_SMALL / 2.0,
        rect.center().y,
    );
    widgets::paint_icon(
        painter,
        icon_center,
        glyph,
        ICON_SIZE_META_SMALL,
        color.text_muted,
    );
    let caret_center = Pos2::new(
        rect.right() - FIELD_PADDING_X - ICON_SIZE_META / 2.0,
        rect.center().y,
    );
    widgets::paint_icon(
        painter,
        caret_center,
        icon::CARET_DOWN,
        ICON_SIZE_META,
        color.text_muted,
    );
    let text_left = icon_center.x + ICON_SIZE_META_SMALL / 2.0 + SPACE_2;
    let room = caret_center.x - ICON_SIZE_META / 2.0 - SPACE_2 - text_left;
    let text_color = if muted { color.text_muted } else { color.text };
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        value.to_owned(),
        TYPE_CONTROL.font_id(),
        text_color,
    );
    job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(room.max(0.0));
    let galley = painter.layout_job(job);
    painter.galley(
        Pos2::new(text_left, rect.center().y - galley.size().y / 2.0),
        galley,
        text_color,
    );
}

/// The height of a list of `count` items in its menu frame.
fn list_height(count: usize) -> f32 {
    (count as f32 * MENU_ITEM_HEIGHT).min(MENU_MAX_HEIGHT) + 2.0 * MENU_INSET
}

fn list_response(ui: &mut Ui, id: Id, label: &str) -> Response {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FIELD_HEIGHT),
        Sense::hover(),
    );
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), label));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

fn project_dropdown(ui: &mut Ui, editor: &mut Editor, context: &EditorContext<'_>) {
    let current = context
        .projects
        .iter()
        .find(|project| project.id == editor.project)
        .map(|project| project.name.as_str())
        .or(context.project_name)
        .unwrap_or_default()
        .to_owned();
    let response = list_response(
        ui,
        Id::unique(("editor-project", editor.task.as_str())),
        &current,
    );
    let popup_id = PopupKind::Projects.id(editor);
    let open = Popup::is_id_open(ui.ctx(), popup_id);
    let state = State {
        focused: response.has_focus() || open,
        ..State::of(&response)
    };
    paint_list_field(ui, response.rect, icon::HASH, &current, false, state);
    let tokens = Tokens::of(ui);
    let width = response.rect.width();
    let expected = Vec2::new(width, list_height(context.projects.len()));
    // A click on the list's scrollbar must not close it: a chosen project closes it below.
    let chosen = Popup::menu(&response)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(Frame::NONE)
        .gap(SPACE_2)
        .align(placement(response.rect, expected, context.bounds, false))
        .align_alternatives(&[])
        .show(|ui| {
            widgets::menu_frame(ui, tokens, width, |ui| {
                projects_menu(ui, context.projects, &editor.project)
            })
        })
        .and_then(|shown| shown.inner);
    if let Some(project) = chosen {
        editor.project = project;
        Popup::close_id(ui.ctx(), popup_id);
    }
}

/// The projects, indented by depth; returns the one clicked.
pub fn projects_menu(
    ui: &mut Ui,
    projects: &[ProjectChoice],
    selected: &ProjectId,
) -> Option<ProjectId> {
    let mut chosen = None;
    ScrollArea::vertical()
        .id_salt("editor-projects")
        .max_height(MENU_MAX_HEIGHT)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for project in projects {
                let (row, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), MENU_ITEM_HEIGHT),
                    Sense::click(),
                );
                let is_selected = project.id == *selected;
                response.widget_info(|| {
                    WidgetInfo::selected(
                        Role::MenuItem,
                        ui.is_enabled(),
                        is_selected,
                        &project.name,
                    )
                });
                widgets::paint_menu_item(
                    ui,
                    row,
                    &project.name,
                    project.depth as f32 * SPACE_6,
                    is_selected,
                    State::of(&response),
                );
                if response.clicked() {
                    chosen = Some(project.id.clone());
                }
            }
        });
    chosen
}

/// The closed labels list: the first label and how many more (lot 7b decision).
pub fn labels_summary(labels: &[String], i18n: &I18n) -> (String, bool) {
    match labels {
        [] => (i18n.text(Msg::EditorLabelsEmpty), true),
        [only] => (only.clone(), false),
        [first, rest @ ..] => (format!("{first} +{}", rest.len()), false),
    }
}

fn labels_dropdown(ui: &mut Ui, editor: &mut Editor, context: &EditorContext<'_>) {
    let (summary, muted) = labels_summary(&editor.labels, context.i18n);
    let response = list_response(
        ui,
        Id::unique(("editor-labels", editor.task.as_str())),
        &summary,
    );
    let popup_id = PopupKind::Labels.id(editor);
    let open = Popup::is_id_open(ui.ctx(), popup_id);
    let state = State {
        focused: response.has_focus() || open,
        ..State::of(&response)
    };
    paint_list_field(ui, response.rect, icon::TAG, &summary, muted, state);
    let tokens = Tokens::of(ui);
    let width = response.rect.width();
    let choices = editor.label_choices(context.labels);
    let expected = Vec2::new(width, list_height(choices.len()));
    let toggled = Popup::menu(&response)
        .id(popup_id)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(Frame::NONE)
        .gap(SPACE_2)
        .align(placement(response.rect, expected, context.bounds, false))
        .align_alternatives(&[])
        .show(|ui| {
            widgets::menu_frame(ui, tokens, width, |ui| {
                labels_menu(ui, &choices, &editor.labels)
            })
        })
        .and_then(|shown| shown.inner);
    if let Some(label) = toggled {
        editor.toggle_label(&label);
    }
}

/// The labels with their checkboxes; returns the one clicked.
pub fn labels_menu(ui: &mut Ui, choices: &[String], selected: &[String]) -> Option<String> {
    let mut toggled = None;
    ScrollArea::vertical()
        .id_salt("editor-labels-list")
        .max_height(MENU_MAX_HEIGHT)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for label in choices {
                let (row, response) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), MENU_ITEM_HEIGHT),
                    Sense::click(),
                );
                let checked = selected.contains(label);
                response.widget_info(|| {
                    WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), checked, label)
                });
                paint_label_item(ui, row, label, checked, State::of(&response));
                if response.clicked() {
                    toggled = Some(label.clone());
                }
            }
        });
    toggled
}

/// A label row: a square checkbox, then the name.
pub fn paint_label_item(ui: &Ui, row: Rect, label: &str, checked: bool, state: State) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let painter = ui.painter();
    if state.hovered || state.focused {
        painter.rect_filled(row, CornerRadius::same(RADIUS_INNER), color.surface_sunken);
    }
    let padding = FIELD_PADDING_X - MENU_INSET;
    let box_rect = Rect::from_center_size(
        Pos2::new(
            row.left() + padding + MENU_CHECKBOX_SIZE / 2.0,
            row.center().y,
        ),
        Vec2::splat(MENU_CHECKBOX_SIZE),
    );
    let corner = CornerRadius::same(RADIUS_INNER);
    if checked {
        painter.rect_filled(box_rect, corner, color.accent);
        let half = MENU_CHECK_MARK_SIZE / 2.0;
        let center = box_rect.center();
        painter.line(
            vec![
                center + Vec2::new(-half, 0.0),
                center + Vec2::new(-0.3 * half, 0.7 * half),
                center + Vec2::new(half, -0.7 * half),
            ],
            Stroke::new(CHECKBOX_RING_WIDTH, color.on_accent),
        );
    } else {
        painter.rect_stroke(
            box_rect,
            corner,
            Stroke::new(CHECKBOX_RING_WIDTH, color.priority_4),
            StrokeKind::Inside,
        );
    }
    let galley = painter.layout_no_wrap(label.to_owned(), TYPE_CONTROL.font_id(), color.text);
    painter.galley(
        Pos2::new(
            box_rect.right() + SPACE_4,
            row.center().y - galley.size().y / 2.0,
        ),
        galley,
        color.text,
    );
}

/// The key hint, then Cancel and Save on the right.
fn bottom_line(ui: &mut Ui, can_save: bool, i18n: &I18n) -> Option<EditorAction> {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, BUTTON_HEIGHT_COMPACT), Sense::hover());
    let muted = Tokens::of(ui).color.text_muted;
    let hint = ui
        .painter()
        .layout_no_wrap(i18n.text(Msg::EditorHint), TYPE_META.font_id(), muted);
    ui.painter().galley(
        Pos2::new(rect.left(), rect.center().y - hint.size().y / 2.0),
        hint,
        muted,
    );
    let save = Button::primary(i18n.text(Msg::EditorSave)).compact();
    let cancel = Button::secondary(i18n.text(Msg::EditorCancel))
        .compact()
        .on_sunken();
    let save_size = save.desired_size(ui);
    let cancel_size = cancel.desired_size(ui);
    let save_rect =
        Rect::from_min_size(Pos2::new(rect.right() - save_size.x, rect.top()), save_size);
    let cancel_rect = Rect::from_min_size(
        Pos2::new(save_rect.left() - SPACE_4 - cancel_size.x, rect.top()),
        cancel_size,
    );
    let mut action = None;
    if ui.put(cancel_rect, cancel).clicked() {
        action = Some(EditorAction::Cancel);
    }
    let saved = ui
        .scope_builder(UiBuilder::new().max_rect(save_rect), |ui| {
            ui.add_enabled(can_save, save).clicked()
        })
        .inner;
    if saved {
        action = Some(EditorAction::Save);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;

    #[test]
    fn the_closed_labels_list_shows_the_first_label_and_the_count() {
        let i18n = I18n::new(Locale::English);
        let labels = |names: &[&str]| {
            names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels_summary(&labels(&[]), &i18n),
            ("No labels".to_owned(), true)
        );
        assert_eq!(
            labels_summary(&labels(&["health"]), &i18n),
            ("health".to_owned(), false)
        );
        assert_eq!(
            labels_summary(&labels(&["health", "errands", "calls"]), &i18n),
            ("health +2".to_owned(), false)
        );
    }

    #[test]
    fn a_popup_opens_below_when_it_fits_and_above_otherwise() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(380.0, 560.0));
        let near_top = Rect::from_min_size(Pos2::new(200.0, 100.0), Vec2::new(28.0, 26.0));
        let near_bottom = Rect::from_min_size(Pos2::new(200.0, 480.0), Vec2::new(28.0, 26.0));
        let size = Vec2::new(240.0, 300.0);
        assert_eq!(
            placement(near_top, size, bounds, true),
            RectAlign::BOTTOM_END
        );
        assert_eq!(
            placement(near_bottom, size, bounds, true),
            RectAlign::TOP_END
        );
        assert_eq!(
            placement(near_bottom, size, bounds, false),
            RectAlign::TOP_START
        );
    }
}

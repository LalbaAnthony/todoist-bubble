//! The editor's date picker (docs/specs.md, section 4.8; docs/design.md, Components): a month
//! grid that starts on the account's first day of the week, an optional time and, for a recurring
//! task, the warning that a fixed date removes the recurrence. A click on a day picks it with the
//! time typed; an invalid time keeps the picker open (lot 7b decisions).

use chrono::{Datelike, Days, Months, NaiveDate, NaiveTime, Weekday};
use eframe::egui::{
    Align2, CornerRadius, CursorIcon, Frame, Key, Margin, Pos2, Rect, Response, Role, Sense,
    Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, text::LayoutJob,
};

use crate::format;
use crate::i18n::{I18n, Msg};
use crate::theme::{
    BORDER_WIDTH, FIELD_HEIGHT, FIELD_PADDING_X, FOCUS_RING_WIDTH, ICON_SIZE, ICON_SIZE_FOOTER,
    MENU_INSET, MENU_ITEM_HEIGHT, PICKER_CELL_WIDTH, PICKER_WEEKDAY_HEIGHT, RADIUS_CONTROL,
    RADIUS_INNER, SPACE_2, SPACE_3, SPACE_4, TYPE_CONTROL, TYPE_META, TYPE_SECTION, Tokens,
};
use crate::widgets::{self, State, icon};

/// The grid always shows six weeks, so that the picker keeps its height from month to month.
pub const WEEKS: usize = 6;

/// The picker's width, its inset included.
pub const PICKER_WIDTH: f32 = 7.0 * PICKER_CELL_WIDTH + 2.0 * MENU_INSET;

/// The picker while it is open: the month shown and the time typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    /// The first day of the month shown.
    pub month: NaiveDate,
    pub time: String,
    /// The time was not a time when a day was clicked; cleared once it changes.
    pub time_invalid: bool,
}

impl Picker {
    /// Opens on the month of `selected`, or of `today`, with `time` filled in.
    pub fn new(
        selected: Option<NaiveDate>,
        today: NaiveDate,
        time: Option<NaiveTime>,
        i18n: &I18n,
    ) -> Self {
        Self {
            month: first_of_month(selected.unwrap_or(today)),
            time: time
                .map(|time| format::time(i18n, time))
                .unwrap_or_default(),
            time_invalid: false,
        }
    }

    pub fn previous_month(&mut self) {
        self.month = self
            .month
            .checked_sub_months(Months::new(1))
            .unwrap_or(self.month);
    }

    pub fn next_month(&mut self) {
        self.month = self
            .month
            .checked_add_months(Months::new(1))
            .unwrap_or(self.month);
    }

    /// Picks `day` with the time typed: `None`, and the time marked invalid, when the time is
    /// neither empty nor a time.
    pub fn pick(&mut self, day: NaiveDate) -> Option<Picked> {
        let typed = self.time.trim();
        let time = if typed.is_empty() {
            None
        } else if let Some(time) = format::parse_time(typed) {
            Some(time)
        } else {
            self.time_invalid = true;
            return None;
        };
        Some(Picked { day, time })
    }
}

/// A day picked, with its time; a full-day date without one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    pub day: NaiveDate,
    pub time: Option<NaiveTime>,
}

pub fn first_of_month(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

/// The days of the grid of `month`'s first day: six weeks from the `start` weekday on or before
/// it.
pub fn month_grid(month: NaiveDate, start: Weekday) -> Vec<NaiveDate> {
    let back = (month.weekday().num_days_from_monday() + 7 - start.num_days_from_monday()) % 7;
    let first = month
        .checked_sub_days(Days::new(u64::from(back)))
        .unwrap_or(month);
    first.iter_days().take(7 * WEEKS).collect()
}

/// What the picker shows around its grid.
pub struct PickerContext<'a> {
    pub i18n: &'a I18n,
    pub today: NaiveDate,
    pub start_day: Weekday,
    /// The day the editor's due date is on.
    pub selected: Option<NaiveDate>,
    pub recurring: bool,
}

/// Draws the picker's content in a menu frame; returns the day picked, with its time.
pub fn picker_ui(ui: &mut Ui, picker: &mut Picker, context: &PickerContext<'_>) -> Option<Picked> {
    let tokens = Tokens::of(ui);
    let i18n = context.i18n;
    let inner_width = PICKER_WIDTH - 2.0 * MENU_INSET;
    widgets::menu_frame(ui, tokens, PICKER_WIDTH, |ui| {
        let mut picked = None;
        month_header(ui, picker, i18n, inner_width);
        weekday_row(ui, context.start_day, i18n);
        let days = month_grid(picker.month, context.start_day);
        for week in days.chunks(7) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for day in week {
                    if day_cell(ui, *day, picker.month, context) {
                        picked = picker.pick(*day);
                    }
                }
            });
        }
        ui.add_space(SPACE_4);
        let entered = time_field(ui, picker, i18n);
        if entered && let Some(day) = context.selected {
            picked = picker.pick(day);
        }
        if context.recurring {
            ui.add_space(SPACE_4);
            recurring_warning(ui, i18n, inner_width);
        }
        ui.add_space(SPACE_2);
        picked
    })
}

fn month_header(ui: &mut Ui, picker: &mut Picker, i18n: &I18n, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, MENU_ITEM_HEIGHT), Sense::hover());
    let side = Vec2::splat(MENU_ITEM_HEIGHT);
    let previous = Rect::from_min_size(rect.min, side);
    let next = Rect::from_min_size(Pos2::new(rect.right() - side.x, rect.top()), side);
    if caret_button(
        ui,
        previous,
        icon::CARET_LEFT,
        &i18n.text(Msg::PickerPrevious),
    )
    .clicked()
    {
        picker.previous_month();
    }
    if caret_button(ui, next, icon::CARET_RIGHT, &i18n.text(Msg::PickerNext)).clicked() {
        picker.next_month();
    }
    let color = Tokens::of(ui).color.text;
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        format::month_year(i18n, picker.month),
        TYPE_SECTION.font_id(),
        color,
    );
}

fn caret_button(ui: &mut Ui, rect: Rect, glyph: &str, label: &str) -> Response {
    let response = ui.interact(
        rect,
        ui.make_persistent_id(("picker", glyph)),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let tokens = Tokens::of(ui);
    let state = State::of(&response);
    let painter = ui.painter();
    if state.hovered {
        painter.rect_filled(
            rect,
            CornerRadius::same(RADIUS_INNER),
            tokens.color.surface_sunken,
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    widgets::paint_icon(painter, rect.center(), glyph, ICON_SIZE, tokens.color.text);
    if state.focused {
        widgets::paint_focus_ring(painter, rect, RADIUS_INNER, tokens);
    }
    response
}

fn weekday_row(ui: &mut Ui, start: Weekday, i18n: &I18n) {
    let muted = Tokens::of(ui).color.text_muted;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let mut weekday = start;
        for _ in 0..7 {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(PICKER_CELL_WIDTH, PICKER_WEEKDAY_HEIGHT),
                Sense::hover(),
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                format::weekday_initials(i18n, weekday),
                TYPE_META.font_id(),
                muted,
            );
            weekday = weekday.succ();
        }
    });
}

/// One day of the grid; returns whether it was clicked.
fn day_cell(ui: &mut Ui, day: NaiveDate, month: NaiveDate, context: &PickerContext<'_>) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(PICKER_CELL_WIDTH, MENU_ITEM_HEIGHT),
        Sense::click(),
    );
    let selected = context.selected == Some(day);
    let label = format::picked_date(context.i18n, day, None);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), selected, &label));
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let state = State::of(&response);
    let cell = rect.shrink(1.0);
    let painter = ui.painter();
    if state.hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let (font, text_color) = if selected {
        painter.rect_filled(cell, CornerRadius::same(RADIUS_INNER), color.accent);
        (TYPE_SECTION.font_id(), color.on_accent)
    } else {
        if state.hovered {
            painter.rect_filled(cell, CornerRadius::same(RADIUS_INNER), color.surface_sunken);
        }
        if day == context.today {
            (TYPE_SECTION.font_id(), color.date_today)
        } else if day.month() == month.month() {
            (TYPE_CONTROL.font_id(), color.text)
        } else {
            (TYPE_CONTROL.font_id(), color.text_muted)
        }
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        day.day().to_string(),
        font,
        text_color,
    );
    if state.focused {
        widgets::paint_focus_ring(painter, cell, RADIUS_INNER, tokens);
    }
    response.clicked()
}

/// The time label and field; returns whether `Enter` was pressed in it.
fn time_field(ui: &mut Ui, picker: &mut Picker, i18n: &I18n) -> bool {
    widgets::field_label(ui, &i18n.text(Msg::PickerTime));
    ui.add_space(SPACE_2);
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FIELD_HEIGHT),
        Sense::hover(),
    );
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        color.surface_sunken,
    );
    let before = picker.time.clone();
    let edit = TextEdit::singleline(&mut picker.time)
        .id(ui.make_persistent_id("picker-time"))
        .font(TYPE_CONTROL.font_id())
        .text_color(color.text)
        .hint_text(TYPE_CONTROL.rich(i18n.text(Msg::PickerTimeHint), color.text_muted))
        .frame(Frame::NONE.inner_margin(Margin::symmetric(FIELD_PADDING_X as i8, 0)))
        .align(Align2::LEFT_CENTER)
        .desired_width(rect.width())
        .min_size(rect.size());
    let response = ui.put(rect, edit);
    if picker.time != before {
        picker.time_invalid = false;
    }
    let focused = response.has_focus();
    let stroke = match (picker.time_invalid, focused) {
        (true, true) => Stroke::new(FOCUS_RING_WIDTH, color.danger),
        (true, false) => Stroke::new(BORDER_WIDTH, color.danger),
        (false, true) => Stroke::new(FOCUS_RING_WIDTH, color.accent),
        (false, false) => Stroke::new(BORDER_WIDTH, color.border_control),
    };
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        stroke,
        StrokeKind::Inside,
    );
    response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

fn recurring_warning(ui: &mut Ui, i18n: &I18n, width: f32) {
    let tokens = Tokens::of(ui);
    let color = &tokens.color;
    let text_left = ICON_SIZE_FOOTER + SPACE_3;
    let mut job = LayoutJob::single_section(
        i18n.text(Msg::PickerRecurring),
        eframe::egui::TextFormat::simple(TYPE_META.font_id(), color.text),
    );
    job.wrap.max_width = width - text_left;
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y.max(TYPE_META.line_height);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    widgets::paint_icon(
        painter,
        Pos2::new(
            rect.left() + ICON_SIZE_FOOTER / 2.0,
            rect.top() + TYPE_META.line_height / 2.0,
        ),
        icon::WARNING,
        ICON_SIZE_FOOTER,
        color.status_failed,
    );
    painter.galley(
        Pos2::new(rect.left() + text_left, rect.top()),
        galley,
        color.text,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Locale;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    #[test]
    fn the_grid_starts_on_the_account_first_day_of_the_week() {
        // 1 December 2025 is a Monday.
        let monday = month_grid(day(2025, 12, 1), Weekday::Mon);
        assert_eq!(monday.len(), 42);
        assert_eq!(monday[0], day(2025, 12, 1));
        assert_eq!(monday[41], day(2026, 1, 11));

        let sunday = month_grid(day(2025, 12, 1), Weekday::Sun);
        assert_eq!(sunday[0], day(2025, 11, 30));
        assert_eq!(sunday[0].weekday(), Weekday::Sun);

        // 1 February 2026 is a Sunday: a Monday grid starts six days before.
        let february = month_grid(day(2026, 2, 1), Weekday::Mon);
        assert_eq!(february[0], day(2026, 1, 26));
        assert!(february.contains(&day(2026, 2, 28)));
    }

    #[test]
    fn the_picker_opens_on_the_selected_month_and_moves_by_month() {
        let i18n = I18n::new(Locale::French);
        let at = NaiveTime::from_hms_opt(11, 0, 0);
        let mut picker = Picker::new(Some(day(2025, 12, 17)), day(2025, 12, 15), at, &i18n);
        assert_eq!(picker.month, day(2025, 12, 1));
        assert_eq!(picker.time, "11:00");
        picker.next_month();
        assert_eq!(picker.month, day(2026, 1, 1));
        picker.previous_month();
        picker.previous_month();
        assert_eq!(picker.month, day(2025, 11, 1));

        let empty = Picker::new(None, day(2025, 12, 15), None, &i18n);
        assert_eq!(empty.month, day(2025, 12, 1));
        assert_eq!(empty.time, "");
    }

    #[test]
    fn a_day_is_picked_with_a_valid_or_empty_time_only() {
        let i18n = I18n::new(Locale::English);
        let mut picker = Picker::new(None, day(2025, 12, 15), None, &i18n);
        assert_eq!(
            picker.pick(day(2025, 12, 18)),
            Some(Picked {
                day: day(2025, 12, 18),
                time: None
            })
        );
        picker.time = "9:30 PM".to_owned();
        assert_eq!(
            picker.pick(day(2025, 12, 18)),
            Some(Picked {
                day: day(2025, 12, 18),
                time: NaiveTime::from_hms_opt(21, 30, 0)
            })
        );
        picker.time = "25:99".to_owned();
        assert_eq!(picker.pick(day(2025, 12, 18)), None);
        assert!(picker.time_invalid);
    }
}

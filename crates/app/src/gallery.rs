//! `todoist-bubble --gallery`: every shared widget in each state, the bubble, its menu and the tray
//! icon, the panel with its editor and failed changes list, the hotkey overlay with the keyboard
//! selection, the editor's lists and date picker, the first-run, error and settings windows, the
//! strings, and every token of docs/design.md, in light or dark and in English or French. A
//! developer tool: it reads no settings, keyring or cache, and its own labels stay in English.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bubble_core::{
    Auth, BubbleSize, Change, DueChange, FailedChange, FailureReason, Lists, LogLevel, OperationId,
    QueuedChange, Settings, SignInFailure, Snapshot, TaskFields, TaskRow, TodayView,
};
use chrono::{DateTime, NaiveDate, TimeDelta, TimeZone, Utc};
use eframe::egui::{
    Align, Color32, ColorImage, CornerRadius, Frame, Grid, Image, Layout, Margin, Pos2, Rect,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
    ViewportBuilder,
};
use todoist_api::{Priority, ProjectId, TaskId};
use tracing::error;

use crate::bubble::{self, BubbleLook, StatusMark};
use crate::completion::RowPhase;
use crate::dialog::{self, Content, Dialog, ErrorText, SignInForm};
use crate::editor::Editor;
use crate::editor_view;
use crate::i18n::{self, I18n, Locale, Msg};
use crate::icon_art;
use crate::keyboard::{Nav, Zone};
use crate::menu::{self, MenuState};
use crate::panel_view::{
    self, Check, CheckboxLook, FooterStatus, PanelData, PanelInput, PanelState, Surface,
};
use crate::picker::{self, PICKER_WIDTH, Picker, PickerContext};
use crate::settings_view::{SettingsView, SettingsWindow, SignOut};
use crate::theme::{self, Mode, Palette, Tokens, TypeToken};
use crate::ui_state::Tab;
use crate::widgets::{self, Button, Dropdown, Field, Segmented, State, Switch, TextButton, icon};
use crate::{demo, fonts, stderr_log, tray};

const TITLE: &str = "Bubble for Todoist widget gallery";
/// Width of a field or a dropdown in the gallery.
const CONTROL_WIDTH: f32 = 260.0;
/// Width of the label column of the state tables.
const LABEL_WIDTH: f32 = 150.0;

pub fn run(started: Instant) -> eframe::Result {
    stderr_log::init(started);
    let system_fonts = fonts::load();
    let os_mode = theme::detect_os_mode();
    let os_locale = i18n::os_locale();
    let mode = theme::resolve(bubble_core::Theme::System, || os_mode);
    let locale = Locale::resolve(bubble_core::Language::System, || os_locale.clone());
    let mut environment = vec![
        format!("OS theme: {os_mode:?}, so {mode:?}"),
        format!("OS locale: {os_locale:?}, so {locale:?}"),
    ];
    environment.extend(
        system_fonts
            .report
            .iter()
            .map(|line| format!("fonts: {line}")),
    );
    let viewport = ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([1120.0, 720.0]);
    eframe::run_native(
        TITLE,
        crate::native_options(viewport, mode),
        Box::new(move |creation_context| {
            creation_context
                .egui_ctx
                .set_fonts(system_fonts.definitions);
            theme::apply(&creation_context.egui_ctx, mode);
            Ok(Box::new(Gallery::new(mode, locale, environment)))
        }),
    )
}

struct Gallery {
    mode: Mode,
    i18n: I18n,
    environment: Vec<String>,
    text: String,
    secret: String,
    show_secret: bool,
    switch_on: bool,
    size: BubbleSize,
    level: LogLevel,
    sign_in: Vec<(&'static str, Dialog)>,
    errors: Vec<(&'static str, Dialog)>,
    settings: Vec<(&'static str, SettingsView)>,
    panels: Vec<PanelSample>,
    /// The panel samples' data in the current language.
    panel_data: Option<(Locale, Vec<Option<PanelData>>)>,
    /// The date pickers of the editor's lists section: plain, and for a recurring task with a time
    /// that is not one.
    pickers: [Picker; 2],
    /// The tray icons drawn for a theme: per status, per size.
    tray_icons: Option<(Mode, Vec<Vec<TextureHandle>>)>,
}

/// A panel preview: its lists, its footer, its state and its rows being completed.
struct PanelSample {
    name: &'static str,
    lists: Option<Arc<Lists>>,
    footer: FooterStatus,
    state: PanelState,
    offline: bool,
    completing: Vec<(TaskId, RowPhase)>,
    /// The editor opened again on this task once closed, so that the preview stays.
    keep_editor: Option<TaskId>,
    /// The failed changes list opened again once closed.
    keep_failed: bool,
    surface: Surface,
}

impl Gallery {
    fn new(mode: Mode, locale: Locale, environment: Vec<String>) -> Self {
        Self {
            mode,
            i18n: I18n::new(locale),
            environment,
            text: String::new(),
            secret: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            show_secret: false,
            switch_on: true,
            size: BubbleSize::M,
            level: LogLevel::Info,
            sign_in: sign_in_samples(),
            errors: error_samples(),
            settings: settings_samples(),
            panels: panel_samples(),
            panel_data: None,
            pickers: [
                Picker {
                    month: picker::first_of_month(sample_now().date_naive()),
                    time: String::new(),
                    time_invalid: false,
                },
                Picker {
                    month: picker::first_of_month(sample_now().date_naive()),
                    time: "25:00".to_owned(),
                    time_invalid: true,
                },
            ],
            tray_icons: None,
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        let tokens = Tokens::of(ui);
        ui.horizontal(|ui| {
            widgets::heading(ui, "Widget gallery");
            ui.add_space(theme::SPACE_10);
            let modes = [
                (Mode::Light, "Light".to_owned()),
                (Mode::Dark, "Dark".to_owned()),
            ];
            if ui
                .add(Segmented::new("gallery-mode", &mut self.mode, &modes))
                .changed()
            {
                theme::set_mode(ui.ctx(), self.mode);
            }
            ui.add_space(theme::SPACE_8);
            let languages = Locale::ALL.map(|locale| {
                let label = match locale {
                    Locale::English => "English",
                    Locale::French => "Français",
                };
                (locale, label.to_owned())
            });
            let mut locale = self.i18n.locale();
            if ui
                .add(Segmented::new("gallery-language", &mut locale, &languages))
                .changed()
            {
                self.i18n = I18n::new(locale);
            }
        });
        ui.add_space(theme::SPACE_4);
        for line in &self.environment {
            ui.label(theme::TYPE_META.rich(line, tokens.color.text_muted));
        }
    }

    fn buttons(&self, ui: &mut Ui) {
        section(ui, "Buttons");
        let connect = self.i18n.text(Msg::SignInConnect);
        let quit = self.i18n.text(Msg::Quit);
        let variants = [
            ("Primary", Button::primary(connect.clone())),
            ("Primary, compact", Button::primary(connect).compact()),
            ("Secondary", Button::secondary(quit.clone())),
            ("Secondary, compact", Button::secondary(quit).compact()),
        ];
        state_table(ui, "buttons", |ui| {
            for (index, (name, button)) in variants.into_iter().enumerate() {
                row_label(ui, name);
                let size = button.desired_size(ui);
                ui.push_id(index, |ui| ui.add(button.clone()));
                for state in [State::REST, State::HOVERED, State::PRESSED, State::FOCUSED] {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    button.paint(ui, rect, state);
                }
                ui.add_enabled_ui(false, |ui| {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    button.paint(ui, rect, State::REST);
                });
                ui.end_row();
            }
        });
        let text_buttons = [
            (
                "Text, danger",
                TextButton::danger(self.i18n.text(Msg::SettingsSignOut)),
            ),
            (
                "Text",
                TextButton::text(self.i18n.text(Msg::SettingsOpenLogs)),
            ),
        ];
        state_table(ui, "text-buttons", |ui| {
            for (index, (name, button)) in text_buttons.into_iter().enumerate() {
                row_label(ui, name);
                let size = button.desired_size(ui);
                ui.push_id(index, |ui| ui.add(button.clone()));
                for state in [State::REST, State::HOVERED, State::PRESSED, State::FOCUSED] {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    button.paint(ui, rect, state);
                }
                ui.add_enabled_ui(false, |ui| {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    button.paint(ui, rect, State::REST);
                });
                ui.end_row();
            }
        });
    }

    fn fields(&mut self, ui: &mut Ui) {
        section(ui, "Field");
        let hint = "Buy milk tomorrow #Errands";
        let size = Vec2::new(CONTROL_WIDTH, theme::FIELD_HEIGHT);
        Grid::new("fields")
            .spacing([theme::SPACE_8, theme::SPACE_6])
            .show(ui, |ui| {
                row_label(ui, "Live");
                ui.allocate_ui(size, |ui| {
                    Field::new(&mut self.text, "gallery-text")
                        .hint(hint)
                        .show(ui);
                });
                let toggle = self.i18n.text(if self.show_secret {
                    Msg::SignInHide
                } else {
                    Msg::SignInShow
                });
                let output = ui
                    .allocate_ui(size, |ui| {
                        Field::new(&mut self.secret, "gallery-secret")
                            .password(!self.show_secret)
                            .toggle(toggle)
                            .show(ui)
                    })
                    .inner;
                if output.toggle_clicked {
                    self.show_secret = !self.show_secret;
                }
                ui.end_row();

                row_label(ui, "Rest, focus, disabled");
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                widgets::paint_field(ui, rect, "", hint, false);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                widgets::paint_field(ui, rect, "Call the plumber", hint, true);
                ui.add_enabled_ui(false, |ui| {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    widgets::paint_field(ui, rect, "Call the plumber", hint, false);
                });
                ui.end_row();
            });
    }

    fn recorders(&self, ui: &mut Ui) {
        section(ui, "Hotkey recorder");
        let size = Vec2::new(theme::HOTKEY_FIELD_WIDTH, theme::FIELD_HEIGHT);
        let prompt = self.i18n.text(Msg::SettingsRecording);
        Grid::new("recorders")
            .spacing([theme::SPACE_8, theme::SPACE_6])
            .show(ui, |ui| {
                row_label(ui, "Rest, focus, recording");
                for (text, recording, state) in [
                    ("Ctrl+Alt+Space", false, State::REST),
                    ("Ctrl+Alt+Space", false, State::FOCUSED),
                    (prompt.as_str(), true, State::REST),
                ] {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    widgets::paint_recorder(ui, rect, text, recording, state);
                }
                ui.end_row();
            });
    }

    fn switches(&mut self, ui: &mut Ui) {
        section(ui, "Switch");
        let size = Vec2::new(theme::SWITCH_WIDTH, theme::SWITCH_HEIGHT);
        state_table(ui, "switches", |ui| {
            row_label(ui, "Live");
            ui.add(Switch::new(&mut self.switch_on, "Show bubble"));
            ui.end_row();
            for on in [false, true] {
                row_label(ui, if on { "On" } else { "Off" });
                ui.label("");
                for state in [State::REST, State::HOVERED, State::PRESSED, State::FOCUSED] {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    widgets::paint_switch(ui, rect, on, state);
                }
                ui.add_enabled_ui(false, |ui| {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    widgets::paint_switch(ui, rect, on, State::REST);
                });
                ui.end_row();
            }
        });
    }

    fn segmented(&mut self, ui: &mut Ui) {
        section(ui, "Segmented control");
        let sizes = [
            (BubbleSize::S, "S".to_owned()),
            (BubbleSize::M, "M".to_owned()),
            (BubbleSize::L, "L".to_owned()),
        ];
        let labels = ["System", "Light", "Dark"];
        state_table(ui, "segmented", |ui| {
            row_label(ui, "Live");
            ui.add(Segmented::new("gallery-size", &mut self.size, &sizes));
            ui.end_row();
            row_label(ui, "Second item in state");
            ui.label("");
            for state in [State::REST, State::HOVERED, State::PRESSED, State::FOCUSED] {
                static_segmented(ui, &labels, 0, 1, state);
            }
            ui.add_enabled_ui(false, |ui| static_segmented(ui, &labels, 0, 1, State::REST));
            ui.end_row();
        });
    }

    fn dropdowns(&mut self, ui: &mut Ui) {
        section(ui, "Dropdown");
        let levels = [
            (LogLevel::Error, "error".to_owned()),
            (LogLevel::Warn, "warn".to_owned()),
            (LogLevel::Info, "info".to_owned()),
            (LogLevel::Debug, "debug".to_owned()),
            (LogLevel::Trace, "trace".to_owned()),
        ];
        let size = Vec2::new(CONTROL_WIDTH, theme::FIELD_HEIGHT);
        Grid::new("dropdowns")
            .spacing([theme::SPACE_8, theme::SPACE_6])
            .show(ui, |ui| {
                row_label(ui, "Live");
                ui.add(
                    Dropdown::new("gallery-level", &mut self.level, &levels).width(CONTROL_WIDTH),
                );
                ui.end_row();
                row_label(ui, "Rest, focus, disabled");
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                widgets::paint_dropdown(ui, rect, "info", State::REST);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                widgets::paint_dropdown(ui, rect, "info", State::FOCUSED);
                ui.add_enabled_ui(false, |ui| {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    widgets::paint_dropdown(ui, rect, "info", State::REST);
                });
                ui.end_row();
                row_label(ui, "Open, debug hovered");
                static_menu(ui, &levels, 2, 3);
                ui.end_row();
            });
    }

    fn window_parts(&self, ui: &mut Ui) {
        section(ui, "Window parts and text");
        let close = Vec2::splat(theme::CLOSE_BUTTON_SIZE);
        state_table(ui, "window-parts", |ui| {
            row_label(ui, "Close button");
            let (rect, _) = ui.allocate_exact_size(close, Sense::hover());
            widgets::close_button(ui, rect, &self.i18n.text(Msg::Close));
            for state in [State::REST, State::HOVERED, State::PRESSED, State::FOCUSED] {
                let (rect, _) = ui.allocate_exact_size(close, Sense::hover());
                widgets::paint_close_button(ui, rect, state);
            }
            ui.end_row();
        });
        ui.add_space(theme::SPACE_6);
        ui.allocate_ui(Vec2::new(theme::DIALOG_WIDTH, f32::INFINITY), |ui| {
            ui.spacing_mut().item_spacing.y = theme::SPACE_4;
            widgets::heading(ui, &self.i18n.text(Msg::SignInHeading));
            widgets::paragraph(ui, &self.i18n.text(Msg::SignInIntro));
            widgets::link(
                ui,
                &self.i18n.text(Msg::SignInLink),
                crate::dialog::INTEGRATIONS_URL,
            );
            widgets::credit(
                ui,
                &self
                    .i18n
                    .text_with(Msg::SignInCredit, &[("name", widgets::AUTHOR_NAME)]),
            );
            widgets::field_label(ui, &self.i18n.text(Msg::SignInTokenLabel));
            widgets::error_line(ui, &self.i18n.text(Msg::SignInRefused));
            widgets::detail(
                ui,
                "Platform secure storage failure: the specified item could not be found",
            );
        });
    }

    fn icons(&self, ui: &mut Ui) {
        section(ui, "Icons");
        let color = Tokens::of(ui).color.text;
        let icons = [
            ("Plus", icon::PLUS),
            ("CalendarBlank", icon::CALENDAR_BLANK),
            ("Clock", icon::CLOCK),
            ("Repeat", icon::REPEAT),
            ("Tag", icon::TAG),
            ("Hash", icon::HASH),
            ("ArrowElbowDownRight", icon::ARROW_ELBOW_DOWN_RIGHT),
            ("SlidersHorizontal", icon::SLIDERS_HORIZONTAL),
            ("CloudCheck", icon::CLOUD_CHECK),
            ("CloudSlash", icon::CLOUD_SLASH),
            ("ArrowsClockwise", icon::ARROWS_CLOCKWISE),
            ("Warning", icon::WARNING),
            ("Flag", icon::FLAG),
            ("CaretLeft", icon::CARET_LEFT),
            ("CaretDown", icon::CARET_DOWN),
            ("CaretUp", icon::CARET_UP),
            ("X", icon::X),
            ("Check", icon::CHECK),
        ];
        Grid::new("icons")
            .spacing([theme::SPACE_8, theme::SPACE_3])
            .show(ui, |ui| {
                for (index, (name, glyph)) in icons.into_iter().enumerate() {
                    for size in [
                        theme::ICON_SIZE,
                        theme::ICON_SIZE_FOOTER,
                        theme::ICON_SIZE_META,
                    ] {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(theme::ICON_SIZE), Sense::hover());
                        widgets::paint_icon(ui.painter(), rect.center(), glyph, size, color);
                    }
                    ui.label(theme::TYPE_CONTROL.rich(name, color));
                    if index % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
    }

    fn bubbles(&self, ui: &mut Ui) {
        section(ui, "Bubble");
        let color = Tokens::of(ui).color.text_muted;
        let rest = |size, badge: Option<&str>| BubbleLook {
            size,
            badge: badge.map(str::to_owned),
            status: None,
            hovered: false,
            pressed: false,
        };
        let samples = [
            ("S, 3 due", rest(BubbleSize::S, Some("3"))),
            ("M, 12 due", rest(BubbleSize::M, Some("12"))),
            (
                "L, over 99",
                rest(BubbleSize::L, bubble::badge_text(140).as_deref()),
            ),
            ("M, nothing due", rest(BubbleSize::M, None)),
            (
                "M, offline",
                BubbleLook {
                    status: Some(StatusMark::Offline),
                    ..rest(BubbleSize::M, Some("5"))
                },
            ),
            (
                "M, failed changes",
                BubbleLook {
                    status: Some(StatusMark::Failed),
                    ..rest(BubbleSize::M, Some("5"))
                },
            ),
            (
                "M, token refused",
                BubbleLook {
                    status: Some(StatusMark::AuthError),
                    ..rest(BubbleSize::M, Some("5"))
                },
            ),
            (
                "M, hover",
                BubbleLook {
                    hovered: true,
                    ..rest(BubbleSize::M, Some("5"))
                },
            ),
            (
                "M, pressed",
                BubbleLook {
                    pressed: true,
                    ..rest(BubbleSize::M, Some("5"))
                },
            ),
        ];
        let cell = Vec2::splat(theme::BUBBLE_DISC_L + 2.0 * theme::BUBBLE_MARGIN);
        ui.horizontal(|ui| {
            for (name, look) in samples {
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(cell, Sense::hover());
                    bubble::paint(ui.painter(), rect.center(), &look, Tokens::of(ui));
                    ui.label(theme::TYPE_META.rich(name, color));
                });
            }
        });
    }

    fn bubble_menus(&self, ui: &mut Ui) {
        section(ui, "Bubble menu");
        let color = Tokens::of(ui).color.text_muted;
        let hotkey = Some(bubble_core::DEFAULT_HOTKEY);
        let all = MenuState {
            hotkey,
            show_bubble: true,
            logs: true,
        };
        let samples = [
            ("Rest", all, None),
            ("Quick add hovered", all, Some(1)),
            (
                "Show bubble off, hotkey unavailable",
                MenuState {
                    hotkey: None,
                    show_bubble: false,
                    ..all
                },
                Some(3),
            ),
            (
                "--demo: no logs folder",
                MenuState { logs: false, ..all },
                None,
            ),
        ];
        ui.horizontal_top(|ui| {
            for (name, state, highlight) in samples {
                ui.vertical(|ui| {
                    ui.label(theme::TYPE_META.rich(name, color));
                    ui.add_space(theme::SPACE_4);
                    let entries = menu::entries(&self.i18n, state);
                    let size = menu::size(ui, &entries);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let mut highlight = highlight;
                    ui.push_id(name, |ui| {
                        menu::menu_ui(ui, rect, &entries, &mut highlight);
                    });
                });
                ui.add_space(theme::SPACE_8);
            }
        });
    }

    /// The tray icon of each status at the notification area's sizes, in actual pixels, then the
    /// 16 px one four times larger.
    fn tray_icons(&mut self, ui: &mut Ui) {
        const SIZES: [u32; 4] = [16, 20, 24, 32];
        const ZOOM: f32 = 4.0;
        section(ui, "Tray icon");
        let statuses = [
            ("Normal", None),
            ("Offline", Some(StatusMark::Offline)),
            ("Failed changes", Some(StatusMark::Failed)),
            ("Token refused", Some(StatusMark::AuthError)),
        ];
        if self
            .tray_icons
            .as_ref()
            .is_none_or(|(mode, _)| *mode != self.mode)
        {
            let textures = statuses
                .iter()
                .map(|(name, status)| {
                    SIZES
                        .iter()
                        .map(|size| {
                            let colors = tray::icon_colors(*status, self.mode);
                            let pixels = icon_art::tray_icon(*size, &colors);
                            let side = pixels.size as usize;
                            let image =
                                ColorImage::from_rgba_unmultiplied([side, side], &pixels.rgba);
                            ui.ctx().load_texture(
                                format!("tray-{name}-{size}"),
                                image,
                                TextureOptions::NEAREST,
                            )
                        })
                        .collect()
                })
                .collect();
            self.tray_icons = Some((self.mode, textures));
        }
        let Some((_, textures)) = &self.tray_icons else {
            return;
        };
        let color = Tokens::of(ui).color.text_muted;
        let ppp = ui.ctx().pixels_per_point();
        Grid::new("tray-icons")
            .spacing([theme::SPACE_8, theme::SPACE_6])
            .show(ui, |ui| {
                ui.label("");
                for size in SIZES {
                    ui.label(theme::TYPE_META.rich(format!("{size} px"), color));
                }
                ui.label(theme::TYPE_META.rich("16 px, ×4", color));
                ui.end_row();
                for ((name, _), row) in statuses.iter().zip(textures) {
                    ui.label(theme::TYPE_META.rich(*name, color));
                    for (size, texture) in SIZES.iter().zip(row) {
                        let points = *size as f32 / ppp;
                        ui.add(Image::from_texture((texture.id(), Vec2::splat(points))));
                    }
                    if let Some(texture) = row.first() {
                        let points = SIZES[0] as f32 * ZOOM / ppp;
                        ui.add(Image::from_texture((texture.id(), Vec2::splat(points))));
                    }
                    ui.end_row();
                }
            });
    }

    fn panels(&mut self, ui: &mut Ui) {
        section(ui, "Panel");
        let locale = self.i18n.locale();
        if self
            .panel_data
            .as_ref()
            .is_none_or(|(built_for, _)| *built_for != locale)
        {
            let data = self
                .panels
                .iter()
                .map(|sample| {
                    sample
                        .lists
                        .as_ref()
                        .map(|lists| PanelData::new(Arc::clone(lists), &self.i18n))
                })
                .collect();
            self.panel_data = Some((locale, data));
        }
        let Some((_, data)) = &self.panel_data else {
            return;
        };
        let color = Tokens::of(ui).color.text_muted;
        let mut samples = self.panels.iter_mut().zip(data).peekable();
        while samples.peek().is_some() {
            ui.horizontal_top(|ui| {
                for (sample, data) in samples.by_ref().take(2) {
                    ui.vertical(|ui| {
                        ui.label(theme::TYPE_META.rich(sample.name, color));
                        ui.add_space(theme::SPACE_4);
                        let size = match sample.surface {
                            Surface::Panel => Vec2::from(theme::PANEL_SIZE),
                            Surface::HotkeyOverlay => Vec2::from(theme::OVERLAY_SIZE),
                        };
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        match sample.surface {
                            Surface::Panel => {
                                dialog::paint_window_frame(ui.painter(), rect, Tokens::of(ui));
                            }
                            Surface::HotkeyOverlay => {
                                dialog::paint_overlay_frame(ui.painter(), rect, Tokens::of(ui));
                            }
                        }
                        let hint = panel_view::quick_add_hint(
                            &self.i18n,
                            data.as_ref()
                                .and_then(|data| data.lists.language.as_deref()),
                        );
                        let input = PanelInput {
                            data: data.as_ref(),
                            footer: &sample.footer,
                            i18n: &self.i18n,
                            scroll_to_top: false,
                            focus_quick_add: false,
                            quick_add_hint: &hint,
                            offline: sample.offline,
                            completing: &sample.completing,
                            now: sample_now(),
                            surface: sample.surface,
                            keys: false,
                        };
                        if sample.state.editor.is_none()
                            && let Some(task) = sample.keep_editor.as_ref().and_then(|id| {
                                sample
                                    .lists
                                    .as_deref()
                                    .and_then(|lists| find_task(lists, id))
                            })
                        {
                            let mut editor = Editor::open(&task);
                            editor.focus_title = false;
                            sample.state.editor = Some(editor);
                        }
                        sample.state.failed_open |= sample.keep_failed;
                        ui.push_id(sample.name, |ui| {
                            panel_view::show(ui, rect, &input, &mut sample.state);
                        });
                    });
                    ui.add_space(theme::WINDOW_MARGIN);
                }
            });
            ui.add_space(theme::WINDOW_MARGIN);
        }
    }

    /// The editor's lists and date picker, open, outside a panel.
    fn editor_lists(&mut self, ui: &mut Ui) {
        section(ui, "Editor lists and date picker");
        let Some(lists) = self.panels.first().and_then(|sample| sample.lists.clone()) else {
            return;
        };
        let tokens = Tokens::of(ui);
        let color = tokens.color.text_muted;
        let width = 171.0;
        let today = lists.day;
        let selected = today.checked_add_days(chrono::Days::new(2));
        let labels = ["calls".to_owned(), "errands".to_owned()];
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(theme::TYPE_META.rich("Projects, Personal selected", color));
                ui.add_space(theme::SPACE_4);
                ui.allocate_ui(Vec2::new(width, f32::INFINITY), |ui| {
                    widgets::menu_frame(ui, tokens, width, |ui| {
                        editor_view::projects_menu(ui, &lists.projects, &ProjectId::new("personal"))
                    });
                });
            });
            ui.add_space(theme::SPACE_10);
            ui.vertical(|ui| {
                ui.label(theme::TYPE_META.rich("Labels, two checked", color));
                ui.add_space(theme::SPACE_4);
                ui.allocate_ui(Vec2::new(width, f32::INFINITY), |ui| {
                    widgets::menu_frame(ui, tokens, width, |ui| {
                        editor_view::labels_menu(ui, &lists.labels, &labels)
                    });
                });
            });
            for (index, (name, recurring)) in [
                ("Date picker", false),
                ("Recurring task, invalid time", true),
            ]
            .into_iter()
            .enumerate()
            {
                ui.add_space(theme::SPACE_10);
                ui.vertical(|ui| {
                    ui.label(theme::TYPE_META.rich(name, color));
                    ui.add_space(theme::SPACE_4);
                    ui.push_id(("gallery-picker", index), |ui| {
                        ui.allocate_ui(Vec2::new(PICKER_WIDTH, f32::INFINITY), |ui| {
                            picker::picker_ui(
                                ui,
                                &mut self.pickers[index],
                                &PickerContext {
                                    i18n: &self.i18n,
                                    today,
                                    start_day: lists.start_day,
                                    selected,
                                    recurring,
                                },
                            );
                        });
                    });
                });
            }
        });
        ui.add_space(theme::SPACE_6);
        ui.horizontal(|ui| {
            for (index, priority) in [Priority::P1, Priority::P2, Priority::P3, Priority::P4]
                .into_iter()
                .enumerate()
            {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(40.0, theme::FIELD_HEIGHT), Sense::hover());
                let state = if index == 2 {
                    State::HOVERED
                } else {
                    State::REST
                };
                editor_view::paint_priority_button(ui, rect, priority, index == 0, state);
            }
            ui.label(theme::TYPE_META.rich("Priority: p1 selected, p3 hovered", color));
        });
    }

    fn dialogs(&mut self, ui: &mut Ui) {
        section(ui, "First-run window");
        previews(ui, &mut self.sign_in, &self.i18n);
        section(ui, "Error windows");
        previews(ui, &mut self.errors, &self.i18n);
        section(ui, "Settings window");
        settings_previews(ui, &mut self.settings, &self.i18n);
    }

    fn strings(&self, ui: &mut Ui) {
        section(ui, "Strings");
        let color = &Tokens::of(ui).color;
        Grid::new("strings")
            .spacing([theme::SPACE_8, theme::SPACE_3])
            .show(ui, |ui| {
                for msg in Msg::ALL {
                    ui.label(theme::TYPE_META.rich(msg.id(), color.text_muted));
                    let text = self.i18n.text_args(msg, &Msg::sample_args());
                    ui.label(theme::TYPE_CONTROL.rich(text, color.text));
                    ui.end_row();
                }
            });
    }
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let tokens = Tokens::of(ui);
        ui.painter()
            .rect_filled(ui.max_rect(), CornerRadius::ZERO, tokens.color.surface);
        Frame::NONE
            .inner_margin(Margin::same(theme::SPACE_10 as i8))
            .show(ui, |ui| {
                self.top_bar(ui);
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    // Room for the shadows of the dialog previews.
                    ui.add_space(theme::SPACE_4);
                    self.buttons(ui);
                    self.fields(ui);
                    self.recorders(ui);
                    self.switches(ui);
                    self.segmented(ui);
                    self.dropdowns(ui);
                    self.window_parts(ui);
                    self.icons(ui);
                    self.bubbles(ui);
                    self.bubble_menus(ui);
                    self.tray_icons(ui);
                    checkboxes(ui);
                    self.panels(ui);
                    self.editor_lists(ui);
                    self.dialogs(ui);
                    self.strings(ui);
                    tokens_section(ui);
                });
            });
    }
}

fn section(ui: &mut Ui, title: &str) {
    let tokens = Tokens::of(ui);
    ui.add_space(theme::SPACE_10);
    ui.label(theme::TYPE_WINDOW_TITLE.rich(title, tokens.color.text));
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), theme::SPACE_4),
        Sense::hover(),
    );
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(theme::BORDER_WIDTH, tokens.color.hairline),
    );
    ui.add_space(theme::SPACE_4);
}

fn row_label(ui: &mut Ui, text: &str) {
    let color = Tokens::of(ui).color.text_muted;
    ui.allocate_ui(Vec2::new(LABEL_WIDTH, theme::BUTTON_HEIGHT), |ui| {
        ui.set_min_width(LABEL_WIDTH);
        ui.label(theme::TYPE_META.rich(text, color));
    });
}

/// A grid whose columns are Live, Rest, Hover, Pressed, Focus and Disabled.
fn state_table(ui: &mut Ui, id: &str, rows: impl FnOnce(&mut Ui)) {
    let color = Tokens::of(ui).color.text_muted;
    Grid::new(id)
        .spacing([theme::SPACE_8, theme::SPACE_6])
        .show(ui, |ui| {
            ui.label("");
            for column in ["Live", "Rest", "Hover", "Pressed", "Focus", "Disabled"] {
                ui.label(theme::TYPE_META.rich(column, color));
            }
            ui.end_row();
            rows(ui);
        });
}

/// A segmented control with `selected` selected and the item `shown` in `state`.
fn static_segmented(ui: &mut Ui, labels: &[&str], selected: usize, shown: usize, state: State) {
    let item_width = widgets::segmented_item_width(ui, labels.iter().copied());
    let size = Vec2::new(
        item_width * labels.len() as f32 + 2.0 * theme::SEGMENTED_INSET,
        theme::SEGMENTED_HEIGHT,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    widgets::paint_segmented_track(ui.painter(), rect, Tokens::of(ui));
    for (index, label) in labels.iter().enumerate() {
        let item = widgets::segmented_item_rect(rect, item_width, index);
        let item_state = if index == shown { state } else { State::REST };
        widgets::paint_segmented_item(ui, item, label, index == selected, item_state);
    }
}

/// An open dropdown: the closed control, then its list with `selected` checked and `hovered`
/// hovered.
fn static_menu<T>(ui: &mut Ui, options: &[(T, String)], selected: usize, hovered: usize) {
    let tokens = Tokens::of(ui);
    let rows = options.len() as f32 * theme::MENU_ITEM_HEIGHT + 2.0 * theme::MENU_INSET;
    let size = Vec2::new(CONTROL_WIDTH, theme::FIELD_HEIGHT + theme::SPACE_2 + rows);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let control = Rect::from_min_size(rect.min, Vec2::new(CONTROL_WIDTH, theme::FIELD_HEIGHT));
    widgets::paint_dropdown(ui, control, &options[selected].1, State::REST);
    let menu = Rect::from_min_size(
        Pos2::new(rect.left(), control.bottom() + theme::SPACE_2),
        Vec2::new(CONTROL_WIDTH, rows),
    );
    widgets::paint_menu_frame(ui.painter(), menu, tokens);
    for (index, (_, label)) in options.iter().enumerate() {
        let row = Rect::from_min_size(
            menu.min
                + Vec2::new(
                    theme::MENU_INSET,
                    theme::MENU_INSET + index as f32 * theme::MENU_ITEM_HEIGHT,
                ),
            Vec2::new(
                CONTROL_WIDTH - 2.0 * theme::MENU_INSET,
                theme::MENU_ITEM_HEIGHT,
            ),
        );
        let state = if index == hovered {
            State::HOVERED
        } else {
            State::REST
        };
        widgets::paint_menu_item(ui, row, label, 0.0, index == selected, state);
    }
}

/// Dialog previews, two per row.
fn previews(ui: &mut Ui, dialogs: &mut [(&'static str, Dialog)], i18n: &I18n) {
    let color = Tokens::of(ui).color.text_muted;
    let column = Vec2::new(theme::DIALOG_WIDTH, f32::INFINITY);
    for pair in dialogs.chunks_mut(2) {
        ui.horizontal_top(|ui| {
            for (name, dialog) in pair {
                ui.allocate_ui_with_layout(column, Layout::top_down(Align::Min), |ui| {
                    ui.label(theme::TYPE_META.rich(*name, color));
                    ui.add_space(theme::SPACE_4);
                    dialog.preview(ui, i18n, name);
                });
                ui.add_space(theme::WINDOW_MARGIN);
            }
        });
    }
}

/// The settings window's states (lot 9 decision): at rest, recording, a refused hotkey, the sign-out
/// confirmation and the failures.
fn settings_samples() -> Vec<(&'static str, SettingsView)> {
    let rest = SettingsView::new(Settings::default(), "a1b2".to_owned());
    let with = |change: fn(&mut SettingsView)| {
        let mut view = rest.clone();
        change(&mut view);
        view
    };
    vec![
        ("At rest", rest.clone()),
        ("Recording a hotkey", with(|view| view.recording = true)),
        (
            "Hotkey refused by the OS",
            with(|view| view.hotkey_taken = Some("Ctrl+Shift+K".to_owned())),
        ),
        (
            "Sign-out confirmation, 3 unsent changes",
            with(|view| {
                view.sign_out = SignOut::Confirm;
                view.unsent = 3;
            }),
        ),
        (
            "Sign-out confirmation, nothing unsent",
            with(|view| view.sign_out = SignOut::Confirm),
        ),
        (
            "Settings not saved",
            with(|view| {
                view.save_error =
                    Some("cannot write settings.toml: Access is denied. (os error 5)".to_owned());
            }),
        ),
        (
            "Start at login and sign-out refused",
            with(|view| {
                view.start_at_login_error = Some("Access is denied. (os error 5)".to_owned());
                view.sign_out =
                    SignOut::Failed("Platform secure storage failure: locked".to_owned());
            }),
        ),
        (
            "Demo",
            with(|view| {
                view.demo = true;
                view.logs = false;
                view.token_tail = "demo".to_owned();
            }),
        ),
    ]
}

/// Settings window previews, two per row.
fn settings_previews(ui: &mut Ui, samples: &mut [(&'static str, SettingsView)], i18n: &I18n) {
    let color = Tokens::of(ui).color.text_muted;
    let column = Vec2::new(theme::SETTINGS_WIDTH, f32::INFINITY);
    for pair in samples.chunks_mut(2) {
        ui.horizontal_top(|ui| {
            for (name, view) in pair {
                ui.allocate_ui_with_layout(column, Layout::top_down(Align::Min), |ui| {
                    ui.label(theme::TYPE_META.rich(*name, color));
                    ui.add_space(theme::SPACE_4);
                    SettingsWindow::preview(view, ui, i18n, name);
                });
                ui.add_space(theme::WINDOW_MARGIN);
            }
        });
    }
}

/// The moment of the panel previews, fixed so that they do not change.
fn sample_now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2025, 12, 15, 14, 10, 0)
        .single()
        .unwrap_or_default()
}

/// The demo's tasks, with changes queued 30 s before `sample_now` when `queued`.
fn sample_lists(queued: bool) -> Option<Arc<Lists>> {
    let now = sample_now();
    let lists = demo::sample_store(now, "en").and_then(|mut store| {
        if queued {
            let ago = now - TimeDelta::seconds(30);
            let rename = TaskFields {
                content: Some("Call the dentist to move the appointment to Friday".to_owned()),
                ..TaskFields::default()
            };
            let due = TaskFields {
                due: Some(DueChange::Text {
                    text: "friday 5pm".to_owned(),
                }),
                ..TaskFields::default()
            };
            for change in [
                Change::QuickAdd("Buy milk tomorrow 8am #Home".to_owned()),
                Change::QuickAdd("Renew the car insurance p2".to_owned()),
                Change::Update(TaskId::new("demo-3"), rename),
                Change::Update(TaskId::new("demo-0"), due),
            ] {
                store
                    .enqueue(change, ago)
                    .map_err(|err| format!("cannot queue a sample change: {err}"))?;
            }
        }
        store
            .lists(now)
            .map_err(|err| format!("cannot read the sample lists: {err}"))
    });
    match lists {
        Ok(lists) => Some(Arc::new(lists)),
        Err(err) => {
            error!("gallery: {err}");
            None
        }
    }
}

/// The task `id` in the lists.
fn find_task(lists: &Lists, id: &TaskId) -> Option<TaskRow> {
    lists
        .today
        .overdue
        .iter()
        .chain(&lists.today.today)
        .chain(lists.upcoming.iter().flat_map(|day| &day.tasks))
        .find(|task| task.id == *id)
        .cloned()
}

/// Failed changes of the demo's tasks: two tasks with one change each and a change behind, and a
/// quick-add Todoist may have created.
fn sample_failed(now: DateTime<Utc>) -> Vec<FailedChange> {
    let change = |id, task: &str, title: &str, change, error| FailedChange {
        id: OperationId::new(id),
        task_id: TaskId::new(task),
        task: Some(title.to_owned()),
        change,
        error,
        maybe_applied: false,
        failed_at: now,
    };
    let refused = |message: &str| Some(FailureReason::Refused(message.to_owned()));
    vec![
        change(
            1,
            "demo-1",
            "Renew passport photos",
            QueuedChange::Move {
                project_id: ProjectId::new("archive-2025"),
            },
            refused("Project not found"),
        ),
        change(
            2,
            "demo-1",
            "Renew passport photos",
            QueuedChange::Update(TaskFields {
                content: Some("Renew passport photos".to_owned()),
                due: Some(DueChange::Date {
                    date: NaiveDate::from_ymd_opt(2025, 12, 19).unwrap_or_default(),
                }),
                ..TaskFields::default()
            }),
            None,
        ),
        change(
            3,
            "demo-6",
            "Buy oat milk",
            QueuedChange::Close,
            refused("Task not found"),
        ),
        FailedChange {
            maybe_applied: true,
            ..change(
                4,
                "local-1",
                "Book the dentist friday 4pm #Personal",
                QueuedChange::QuickAdd {
                    text: "Book the dentist friday 4pm #Personal".to_owned(),
                },
                refused("unexpected answer: HTTP 502"),
            )
        },
    ]
}

/// The panel in its states.
fn panel_samples() -> Vec<PanelSample> {
    let timezone = chrono_tz::UTC;
    let full = sample_lists(false);
    let queued = sample_lists(true);
    let with_failed = full.as_ref().map(|full| {
        Arc::new(Lists {
            failed: sample_failed(sample_now()),
            ..(**full).clone()
        })
    });
    let all_clear = full.as_ref().map(|full| {
        Arc::new(Lists {
            today: TodayView::default(),
            ..(**full).clone()
        })
    });
    let nothing_due = full.as_ref().map(|full| {
        Arc::new(Lists {
            today: TodayView::default(),
            upcoming: full
                .upcoming
                .iter()
                .map(|day| bubble_core::UpcomingDay {
                    day: day.day,
                    tasks: Vec::new(),
                })
                .collect(),
            ..(**full).clone()
        })
    });
    let footer = |snapshot: Snapshot, syncing_for| {
        panel_view::footer_status(&snapshot, syncing_for, timezone)
    };
    let snapshot = Snapshot {
        auth: Auth::SignedIn,
        syncing: false,
        offline: false,
        last_synced_at: Utc.with_ymd_and_hms(2025, 12, 15, 14, 5, 0).single(),
        last_error: None,
        badge_count: 7,
        queued: 0,
        failed: 0,
    };
    let sample = |name, lists: Option<Arc<Lists>>, footer, tab| PanelSample {
        name,
        lists,
        footer,
        state: PanelState::new(tab),
        offline: false,
        completing: Vec::new(),
        keep_editor: None,
        keep_failed: false,
        surface: Surface::Panel,
    };
    let with_draft = |mut sample: PanelSample, draft: &str| {
        sample.state.draft = draft.to_owned();
        sample
    };
    vec![
        sample(
            "Today, synced",
            full.clone(),
            footer(snapshot.clone(), None),
            Tab::Today,
        ),
        sample(
            "Upcoming, syncing for over 1 s",
            full,
            footer(
                Snapshot {
                    syncing: true,
                    ..snapshot.clone()
                },
                Some(Duration::from_secs(2)),
            ),
            Tab::Upcoming,
        ),
        PanelSample {
            offline: true,
            completing: vec![(TaskId::new("demo-4"), RowPhase::Struck)],
            ..with_draft(
                sample(
                    "Offline: changes waiting, a due date to parse, a task completing, a draft",
                    queued,
                    footer(
                        Snapshot {
                            offline: true,
                            queued: 4,
                            ..snapshot.clone()
                        },
                        None,
                    ),
                    Tab::Today,
                ),
                "Pick up the parcel at 6pm",
            )
        },
        PanelSample {
            keep_editor: Some(TaskId::new("demo-3")),
            ..sample(
                "Editing a task, with failed changes",
                with_failed.clone(),
                footer(snapshot.clone(), None),
                Tab::Today,
            )
        },
        PanelSample {
            keep_failed: true,
            ..sample(
                "Failed changes list",
                with_failed,
                footer(snapshot.clone(), None),
                Tab::Today,
            )
        },
        sample(
            "Today all clear, offline",
            all_clear,
            footer(
                Snapshot {
                    offline: true,
                    ..snapshot.clone()
                },
                None,
            ),
            Tab::Today,
        ),
        sample(
            "Upcoming with nothing due, token refused",
            nothing_due,
            footer(
                Snapshot {
                    auth: Auth::Refused,
                    ..snapshot.clone()
                },
                None,
            ),
            Tab::Upcoming,
        ),
        in_overlay(
            sample(
                "Hotkey overlay, the keyboard on a row",
                sample_lists(false),
                footer(snapshot.clone(), None),
                Tab::Today,
            ),
            Nav::on_row(TaskId::new("demo-3")),
        ),
        in_overlay(
            with_draft(
                sample(
                    "Hotkey overlay, the keyboard on the tabs, a draft",
                    sample_lists(false),
                    footer(snapshot.clone(), None),
                    Tab::Upcoming,
                ),
                "Book the train",
            ),
            Nav::in_zone(Zone::Tabs),
        ),
        sample(
            "Before the first sync",
            None,
            footer(
                Snapshot {
                    last_synced_at: None,
                    ..snapshot
                },
                None,
            ),
            Tab::Today,
        ),
    ]
}

/// `sample` in the hotkey overlay, the keyboard navigation at `nav`.
fn in_overlay(mut sample: PanelSample, nav: Nav) -> PanelSample {
    sample.surface = Surface::HotkeyOverlay;
    sample.state.nav = Some(nav);
    sample
}

/// The task checkbox in its states, for each priority.
fn checkboxes(ui: &mut Ui) {
    section(ui, "Checkbox");
    let tokens = Tokens::of(ui);
    let color = tokens.color.text_muted;
    let columns = [
        ("Rest", Check::None, false),
        ("Hover", Check::Preview, false),
        ("Completing", Check::Done, false),
        ("Pending task", Check::None, true),
        ("Pending, hover", Check::Preview, true),
    ];
    Grid::new("checkboxes")
        .spacing([theme::SPACE_8, theme::SPACE_6])
        .show(ui, |ui| {
            ui.label("");
            for (name, _, _) in columns {
                ui.label(theme::TYPE_META.rich(name, color));
            }
            ui.end_row();
            for (name, priority) in [
                ("p1", Priority::P1),
                ("p2", Priority::P2),
                ("p3", Priority::P3),
                ("p4", Priority::P4),
            ] {
                row_label(ui, name);
                for (_, check, dashed) in columns {
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::splat(theme::CHECKBOX_SIZE + 2.0 * theme::SPACE_2),
                        Sense::hover(),
                    );
                    // A pending task has no priority yet: its ring is p4's.
                    let shown = if dashed { Priority::P4 } else { priority };
                    panel_view::paint_checkbox(
                        ui.painter(),
                        rect.center(),
                        &CheckboxLook {
                            priority: shown,
                            dashed,
                            check,
                        },
                        tokens,
                    );
                }
                ui.end_row();
            }
        });
}

fn sign_in_samples() -> Vec<(&'static str, Dialog)> {
    let token = "0123456789abcdef0123456789abcdef01234567".to_owned();
    let form = |token: &str, error: Option<SignInFailure>, checking: bool| SignInForm {
        token: token.to_owned(),
        error,
        checking,
        ..SignInForm::default()
    };
    [
        ("Empty", SignInForm::default()),
        (
            "Todoist refused the token",
            form(&token, Some(SignInFailure::Refused), false),
        ),
        ("Checking", form(&token, None, true)),
        (
            "Todoist unreachable",
            form(&token, Some(SignInFailure::Unreachable), false),
        ),
        (
            "Other error",
            form(
                &token,
                Some(SignInFailure::Other(
                    "HTTP 500 Internal Server Error".to_owned(),
                )),
                false,
            ),
        ),
        ("After a refusal", SignInForm::after_refusal()),
    ]
    .into_iter()
    .map(|(name, form)| (name, Dialog::new(Content::SignIn(form))))
    .collect()
}

fn error_samples() -> Vec<(&'static str, Dialog)> {
    let settings_path = if cfg!(windows) {
        r"C:\Users\you\AppData\Roaming\todoist-bubble\config\settings.toml"
    } else {
        "/home/you/.config/todoist-bubble/settings.toml"
    };
    [
        (
            "Keyring",
            ErrorText::keyring(
                "Platform secure storage failure: the keyring is locked".to_owned(),
            ),
        ),
        (
            "Settings",
            ErrorText::settings(
                Path::new(settings_path),
                "TOML parse error at line 5, column 9: unknown variant `blue`, expected one of `system`, `light`, `dark`".to_owned(),
            ),
        ),
        ("Engine stopped", ErrorText::engine_stopped()),
        (
            "Other",
            ErrorText::other("cannot open the cache cache.sqlite3: disk full".to_owned()),
        ),
    ]
    .into_iter()
    .map(|(name, text)| (name, Dialog::new(Content::Error(text))))
    .collect()
}

/// Every token of docs/design.md.
fn tokens_section(ui: &mut Ui) {
    let current = Tokens::of(ui);
    let color = &current.color;

    section(ui, "Palette");
    Grid::new("palette")
        .spacing([theme::SPACE_8, theme::SPACE_2])
        .show(ui, |ui| {
            ui.label("");
            for mode in [Mode::Light, Mode::Dark] {
                ui.label(theme::TYPE_META.rich(format!("{mode:?}"), color.text_muted));
                ui.label("");
            }
            ui.end_row();
            for (name, pick) in PALETTE {
                ui.label(theme::TYPE_CONTROL.rich(name, color.text));
                for mode in [Mode::Light, Mode::Dark] {
                    let swatch = pick(&mode.tokens().color);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 20.0), Sense::hover());
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(theme::RADIUS_INNER),
                        swatch,
                        Stroke::new(theme::BORDER_WIDTH, color.hairline),
                        StrokeKind::Outside,
                    );
                    ui.label(theme::TYPE_META.rich(hex(swatch), color.text_muted));
                }
                ui.end_row();
            }
        });
    ui.add_space(theme::SPACE_4);
    ui.horizontal(|ui| {
        for mode in [Mode::Light, Mode::Dark] {
            let tokens = mode.tokens();
            ui.label(theme::TYPE_META.rich(
                format!(
                    "checkbox_fill_opacity, {mode:?}: {}",
                    tokens.checkbox_fill_opacity
                ),
                color.text_muted,
            ));
            ui.add_space(theme::SPACE_8);
        }
        for priority in [
            color.priority_1,
            color.priority_2,
            color.priority_3,
            color.priority_4,
        ] {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::splat(theme::CHECKBOX_SIZE), Sense::hover());
            let radius = theme::CHECKBOX_SIZE / 2.0 - theme::BORDER_WIDTH;
            if priority != color.priority_4 {
                ui.painter().circle_filled(
                    rect.center(),
                    radius,
                    priority.gamma_multiply(current.checkbox_fill_opacity),
                );
            }
            ui.painter()
                .circle_stroke(rect.center(), radius, Stroke::new(1.5, priority));
        }
    });

    section(ui, "Typography");
    let types: [(&str, TypeToken); 8] = [
        ("type_window_title", theme::TYPE_WINDOW_TITLE),
        ("type_quick_add", theme::TYPE_QUICK_ADD),
        ("type_task", theme::TYPE_TASK),
        ("type_control", theme::TYPE_CONTROL),
        ("type_section", theme::TYPE_SECTION),
        ("type_meta", theme::TYPE_META),
        ("type_meta_strong", theme::TYPE_META_STRONG),
        ("type_badge", theme::TYPE_BADGE),
    ];
    Grid::new("types")
        .spacing([theme::SPACE_8, theme::SPACE_2])
        .show(ui, |ui| {
            for (name, token) in types {
                ui.label(theme::TYPE_META.rich(
                    format!(
                        "{name} {}/{} {:?}",
                        token.size, token.line_height, token.weight
                    ),
                    color.text_muted,
                ));
                ui.label(token.rich(
                    "Réunion d'équipe demain à 9 h · Buy milk 0123456789 99+",
                    color.text,
                ));
                ui.end_row();
            }
        });

    section(ui, "Spacing");
    let spaces = [
        theme::SPACE_1,
        theme::SPACE_2,
        theme::SPACE_3,
        theme::SPACE_4,
        theme::SPACE_5,
        theme::SPACE_6,
        theme::SPACE_7,
        theme::SPACE_8,
        theme::SPACE_9,
        theme::SPACE_10,
    ];
    Grid::new("spacing")
        .spacing([theme::SPACE_8, theme::SPACE_2])
        .show(ui, |ui| {
            for (index, space) in spaces.into_iter().enumerate() {
                ui.label(
                    theme::TYPE_META
                        .rich(format!("space_{} = {space}", index + 1), color.text_muted),
                );
                let (rect, _) = ui.allocate_exact_size(Vec2::new(space, 12.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::ZERO, color.accent);
                ui.end_row();
            }
        });

    section(ui, "Radius");
    ui.horizontal(|ui| {
        for (name, radius) in [
            ("radius_round", theme::RADIUS_ROUND),
            ("radius_window", theme::RADIUS_WINDOW),
            ("radius_menu", theme::RADIUS_MENU),
            ("radius_control", theme::RADIUS_CONTROL),
            ("radius_inner", theme::RADIUS_INNER),
        ] {
            ui.vertical(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 36.0), Sense::hover());
                ui.painter().rect(
                    rect,
                    CornerRadius::same(radius),
                    color.surface_sunken,
                    Stroke::new(theme::BORDER_WIDTH, color.border_control),
                    StrokeKind::Inside,
                );
                ui.label(theme::TYPE_META.rich(name, color.text_muted));
            });
            ui.add_space(theme::SPACE_8);
        }
    });

    section(ui, "Elevation and bubble sizes");
    ui.add_space(theme::SPACE_4);
    ui.horizontal(|ui| {
        let shadows = [
            ("shadow_window", current.shadow.window, theme::RADIUS_WINDOW),
            (
                "shadow_overlay",
                current.shadow.overlay,
                theme::RADIUS_WINDOW,
            ),
            ("shadow_menu", current.shadow.menu, theme::RADIUS_MENU),
        ];
        for (name, layers, radius) in shadows {
            ui.vertical(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(120.0, 72.0), Sense::hover());
                let corner = CornerRadius::same(radius);
                for layer in layers {
                    ui.painter().add(Shape::from(layer.as_shape(rect, corner)));
                }
                ui.painter().rect(
                    rect,
                    corner,
                    color.surface_raised,
                    Stroke::new(theme::BORDER_WIDTH, color.hairline),
                    StrokeKind::Inside,
                );
                ui.add_space(theme::SPACE_4);
                ui.label(theme::TYPE_META.rich(name, color.text_muted));
            });
            ui.add_space(theme::WINDOW_MARGIN);
        }
        for (name, disc, shadow) in [
            (
                "shadow_bubble, S",
                theme::BUBBLE_DISC_S,
                current.shadow.bubble,
            ),
            (
                "shadow_bubble, M",
                theme::BUBBLE_DISC_M,
                current.shadow.bubble,
            ),
            (
                "shadow_bubble, L",
                theme::BUBBLE_DISC_L,
                current.shadow.bubble,
            ),
            (
                "shadow_bubble_hover, M",
                theme::BUBBLE_DISC_M,
                current.shadow.bubble_hover,
            ),
        ] {
            ui.vertical(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(disc), Sense::hover());
                for layer in shadow {
                    ui.painter().add(Shape::from(
                        layer.as_shape(rect, CornerRadius::same(theme::RADIUS_ROUND)),
                    ));
                }
                ui.painter()
                    .circle_filled(rect.center(), disc / 2.0, color.accent);
                widgets::paint_icon(
                    ui.painter(),
                    rect.center(),
                    icon::CHECK,
                    disc / 2.0,
                    color.on_accent,
                );
                ui.add_space(theme::SPACE_4);
                ui.label(theme::TYPE_META.rich(format!("{name} {disc}"), color.text_muted));
            });
            ui.add_space(theme::SPACE_10);
        }
    });

    section(ui, "Sizes");
    let sizes = [
        ("quick_add_height", theme::QUICK_ADD_HEIGHT),
        ("quick_add_height_overlay", theme::QUICK_ADD_HEIGHT_OVERLAY),
        ("tab_bar_height", theme::TAB_BAR_HEIGHT),
        ("footer_height", theme::FOOTER_HEIGHT),
        ("settings_row_height", theme::SETTINGS_ROW_HEIGHT),
        ("settings_width", theme::SETTINGS_WIDTH),
        ("hotkey_field_width", theme::HOTKEY_FIELD_WIDTH),
        ("log_level_width", theme::LOG_LEVEL_WIDTH),
        ("button_height", theme::BUTTON_HEIGHT),
        ("button_height_compact", theme::BUTTON_HEIGHT_COMPACT),
        ("button_padding_x", theme::BUTTON_PADDING_X),
        ("field_height", theme::FIELD_HEIGHT),
        ("field_padding_x", theme::FIELD_PADDING_X),
        ("checkbox_size", theme::CHECKBOX_SIZE),
        ("switch_width", theme::SWITCH_WIDTH),
        ("switch_height", theme::SWITCH_HEIGHT),
        ("switch_knob", theme::SWITCH_KNOB),
        ("segmented_height", theme::SEGMENTED_HEIGHT),
        ("segmented_inset", theme::SEGMENTED_INSET),
        ("menu_item_height", theme::MENU_ITEM_HEIGHT),
        ("menu_inset", theme::MENU_INSET),
        ("close_button_size", theme::CLOSE_BUTTON_SIZE),
        ("icon_size", theme::ICON_SIZE),
        ("icon_size_footer", theme::ICON_SIZE_FOOTER),
        ("icon_size_meta", theme::ICON_SIZE_META),
        ("icon_size_meta_small", theme::ICON_SIZE_META_SMALL),
        ("panel_width", theme::PANEL_SIZE[0]),
        ("panel_height", theme::PANEL_SIZE[1]),
        ("panel_min_width", theme::PANEL_MIN_SIZE[0]),
        ("panel_min_height", theme::PANEL_MIN_SIZE[1]),
        ("panel_gap", theme::PANEL_GAP),
        ("resize_band", theme::RESIZE_BAND),
        ("tab_underline", theme::TAB_UNDERLINE),
        ("checkbox_ring_width", theme::CHECKBOX_RING_WIDTH),
        ("empty_state_padding_y", theme::EMPTY_STATE_PADDING_Y),
        ("bubble_margin", theme::BUBBLE_MARGIN),
        ("bubble_mark_ratio", theme::BUBBLE_MARK_RATIO),
        ("bubble_pressed_darken", theme::BUBBLE_PRESSED_DARKEN),
        ("badge_height_s", theme::BADGE_HEIGHT_S),
        ("badge_height_m", theme::BADGE_HEIGHT_M),
        ("badge_height_l", theme::BADGE_HEIGHT_L),
        ("badge_padding_x", theme::BADGE_PADDING_X),
        ("badge_offset", theme::BADGE_OFFSET),
        ("footer_button_height", theme::FOOTER_BUTTON_HEIGHT),
        ("field_button_width", theme::FIELD_BUTTON_SIZE[0]),
        ("field_button_height", theme::FIELD_BUTTON_SIZE[1]),
        ("selected_border_width", theme::SELECTED_BORDER_WIDTH),
        ("menu_checkbox_size", theme::MENU_CHECKBOX_SIZE),
        ("menu_check_mark_size", theme::MENU_CHECK_MARK_SIZE),
        ("menu_max_height", theme::MENU_MAX_HEIGHT),
        ("description_min_lines", theme::DESCRIPTION_MIN_LINES as f32),
        ("description_max_lines", theme::DESCRIPTION_MAX_LINES as f32),
        ("picker_cell_width", theme::PICKER_CELL_WIDTH),
        ("picker_weekday_height", theme::PICKER_WEEKDAY_HEIGHT),
        ("status_dot_size", theme::STATUS_DOT_SIZE),
        ("status_dot_offset", theme::STATUS_DOT_OFFSET),
        ("mark_ring_width", theme::MARK_RING_WIDTH),
        ("motion_open", theme::MOTION_OPEN),
        ("motion_close", theme::MOTION_CLOSE),
        ("motion_open_scale", theme::MOTION_OPEN_SCALE),
        ("border_width", theme::BORDER_WIDTH),
        ("focus_ring_width", theme::FOCUS_RING_WIDTH),
        ("hover_mix", theme::HOVER_MIX),
        ("pressed_mix", theme::PRESSED_MIX),
        ("disabled_opacity", theme::DISABLED_OPACITY),
    ];
    Grid::new("sizes")
        .spacing([theme::SPACE_8, theme::SPACE_1])
        .show(ui, |ui| {
            for (index, (name, value)) in sizes.into_iter().enumerate() {
                ui.label(theme::TYPE_META.rich(format!("{name} = {value}"), color.text_muted));
                if index % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    ui.add_space(theme::SPACE_10);
}

/// A palette token: its name and how to read it.
type PaletteToken = (&'static str, fn(&Palette) -> Color32);

/// The palette tokens, by name.
const PALETTE: [PaletteToken; 22] = [
    ("surface", |p| p.surface),
    ("surface_sunken", |p| p.surface_sunken),
    ("surface_raised", |p| p.surface_raised),
    ("hairline", |p| p.hairline),
    ("border_control", |p| p.border_control),
    ("text", |p| p.text),
    ("text_muted", |p| p.text_muted),
    ("accent", |p| p.accent),
    ("on_accent", |p| p.on_accent),
    ("priority_1", |p| p.priority_1),
    ("priority_2", |p| p.priority_2),
    ("priority_3", |p| p.priority_3),
    ("priority_4", |p| p.priority_4),
    ("date_overdue", |p| p.date_overdue),
    ("date_today", |p| p.date_today),
    ("date_tomorrow", |p| p.date_tomorrow),
    ("date_week", |p| p.date_week),
    ("badge", |p| p.badge),
    ("on_badge", |p| p.on_badge),
    ("status_offline", |p| p.status_offline),
    ("status_failed", |p| p.status_failed),
    ("danger", |p| p.danger),
];

fn hex(color: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_codes_read_back() {
        assert_eq!(hex(theme::LIGHT.color.accent), "#2B2926");
        assert_eq!(hex(theme::DARK.color.surface_raised), "#262421");
    }
}

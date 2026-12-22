//! The settings window (docs/specs.md, section 4.9; lot 9 decisions): a `FramedWindow` 480 px wide,
//! centered on the monitor under the pointer, with four groups of 40 px rows: Account, General,
//! Appearance and Advanced. Every change goes to the owner at once as an action; the owner applies
//! it, writes `settings.toml` and gives the window the settings back, so that a change the OS
//! refuses shows as it was.

use bubble_core::{BubbleSize, Language, LogLevel, Settings, Theme};
use eframe::egui::{
    self, Align, Event, FontSelection, Key, Label, Layout, Pos2, Rect, Role, Sense, Stroke, Ui,
    UiBuilder, Vec2, ViewportBuilder, WidgetInfo, WidgetText,
};
use todoist_api::ApiToken;
use tracing::debug;

use crate::dialog::{FramedWindow, Placement};
use crate::hotkey::{Held, Hotkey};
use crate::i18n::{I18n, Msg};
use crate::platform::{self, Platform};
use crate::theme::{
    BORDER_WIDTH, BUTTON_PADDING_X, FIELD_HEIGHT, HOTKEY_FIELD_WIDTH, LOG_LEVEL_WIDTH,
    SETTINGS_PADDING, SETTINGS_ROW_HEIGHT, SETTINGS_WIDTH, SPACE_2, SPACE_4, SPACE_5, SPACE_8,
    TYPE_CONTROL, TYPE_META, TYPE_SECTION, Tokens,
};
use crate::widgets::{self, Button, Dropdown, Segmented, State, Switch, TextButton};

/// The dots before the token's last characters.
const TOKEN_MASK: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";
/// How many of the token's last characters show.
const TOKEN_TAIL: usize = 4;

/// The token's last characters, which the API token row shows after the mask.
pub fn token_tail(token: &ApiToken) -> String {
    let chars: Vec<char> = token.expose().chars().collect();
    chars[chars.len().saturating_sub(TOKEN_TAIL)..]
        .iter()
        .collect()
}

/// The window's title in the taskbar: "Settings – Bubble for Todoist".
pub fn title(i18n: &I18n) -> String {
    format!(
        "{}{}",
        i18n.text(Msg::SettingsTitle),
        platform::SETTINGS_TITLE_SUFFIX
    )
}

/// Where Sign out stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SignOut {
    #[default]
    Rest,
    /// The row asks to confirm.
    Confirm,
    /// Confirmed: the engine deletes the token once its request in flight ends.
    Running,
    /// The keyring kept the token: nothing changed.
    Failed(String),
}

/// What the window shows. The owner sets the settings, the unsent changes and the errors it
/// knows of; the window keeps the rest.
#[derive(Clone, Debug)]
pub struct SettingsView {
    pub settings: Settings,
    /// The token's last characters.
    pub token_tail: String,
    /// `--demo`: Replace and Sign out are disabled.
    pub demo: bool,
    /// The Open logs folder row shows: not in `--demo`, which writes no logs.
    pub logs: bool,
    /// The queued and failed changes Sign out would drop.
    pub unsent: u32,
    /// The hotkey the OS refused, at startup or when recorded.
    pub hotkey_taken: Option<String>,
    pub start_at_login_error: Option<String>,
    /// Why `settings.toml` could not be written, until it can.
    pub save_error: Option<String>,
    pub recording: bool,
    pub sign_out: SignOut,
}

impl SettingsView {
    pub fn new(settings: Settings, token_tail: String) -> Self {
        Self {
            settings,
            token_tail,
            demo: false,
            logs: true,
            unsent: 0,
            hotkey_taken: None,
            start_at_login_error: None,
            save_error: None,
            recording: false,
            sign_out: SignOut::Rest,
        }
    }
}

/// What the user did.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsAction {
    /// The hotkey field started (`true`) or stopped recording: the current hotkey stops working
    /// while it records.
    Record(bool),
    Hotkey(Hotkey),
    StartAtLogin(bool),
    ShowBubble(bool),
    BubbleSize(BubbleSize),
    Theme(Theme),
    Language(Language),
    LogLevel(LogLevel),
    ReplaceToken,
    /// Confirmed.
    SignOut,
    OpenLogs,
    Close,
}

pub struct SettingsWindow {
    pub view: SettingsView,
    window: FramedWindow,
}

impl SettingsWindow {
    pub fn new(view: SettingsView) -> Self {
        Self {
            view,
            window: FramedWindow::new(SETTINGS_WIDTH, SETTINGS_PADDING, Placement::Pointer),
        }
    }

    /// The window, centered on the monitor under the pointer.
    pub fn viewport_builder(
        &mut self,
        i18n: &I18n,
        platform: Option<&Platform>,
    ) -> ViewportBuilder {
        self.window.viewport_builder(&title(i18n), platform)
    }

    /// Draws the window into `ui`, which covers it; returns what the user did.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        platform: Option<&Platform>,
        i18n: &I18n,
    ) -> Vec<SettingsAction> {
        let mut actions = Vec::new();
        let (escape, focused) =
            ui.input(|input| (input.key_pressed(Key::Escape), input.viewport().focused));
        // Esc closes an open list first: read before the list sees it.
        let popup_open = egui::Popup::is_any_open(ui.ctx());
        let super_down = platform.is_some_and(Platform::super_down);
        let view = &mut self.view;
        let output = self
            .window
            .show(ui, platform, &i18n.text(Msg::Close), |ui, _| {
                if view.recording {
                    record(ui, view, super_down, &mut actions);
                }
                content(ui, view, i18n, &mut actions)
            });
        if output.close {
            stop_recording(view, &mut actions);
            actions.push(SettingsAction::Close);
            return actions;
        }
        let Some(recorder) = output.inner else {
            return actions;
        };
        if view.recording {
            let pressed_elsewhere = ui.input(|input| {
                input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| !recorder.contains(pos))
            });
            if escape || pressed_elsewhere || focused == Some(false) {
                debug!("hotkey recording cancelled");
                stop_recording(view, &mut actions);
            }
        } else if escape && !popup_open {
            actions.push(SettingsAction::Close);
        }
        actions
    }

    /// Draws `view` in the window's frame at the cursor of `ui`, as the gallery shows it. Actions
    /// are ignored.
    pub fn preview(view: &mut SettingsView, ui: &mut Ui, i18n: &I18n, id_salt: &str) {
        FramedWindow::preview(
            SETTINGS_WIDTH,
            SETTINGS_PADDING,
            ui,
            &i18n.text(Msg::Close),
            id_salt,
            |ui| {
                content(ui, view, i18n, &mut Vec::new());
            },
        );
    }
}

fn stop_recording(view: &mut SettingsView, actions: &mut Vec<SettingsAction>) {
    if view.recording {
        view.recording = false;
        actions.push(SettingsAction::Record(false));
    }
}

/// While the hotkey field records: the first key pressed with Ctrl, Alt or Super, or a function
/// key, becomes the hotkey. `Esc` is left to the caller, which cancels.
fn record(ui: &Ui, view: &mut SettingsView, super_down: bool, actions: &mut Vec<SettingsAction>) {
    let events = ui.input(|input| input.events.clone());
    for event in events {
        let Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat: false,
            modifiers,
        } = event
        else {
            continue;
        };
        if key == Key::Escape {
            return;
        }
        let held = Held {
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
            super_: super_down,
        };
        if let Some(hotkey) = Hotkey::recorded(held, key, physical_key) {
            debug!("hotkey {} recorded", hotkey.text());
            // Taken here, so that it does not click the field it was typed in.
            ui.input_mut(|input| input.consume_key(modifiers, key));
            view.recording = false;
            view.settings.hotkey = hotkey.text().to_owned();
            actions.push(SettingsAction::Hotkey(hotkey));
            return;
        }
    }
}

/// The window's content; returns the hotkey field, which a press elsewhere leaves.
fn content(
    ui: &mut Ui,
    view: &mut SettingsView,
    i18n: &I18n,
    actions: &mut Vec<SettingsAction>,
) -> Rect {
    let tokens = Tokens::of(ui);
    widgets::heading(ui, &i18n.text(Msg::SettingsTitle));
    if let Some(error) = &view.save_error {
        ui.add_space(SPACE_2);
        meta_line(
            ui,
            &i18n.text_with(Msg::SettingsSaveFailed, &[("error", error)]),
        );
    }

    group_title(ui, &i18n.text(Msg::SettingsAccount));
    row(ui, Some(&i18n.text(Msg::SettingsToken)), None, |ui| {
        let replace = ui
            .add_enabled(
                !view.demo,
                Button::secondary(i18n.text(Msg::SettingsReplace)).compact(),
            )
            .clicked();
        ui.add_space(SPACE_4);
        ui.label(TYPE_CONTROL.rich(
            format!("{TOKEN_MASK} {}", view.token_tail),
            tokens.color.text_muted,
        ));
        if replace {
            actions.push(SettingsAction::ReplaceToken);
        }
    });
    sign_out_row(ui, view, i18n, actions);

    group_title(ui, &i18n.text(Msg::SettingsGeneral));
    let taken = view
        .hotkey_taken
        .as_ref()
        .map(|hotkey| i18n.text_with(Msg::SettingsHotkeyTaken, &[("hotkey", hotkey)]));
    let recorder = row(
        ui,
        Some(&i18n.text(Msg::SettingsHotkey)),
        taken.as_deref(),
        |ui| recorder_ui(ui, view, i18n, actions),
    );
    let login_error = view
        .start_at_login_error
        .as_ref()
        .map(|error| i18n.text_with(Msg::SettingsStartAtLoginFailed, &[("error", error)]));
    let label = i18n.text(Msg::SettingsStartAtLogin);
    row(ui, Some(&label), login_error.as_deref(), |ui| {
        let mut on = view.settings.start_with_os;
        if ui.add(Switch::new(&mut on, label.clone())).changed() {
            view.settings.start_with_os = on;
            actions.push(SettingsAction::StartAtLogin(on));
        }
    });
    let label = i18n.text(Msg::SettingsShowBubble);
    row(ui, Some(&label), None, |ui| {
        let mut on = view.settings.show_bubble;
        if ui.add(Switch::new(&mut on, label.clone())).changed() {
            view.settings.show_bubble = on;
            actions.push(SettingsAction::ShowBubble(on));
        }
    });

    group_title(ui, &i18n.text(Msg::SettingsAppearance));
    row(ui, Some(&i18n.text(Msg::SettingsBubbleSize)), None, |ui| {
        let options = [
            (BubbleSize::S, "S".to_owned()),
            (BubbleSize::M, "M".to_owned()),
            (BubbleSize::L, "L".to_owned()),
        ];
        let mut size = view.settings.bubble_size;
        if ui
            .add(Segmented::new("bubble-size", &mut size, &options))
            .changed()
        {
            view.settings.bubble_size = size;
            actions.push(SettingsAction::BubbleSize(size));
        }
    });
    row(ui, Some(&i18n.text(Msg::SettingsTheme)), None, |ui| {
        let options = [
            (Theme::System, i18n.text(Msg::SettingsThemeSystem)),
            (Theme::Light, i18n.text(Msg::SettingsThemeLight)),
            (Theme::Dark, i18n.text(Msg::SettingsThemeDark)),
        ];
        let mut theme = view.settings.theme;
        if ui
            .add(Segmented::new("theme", &mut theme, &options))
            .changed()
        {
            view.settings.theme = theme;
            actions.push(SettingsAction::Theme(theme));
        }
    });
    row(ui, Some(&i18n.text(Msg::SettingsLanguage)), None, |ui| {
        let options = [
            (Language::System, i18n.text(Msg::SettingsLanguageSystem)),
            (Language::English, i18n.text(Msg::SettingsLanguageEn)),
            (Language::French, i18n.text(Msg::SettingsLanguageFr)),
        ];
        let mut language = view.settings.language;
        if ui
            .add(Segmented::new("language", &mut language, &options))
            .changed()
        {
            view.settings.language = language;
            actions.push(SettingsAction::Language(language));
        }
    });

    group_title(ui, &i18n.text(Msg::SettingsAdvanced));
    row(ui, Some(&i18n.text(Msg::SettingsLogLevel)), None, |ui| {
        let options = [
            (LogLevel::Error, "error".to_owned()),
            (LogLevel::Warn, "warn".to_owned()),
            (LogLevel::Info, "info".to_owned()),
            (LogLevel::Debug, "debug".to_owned()),
            (LogLevel::Trace, "trace".to_owned()),
        ];
        let mut level = view.settings.log_level;
        if ui
            .add(Dropdown::new("log-level", &mut level, &options).width(LOG_LEVEL_WIDTH))
            .changed()
        {
            view.settings.log_level = level;
            actions.push(SettingsAction::LogLevel(level));
        }
    });
    if view.logs {
        let button = TextButton::text(i18n.text(Msg::SettingsOpenLogs));
        if text_button_row(ui, button, true, None) {
            actions.push(SettingsAction::OpenLogs);
        }
    }

    ui.add_space(SPACE_8);
    widgets::credit(
        ui,
        &i18n.text_with(
            Msg::SettingsAbout,
            &[
                ("version", env!("CARGO_PKG_VERSION")),
                ("name", widgets::AUTHOR_NAME),
            ],
        ),
    );
    recorder
}

/// A group's title, `space_8` below what comes before.
fn group_title(ui: &mut Ui, text: &str) {
    let color = Tokens::of(ui).color.text;
    ui.add_space(SPACE_8);
    ui.add(Label::new(TYPE_SECTION.rich(text, color)).wrap());
}

/// A line under a row or the title: `type_meta` in `danger`.
fn meta_line(ui: &mut Ui, text: &str) {
    let color = Tokens::of(ui).color.danger;
    ui.add(Label::new(TYPE_META.rich(text, color)).wrap());
}

/// A settings row: `label` on the left, what `control` adds from the right edge leftward,
/// centered on the row's 40 px, `below` under them, and a hairline at the bottom.
fn row<R>(
    ui: &mut Ui,
    label: Option<&str>,
    below: Option<&str>,
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let tokens = Tokens::of(ui);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, SETTINGS_ROW_HEIGHT), Sense::hover());
    if let Some(label) = label {
        let galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            TYPE_CONTROL.font_id(),
            tokens.color.text,
        );
        let pos = Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, tokens.color.text);
    }
    let inner = ui
        .scope_builder(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                control(ui)
            },
        )
        .inner;
    if let Some(below) = below {
        meta_line(ui, below);
        ui.add_space(SPACE_4);
    }
    hairline(ui, width);
    inner
}

fn hairline(ui: &mut Ui, width: f32) {
    let color = Tokens::of(ui).color.hairline;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, BORDER_WIDTH), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(BORDER_WIDTH, color),
    );
}

/// A row holding a text button on the left, its label aligned with the rows' labels; returns
/// whether it was clicked.
fn text_button_row(ui: &mut Ui, button: TextButton, enabled: bool, below: Option<&str>) -> bool {
    row(ui, None, below, |ui| {
        let size = button.desired_size(ui);
        let rect = ui.max_rect();
        let button_rect = Rect::from_min_size(
            Pos2::new(
                rect.left() - BUTTON_PADDING_X / 2.0,
                rect.center().y - size.y / 2.0,
            ),
            size,
        );
        ui.add_enabled_ui(enabled, |ui| ui.put(button_rect, button))
            .inner
            .clicked()
    })
}

/// Sign out, or its confirmation: what would be lost, then Cancel and Sign out on the right.
fn sign_out_row(
    ui: &mut Ui,
    view: &mut SettingsView,
    i18n: &I18n,
    actions: &mut Vec<SettingsAction>,
) {
    if view.sign_out != SignOut::Confirm {
        let failed = match &view.sign_out {
            SignOut::Failed(error) => {
                Some(i18n.text_with(Msg::SettingsSignOutFailed, &[("error", error)]))
            }
            _ => None,
        };
        let enabled = !view.demo && view.sign_out != SignOut::Running;
        let button = TextButton::danger(i18n.text(Msg::SettingsSignOut));
        if text_button_row(ui, button, enabled, failed.as_deref()) {
            view.sign_out = SignOut::Confirm;
        }
        return;
    }

    let tokens = Tokens::of(ui);
    let width = ui.available_width();
    let message = if view.unsent > 0 {
        let mut args = fluent_bundle::FluentArgs::new();
        args.set("count", view.unsent);
        i18n.text_args(Msg::SettingsSignOutLost, &args)
    } else {
        i18n.text(Msg::SettingsSignOutCache)
    };
    let cancel = Button::secondary(i18n.text(Msg::SettingsCancel)).compact();
    let confirm = TextButton::danger(i18n.text(Msg::SettingsSignOut));
    let cancel_size = cancel.desired_size(ui);
    let confirm_size = confirm.desired_size(ui);
    let buttons_width = cancel_size.x + SPACE_4 + confirm_size.x;
    let message_width = (width - buttons_width - SPACE_8).max(0.0);
    let galley = WidgetText::from(TYPE_CONTROL.rich(message, tokens.color.text)).into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        message_width,
        FontSelection::Default,
    );
    let height = (galley.size().y + 2.0 * SPACE_5).max(SETTINGS_ROW_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter().galley(
        Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        tokens.color.text,
    );
    let confirm_rect = Rect::from_min_size(
        Pos2::new(
            rect.right() - confirm_size.x + BUTTON_PADDING_X / 2.0,
            rect.center().y - confirm_size.y / 2.0,
        ),
        confirm_size,
    );
    let cancel_rect = Rect::from_min_size(
        Pos2::new(
            confirm_rect.left() - SPACE_4 - cancel_size.x,
            rect.center().y - cancel_size.y / 2.0,
        ),
        cancel_size,
    );
    if ui.put(cancel_rect, cancel).clicked() {
        view.sign_out = SignOut::Rest;
    }
    if ui.put(confirm_rect, confirm).clicked() {
        view.sign_out = SignOut::Running;
        actions.push(SettingsAction::SignOut);
    }
    hairline(ui, width);
}

/// The hotkey field: the hotkey, or the prompt while it records; a click starts recording.
fn recorder_ui(
    ui: &mut Ui,
    view: &mut SettingsView,
    i18n: &I18n,
    actions: &mut Vec<SettingsAction>,
) -> Rect {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(HOTKEY_FIELD_WIDTH, FIELD_HEIGHT), Sense::click());
    let text = if view.recording {
        i18n.text(Msg::SettingsRecording)
    } else {
        view.settings.hotkey.clone()
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &text));
    if response.clicked() && !view.recording {
        view.recording = true;
        actions.push(SettingsAction::Record(true));
    }
    widgets::paint_recorder(ui, rect, &text, view.recording, State::of(&response));
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_row_shows_the_last_four_characters() {
        assert_eq!(token_tail(&ApiToken::new("0123456789abcdef")), "cdef");
        assert_eq!(token_tail(&ApiToken::new("ab")), "ab");
    }

    #[test]
    fn the_title_ends_with_the_taskbar_suffix() {
        let title = title(&I18n::new(crate::i18n::Locale::French));
        assert_eq!(title, "Paramètres \u{2013} Bubble for Todoist");
        assert!(platform::keeps_taskbar(&title));
        assert!(!platform::keeps_taskbar("Bubble for Todoist bubble"));
    }
}

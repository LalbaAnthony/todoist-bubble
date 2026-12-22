//! The dialog window (docs/specs.md, section 4.11): the first-run sign-in form, or an error with a
//! Quit button, in a `FramedWindow`, which the settings window shares: borderless, with the app's
//! rounded frame and shadow, its own close button and drag area, centered in a monitor's work
//! area and as tall as its content. The dialog opens on the primary monitor, as wide as
//! `theme::DIALOG_WIDTH`. Drawn with the tokens and widgets of docs/design.md, in the language of
//! the `I18n` it is given.

use std::path::{Path, PathBuf};

use bubble_core::SignInFailure;
use eframe::egui::{
    self, Align, CornerRadius, InnerResponse, Key, Layout, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, UiBuilder, Vec2, ViewportBuilder, ViewportCommand, epaint::RectShape,
};
use todoist_api::ApiToken;
use tracing::{debug, warn};

use crate::geometry::{self, PhysRect};
use crate::i18n::{I18n, Msg};
use crate::platform::{self, Platform};
use crate::theme::{
    BORDER_WIDTH, CLOSE_BUTTON_SIZE, DIALOG_PADDING, DIALOG_WIDTH, RADIUS_WINDOW, SPACE_2, SPACE_4,
    SPACE_6, SPACE_8, Tokens, WINDOW_MARGIN,
};
use crate::widgets::{self, Button, Field};

pub const INTEGRATIONS_URL: &str = "https://app.todoist.com/app/settings/integrations";

/// Content height assumed before the first frame measures it.
const CONTENT_ESTIMATE: f32 = 260.0;
/// Room for the content while it is measured: more than any framed window needs.
const MEASURE_HEIGHT: f32 = 4000.0;

pub enum Content {
    SignIn(SignInForm),
    Error(ErrorText),
}

#[derive(Default)]
pub struct SignInForm {
    pub token: String,
    pub show_token: bool,
    /// The full sync that checks the token runs.
    pub checking: bool,
    pub error: Option<SignInFailure>,
    /// Opened because Todoist refused the stored token: closing the window keeps the app running.
    pub after_refusal: bool,
    /// Opened by Replace in the settings: the stored token works until a new one passes, and
    /// closing the window keeps it (lot 9 decision).
    pub replacing: bool,
}

impl SignInForm {
    pub fn after_refusal() -> Self {
        Self {
            after_refusal: true,
            ..Self::default()
        }
    }

    pub fn replacing() -> Self {
        Self {
            replacing: true,
            ..Self::default()
        }
    }
}

/// What kept the app from starting.
pub enum ErrorKind {
    Keyring,
    /// The settings file at this path cannot be read.
    Settings(PathBuf),
    Start,
}

/// The error itself, under the explanation.
pub enum Detail {
    /// From the OS or a library: shown in English, as in the log.
    Text(String),
    EngineStopped,
}

pub struct ErrorText {
    pub kind: ErrorKind,
    pub detail: Detail,
}

impl ErrorText {
    pub fn keyring(detail: String) -> Self {
        Self {
            kind: ErrorKind::Keyring,
            detail: Detail::Text(detail),
        }
    }

    pub fn settings(path: &Path, detail: String) -> Self {
        Self {
            kind: ErrorKind::Settings(path.to_owned()),
            detail: Detail::Text(detail),
        }
    }

    pub fn other(detail: String) -> Self {
        Self {
            kind: ErrorKind::Start,
            detail: Detail::Text(detail),
        }
    }

    pub fn engine_stopped() -> Self {
        Self {
            kind: ErrorKind::Start,
            detail: Detail::EngineStopped,
        }
    }

    /// The error in English, for the log.
    pub fn log_line(&self) -> String {
        let kind = match &self.kind {
            ErrorKind::Keyring => "system keyring unavailable",
            ErrorKind::Settings(_) => "cannot read the settings",
            ErrorKind::Start => "cannot start",
        };
        let detail = match &self.detail {
            Detail::Text(text) => text.as_str(),
            Detail::EngineStopped => "the sync engine stopped",
        };
        format!("{kind}: {detail}")
    }

    fn heading(&self, i18n: &I18n) -> String {
        i18n.text(match self.kind {
            ErrorKind::Keyring => Msg::ErrorKeyringHeading,
            ErrorKind::Settings(_) => Msg::ErrorSettingsHeading,
            ErrorKind::Start => Msg::ErrorStartHeading,
        })
    }

    /// What to do, when there is something to say.
    fn explanation(&self, i18n: &I18n) -> Option<String> {
        match &self.kind {
            ErrorKind::Keyring => Some(i18n.text(Msg::keyring_text())),
            ErrorKind::Settings(path) => Some(i18n.text_with(
                Msg::ErrorSettingsText,
                &[("path", &path.display().to_string())],
            )),
            ErrorKind::Start => None,
        }
    }

    fn detail(&self, i18n: &I18n) -> String {
        match &self.detail {
            Detail::Text(text) => text.clone(),
            Detail::EngineStopped => i18n.text(Msg::ErrorEngineStopped),
        }
    }
}

/// What the user asked for.
pub enum Action {
    Connect(ApiToken),
    /// Close the window, the app keeps running.
    Dismiss,
    Quit,
}

pub struct Dialog {
    pub content: Content,
    window: FramedWindow,
}

impl Dialog {
    pub fn new(content: Content) -> Self {
        Self {
            content,
            window: FramedWindow::new(DIALOG_WIDTH, DIALOG_PADDING, Placement::Primary),
        }
    }

    /// The window: its size before the content is measured, centered on the primary monitor.
    pub fn viewport_builder(&mut self, platform: Option<&Platform>) -> ViewportBuilder {
        self.window
            .viewport_builder(platform::KEEPS_TASKBAR_TITLE, platform)
    }

    /// Draws the window into `ui`, which covers it.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        platform: Option<&Platform>,
        i18n: &I18n,
    ) -> Option<Action> {
        let close_action = self.close_action();
        let Self { content, window } = self;
        let output = window.show(ui, platform, &i18n.text(Msg::Close), |ui, first_shown| {
            content_ui(content, ui, i18n, first_shown)
        });
        if output.close {
            return Some(close_action);
        }
        output.inner.flatten()
    }

    /// Draws the window's frame and content at the cursor of `ui`, as the gallery shows it.
    /// Actions are ignored. `id_salt` tells the previews of one `Ui` apart.
    pub fn preview(&mut self, ui: &mut egui::Ui, i18n: &I18n, id_salt: &str) {
        FramedWindow::preview(
            DIALOG_WIDTH,
            DIALOG_PADDING,
            ui,
            &i18n.text(Msg::Close),
            id_salt,
            |ui| {
                content_ui(&mut self.content, ui, i18n, false);
            },
        );
    }

    fn close_action(&self) -> Action {
        match &self.content {
            Content::SignIn(form) if form.after_refusal || form.replacing => Action::Dismiss,
            _ => Action::Quit,
        }
    }
}

fn content_ui(
    content: &mut Content,
    ui: &mut egui::Ui,
    i18n: &I18n,
    focus_field: bool,
) -> Option<Action> {
    match content {
        Content::SignIn(form) => sign_in_ui(ui, form, i18n, focus_field),
        Content::Error(text) => error_ui(ui, text, i18n),
    }
}

/// Where a framed window opens: centered in a monitor's work area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// The primary monitor: the first-run and error windows.
    Primary,
    /// The monitor under the pointer when the window opens: the settings window.
    Pointer,
}

/// What a frame of a framed window gives back.
pub struct FrameOutput<R> {
    /// What the content returned; `None` while the first frame measures it.
    pub inner: Option<R>,
    /// The close button or the OS asked to close the window: its owner decides.
    pub close: bool,
}

/// A borderless window with the app's rounded frame and shadow, its own close button and drag
/// area, `width` wide and as tall as its content, which sits `padding` inside the frame. It opens
/// centered in the work area of the monitor its placement names, and cannot be resized.
pub struct FramedWindow {
    width: f32,
    padding: f32,
    placement: Placement,
    /// The work area and scale chosen when the window opened.
    work_area: Option<(PhysRect, f32)>,
    frames: u32,
    content_height: f32,
}

impl FramedWindow {
    pub fn new(width: f32, padding: f32, placement: Placement) -> Self {
        Self {
            width,
            padding,
            placement,
            work_area: None,
            frames: 0,
            content_height: CONTENT_ESTIMATE,
        }
    }

    /// The window: its size before the content is measured, centered on its monitor.
    pub fn viewport_builder(
        &mut self,
        title: &str,
        platform: Option<&Platform>,
    ) -> ViewportBuilder {
        let size = self.window_size(CONTENT_ESTIMATE);
        let builder = ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(true)
            .with_active(true);
        self.work_area = work_area(platform, self.placement);
        match self.work_area {
            Some((work_area, scale)) => {
                let origin = geometry::centered_origin(work_area, to_phys_size(size, scale));
                builder.with_position(to_points(origin, scale))
            }
            None => builder,
        }
    }

    /// Draws the window into `ui`, which covers it; `content` draws what the frame holds and gets
    /// whether the window shows for the first time. The first frame draws nothing: it fixes the
    /// window up, measures the content, then sizes and centers the window.
    pub fn show<R>(
        &mut self,
        ui: &mut egui::Ui,
        platform: Option<&Platform>,
        close_label: &str,
        mut content: impl FnMut(&mut egui::Ui, bool) -> R,
    ) -> FrameOutput<R> {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        let (ppp, close_requested) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.native_pixels_per_point.unwrap_or(1.0),
                viewport.close_requested(),
            )
        });

        let frame = Rect::from_min_size(
            ui.max_rect().min + Vec2::splat(WINDOW_MARGIN),
            Vec2::new(self.width, self.content_height + 2.0 * self.padding),
        );
        let content_rect = self.content_rect(frame.min);

        if self.frames == 1 {
            if let Some(platform) = platform {
                for line in platform.fix_up_own_windows() {
                    debug!("framed window: {line}");
                }
            }
            self.content_height = ui
                .scope_builder(
                    UiBuilder::new()
                        .id_salt("framed-measure")
                        .max_rect(content_rect)
                        .layout(content_layout())
                        .invisible(),
                    |ui| spaced(ui, |ui| content(ui, false)),
                )
                .response
                .rect
                .height();
            self.place(&ctx, ppp);
            ctx.request_repaint();
            return FrameOutput {
                inner: None,
                close: false,
            };
        }
        // The caller acts on it: a child window stays open while it is shown, the root closes.
        if close_requested {
            return FrameOutput {
                inner: None,
                close: true,
            };
        }
        let first_shown = self.frames == 2;
        if first_shown {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }

        paint_window_frame(ui.painter(), frame, Tokens::of(ui));
        // Added first, so every widget drawn over it wins the pointer.
        let drag = ui.interact(frame, ui.make_persistent_id("framed-drag"), Sense::drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let inner = ui.scope_builder(
            UiBuilder::new()
                .id_salt("framed-content")
                .max_rect(content_rect)
                .layout(content_layout()),
            |ui| spaced(ui, |ui| content(ui, first_shown)),
        );
        let height = inner.response.rect.height();
        if (height - self.content_height).abs() > 0.5 {
            self.content_height = height;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.window_size(height)));
        }

        let close = widgets::close_button(ui, self.close_button_rect(frame), close_label).clicked();
        FrameOutput {
            inner: Some(inner.inner),
            close,
        }
    }

    /// Draws a window of this frame at the cursor of `ui`, as the gallery shows it. `id_salt`
    /// tells the previews of one `Ui` apart.
    pub fn preview(
        width: f32,
        padding: f32,
        ui: &mut egui::Ui,
        close_label: &str,
        id_salt: &str,
        content: impl FnOnce(&mut egui::Ui),
    ) {
        let window = Self::new(width, padding, Placement::Primary);
        let tokens = Tokens::of(ui);
        let origin = ui.cursor().min;
        let painter = ui.painter().clone();
        let background = [
            painter.add(Shape::Noop),
            painter.add(Shape::Noop),
            painter.add(Shape::Noop),
        ];
        let InnerResponse { response, .. } = ui.scope_builder(
            UiBuilder::new()
                .id_salt(id_salt)
                .max_rect(window.content_rect(origin))
                .layout(content_layout()),
            |ui| spaced(ui, content),
        );
        let frame = Rect::from_min_size(
            origin,
            Vec2::new(width, response.rect.height() + 2.0 * padding),
        );
        let corner = CornerRadius::same(RADIUS_WINDOW);
        for (index, shadow) in background.into_iter().zip(tokens.shadow.window) {
            painter.set(index, shadow.as_shape(frame, corner));
        }
        painter.set(
            background[2],
            RectShape::new(
                frame,
                corner,
                tokens.color.surface,
                Stroke::new(BORDER_WIDTH, tokens.color.hairline),
                StrokeKind::Inside,
            ),
        );
        widgets::close_button(ui, window.close_button_rect(frame), close_label);
        // Moves the cursor below the frame.
        ui.allocate_rect(
            Rect::from_min_max(
                frame.min,
                Pos2::new(frame.right(), frame.bottom() + SPACE_8),
            ),
            Sense::hover(),
        );
    }

    fn place(&self, ctx: &egui::Context, ppp: f32) {
        let size = self.window_size(self.content_height);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        if let Some((work_area, _)) = self.work_area {
            let origin = geometry::centered_origin(work_area, to_phys_size(size, ppp));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to_points(origin, ppp)));
        }
    }

    /// The content area of a frame whose top-left corner is `origin`, as tall as any content.
    fn content_rect(&self, origin: Pos2) -> Rect {
        Rect::from_min_size(
            origin + Vec2::splat(self.padding),
            Vec2::new(self.width - 2.0 * self.padding, MEASURE_HEIGHT),
        )
    }

    /// The close button, in the frame's top-right corner, half the padding from its edges.
    fn close_button_rect(&self, frame: Rect) -> Rect {
        Rect::from_min_size(
            Pos2::new(
                frame.right() - self.padding / 2.0 - CLOSE_BUTTON_SIZE,
                frame.top() + self.padding / 2.0,
            ),
            Vec2::splat(CLOSE_BUTTON_SIZE),
        )
    }

    fn window_size(&self, content_height: f32) -> Vec2 {
        Vec2::new(
            self.width + 2.0 * WINDOW_MARGIN,
            content_height + 2.0 * (self.padding + WINDOW_MARGIN),
        )
    }
}

/// The content of a framed window: top to bottom, left-aligned, spaced by the tokens only.
fn spaced<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    content(ui)
}

fn sign_in_ui(
    ui: &mut egui::Ui,
    form: &mut SignInForm,
    i18n: &I18n,
    focus_field: bool,
) -> Option<Action> {
    widgets::heading(ui, &i18n.text(Msg::SignInHeading));
    ui.add_space(SPACE_4);
    widgets::paragraph(ui, &i18n.text(Msg::SignInIntro));
    ui.add_space(SPACE_2);
    widgets::link(ui, &i18n.text(Msg::SignInLink), INTEGRATIONS_URL);
    ui.add_space(SPACE_8);
    if form.after_refusal {
        widgets::paragraph(ui, &i18n.text(Msg::SignInTokenRejected));
        ui.add_space(SPACE_4);
    }

    widgets::field_label(ui, &i18n.text(Msg::SignInTokenLabel));
    ui.add_space(SPACE_2);
    let toggle = i18n.text(if form.show_token {
        Msg::SignInHide
    } else {
        Msg::SignInShow
    });
    let field = ui
        .add_enabled_ui(!form.checking, |ui| {
            Field::new(&mut form.token, "api-token")
                .password(!form.show_token)
                .toggle(toggle)
                .show(ui)
        })
        .inner;
    if field.toggle_clicked {
        form.show_token = !form.show_token;
    }
    if focus_field {
        field.response.request_focus();
    }
    let submitted = field.response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if let Some(failure) = &form.error {
        ui.add_space(SPACE_2);
        widgets::error_line(ui, &failure_message(failure, i18n));
    }

    ui.add_space(SPACE_8);
    let token = form.token.trim();
    let ready = !form.checking && !token.is_empty();
    let label = i18n.text(if form.checking {
        Msg::SignInChecking
    } else {
        Msg::SignInConnect
    });
    let clicked = ui.add_enabled(ready, Button::primary(label)).clicked();
    let action = (ready && (clicked || submitted)).then(|| Action::Connect(ApiToken::new(token)));

    ui.add_space(SPACE_8);
    widgets::credit(
        ui,
        &i18n.text_with(Msg::SignInCredit, &[("name", widgets::AUTHOR_NAME)]),
    );
    action
}

fn error_ui(ui: &mut egui::Ui, text: &ErrorText, i18n: &I18n) -> Option<Action> {
    widgets::heading(ui, &text.heading(i18n));
    if let Some(explanation) = text.explanation(i18n) {
        ui.add_space(SPACE_4);
        widgets::paragraph(ui, &explanation);
    }
    ui.add_space(SPACE_6);
    widgets::detail(ui, &text.detail(i18n));
    ui.add_space(SPACE_8);
    ui.add(Button::primary(i18n.text(Msg::Quit)))
        .clicked()
        .then_some(Action::Quit)
}

pub fn failure_message(failure: &SignInFailure, i18n: &I18n) -> String {
    match failure {
        SignInFailure::Refused => i18n.text(Msg::SignInRefused),
        SignInFailure::Unreachable => i18n.text(Msg::SignInUnreachable),
        SignInFailure::Other(err) => i18n.text_with(Msg::SignInFailed, &[("error", err)]),
    }
}

/// A window's visible frame: its two shadows, `surface` and a `hairline` border.
pub fn paint_window_frame(painter: &egui::Painter, frame: Rect, tokens: &Tokens) {
    paint_frame(painter, frame, tokens, &tokens.shadow.window);
}

/// The hotkey overlay's frame: the window frame with `shadow_overlay`.
pub fn paint_overlay_frame(painter: &egui::Painter, frame: Rect, tokens: &Tokens) {
    paint_frame(painter, frame, tokens, &tokens.shadow.overlay);
}

fn paint_frame(painter: &egui::Painter, frame: Rect, tokens: &Tokens, shadows: &[egui::Shadow]) {
    let corner = CornerRadius::same(RADIUS_WINDOW);
    for shadow in shadows {
        painter.add(shadow.as_shape(frame, corner));
    }
    painter.rect(
        frame,
        corner,
        tokens.color.surface,
        Stroke::new(BORDER_WIDTH, tokens.color.hairline),
        StrokeKind::Inside,
    );
}

/// Top to bottom, left-aligned, whatever the layout of the `Ui` the window is drawn in.
fn content_layout() -> Layout {
    Layout::top_down(Align::Min)
}

/// The work area and scale of the monitor `placement` names, in physical pixels.
fn work_area(platform: Option<&Platform>, placement: Placement) -> Option<(PhysRect, f32)> {
    let platform = platform?;
    let monitors = match platform.monitors() {
        Ok(monitors) => monitors,
        Err(err) => {
            warn!("the window is not centered: {err}");
            return None;
        }
    };
    let primary = || {
        monitors
            .iter()
            .find(|monitor| monitor.primary)
            .or(monitors.first())
    };
    let monitor = match placement {
        Placement::Primary => primary(),
        Placement::Pointer => match platform.pointer() {
            Ok(pointer) => geometry::monitor_for_point(&monitors, pointer.x, pointer.y),
            Err(err) => {
                warn!("pointer unknown, the window opens on the primary monitor: {err}");
                primary()
            }
        },
    }?;
    Some((monitor.work_area, monitor.scale.unwrap_or(1.0)))
}

fn to_phys_size(size: Vec2, scale: f32) -> (i32, i32) {
    (
        (size.x * scale).round() as i32,
        (size.y * scale).round() as i32,
    )
}

fn to_points(origin: (i32, i32), scale: f32) -> Pos2 {
    Pos2::new(origin.0 as f32 / scale, origin.1 as f32 / scale)
}

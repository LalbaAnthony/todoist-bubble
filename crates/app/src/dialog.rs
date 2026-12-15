//! The dialog window (docs/specs.md, section 4.11; docs/plan.md, lot 4a): the first-run sign-in form,
//! or an error with a Quit button. A borderless window with the app's rounded frame and shadow, its
//! own close button and drag area, centered in the primary monitor's work area, as wide as
//! `style::DIALOG_WIDTH` and as tall as its content. Widgets keep egui's look until the theme of
//! lot 4b; the texts move to the Fluent catalogs then.

use eframe::egui::{
    self, Button, CornerRadius, FontFamily, Id, Key, Label, Pos2, Rect, RichText, Sense, Stroke,
    TextEdit, UiBuilder, Vec2, ViewportBuilder, ViewportCommand,
};
use todoist_api::ApiToken;
use tracing::{debug, warn};

use crate::fonts;
use crate::geometry::{self, PhysRect};
use crate::platform::{self, Platform};
use crate::style;

pub const INTEGRATIONS_URL: &str = "https://app.todoist.com/app/settings/integrations";

/// Content height assumed before the first frame measures it.
const CONTENT_ESTIMATE: f32 = 260.0;
/// Room for the content while it is measured: more than any dialog needs.
const MEASURE_HEIGHT: f32 = 4000.0;
const HEADING_SIZE: f32 = 16.0;
const CLOSE_BUTTON: f32 = 24.0;
const TOGGLE_WIDTH: f32 = 56.0;

pub enum Content {
    SignIn(SignInForm),
    Error(ErrorText),
}

#[derive(Default)]
pub struct SignInForm {
    token: String,
    show_token: bool,
    /// The full sync that checks the token runs.
    pub checking: bool,
    pub error: Option<String>,
    /// Opened because Todoist refused the stored token: closing the window keeps the app running.
    pub after_refusal: bool,
}

impl SignInForm {
    pub fn after_refusal() -> Self {
        Self {
            after_refusal: true,
            ..Self::default()
        }
    }
}

pub struct ErrorText {
    pub heading: String,
    /// What to do; empty when there is nothing to explain.
    pub text: String,
    pub detail: String,
}

impl ErrorText {
    pub fn keyring(detail: String) -> Self {
        Self {
            heading: "System keyring unavailable".to_owned(),
            text: KEYRING_TEXT.to_owned(),
            detail,
        }
    }

    pub fn settings(path: &std::path::Path, detail: String) -> Self {
        Self {
            heading: "Cannot read the settings".to_owned(),
            text: format!(
                "Fix or delete {}, then start Bubble for Todoist again.",
                path.display()
            ),
            detail,
        }
    }

    pub fn other(detail: String) -> Self {
        Self {
            heading: "Bubble for Todoist cannot start".to_owned(),
            text: String::new(),
            detail,
        }
    }
}

#[cfg(windows)]
const KEYRING_TEXT: &str = "Bubble for Todoist keeps your Todoist token in Windows Credential Manager, which returned an error.";
#[cfg(not(windows))]
const KEYRING_TEXT: &str = "Bubble for Todoist keeps your Todoist token in the system keyring, through the Secret Service. Start and unlock a Secret Service provider, such as GNOME Keyring or KWallet, then start Bubble for Todoist again.";

/// What the user asked for.
pub enum Action {
    Connect(ApiToken),
    /// Close the window, the app keeps running.
    Dismiss,
    Quit,
}

pub struct Dialog {
    pub content: Content,
    frames: u32,
    content_height: f32,
}

impl Dialog {
    pub fn new(content: Content) -> Self {
        Self {
            content,
            frames: 0,
            content_height: CONTENT_ESTIMATE,
        }
    }

    /// The window: its size before the content is measured, centered on the primary monitor.
    pub fn viewport_builder(platform: Option<&Platform>) -> ViewportBuilder {
        let size = window_size(CONTENT_ESTIMATE);
        let builder = ViewportBuilder::default()
            .with_title(platform::KEEPS_TASKBAR_TITLE)
            .with_inner_size(size)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(true)
            .with_active(true);
        match primary_work_area(platform) {
            Some((work_area, scale)) => {
                let origin = geometry::centered_origin(work_area, to_phys_size(size, scale));
                builder.with_position(to_points(origin, scale))
            }
            None => builder,
        }
    }

    /// Draws the window into `ui`, which covers it. The first frame draws nothing: it fixes the
    /// window up, measures the content, then sizes and centers the window.
    pub fn ui(&mut self, ui: &mut egui::Ui, platform: Option<&Platform>) -> Option<Action> {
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
            ui.max_rect().min + Vec2::splat(style::DIALOG_MARGIN),
            Vec2::new(
                style::DIALOG_WIDTH,
                self.content_height + 2.0 * style::DIALOG_PADDING,
            ),
        );
        let content = Rect::from_min_size(
            frame.min + Vec2::splat(style::DIALOG_PADDING),
            Vec2::new(
                style::DIALOG_WIDTH - 2.0 * style::DIALOG_PADDING,
                MEASURE_HEIGHT,
            ),
        );

        if self.frames == 1 {
            if let Some(platform) = platform {
                for line in platform.fix_up_own_windows() {
                    debug!("dialog window: {line}");
                }
            }
            self.content_height = ui
                .scope_builder(UiBuilder::new().max_rect(content).invisible(), |ui| {
                    self.content_ui(ui, false)
                })
                .response
                .rect
                .height();
            self.place(&ctx, platform, ppp);
            ctx.request_repaint();
            return None;
        }
        // The caller acts on it: a child window stays open while it is shown, the root closes.
        if close_requested {
            return Some(self.close_action());
        }
        let first_shown = self.frames == 2;
        if first_shown {
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }

        paint_frame(ui, frame);
        // Added first, so every widget drawn over it wins the pointer.
        let drag = ui.interact(frame, Id::unique("dialog-drag"), Sense::drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let inner = ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            self.content_ui(ui, first_shown)
        });
        let mut action = inner.inner;
        let height = inner.response.rect.height();
        if (height - self.content_height).abs() > 0.5 {
            self.content_height = height;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(window_size(height)));
        }

        let close = Rect::from_min_size(
            Pos2::new(
                frame.right() - style::DIALOG_PADDING / 2.0 - CLOSE_BUTTON,
                frame.top() + style::DIALOG_PADDING / 2.0,
            ),
            Vec2::splat(CLOSE_BUTTON),
        );
        if ui
            .put(
                close,
                Button::new(RichText::new("×").size(HEADING_SIZE)).frame(false),
            )
            .clicked()
        {
            action = Some(self.close_action());
        }
        action
    }

    fn close_action(&self) -> Action {
        match &self.content {
            Content::SignIn(form) if form.after_refusal => Action::Dismiss,
            _ => Action::Quit,
        }
    }

    fn place(&self, ctx: &egui::Context, platform: Option<&Platform>, ppp: f32) {
        let size = window_size(self.content_height);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        if let Some((work_area, _)) = primary_work_area(platform) {
            let origin = geometry::centered_origin(work_area, to_phys_size(size, ppp));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to_points(origin, ppp)));
        }
    }

    fn content_ui(&mut self, ui: &mut egui::Ui, focus_field: bool) -> Option<Action> {
        ui.style_mut().interaction.selectable_labels = false;
        ui.visuals_mut().override_text_color = Some(style::TEXT);
        match &mut self.content {
            Content::SignIn(form) => sign_in_ui(ui, form, focus_field),
            Content::Error(text) => error_ui(ui, text),
        }
    }
}

fn sign_in_ui(ui: &mut egui::Ui, form: &mut SignInForm, focus_field: bool) -> Option<Action> {
    heading(ui, "Connect to Todoist");
    ui.add_space(8.0);
    ui.add(
        Label::new(
            "Bubble for Todoist needs your personal API token. Copy it from Todoist: Settings, Integrations, Developer.",
        )
        .wrap(),
    );
    ui.add_space(4.0);
    ui.hyperlink_to("Open Todoist integrations settings", INTEGRATIONS_URL);
    ui.add_space(16.0);
    if form.after_refusal {
        ui.add(Label::new("Todoist no longer accepts the saved token. Enter a new one.").wrap());
        ui.add_space(8.0);
    }

    ui.label("API token");
    let field = ui
        .horizontal(|ui| {
            let width = ui.available_width() - TOGGLE_WIDTH - ui.spacing().item_spacing.x;
            let field = ui.add_enabled(
                !form.checking,
                TextEdit::singleline(&mut form.token)
                    .password(!form.show_token)
                    .desired_width(width),
            );
            let toggle = if form.show_token { "Hide" } else { "Show" };
            if ui
                .add_sized([TOGGLE_WIDTH, field.rect.height()], Button::new(toggle))
                .clicked()
            {
                form.show_token = !form.show_token;
            }
            field
        })
        .inner;
    if focus_field {
        field.request_focus();
    }
    let submitted = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if let Some(error) = &form.error {
        ui.add_space(4.0);
        let color = ui.visuals().error_fg_color;
        ui.add(Label::new(RichText::new(error).color(color)).wrap());
    }

    ui.add_space(16.0);
    let token = form.token.trim();
    let ready = !form.checking && !token.is_empty();
    let label = if form.checking {
        "Checking…"
    } else {
        "Connect"
    };
    let clicked = ui.add_enabled(ready, Button::new(label)).clicked();
    (ready && (clicked || submitted)).then(|| Action::Connect(ApiToken::new(token)))
}

fn error_ui(ui: &mut egui::Ui, text: &ErrorText) -> Option<Action> {
    heading(ui, &text.heading);
    if !text.text.is_empty() {
        ui.add_space(8.0);
        ui.add(Label::new(text.text.as_str()).wrap());
    }
    ui.add_space(12.0);
    ui.add(
        Label::new(RichText::new(&text.detail).monospace())
            .wrap()
            .selectable(true),
    );
    ui.add_space(16.0);
    ui.button("Quit").clicked().then_some(Action::Quit)
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .family(FontFamily::Name(fonts::SEMIBOLD.into()))
            .size(HEADING_SIZE),
    );
}

fn paint_frame(ui: &egui::Ui, frame: Rect) {
    let corner = CornerRadius::same(style::RADIUS_WINDOW);
    for shadow in style::SHADOW_WINDOW {
        ui.painter().add(shadow.as_shape(frame, corner));
    }
    ui.painter().rect(
        frame,
        corner,
        style::SURFACE,
        Stroke::new(1.0, style::HAIRLINE),
        egui::StrokeKind::Inside,
    );
}

fn window_size(content_height: f32) -> Vec2 {
    Vec2::new(
        style::DIALOG_WIDTH + 2.0 * style::DIALOG_MARGIN,
        content_height + 2.0 * (style::DIALOG_PADDING + style::DIALOG_MARGIN),
    )
}

/// The primary monitor's work area and scale, in physical pixels.
fn primary_work_area(platform: Option<&Platform>) -> Option<(PhysRect, f32)> {
    let monitors = match platform?.monitors() {
        Ok(monitors) => monitors,
        Err(err) => {
            warn!("the dialog window is not centered: {err}");
            return None;
        }
    };
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.primary)
        .or(monitors.first())?;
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

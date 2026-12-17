//! The windows of a normal launch. The root viewport is the bubble, with its panel (docs/plan.md,
//! lot 5), hidden until a token is accepted. The dialog window is a deferred viewport, so it keeps
//! its own frame rate while the root is hidden: it asks for the token at first run and after
//! Todoist refuses the stored one, and shows a keyring error.

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use bubble_core::{Auth, BubbleSize, Command, EngineHandle, Event, Settings};
use eframe::egui::{self, Color32, FontDefinitions, ViewportBuilder, ViewportCommand, ViewportId};
use tracing::{debug, error, info, warn};

use crate::dialog::{Action, Content, Dialog, ErrorText, SignInForm};
use crate::fonts;
use crate::i18n::{self, I18n, Locale};
use crate::overlay::{self, Overlay};
use crate::platform::{self, Platform};
use crate::theme::{self, Mode};
use crate::ui_state::UiState;

const APP_NAME: &str = "Bubble for Todoist";

/// Lets the engine thread ask for a repaint once the UI exists.
#[derive(Clone, Default)]
pub struct Repaint(Arc<OnceLock<egui::Context>>);

impl Repaint {
    pub fn set(&self, ctx: &egui::Context) {
        if self.0.set(ctx.clone()).is_err() {
            debug!("the repaint context was already set");
        }
    }

    /// Repaints the root viewport, which reads the engine's news.
    pub fn request(&self) {
        if let Some(ctx) = self.0.get() {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
    }
}

/// The theme and the language of the windows, fixed at startup (docs/specs.md, section 4.13).
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub mode: Mode,
    pub locale: Locale,
}

impl Look {
    /// The settings' choices, the OS settings for `system`.
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            mode: theme::resolve(settings.theme, theme::detect_os_mode),
            locale: Locale::resolve(settings.language, i18n::os_locale),
        }
    }
}

/// What the bubble starts with: its size from the settings, and the UI state saved in the cache.
pub struct BubbleStart {
    pub size: BubbleSize,
    pub state: UiState,
}

/// Runs the windows until the app quits.
pub fn run(
    engine: EngineHandle,
    show_requests: Receiver<()>,
    repaint: Repaint,
    look: Look,
    bubble: BubbleStart,
) -> eframe::Result {
    let system_fonts = fonts::load();
    for line in &system_fonts.report {
        debug!("fonts: {line}");
    }
    let animations = platform::animations_enabled();
    info!("animations {}", if animations { "on" } else { "off" });
    let root = overlay::root_builder(bubble.size);
    eframe::run_native(
        APP_NAME,
        crate::native_options(root),
        Box::new(move |creation_context| {
            setup_context(
                &creation_context.egui_ctx,
                system_fonts.definitions,
                look.mode,
            );
            repaint.set(&creation_context.egui_ctx);
            let overlay = Overlay::new(
                Platform::new(),
                I18n::new(look.locale),
                bubble.size,
                animations,
                bubble.state,
            );
            Ok(Box::new(RuntimeApp::new(
                engine,
                show_requests,
                overlay,
                I18n::new(look.locale),
            )))
        }),
    )
}

/// Shows a startup error in the dialog window until the user quits.
pub fn run_error(text: ErrorText, look: Look) -> eframe::Result {
    let system_fonts = fonts::load();
    let platform = Platform::new();
    if let Err(err) = &platform {
        warn!("platform layer unavailable: {err}");
    }
    let root = Dialog::viewport_builder(platform.as_ref().ok());
    eframe::run_native(
        APP_NAME,
        crate::native_options(root),
        Box::new(move |creation_context| {
            setup_context(
                &creation_context.egui_ctx,
                system_fonts.definitions,
                look.mode,
            );
            Ok(Box::new(ErrorApp {
                dialog: Dialog::new(Content::Error(text)),
                platform,
                i18n: I18n::new(look.locale),
            }))
        }),
    )
}

fn setup_context(ctx: &egui::Context, fonts: FontDefinitions, mode: Mode) {
    ctx.set_fonts(fonts);
    theme::apply(ctx, mode);
}

/// The dialog and what the user did in it, shared with its deferred viewport.
struct DialogState {
    dialog: Option<Dialog>,
    actions: Vec<Action>,
    platform: Result<Platform, String>,
    i18n: Arc<I18n>,
}

struct RuntimeApp {
    overlay: Overlay,
    engine: EngineHandle,
    show_requests: Receiver<()>,
    dialog: Arc<Mutex<DialogState>>,
    /// Kept while the dialog is open: a builder that changes would reconfigure the window.
    dialog_builder: Option<ViewportBuilder>,
    /// A token was accepted during this run: the bubble shows.
    signed_in: bool,
    root_visible: Option<bool>,
    root_frames: u32,
    engine_stopped: bool,
}

impl RuntimeApp {
    fn new(
        engine: EngineHandle,
        show_requests: Receiver<()>,
        overlay: Overlay,
        i18n: I18n,
    ) -> Self {
        let auth = engine.snapshots.borrow().auth;
        let platform = Platform::new();
        if let Err(err) = &platform {
            warn!("platform layer unavailable: {err}");
        }
        let dialog =
            (auth == Auth::SignedOut).then(|| Dialog::new(Content::SignIn(SignInForm::default())));
        Self {
            overlay,
            engine,
            show_requests,
            dialog: Arc::new(Mutex::new(DialogState {
                dialog,
                actions: Vec::new(),
                platform,
                i18n: Arc::new(i18n),
            })),
            dialog_builder: None,
            signed_in: auth == Auth::SignedIn,
            root_visible: None,
            root_frames: 0,
            engine_stopped: false,
        }
    }

    fn handle_engine_events(&mut self, ctx: &egui::Context) {
        let mut received = false;
        loop {
            match self.engine.events.try_recv() {
                Ok(event) => {
                    self.on_event(ctx, event);
                    received = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !self.engine_stopped {
                        self.engine_stopped = true;
                        error!("the sync engine stopped");
                    }
                    break;
                }
            }
        }
        if self.engine.snapshots.borrow().auth == Auth::SignedIn {
            self.signed_in = true;
        }
        if received {
            ctx.request_repaint_of(dialog_id());
        }
    }

    fn on_event(&mut self, ctx: &egui::Context, event: Event) {
        if let Event::Lists(lists) = event {
            debug!(
                "engine event: lists of {} ({} overdue, {} today)",
                lists.day,
                lists.today.overdue.len(),
                lists.today.today.len()
            );
            self.overlay.set_lists(lists);
            return;
        }
        debug!("engine event: {event:?}");
        let mut state = lock(&self.dialog);
        match event {
            Event::SignedIn => {
                self.signed_in = true;
                if matches!(
                    state.dialog.as_ref().map(|dialog| &dialog.content),
                    Some(Content::SignIn(_))
                ) {
                    state.dialog = None;
                }
            }
            Event::SignInFailed(failure) => {
                if let Some(Content::SignIn(form)) =
                    state.dialog.as_mut().map(|dialog| &mut dialog.content)
                {
                    form.checking = false;
                    form.error = Some(failure);
                }
            }
            Event::TokenNotSaved(detail) => {
                let content = Content::Error(ErrorText::keyring(detail));
                match state.dialog.as_mut() {
                    Some(dialog) => dialog.content = content,
                    None => {
                        state.dialog = Some(Dialog::new(content));
                        wake_root(ctx);
                    }
                }
            }
            Event::AuthenticationLost => {
                if state.dialog.is_none() {
                    info!("asking for a new token");
                    state.dialog = Some(Dialog::new(Content::SignIn(SignInForm::after_refusal())));
                    wake_root(ctx);
                }
            }
            // Handled above, without the dialog's lock.
            Event::Lists(_) => {}
        }
    }

    /// Sends what the overlay asked of the engine.
    fn send_overlay_commands(&mut self) {
        for command in self.overlay.take_commands() {
            if self.engine.commands.send(command).is_err() {
                if !self.engine_stopped {
                    self.engine_stopped = true;
                    error!("the sync engine stopped");
                }
                return;
            }
        }
    }

    fn handle_dialog_actions(&mut self, ctx: &egui::Context) {
        let mut state = lock(&self.dialog);
        let actions = std::mem::take(&mut state.actions);
        if !actions.is_empty() {
            ctx.request_repaint_of(dialog_id());
        }
        for action in actions {
            match action {
                Action::Connect(token) => {
                    if self.engine.commands.send(Command::SignIn(token)).is_err() {
                        error!("the sync engine stopped: the token cannot be checked");
                        state.dialog =
                            Some(Dialog::new(Content::Error(ErrorText::engine_stopped())));
                    } else if let Some(Content::SignIn(form)) =
                        state.dialog.as_mut().map(|dialog| &mut dialog.content)
                    {
                        form.checking = true;
                        form.error = None;
                    }
                }
                Action::Dismiss => state.dialog = None,
                Action::Quit => ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close),
            }
        }
    }

    /// A second launch: the open dialog comes to the front, otherwise the panel opens.
    fn handle_show_requests(&mut self, ctx: &egui::Context) {
        while self.show_requests.try_recv().is_ok() {
            if lock(&self.dialog).dialog.is_some() {
                ctx.send_viewport_cmd_to(dialog_id(), ViewportCommand::Focus);
            } else if self.signed_in {
                self.overlay.request_panel();
                wake_root(ctx);
            }
        }
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        if lock(&self.dialog).dialog.is_none() {
            self.dialog_builder = None;
            return;
        }
        let builder = self
            .dialog_builder
            .get_or_insert_with(|| {
                Dialog::viewport_builder(lock(&self.dialog).platform.as_ref().ok())
            })
            .clone();
        let state = Arc::clone(&self.dialog);
        ctx.show_viewport_deferred(dialog_id(), builder, move |ui, _class| {
            let mut state = lock(&state);
            let DialogState {
                dialog,
                actions,
                platform,
                i18n,
            } = &mut *state;
            if let Some(dialog) = dialog.as_mut()
                && let Some(action) = dialog.ui(ui, platform.as_ref().ok(), i18n)
            {
                actions.push(action);
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
        });
    }
}

impl eframe::App for RuntimeApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    /// Runs before each `ui`, and alone while the root is hidden with no window shown.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_engine_events(ctx);
        self.handle_dialog_actions(ctx);
        self.handle_show_requests(ctx);
        self.send_overlay_commands();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.root_frames += 1;
        if self.root_frames == 1 {
            // eframe shows the root after its first frame even while it should stay hidden:
            // fixed up, the window shows nothing for that moment.
            if let Ok(platform) = &lock(&self.dialog).platform {
                for line in platform.fix_up_own_windows() {
                    debug!("root window: {line}");
                }
            }
        }
        if self.root_visible != Some(self.signed_in) {
            ctx.send_viewport_cmd(ViewportCommand::Visible(self.signed_in));
            self.root_visible = Some(self.signed_in);
        }
        if self.signed_in {
            let snapshot = self.engine.snapshots.borrow().clone();
            self.overlay.ui(ui, &snapshot);
            self.send_overlay_commands();
        }
        self.show_dialog(&ctx);
    }
}

/// The startup error window, as the root viewport.
struct ErrorApp {
    dialog: Dialog,
    platform: Result<Platform, String>,
    i18n: I18n,
}

impl eframe::App for ErrorApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        match self.dialog.ui(ui, self.platform.as_ref().ok(), &self.i18n) {
            Some(Action::Quit | Action::Dismiss) => {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            // The error window has no form.
            Some(Action::Connect(_)) | None => {}
        }
    }
}

/// The root's next pass runs `ui` even while its window is minimized or occluded: the dialog and
/// the panel only open from there.
fn wake_root(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::RequestPaintWhileHidden);
    ctx.request_repaint_of(ViewportId::ROOT);
}

fn dialog_id() -> ViewportId {
    ViewportId::from_hash_of("dialog")
}

/// A panic while the lock was held already reached the log: the state is used as it is.
fn lock(state: &Mutex<DialogState>) -> MutexGuard<'_, DialogState> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

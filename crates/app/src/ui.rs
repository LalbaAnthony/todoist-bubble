//! The windows of a normal launch. The root viewport is the bubble, with its panel, hotkey overlay
//! and menu (docs/plan.md, lots 5 and 8), hidden until a token is accepted, while Show bubble is off
//! and over a fullscreen window. The tray icon and the global hotkey start once a token is accepted
//! and go when the user signs out. The dialog and the settings window are deferred viewports, so
//! they keep their own frame rate while the root is hidden: the dialog asks for the token at first
//! run, after Todoist refuses the stored one and to replace it, and shows a keyring error.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use bubble_core::{Auth, BubbleSize, Command, EngineHandle, Event, Settings};
use eframe::egui::{self, Color32, FontDefinitions, ViewportBuilder, ViewportCommand, ViewportId};
use tracing::{debug, error, info, warn};

use crate::dialog::{Action, Content, Dialog, ErrorText, SignInForm};
use crate::fonts;
use crate::hotkey::Hotkey;
use crate::i18n::{self, I18n, Locale};
use crate::icon_art;
use crate::overlay::{self, Overlay, Request};
use crate::platform::{self, Platform};
use crate::settings_host::{Followup, SettingsHost};
use crate::settings_view;
use crate::shell::Shell;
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

/// The theme and the language of the windows (docs/specs.md, section 4.13), read at startup and
/// changed from the settings window.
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

/// What the tray, the hotkey, the menus and the settings window start with: the settings and their
/// file, the logs folder and the stored token's last characters.
pub struct ShellStart {
    pub hotkey: Hotkey,
    pub settings: Settings,
    pub settings_file: PathBuf,
    pub logs_dir: PathBuf,
    pub token_tail: Option<String>,
}

/// Runs the windows until the app quits.
pub fn run(
    engine: EngineHandle,
    show_requests: Receiver<()>,
    repaint: Repaint,
    look: Look,
    bubble: BubbleStart,
    shell: ShellStart,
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
        crate::native_options(root, look.mode),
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
                shell.settings.show_bubble,
            );
            Ok(Box::new(RuntimeApp::new(
                engine,
                show_requests,
                overlay,
                look,
                shell,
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
    let mut dialog = Dialog::new(Content::Error(text));
    let root = dialog.viewport_builder(platform.as_ref().ok());
    eframe::run_native(
        APP_NAME,
        crate::native_options(root, look.mode),
        Box::new(move |creation_context| {
            setup_context(
                &creation_context.egui_ctx,
                system_fonts.definitions,
                look.mode,
            );
            Ok(Box::new(ErrorApp {
                dialog,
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
    /// The settings, their window, and the theme and language they give.
    host: SettingsHost,
    /// A token was accepted and the user has not signed out since: the bubble, the tray icon and
    /// the hotkey work.
    signed_in: bool,
    root_visible: Option<bool>,
    root_frames: u32,
    engine_stopped: bool,
    /// Moves to the shell when it starts; read from the settings again after a sign-out.
    hotkey: Option<Hotkey>,
    shell: Option<Shell>,
    logs_dir: PathBuf,
    /// The last characters of the token being checked, kept once Todoist accepts it.
    pending_tail: Option<String>,
}

impl RuntimeApp {
    fn new(
        engine: EngineHandle,
        show_requests: Receiver<()>,
        overlay: Overlay,
        look: Look,
        start: ShellStart,
    ) -> Self {
        let auth = engine.snapshots.borrow().auth;
        let platform = Platform::new();
        if let Err(err) = &platform {
            warn!("platform layer unavailable: {err}");
        }
        let dialog =
            (auth == Auth::SignedOut).then(|| Dialog::new(Content::SignIn(SignInForm::default())));
        let mut host = SettingsHost::new(start.settings, Some(start.settings_file), look);
        if let Some(tail) = start.token_tail {
            host.set_token_tail(tail);
        }
        Self {
            overlay,
            engine,
            show_requests,
            dialog: Arc::new(Mutex::new(DialogState {
                dialog,
                actions: Vec::new(),
                platform,
                i18n: Arc::new(I18n::new(look.locale)),
            })),
            dialog_builder: None,
            host,
            signed_in: auth == Auth::SignedIn,
            root_visible: None,
            root_frames: 0,
            engine_stopped: false,
            hotkey: Some(start.hotkey),
            shell: None,
            logs_dir: start.logs_dir,
            pending_tail: None,
        }
    }

    /// The tray icon and the hotkey, once a token is accepted (lot 8 decision).
    fn start_shell(&mut self, ctx: &egui::Context) {
        if !self.signed_in {
            return;
        }
        let Some(hotkey) = self.hotkey.take() else {
            return;
        };
        let snapshot = self.engine.snapshots.borrow().clone();
        let look = self.host.look();
        let shell = Shell::start(
            ctx,
            hotkey,
            (look.mode, look.locale),
            &snapshot,
            self.overlay.show_bubble(),
            true,
        );
        self.overlay.set_menu_info(shell.hotkey_shown(), true);
        self.host
            .set_hotkey_taken(shell.hotkey_unavailable().map(str::to_owned));
        self.shell = Some(shell);
    }

    /// The tray's clicks and menu choices and the hotkey's presses go to the overlay; the tray
    /// shows the engine's state.
    fn handle_shell(&mut self, ctx: &egui::Context) {
        let Some(shell) = &mut self.shell else {
            return;
        };
        if shell.dispatch(&mut self.overlay) {
            wake_root(ctx);
        }
        shell.update(&self.engine.snapshots.borrow());
    }

    /// Carries out what the overlay asked: Show bubble saved to the settings, the settings window
    /// or the logs folder opened, the app quit.
    fn handle_overlay_requests(&mut self, ctx: &egui::Context) {
        for request in self.overlay.take_requests() {
            match request {
                Request::ShowBubble(on) => {
                    self.host.show_bubble(on, self.shell.as_mut());
                    wake_root(ctx);
                }
                Request::OpenSettings => {
                    if self.signed_in {
                        self.host.open(ctx);
                        wake_root(ctx);
                    }
                }
                Request::OpenLogs => self.open_logs(),
                Request::Quit => {
                    info!("quit chosen in a menu");
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                }
            }
        }
    }

    fn open_logs(&self) {
        match platform::open_folder(&self.logs_dir) {
            Ok(()) => info!("logs folder opened"),
            Err(err) => warn!("cannot open the logs folder: {err}"),
        }
    }

    /// Applies what the user changed in the settings window, and what follows from it here.
    fn handle_settings_actions(&mut self, ctx: &egui::Context) {
        let actions = self.host.take_actions();
        if actions.is_empty() {
            return;
        }
        for action in actions {
            let followup = self
                .host
                .apply(ctx, action, &mut self.overlay, self.shell.as_mut());
            match followup {
                Some(Followup::ReplaceToken) => self.replace_token(ctx),
                Some(Followup::SignOut) => {
                    info!("sign out confirmed");
                    if self.engine.commands.send(Command::SignOut).is_err() {
                        error!("the sync engine stopped: cannot sign out");
                        self.host
                            .sign_out_failed("the sync engine stopped".to_owned());
                    }
                }
                Some(Followup::OpenLogs) => self.open_logs(),
                Some(Followup::Locale(locale)) => {
                    lock(&self.dialog).i18n = Arc::new(I18n::new(locale));
                    ctx.request_repaint_of(dialog_id());
                }
                None => {}
            }
        }
        wake_root(ctx);
    }

    /// Replace in the settings: the first-run window, while the stored token keeps working
    /// (lot 9 decision). An open dialog comes to the front instead.
    fn replace_token(&mut self, ctx: &egui::Context) {
        let mut state = lock(&self.dialog);
        if state.dialog.is_some() {
            ctx.send_viewport_cmd_to(dialog_id(), ViewportCommand::Focus);
            return;
        }
        info!("replacing the token");
        state.dialog = Some(Dialog::new(Content::SignIn(SignInForm::replacing())));
        wake_root(ctx);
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
        match event {
            Event::Lists(lists) => {
                debug!(
                    "engine event: lists of {} ({} overdue, {} today)",
                    lists.day,
                    lists.today.overdue.len(),
                    lists.today.today.len()
                );
                self.overlay.set_lists(lists);
                return;
            }
            Event::SignedOut => {
                debug!("engine event: {event:?}");
                self.signed_out(ctx);
                return;
            }
            Event::SignOutFailed(err) => {
                warn!("sign out failed: {err}");
                self.host.sign_out_failed(err);
                return;
            }
            _ => {}
        }
        debug!("engine event: {event:?}");
        let mut state = lock(&self.dialog);
        match event {
            Event::SignedIn => {
                self.signed_in = true;
                if let Some(tail) = self.pending_tail.take() {
                    self.host.set_token_tail(tail);
                }
                if matches!(
                    state.dialog.as_ref().map(|dialog| &dialog.content),
                    Some(Content::SignIn(_))
                ) {
                    state.dialog = None;
                }
            }
            Event::SignInFailed(failure) => {
                self.pending_tail = None;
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
            Event::Lists(_) | Event::SignedOut | Event::SignOutFailed(_) => {}
        }
    }

    /// The token is gone from the keyring and the cache is cleared (lot 9 decision): the settings
    /// window closes, the bubble, the tray icon and the hotkey go, and the first-run window
    /// opens; closing it quits.
    fn signed_out(&mut self, ctx: &egui::Context) {
        info!("signed out");
        self.host.close(self.shell.as_mut());
        self.shell = None;
        self.signed_in = false;
        self.overlay.signed_out();
        self.host.set_token_tail(String::new());
        self.host.set_hotkey_taken(None);
        match Hotkey::parse(&self.host.settings().hotkey) {
            Ok(hotkey) => self.hotkey = Some(hotkey),
            Err(err) => error!("no hotkey after the next sign-in: {err}"),
        }
        lock(&self.dialog).dialog = Some(Dialog::new(Content::SignIn(SignInForm::default())));
        wake_root(ctx);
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
                    let tail = settings_view::token_tail(&token);
                    if self.engine.commands.send(Command::SignIn(token)).is_err() {
                        error!("the sync engine stopped: the token cannot be checked");
                        state.dialog =
                            Some(Dialog::new(Content::Error(ErrorText::engine_stopped())));
                    } else if let Some(Content::SignIn(form)) =
                        state.dialog.as_mut().map(|dialog| &mut dialog.content)
                    {
                        self.pending_tail = Some(tail);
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

    /// The bubble hides over a fullscreen window and comes back after it (lot 9 decision).
    fn follow_fullscreen(&mut self, ctx: &egui::Context) {
        if !self.signed_in {
            return;
        }
        self.overlay.poll_fullscreen(ctx);
        if self.root_visible != Some(self.overlay.bubble_visible()) {
            wake_root(ctx);
        }
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let mut state = lock(&self.dialog);
        let DialogState {
            dialog, platform, ..
        } = &mut *state;
        let Some(dialog) = dialog.as_mut() else {
            self.dialog_builder = None;
            return;
        };
        // The icon follows a theme change made in the settings meanwhile.
        let builder = self
            .dialog_builder
            .get_or_insert_with(|| dialog.viewport_builder(platform.as_ref().ok()))
            .clone()
            .with_icon(icon_art::window_icon(theme::current_mode(ctx)));
        drop(state);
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
        self.start_shell(ctx);
        self.handle_shell(ctx);
        self.handle_dialog_actions(ctx);
        self.handle_settings_actions(ctx);
        self.handle_show_requests(ctx);
        self.handle_overlay_requests(ctx);
        self.send_overlay_commands();
        self.follow_fullscreen(ctx);
        let snapshot = self.engine.snapshots.borrow().clone();
        self.host.sync(ctx, snapshot.queued + snapshot.failed);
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
        if self.signed_in {
            let snapshot = self.engine.snapshots.borrow().clone();
            self.overlay.ui(ui, &snapshot);
            self.send_overlay_commands();
            self.handle_overlay_requests(&ctx);
        }
        let visible = self.signed_in && self.overlay.bubble_visible();
        if self.root_visible != Some(visible) {
            ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
            self.root_visible = Some(visible);
        }
        self.show_dialog(&ctx);
        self.host.show(&ctx);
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

/// The root's next pass runs `ui` even while its window is hidden, minimized or occluded: the
/// dialog and the bubble's windows only open from there.
pub fn wake_root(ctx: &egui::Context) {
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

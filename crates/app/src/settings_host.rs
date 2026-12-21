//! The owner's side of the settings window (docs/specs.md, section 4.9; lot 9 decisions), shared
//! by a normal launch and `--demo`: it opens the window as a deferred viewport, so that it keeps its
//! own frame rate while the bubble is hidden, and applies each change at once: the hotkey, start at
//! login, the bubble, the theme, the language and the log level. A normal launch writes every change
//! to `settings.toml`; `--demo` keeps them in memory, writes no autostart entry and disables
//! Replace and Sign out.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use bubble_core::Settings;
use eframe::egui::{self, ViewportBuilder, ViewportCommand, ViewportId};
use tracing::{debug, error, info, warn};

use crate::autostart;
use crate::hotkey::Hotkey;
use crate::i18n::{self, I18n, Locale};
use crate::icon_art;
use crate::logging;
use crate::overlay::Overlay;
use crate::platform::Platform;
use crate::settings_view::{self, SettingsAction, SettingsView, SettingsWindow, SignOut};
use crate::shell::Shell;
use crate::theme;
use crate::ui::Look;

/// What only the owner can carry out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Followup {
    /// Open the first-run window to replace the token.
    ReplaceToken,
    /// Ask the engine to sign out.
    SignOut,
    OpenLogs,
    /// The UI language changed: the owner's other windows follow.
    Locale(Locale),
}

/// The window and what the user did in it, shared with its deferred viewport.
struct Shared {
    window: Option<SettingsWindow>,
    actions: Vec<SettingsAction>,
    platform: Result<Platform, String>,
    i18n: Arc<I18n>,
}

pub struct SettingsHost {
    shared: Arc<Mutex<Shared>>,
    /// Kept while the window is open: a builder that changes would reconfigure the window.
    builder: Option<ViewportBuilder>,
    settings: Settings,
    /// Where the settings are written; `None` in `--demo`, which keeps them in memory.
    file: Option<PathBuf>,
    look: Look,
    token_tail: String,
    hotkey_taken: Option<String>,
    save_error: Option<String>,
}

impl SettingsHost {
    pub fn new(settings: Settings, file: Option<PathBuf>, look: Look) -> Self {
        let platform = Platform::new();
        if let Err(err) = &platform {
            warn!("platform layer unavailable: {err}");
        }
        Self {
            shared: Arc::new(Mutex::new(Shared {
                window: None,
                actions: Vec::new(),
                platform,
                i18n: Arc::new(I18n::new(look.locale)),
            })),
            builder: None,
            settings,
            file,
            look,
            token_tail: String::new(),
            hotkey_taken: None,
            save_error: None,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The theme and the language the windows show now.
    pub fn look(&self) -> Look {
        self.look
    }

    /// The stored token's last characters, which the API token row shows.
    pub fn set_token_tail(&mut self, tail: String) {
        self.token_tail = tail;
    }

    /// The hotkey the OS refused at startup, which the hotkey row names.
    pub fn set_hotkey_taken(&mut self, hotkey: Option<String>) {
        self.hotkey_taken = hotkey;
    }

    /// Opens the window on the monitor under the pointer, or brings it to the front.
    pub fn open(&mut self, ctx: &egui::Context) {
        let mut shared = lock(&self.shared);
        if shared.window.is_some() {
            ctx.send_viewport_cmd_to(settings_id(), ViewportCommand::Focus);
            return;
        }
        info!("settings window opened");
        let mut view = SettingsView::new(self.settings.clone(), self.token_tail.clone());
        view.demo = self.file.is_none();
        view.logs = self.file.is_some();
        shared.window = Some(SettingsWindow::new(view));
    }

    /// Closes the window, the hotkey working again if it was recording.
    pub fn close(&mut self, shell: Option<&mut Shell>) {
        let window = lock(&self.shared).window.take();
        if window.is_some_and(|window| window.view.recording)
            && let Some(shell) = shell
        {
            shell.resume_hotkey();
        }
        self.builder = None;
    }

    /// The keyring kept the token: the Sign out row says why.
    pub fn sign_out_failed(&mut self, error: String) {
        if let Some(window) = lock(&self.shared).window.as_mut() {
            window.view.sign_out = SignOut::Failed(error);
        }
    }

    /// What the user did since the last call.
    pub fn take_actions(&mut self) -> Vec<SettingsAction> {
        std::mem::take(&mut lock(&self.shared).actions)
    }

    /// Gives the window the settings as applied, the errors and the changes Sign out would drop;
    /// repaints it when they changed.
    pub fn sync(&self, ctx: &egui::Context, unsent: u32) {
        let mut shared = lock(&self.shared);
        let Some(window) = shared.window.as_mut() else {
            return;
        };
        let view = &mut window.view;
        let changed = view.settings != self.settings
            || view.token_tail != self.token_tail
            || view.hotkey_taken != self.hotkey_taken
            || view.save_error != self.save_error
            || view.unsent != unsent;
        if !changed {
            return;
        }
        view.settings = self.settings.clone();
        view.token_tail.clone_from(&self.token_tail);
        view.hotkey_taken.clone_from(&self.hotkey_taken);
        view.save_error.clone_from(&self.save_error);
        view.unsent = unsent;
        ctx.request_repaint_of(settings_id());
    }

    /// Applies `action`; returns what only the owner can do. Call it from the root's pass.
    pub fn apply(
        &mut self,
        ctx: &egui::Context,
        action: SettingsAction,
        overlay: &mut Overlay,
        shell: Option<&mut Shell>,
    ) -> Option<Followup> {
        debug!("settings: {action:?}");
        match action {
            SettingsAction::Record(on) => {
                if let Some(shell) = shell {
                    if on {
                        shell.suspend_hotkey();
                    } else {
                        shell.resume_hotkey();
                    }
                }
            }
            SettingsAction::Hotkey(hotkey) => self.set_hotkey(hotkey, overlay, shell),
            SettingsAction::StartAtLogin(on) => self.set_start_at_login(on),
            // The overlay asks its owner to show or hide the bubble, which calls `show_bubble`.
            SettingsAction::ShowBubble(on) => overlay.set_show_bubble(on),
            SettingsAction::BubbleSize(size) => {
                self.settings.bubble_size = size;
                self.save("bubble_size");
                overlay.set_size(ctx, size);
            }
            SettingsAction::Theme(setting) => {
                self.settings.theme = setting;
                self.save("theme");
                // System reads the OS setting again (lot 9 decision).
                self.look.mode = theme::resolve(setting, theme::detect_os_mode);
                info!("{:?} theme", self.look.mode);
                theme::set_mode(ctx, self.look.mode);
                if let Some(shell) = shell {
                    shell.set_look(self.look.mode, self.look.locale);
                }
            }
            SettingsAction::Language(setting) => {
                self.settings.language = setting;
                self.save("language");
                let locale = Locale::resolve(setting, i18n::os_locale);
                if locale != self.look.locale {
                    info!("{locale:?} language");
                    self.look.locale = locale;
                    let i18n = I18n::new(locale);
                    if let Some(builder) = &mut self.builder {
                        builder.title = Some(settings_view::title(&i18n));
                    }
                    lock(&self.shared).i18n = Arc::new(i18n);
                    overlay.set_i18n(I18n::new(locale));
                    if let Some(shell) = shell {
                        shell.set_look(self.look.mode, locale);
                    }
                    return Some(Followup::Locale(locale));
                }
            }
            SettingsAction::LogLevel(level) => {
                self.settings.log_level = level;
                self.save("log_level");
                match logging::set_level(level) {
                    Ok(()) => info!("log level {level:?}"),
                    Err(err) => warn!("log level {level:?} not applied: {err}"),
                }
            }
            SettingsAction::ReplaceToken => return Some(Followup::ReplaceToken),
            SettingsAction::SignOut => return Some(Followup::SignOut),
            SettingsAction::OpenLogs => return Some(Followup::OpenLogs),
            SettingsAction::Close => {
                info!("settings window closed");
                lock(&self.shared).window = None;
                self.builder = None;
            }
        }
        None
    }

    /// Show bubble changed, from a menu or the window: written to the settings, ticked in the tray.
    pub fn show_bubble(&mut self, on: bool, shell: Option<&mut Shell>) {
        if let Some(shell) = shell {
            shell.set_show_bubble(on);
        }
        self.settings.show_bubble = on;
        self.save("show_bubble");
    }

    /// Shows the window while it is open.
    pub fn show(&mut self, ctx: &egui::Context) {
        let mut shared = lock(&self.shared);
        let Shared {
            window,
            platform,
            i18n,
            ..
        } = &mut *shared;
        let Some(window) = window.as_mut() else {
            self.builder = None;
            return;
        };
        // The icon follows a theme change made in the window.
        let builder = self
            .builder
            .get_or_insert_with(|| window.viewport_builder(i18n, platform.as_ref().ok()))
            .clone()
            .with_icon(icon_art::window_icon(theme::current_mode(ctx)));
        drop(shared);
        let shared = Arc::clone(&self.shared);
        ctx.show_viewport_deferred(settings_id(), builder, move |ui, _class| {
            let mut shared = lock(&shared);
            let Shared {
                window,
                actions,
                platform,
                i18n,
            } = &mut *shared;
            if let Some(window) = window.as_mut() {
                let new = window.ui(ui, platform.as_ref().ok(), i18n);
                if !new.is_empty() {
                    actions.extend(new);
                    ui.ctx().request_repaint_of(ViewportId::ROOT);
                }
            }
        });
    }

    fn set_hotkey(&mut self, hotkey: Hotkey, overlay: &mut Overlay, shell: Option<&mut Shell>) {
        let Some(shell) = shell else {
            warn!("hotkey {} not applied: no hotkey listener", hotkey.text());
            return;
        };
        let text = hotkey.text().to_owned();
        match shell.replace_hotkey(hotkey) {
            Ok(()) => {
                self.hotkey_taken = None;
                self.settings.hotkey = text;
                self.save("hotkey");
            }
            // The previous hotkey works again; nothing is written (lot 9 decision).
            Err(err) => {
                info!("hotkey {text} refused by the OS: {err}");
                self.hotkey_taken = Some(text);
            }
        }
        overlay.set_menu_info(shell.hotkey_shown(), self.file.is_some());
    }

    /// Writes or removes the autostart entry first: when the OS refuses, the switch goes back and
    /// nothing is written to the settings. `--demo` writes no entry.
    fn set_start_at_login(&mut self, on: bool) {
        if self.file.is_some()
            && let Err(err) = autostart::set(on)
        {
            warn!("start at login {on} refused: {err}");
            self.set_start_at_login_error(Some(err));
            return;
        }
        self.set_start_at_login_error(None);
        self.settings.start_with_os = on;
        self.save("start_with_os");
    }

    fn set_start_at_login_error(&self, error: Option<String>) {
        if let Some(window) = lock(&self.shared).window.as_mut() {
            window.view.start_at_login_error = error;
        }
    }

    /// Writes the settings; a failure is logged and shown under the window's title until a save
    /// succeeds, and the change holds for this run. `--demo` writes nothing.
    fn save(&mut self, change: &str) {
        let Some(file) = &self.file else {
            debug!("demo: {change} kept in memory");
            return;
        };
        match self.settings.save(file) {
            Ok(()) => {
                info!("{change} saved to the settings");
                self.save_error = None;
            }
            Err(err) => {
                error!("{change} kept for this run only: {err}");
                self.save_error = Some(err.to_string());
            }
        }
    }
}

pub fn settings_id() -> ViewportId {
    ViewportId::from_hash_of("settings")
}

/// A panic while the lock was held already reached the log: the state is used as it is.
fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

//! A normal launch (docs/plan.md, lot 4a): settings, logs, single instance, keyring and cache, then
//! the engine thread and the windows. Any failure before the windows open shows the error window.

use std::fs;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use bubble_core::{Engine, EngineConfig, Notify, Settings, SettingsError, Store};
use tokio::runtime::Runtime;
use tracing::{debug, error, info, warn};

use crate::autostart;
use crate::dialog::ErrorText;
use crate::hotkey::Hotkey;
use crate::logging::{self, LogGuard};
use crate::paths::Paths;
use crate::settings_view;
use crate::single_instance::{self, Instance, Listener};
use crate::token_store::TokenStore;
use crate::ui::{self, BubbleStart, Look, Repaint, ShellStart};
use crate::ui_state::UiState;

/// How long the app waits for the engine to stop when it quits.
const ENGINE_STOP_TIMEOUT: Duration = Duration::from_secs(2);

pub fn run() -> ExitCode {
    // Until the settings are read, the windows follow the OS theme and language.
    let paths = match Paths::from_os() {
        Ok(paths) => paths,
        Err(err) => return fail(ErrorText::other(err), system_look()),
    };
    let loaded = match Settings::load_or_create(&paths.settings_file) {
        Ok(loaded) => loaded,
        Err(SettingsError::Invalid { path, message }) => {
            return fail(ErrorText::settings(&path, message), system_look());
        }
        Err(err) => return fail(ErrorText::other(err.to_string()), system_look()),
    };
    let _log_guard: LogGuard = match logging::init(&paths.logs_dir, loaded.settings.log_level) {
        Ok(guard) => guard,
        Err(err) => {
            return fail(ErrorText::other(err), Look::from_settings(&loaded.settings));
        }
    };
    info!(
        "Bubble for Todoist {} starting, {} renderer, {} build",
        env!("CARGO_PKG_VERSION"),
        crate::RENDERER_NAME,
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
    let look = Look::from_settings(&loaded.settings);
    info!("{:?} theme, {:?} language", look.mode, look.locale);
    // A hotkey the app cannot read stops the start, as any invalid setting (lot 8 decision).
    let hotkey = match Hotkey::parse(&loaded.settings.hotkey) {
        Ok(hotkey) => hotkey,
        Err(message) => return fail(ErrorText::settings(&paths.settings_file, message), look),
    };
    debug!("files: {paths:?}");
    if loaded.created {
        info!(
            "settings written with the defaults to {}",
            paths.settings_file.display()
        );
    }
    for key in &loaded.unknown_keys {
        warn!(
            "unknown key {key:?} in {}: ignored",
            paths.settings_file.display()
        );
    }

    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .thread_name("engine")
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            return fail(
                ErrorText::other(format!("cannot start the engine: {err}")),
                look,
            );
        }
    };
    let listener = match runtime.block_on(single_instance::acquire()) {
        Ok(Instance::First(listener)) => listener,
        Ok(Instance::Second) => {
            info!("another instance runs: asked it to show itself");
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            return fail(
                ErrorText::other(format!("cannot check for another running instance: {err}")),
                look,
            );
        }
    };
    // The first instance only: the entry points at this executable, wherever it moved (lot 9
    // decision). A failure leaves the app running.
    match autostart::set(loaded.settings.start_with_os) {
        Ok(()) => info!(
            "start at login {}",
            if loaded.settings.start_with_os {
                "registered"
            } else {
                "removed"
            }
        ),
        Err(err) => warn!("start at login not updated: {err}"),
    }

    let token_store = match TokenStore::open() {
        Ok(store) => Arc::new(store),
        Err(err) => return fail(ErrorText::keyring(err), look),
    };
    let token = match token_store.load() {
        Ok(token) => token,
        Err(err) => return fail(ErrorText::keyring(err), look),
    };
    info!(
        "{}",
        if token.is_some() {
            "a token is stored"
        } else {
            "no token stored: first run"
        }
    );

    let store = match open_cache(&paths) {
        Ok(store) => store,
        Err(err) => return fail(ErrorText::other(err), look),
    };
    let bubble = BubbleStart {
        size: loaded.settings.bubble_size,
        state: UiState::load(&store),
    };
    let repaint = Repaint::default();
    let notify: Notify = {
        let repaint = repaint.clone();
        Arc::new(move || repaint.request())
    };
    let (engine, handle) = match Engine::new(
        store,
        token.as_ref(),
        EngineConfig::default(),
        token_store,
        Arc::clone(&notify),
    ) {
        Ok(started) => started,
        Err(err) => {
            return fail(
                ErrorText::other(format!("cannot start the engine: {err}")),
                look,
            );
        }
    };
    let (show_sender, show_requests) = mpsc::channel();
    let on_show = move || {
        if show_sender.send(()).is_err() {
            debug!("the windows are closed: show request dropped");
        }
        notify();
    };
    let engine_thread = match EngineThread::spawn(runtime, engine, listener, on_show) {
        Ok(thread) => thread,
        Err(err) => {
            return fail(
                ErrorText::other(format!("cannot start the engine: {err}")),
                look,
            );
        }
    };

    let shell = ShellStart {
        hotkey,
        token_tail: token.as_ref().map(settings_view::token_tail),
        settings: loaded.settings,
        settings_file: paths.settings_file.clone(),
        logs_dir: paths.logs_dir.clone(),
    };
    let result = ui::run(handle, show_requests, repaint, look, bubble, shell);
    engine_thread.wait();
    match result {
        Ok(()) => {
            info!("Bubble for Todoist quits");
            ExitCode::SUCCESS
        }
        Err(err) => {
            error!("the windows failed: {err}");
            ExitCode::FAILURE
        }
    }
}

fn open_cache(paths: &Paths) -> Result<Store, String> {
    if let Some(folder) = paths.cache_file.parent() {
        fs::create_dir_all(folder)
            .map_err(|err| format!("cannot create the cache folder {}: {err}", folder.display()))?;
    }
    Store::open(&paths.cache_file).map_err(|err| {
        format!(
            "cannot open the cache {}: {err}",
            paths.cache_file.display()
        )
    })
}

/// The OS theme and language, for an error before the settings are read.
fn system_look() -> Look {
    Look::from_settings(&Settings::default())
}

/// Logs the error, to stderr too when the logger is not up yet, and shows it until the user quits.
fn fail(text: ErrorText, look: Look) -> ExitCode {
    let line = text.log_line();
    if tracing::dispatcher::has_been_set() {
        error!("{line}");
    } else {
        eprintln!("{line}");
    }
    if let Err(err) = ui::run_error(text, look) {
        error!("the error window failed: {err}");
        eprintln!("the error window failed: {err}");
    }
    ExitCode::FAILURE
}

/// The engine thread: a current-thread tokio runtime running the engine and the single-instance
/// listener (docs/specs.md, section 6.2).
struct EngineThread {
    stopped: mpsc::Receiver<()>,
}

impl EngineThread {
    fn spawn(
        runtime: Runtime,
        engine: Engine,
        listener: Listener,
        on_show: impl Fn() + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        let (stopped_sender, stopped) = mpsc::channel();
        std::thread::Builder::new()
            .name("engine".to_owned())
            .spawn(move || {
                runtime.block_on(async move {
                    let listener = tokio::spawn(listener.serve(on_show));
                    engine.run().await;
                    listener.abort();
                });
                runtime.shutdown_timeout(ENGINE_STOP_TIMEOUT);
                if stopped_sender.send(()).is_err() {
                    debug!("the app quit before the engine stopped");
                }
            })?;
        Ok(Self { stopped })
    }

    /// The windows are closed, so the engine's command channel is too: the engine stops at its next
    /// step, or is left behind after a while.
    fn wait(self) {
        match self.stopped.recv_timeout(ENGINE_STOP_TIMEOUT) {
            Ok(()) => debug!("the engine stopped"),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                warn!("the engine did not stop in time: left behind");
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => error!("the engine thread failed"),
        }
    }
}

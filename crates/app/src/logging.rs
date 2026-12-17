//! Logging (docs/specs.md, section 6.6): a file per UTC day in the logs folder, 7 kept, plus stderr
//! in debug builds or when launched from a terminal. Lines carry the local time with its offset.
//! The level of the settings applies to the app's crates; dependencies, which log through `log`
//! too, stay at warn or below.

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use bubble_core::LogLevel;
use tracing::level_filters::LevelFilter;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::Registry;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::time::ChronoLocal;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::reload;
use tracing_subscriber::util::SubscriberInitExt as _;

const FILE_PREFIX: &str = "todoist-bubble";
const FILE_SUFFIX: &str = "log";
const FILES_KEPT: usize = 7;
const APP_CRATES: [&str; 3] = ["todoist_bubble", "bubble_core", "todoist_api"];

/// Changes the level filter of the installed logger, for the Log level setting.
static LEVEL: OnceLock<reload::Handle<Targets, Registry>> = OnceLock::new();

/// Keeps the file writer's thread flushing until the end of `main`.
pub struct LogGuard {
    _file: WorkerGuard,
}

pub fn init(logs_dir: &Path, level: LogLevel) -> Result<LogGuard, String> {
    fs::create_dir_all(logs_dir).map_err(|err| {
        format!(
            "cannot create the logs folder {}: {err}",
            logs_dir.display()
        )
    })?;
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(FILE_PREFIX)
        .filename_suffix(FILE_SUFFIX)
        .max_log_files(FILES_KEPT)
        .build(logs_dir)
        .map_err(|err| format!("cannot open a log file in {}: {err}", logs_dir.display()))?;
    let (file_writer, file_guard) = tracing_appender::non_blocking(appender);

    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(file_writer)
        .with_ansi(false)
        .with_timer(ChronoLocal::rfc_3339());
    let stderr_layer = stderr::sink().map(|sink| {
        tracing_subscriber::fmt::layer()
            .with_writer(sink.writer)
            .with_ansi(sink.ansi)
            .with_timer(ChronoLocal::rfc_3339())
    });
    tracing_subscriber::registry()
        .with(level_layer(level))
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(|err| format!("cannot install the logger: {err}"))?;

    log_panics();
    Ok(LogGuard { _file: file_guard })
}

/// The logger of `--demo`: stderr only, when there is a console, without any log file.
pub fn init_stderr(level: LogLevel) {
    let Some(sink) = stderr::sink() else {
        return;
    };
    let layer = tracing_subscriber::fmt::layer()
        .with_writer(sink.writer)
        .with_ansi(sink.ansi)
        .with_timer(ChronoLocal::rfc_3339());
    if let Err(err) = tracing_subscriber::registry()
        .with(level_layer(level))
        .with(layer)
        .try_init()
    {
        eprintln!("cannot install the logger: {err}");
    }
}

/// Applies `level` to the installed logger at once (lot 9).
pub fn set_level(level: LogLevel) -> Result<(), String> {
    let handle = LEVEL
        .get()
        .ok_or_else(|| "no logger is installed".to_owned())?;
    handle
        .reload(filter(level))
        .map_err(|err| format!("cannot change the log level: {err}"))
}

/// The level filter, applied to every layer, kept to change it later.
fn level_layer(level: LogLevel) -> reload::Layer<Targets, Registry> {
    let (layer, handle) = reload::Layer::new(filter(level));
    if LEVEL.set(handle).is_err() {
        eprintln!("a logger was already installed: the log level of the new one cannot change");
    }
    layer
}

fn filter(level: LogLevel) -> Targets {
    let app = level_filter(level);
    let dependencies = app.min(LevelFilter::WARN);
    APP_CRATES.iter().fold(
        Targets::new().with_default(dependencies),
        |targets, name| targets.with_target(*name, app),
    )
}

fn level_filter(level: LogLevel) -> LevelFilter {
    match level {
        LogLevel::Error => LevelFilter::ERROR,
        LogLevel::Warn => LevelFilter::WARN,
        LogLevel::Info => LevelFilter::INFO,
        LogLevel::Debug => LevelFilter::DEBUG,
        LogLevel::Trace => LevelFilter::TRACE,
    }
}

/// Release builds have no console: a panic reaches the log file too.
fn log_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        default_hook(info);
    }));
}

struct StderrSink {
    writer: BoxMakeWriter,
    ansi: bool,
}

#[cfg(not(windows))]
mod stderr {
    use std::io::IsTerminal as _;

    use super::{BoxMakeWriter, StderrSink};

    pub(super) fn sink() -> Option<StderrSink> {
        let terminal = std::io::stderr().is_terminal();
        (cfg!(debug_assertions) || terminal).then(|| StderrSink {
            writer: BoxMakeWriter::new(std::io::stderr),
            ansi: terminal,
        })
    }
}

#[cfg(windows)]
mod stderr {
    use std::fs::OpenOptions;
    use std::sync::Arc;

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE,
    };

    use super::{BoxMakeWriter, StderrSink};

    /// Debug builds use the console subsystem: stderr is always there. Release builds use the GUI
    /// subsystem: stderr exists only when redirected; otherwise the console of the terminal that
    /// launched the app, if any, is attached.
    pub(super) fn sink() -> Option<StderrSink> {
        if cfg!(debug_assertions) || stderr_is_open() {
            return Some(StderrSink {
                writer: BoxMakeWriter::new(std::io::stderr),
                ansi: false,
            });
        }
        // SAFETY: plain call without pointers.
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
            return None;
        }
        // The logger is not installed yet: without the console, the log file is the only output.
        match OpenOptions::new().write(true).open("CONOUT$") {
            Ok(console) => Some(StderrSink {
                writer: BoxMakeWriter::new(Arc::new(console)),
                ansi: false,
            }),
            Err(_) => None,
        }
    }

    fn stderr_is_open() -> bool {
        // SAFETY: plain query call without pointers.
        let handle = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
        !handle.is_null() && handle != INVALID_HANDLE_VALUE
    }
}

#[cfg(test)]
mod tests {
    use tracing::Level;

    use super::*;

    fn enabled(targets: &Targets, target: &str, level: Level) -> bool {
        targets.would_enable(target, &level)
    }

    #[test]
    fn app_crates_follow_the_setting_and_dependencies_stay_at_warn() {
        let targets = filter(LogLevel::Debug);
        assert!(enabled(&targets, "bubble_core::engine", Level::DEBUG));
        assert!(enabled(&targets, "todoist_bubble", Level::DEBUG));
        assert!(enabled(&targets, "todoist_api::client", Level::DEBUG));
        assert!(!enabled(&targets, "todoist_api::client", Level::TRACE));
        assert!(enabled(&targets, "wgpu_core::device", Level::WARN));
        assert!(!enabled(&targets, "wgpu_core::device", Level::INFO));
    }

    #[test]
    fn dependencies_follow_an_error_setting() {
        let targets = filter(LogLevel::Error);
        assert!(!enabled(&targets, "winit::window", Level::WARN));
        assert!(enabled(&targets, "winit::window", Level::ERROR));
        assert!(!enabled(&targets, "bubble_core", Level::WARN));
    }
}

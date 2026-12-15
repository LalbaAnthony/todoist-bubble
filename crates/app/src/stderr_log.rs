//! Minimal `log` backend for the spike: eframe, winit and the renderers log through `log`.
//! The level comes from `SPIKE_LOG` (error, warn, info, debug, trace), default warn.

use std::str::FromStr;
use std::time::Instant;

use log::{LevelFilter, Log, Metadata, Record};

struct StderrLog {
    started: Instant,
}

impl Log for StderrLog {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        let elapsed = self.started.elapsed();
        eprintln!(
            "{:>4}.{:03} {:<5} {}: {}",
            elapsed.as_secs(),
            elapsed.subsec_millis(),
            record.level(),
            record.target(),
            record.args()
        );
    }

    fn flush(&self) {}
}

pub fn init(started: Instant) {
    let level = std::env::var("SPIKE_LOG")
        .ok()
        .and_then(|value| LevelFilter::from_str(&value).ok())
        .unwrap_or(LevelFilter::Warn);
    match log::set_boxed_logger(Box::new(StderrLog { started })) {
        Ok(()) => log::set_max_level(level),
        Err(err) => eprintln!("logger not installed: {err}"),
    }
}

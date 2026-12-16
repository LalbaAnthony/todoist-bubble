//! Core of Bubble for Todoist: SQLite store, sync engine, operation queue and replay, domain queries and settings model.
//!
//! The crate has no GUI dependency and is fully testable headless.

mod day;
mod engine;
mod settings;
mod store;
mod sync;
mod tasks;

pub use day::{due_day, due_time};
pub use engine::{
    Auth, Command, Engine, EngineConfig, EngineError, EngineHandle, Event, Notify, SYNC_INTERVAL,
    SignInFailure, Snapshot, TokenVault,
};
pub use settings::{
    BubbleSize, DEFAULT_HOTKEY, Language, LoadedSettings, LogLevel, Settings, SettingsError, Theme,
};
pub use store::{ApplySummary, Store, StoreError};
pub use sync::{READ_RESOURCES, SyncError, full_sync, read_sync};
pub use tasks::{Lists, TaskDue, TaskRow, TodayView, UPCOMING_DAYS, UpcomingDay};

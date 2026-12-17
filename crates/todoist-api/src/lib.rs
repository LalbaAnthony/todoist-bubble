//! Typed client for Todoist API v1: sync read, sync commands, quick-add, models and error classes.
//!
//! The crate knows nothing of the local cache or the UI. It never retries: the caller classifies
//! each [`Error`] with [`Error::class`] and decides (docs/specs.md, section 5.4).

mod client;
mod command;
mod due;
mod error;
mod ids;
mod model;
mod raw;
mod sync;
mod token;

pub use client::{Client, ClientConfig, DEFAULT_BASE_URL, USER_AGENT};
pub use command::{Command, CommandKind, DueUpdate, ItemUpdate, MAX_COMMANDS_PER_REQUEST};
pub use due::{Due, DueDate};
pub use error::{ApiError, Error, ErrorClass, NetworkErrorKind};
pub use ids::{LabelId, ProjectId, TaskId, UserId};
pub use model::{Item, Label, Priority, Project, User, weekday_from_start_day};
pub use raw::WithRaw;
pub use sync::{CommandStatus, ResourceType, SyncRequest, SyncResponse, SyncToken};
pub use token::ApiToken;

pub use chrono_tz::Tz;
pub use reqwest::Url;
pub use uuid::Uuid;

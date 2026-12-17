//! Replaying the queue (docs/specs.md, section 5.4): the steps the engine sends, what a failed
//! request means for the operations it carried, and the backoff between attempts.

use std::time::Duration;

use todoist_api::{ErrorClass, NetworkErrorKind, TaskId};

use crate::queue::OperationId;

/// The first delay after a transient failure; it doubles after each one.
pub const REPLAY_BACKOFF_FIRST: Duration = Duration::from_secs(5);
/// The longest delay between two attempts.
pub const REPLAY_BACKOFF_MAX: Duration = Duration::from_secs(5 * 60);

/// The next request of a replay, planned from the head of the queue.
#[derive(Debug)]
pub(crate) enum ReplayStep {
    /// Consecutive sync commands, at most 100, in queue order.
    Commands(Vec<(OperationId, todoist_api::Command)>),
    /// A quick-add, alone: it flushes the commands before it.
    QuickAdd { op: OperationId, text: String },
    /// An uncertain quick-add: an incremental read sync first, then the search for its task.
    Guard(OperationId),
}

/// What the engine does after a replay step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReplayOutcome {
    /// Todoist answered: the engine is online, and a read sync follows the replay.
    pub answered: bool,
    pub next: NextReplay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NextReplay {
    /// Go on with the rest of the queue at once.
    Now,
    /// Try again after the backoff, or after Todoist's `retry_after` when longer.
    Later {
        retry_after: Option<Duration>,
        /// Todoist could not be reached.
        offline: bool,
    },
    /// Todoist refused the token: the queue waits for a new one.
    Paused(String),
}

impl ReplayOutcome {
    pub(crate) fn sent() -> Self {
        Self {
            answered: true,
            next: NextReplay::Now,
        }
    }
}

/// What the duplicate guard decided for an uncertain quick-add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum GuardOutcome {
    /// Its task was found: it is linked to it and not sent again.
    Linked(TaskId),
    /// No task matches: it is sent again.
    Resend,
}

/// What a failed request means for the operations it carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RequestFailure {
    /// Try again later.
    Retry {
        retry_after: Option<Duration>,
        offline: bool,
        /// The request may have reached Todoist and been applied: a quick-add becomes uncertain.
        maybe_applied: bool,
        message: String,
    },
    /// HTTP 401.
    Authentication(String),
    /// Retrying the same request cannot succeed: the operations move to the failed list.
    Permanent {
        /// A quick-add whose task may exist, such as after a response that does not match the
        /// model: a Retry searches for it first.
        maybe_applied: bool,
        message: String,
    },
}

impl RequestFailure {
    pub(crate) fn of(error: &todoist_api::Error) -> Self {
        let message = error.to_string();
        let maybe_applied = match error {
            todoist_api::Error::Network { kind, .. } => *kind != NetworkErrorKind::Connect,
            todoist_api::Error::Http { status, .. } => (500..=599).contains(status),
            todoist_api::Error::Decode(_) => true,
            todoist_api::Error::Setup(_) | todoist_api::Error::InvalidRequest(_) => false,
        };
        match error.class() {
            ErrorClass::Transient => Self::Retry {
                retry_after: error.retry_after(),
                offline: matches!(error, todoist_api::Error::Network { .. }),
                maybe_applied,
                message,
            },
            ErrorClass::Authentication => Self::Authentication(message),
            ErrorClass::Permanent => Self::Permanent {
                maybe_applied,
                message,
            },
        }
    }
}

/// The delay before the next attempt after a transient failure: doubles from `first` up to `max`.
#[derive(Clone, Debug)]
pub(crate) struct Backoff {
    first: Duration,
    max: Duration,
    next: Duration,
}

impl Backoff {
    pub(crate) fn new(first: Duration, max: Duration) -> Self {
        Self {
            first,
            max,
            next: first.min(max),
        }
    }

    /// The delay to wait now; the next one is twice as long.
    pub(crate) fn delay(&mut self) -> Duration {
        let delay = self.next;
        self.next = (self.next * 2).min(self.max);
        delay
    }

    pub(crate) fn reset(&mut self) {
        self.next = self.first.min(self.max);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http(status: u16, retry_after: Option<Duration>) -> todoist_api::Error {
        todoist_api::Error::Http {
            status,
            api_error: None,
            retry_after,
        }
    }

    #[test]
    fn backoff_doubles_from_5_s_to_5_min_and_resets() {
        let mut backoff = Backoff::new(REPLAY_BACKOFF_FIRST, REPLAY_BACKOFF_MAX);
        let delays: Vec<u64> = (0..8).map(|_| backoff.delay().as_secs()).collect();
        assert_eq!(delays, [5, 10, 20, 40, 80, 160, 300, 300]);
        backoff.reset();
        assert_eq!(backoff.delay(), REPLAY_BACKOFF_FIRST);
    }

    #[test]
    fn http_failures_are_classified() {
        let retry_after = Some(Duration::from_secs(30));
        assert!(matches!(
            RequestFailure::of(&http(429, retry_after)),
            RequestFailure::Retry {
                retry_after: Some(_),
                offline: false,
                maybe_applied: false,
                ..
            }
        ));
        assert!(matches!(
            RequestFailure::of(&http(502, None)),
            RequestFailure::Retry {
                maybe_applied: true,
                ..
            }
        ));
        assert!(matches!(
            RequestFailure::of(&http(401, None)),
            RequestFailure::Authentication(_)
        ));
        assert!(matches!(
            RequestFailure::of(&http(404, None)),
            RequestFailure::Permanent {
                maybe_applied: false,
                ..
            }
        ));
        assert!(matches!(
            RequestFailure::of(&todoist_api::Error::Decode("missing field".to_owned())),
            RequestFailure::Permanent {
                maybe_applied: true,
                ..
            }
        ));
    }
}

//! Completed rows in the panel (docs/specs.md, section 4.7; docs/design.md, Motion). The engine
//! hides a completed task from its lists at once; the panel keeps a completed row struck through
//! for `MOTION_COMPLETED`, then collapses it. While rows complete, the panel keeps the lists it
//! shows and holds the engine's newer ones until every completed row is gone.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bubble_core::Lists;
use todoist_api::TaskId;

use crate::theme::{MOTION_COLLAPSE, MOTION_COMPLETED};

/// How a completed row is drawn at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowPhase {
    /// Struck through, at its full height.
    Struck,
    /// Struck through, at this share of its height, from 1 down to 0.
    Collapsing(f32),
    /// Collapsed: not drawn.
    Gone,
}

pub struct Completions {
    animations: bool,
    started: Vec<(TaskId, Instant)>,
    /// The latest lists from the engine and when they came, held while rows complete.
    held: Option<(Arc<Lists>, Instant)>,
}

impl Completions {
    /// Without `animations`, a row goes at once when its strike-through ends.
    pub fn new(animations: bool) -> Self {
        Self {
            animations,
            started: Vec::new(),
            held: None,
        }
    }

    /// The user completed the task of this row at `now`.
    pub fn start(&mut self, id: TaskId, now: Instant) {
        if !self.started.iter().any(|(started, _)| *started == id) {
            self.started.push((id, now));
        }
    }

    /// The phase of every completed row at `now`.
    pub fn phases(&self, now: Instant) -> Vec<(TaskId, RowPhase)> {
        self.started
            .iter()
            .map(|(id, at)| {
                (
                    id.clone(),
                    phase_at(now.saturating_duration_since(*at), self.animations),
                )
            })
            .collect()
    }

    /// The engine's lists came at `now`: returns the lists to show now, or holds them while rows
    /// complete.
    pub fn lists_came(&mut self, lists: Arc<Lists>, now: Instant) -> Option<Arc<Lists>> {
        if self.started.is_empty() {
            return Some(lists);
        }
        self.held = Some((lists, now));
        self.release(now)
    }

    /// The held lists, once every completed row is gone and lists that came after the last
    /// completion are held: earlier ones may still show the completed task.
    pub fn release(&mut self, now: Instant) -> Option<Arc<Lists>> {
        let last = self.started.iter().map(|(_, at)| *at).max()?;
        if phase_at(now.saturating_duration_since(last), self.animations) != RowPhase::Gone {
            return None;
        }
        if self.held.as_ref().is_none_or(|(_, came)| *came <= last) {
            return None;
        }
        self.started.clear();
        self.held.take().map(|(lists, _)| lists)
    }
}

fn phase_at(elapsed: Duration, animations: bool) -> RowPhase {
    let struck = Duration::from_secs_f32(MOTION_COMPLETED);
    if elapsed < struck {
        return RowPhase::Struck;
    }
    if !animations {
        return RowPhase::Gone;
    }
    let progress = (elapsed - struck).as_secs_f32() / MOTION_COLLAPSE;
    if progress >= 1.0 {
        RowPhase::Gone
    } else {
        RowPhase::Collapsing((1.0 - progress).powi(3))
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    fn lists(day: u32) -> Arc<Lists> {
        Arc::new(Lists {
            day: NaiveDate::from_ymd_opt(2025, 12, day).expect("valid test date"),
            timezone: chrono_tz::UTC,
            language: None,
            today: Default::default(),
            upcoming: Vec::new(),
            pending: Vec::new(),
            failed: Vec::new(),
            start_day: chrono::Weekday::Mon,
            projects: Vec::new(),
            labels: Vec::new(),
        })
    }

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn a_completed_row_is_struck_then_collapses_then_goes() {
        let start = Instant::now();
        let mut completions = Completions::new(true);
        completions.start(TaskId::new("a"), start);
        let phase = |at| completions.phases(at)[0].1;

        assert_eq!(phase(after(start, 1_499)), RowPhase::Struck);
        match phase(after(start, 1_560)) {
            RowPhase::Collapsing(share) => assert!(share > 0.0 && share < 1.0),
            other => panic!("expected a collapsing row, got {other:?}"),
        }
        assert_eq!(phase(after(start, 1_620)), RowPhase::Gone);
    }

    #[test]
    fn without_animations_the_row_goes_when_the_strike_through_ends() {
        let start = Instant::now();
        let mut completions = Completions::new(false);
        completions.start(TaskId::new("a"), start);

        assert_eq!(
            completions.phases(after(start, 1_499))[0].1,
            RowPhase::Struck
        );
        assert_eq!(completions.phases(after(start, 1_500))[0].1, RowPhase::Gone);
    }

    #[test]
    fn lists_are_shown_at_once_when_nothing_completes() {
        let mut completions = Completions::new(true);
        assert_eq!(
            completions.lists_came(lists(1), Instant::now()),
            Some(lists(1))
        );
    }

    #[test]
    fn lists_wait_until_every_completed_row_is_gone() {
        let start = Instant::now();
        let mut completions = Completions::new(true);
        completions.start(TaskId::new("a"), start);
        completions.start(TaskId::new("b"), after(start, 1_000));

        assert_eq!(completions.lists_came(lists(1), after(start, 10)), None);
        assert_eq!(completions.lists_came(lists(2), after(start, 1_010)), None);
        assert_eq!(
            completions.release(after(start, 1_700)),
            None,
            "a is gone, b is still struck"
        );
        assert_eq!(completions.release(after(start, 2_700)), Some(lists(2)));
        assert!(completions.phases(after(start, 2_700)).is_empty());
        assert_eq!(
            completions.lists_came(lists(3), after(start, 2_800)),
            Some(lists(3))
        );
    }

    #[test]
    fn lists_older_than_the_last_completion_are_not_released() {
        let start = Instant::now();
        let mut completions = Completions::new(true);
        completions.start(TaskId::new("a"), start);
        assert_eq!(completions.lists_came(lists(1), after(start, 10)), None);
        completions.start(TaskId::new("b"), after(start, 1_000));
        assert_eq!(
            completions.release(after(start, 2_700)),
            None,
            "the held lists may still show b"
        );

        assert_eq!(
            completions.lists_came(lists(2), after(start, 2_710)),
            Some(lists(2)),
            "every row is gone: newer lists show at once"
        );
    }

    #[test]
    fn completing_a_row_twice_keeps_its_first_start() {
        let start = Instant::now();
        let mut completions = Completions::new(true);
        completions.start(TaskId::new("a"), start);
        completions.start(TaskId::new("a"), after(start, 1_000));
        assert_eq!(completions.phases(after(start, 1_620)).len(), 1);
        assert_eq!(completions.phases(after(start, 1_620))[0].1, RowPhase::Gone);
    }
}

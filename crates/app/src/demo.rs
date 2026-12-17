//! `todoist-bubble --demo`: the real bubble and panel with sample tasks, a developer tool. It reads
//! no settings, keyring or cache and never syncs: the bubble starts at the bottom-right corner, its
//! position and the panel size last until it quits, and opening the panel runs a fake 1.5 s sync.
//! The theme and the language follow the OS; the sample day is today in UTC.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bubble_core::{
    Auth, BubbleSize, Command, Language, Lists, LogLevel, Snapshot, TaskDue, TaskRow, Theme,
    TodayView, UPCOMING_DAYS, UpcomingDay,
};
use chrono::{Days, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use eframe::egui::{self, Color32};
use todoist_api::{DueDate, Priority, ProjectId, TaskId};
use tracing::{debug, info};

use crate::i18n::{self, I18n, Locale};
use crate::overlay::{self, Overlay};
use crate::platform::{self, Platform};
use crate::ui_state::UiState;
use crate::{fonts, logging, theme};

const TITLE: &str = "Bubble for Todoist demo";
/// The fake sync that opening the panel starts: longer than the footer's 1 s threshold.
const FAKE_SYNC: Duration = Duration::from_millis(1500);

pub fn run() -> eframe::Result {
    logging::init_stderr(LogLevel::Debug);
    let system_fonts = fonts::load();
    let mode = theme::resolve(Theme::System, theme::detect_os_mode);
    let locale = Locale::resolve(Language::System, i18n::os_locale);
    let animations = platform::animations_enabled();
    info!("demo: {mode:?} theme, {locale:?} language, animations {animations}");
    let platform = Platform::new();
    let size = BubbleSize::M;
    eframe::run_native(
        TITLE,
        crate::native_options(overlay::root_builder(size)),
        Box::new(move |creation_context| {
            creation_context
                .egui_ctx
                .set_fonts(system_fonts.definitions);
            theme::apply(&creation_context.egui_ctx, mode);
            let overlay = Overlay::new(
                platform,
                I18n::new(locale),
                size,
                animations,
                UiState::default(),
            );
            Ok(Box::new(Demo::new(overlay)))
        }),
    )
}

struct Demo {
    overlay: Overlay,
    lists: Arc<Lists>,
    snapshot: Snapshot,
    sync_ends_at: Option<Instant>,
}

impl Demo {
    fn new(overlay: Overlay) -> Self {
        let timezone = chrono_tz::UTC;
        let now = Utc::now();
        let lists = Arc::new(sample_lists(now.date_naive(), timezone));
        let badge_count = lists.today.overdue.len() + lists.today.today.len();
        Self {
            overlay,
            lists,
            snapshot: Snapshot {
                auth: Auth::SignedIn,
                syncing: false,
                offline: false,
                last_synced_at: Some(now),
                last_error: None,
                badge_count: u32::try_from(badge_count).unwrap_or(u32::MAX),
                queued: 0,
                failed: 0,
            },
            sync_ends_at: None,
        }
    }

    fn run_commands(&mut self) {
        for command in self.overlay.take_commands() {
            match command {
                Command::SendLists | Command::WatchLists(true) => {
                    self.overlay.set_lists(Arc::clone(&self.lists));
                }
                Command::SyncNow => {
                    self.snapshot.syncing = true;
                    self.sync_ends_at = Some(Instant::now() + FAKE_SYNC);
                }
                Command::WatchLists(false) => {}
                Command::SaveUiState { key, value } => {
                    debug!("demo: UI state {key:?} = {value} kept in memory only");
                }
                Command::SignIn(_) => {}
                change @ (Command::QuickAdd(_)
                | Command::Update { .. }
                | Command::Move { .. }
                | Command::Close(_)
                | Command::Retry(_)
                | Command::Discard(_)) => {
                    debug!("demo: {change:?} ignored, the demo keeps no queue");
                }
            }
        }
    }
}

impl eframe::App for Demo {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self
            .sync_ends_at
            .is_some_and(|ends_at| Instant::now() >= ends_at)
        {
            self.sync_ends_at = None;
            self.snapshot.syncing = false;
            self.snapshot.last_synced_at = Some(Utc::now());
        }
        self.run_commands();
        self.overlay.ui(ui, &self.snapshot);
        self.run_commands();
    }
}

/// The mockups' tasks around `today`: two overdue, five due today, six in the next days.
pub fn sample_lists(today: NaiveDate, timezone: Tz) -> Lists {
    let day = |offset: i64| {
        let shifted = if offset < 0 {
            today.checked_sub_days(Days::new(offset.unsigned_abs()))
        } else {
            today.checked_add_days(Days::new(offset.unsigned_abs()))
        };
        shifted.unwrap_or(today)
    };
    let time = |hour, minute| NaiveTime::from_hms_opt(hour, minute, 0);
    let upcoming_tasks = [
        (
            1,
            sample(
                "Collect topics for the team retro",
                Priority::P2,
                day(1),
                time(10, 0),
                "Work",
            ),
        ),
        (
            1,
            sample(
                "Pick up the bike from the repair shop",
                Priority::P4,
                day(1),
                None,
                "Personal",
            )
            .labelled("errands"),
        ),
        (
            2,
            sample(
                "Pay the electricity bill",
                Priority::P1,
                day(2),
                None,
                "Home",
            )
            .recurring(),
        ),
        (
            3,
            sample(
                "Prepare the offline queue demo",
                Priority::P3,
                day(3),
                time(14, 0),
                "Side projects",
            )
            .under("Ship v0.1"),
        ),
        (
            5,
            sample(
                "Long run, 12 km",
                Priority::P4,
                day(5),
                time(8, 0),
                "Health",
            )
            .recurring(),
        ),
        (
            7,
            sample(
                "Book train tickets for the holidays",
                Priority::P2,
                day(7),
                None,
                "Personal",
            ),
        ),
    ];
    Lists {
        day: today,
        timezone,
        language: None,
        today: TodayView {
            overdue: vec![
                sample(
                    "Send the Q4 expense report",
                    Priority::P1,
                    day(-1),
                    time(17, 0),
                    "Work",
                ),
                sample(
                    "Renew passport photos",
                    Priority::P2,
                    day(-3),
                    None,
                    "Personal",
                )
                .labelled("errands"),
            ],
            today: vec![
                sample(
                    "Review pull request #128 for the sync engine",
                    Priority::P1,
                    today,
                    time(9, 30),
                    "Work",
                )
                .labelled("code"),
                sample(
                    "Call the dentist to move the appointment",
                    Priority::P3,
                    today,
                    time(11, 0),
                    "Personal",
                ),
                sample("Water the plants", Priority::P4, today, None, "Home").recurring(),
                sample(
                    "Draft the release notes",
                    Priority::P2,
                    today,
                    None,
                    "Side projects",
                )
                .under("Ship v0.1"),
                sample("Buy oat milk", Priority::P4, today, None, "Inbox").labelled("groceries"),
            ],
        },
        upcoming: (1..=i64::from(UPCOMING_DAYS))
            .map(|offset| UpcomingDay {
                day: day(offset),
                tasks: upcoming_tasks
                    .iter()
                    .filter(|(on, _)| *on == offset)
                    .map(|(_, task)| task.clone())
                    .collect(),
            })
            .collect(),
        pending: Vec::new(),
        failed: Vec::new(),
    }
}

fn sample(
    title: &str,
    priority: Priority,
    day: NaiveDate,
    time: Option<NaiveTime>,
    project: &str,
) -> TaskRow {
    let date = match time {
        Some(time) => DueDate::Floating(day.and_time(time)),
        None => DueDate::Date(day),
    };
    TaskRow {
        id: TaskId::new(title),
        content: title.to_owned(),
        description: String::new(),
        priority,
        due: Some(TaskDue {
            date,
            day,
            time,
            is_recurring: false,
            string: String::new(),
            lang: "en".to_owned(),
        }),
        project_id: ProjectId::new(project),
        project_name: Some(project.to_owned()),
        labels: Vec::new(),
        parent_id: None,
        parent_content: None,
        responsible_uid: None,
        pending_sync: false,
        pending_due: None,
        pending_since: None,
    }
}

trait SampleTask {
    fn labelled(self, label: &str) -> Self;
    fn recurring(self) -> Self;
    fn under(self, parent: &str) -> Self;
}

impl SampleTask for TaskRow {
    fn labelled(mut self, label: &str) -> Self {
        self.labels.push(label.to_owned());
        self
    }

    fn recurring(mut self) -> Self {
        if let Some(due) = &mut self.due {
            due.is_recurring = true;
        }
        self
    }

    fn under(mut self, parent: &str) -> Self {
        self.parent_id = Some(TaskId::new(parent));
        self.parent_content = Some(parent.to_owned());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_samples_fill_both_tabs() {
        let today = NaiveDate::from_ymd_opt(2025, 12, 15).expect("valid test date");
        let lists = sample_lists(today, chrono_tz::UTC);
        assert_eq!(lists.today.overdue.len(), 2);
        assert_eq!(lists.today.today.len(), 5);
        assert_eq!(lists.upcoming.len(), 7);
        assert!(lists.upcoming[3].tasks.is_empty(), "a day with nothing due");
        let upcoming: usize = lists.upcoming.iter().map(|day| day.tasks.len()).sum();
        assert_eq!(upcoming, 6);
    }
}

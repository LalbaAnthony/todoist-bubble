//! `todoist-bubble --demo`: the real bubble, panel and engine with sample tasks, a developer tool.
//! It reads no settings, keyring or cache and never reaches Todoist: the engine runs without a
//! token on a cache in memory filled with the samples, so changes wait in its queue and the panel
//! always shows the offline state. The bubble starts at the bottom-right corner; its position, the
//! panel and hotkey overlay sizes and the settings last until it quits. It shows the tray icon and
//! registers the default hotkey; its menus have no logs folder. The settings window applies every
//! change, the hotkey included, without writing a file or an autostart entry; Replace and Sign out
//! are disabled. The theme and the language start from the OS, the Todoist account's language
//! follows the UI's at startup, and the sample day is today in UTC.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::time::Duration;

use bubble_core::{
    BubbleSize, Engine, EngineConfig, EngineHandle, Event, Language, LogLevel, Notify, Settings,
    Snapshot, Store, Theme, TokenVault,
};
use chrono::{DateTime, Days, NaiveDate, Utc};
use eframe::egui::{self, Color32, ViewportCommand, ViewportId};
use serde_json::{Value, json};
use todoist_api::{ApiToken, SyncResponse};
use tracing::{debug, error, info};

use crate::hotkey::Hotkey;
use crate::i18n::{self, I18n, Locale};
use crate::overlay::{self, Overlay, Request};
use crate::platform::{self, Platform};
use crate::settings_host::SettingsHost;
use crate::shell::Shell;
use crate::ui::{self, Look, Repaint};
use crate::ui_state::UiState;
use crate::{fonts, logging, theme};

const TITLE: &str = "Bubble for Todoist demo";
const ENGINE_STOP_TIMEOUT: Duration = Duration::from_secs(2);

pub fn run() -> Result<(), String> {
    logging::init_stderr(LogLevel::Debug);
    let system_fonts = fonts::load();
    let mode = theme::resolve(Theme::System, theme::detect_os_mode);
    let locale = Locale::resolve(Language::System, i18n::os_locale);
    let animations = platform::animations_enabled();
    info!("demo: {mode:?} theme, {locale:?} language, animations {animations}");

    let store = sample_store(Utc::now(), locale.code())?;
    let repaint = Repaint::default();
    let notify: Notify = {
        let repaint = repaint.clone();
        Arc::new(move || repaint.request())
    };
    let (engine, handle) = Engine::new(
        store,
        None,
        EngineConfig::default(),
        Arc::new(NoVault),
        notify,
    )
    .map_err(|err| format!("cannot start the engine: {err}"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("cannot start the engine: {err}"))?;
    let (stopped_sender, stopped) = mpsc::channel();
    std::thread::Builder::new()
        .name("engine".to_owned())
        .spawn(move || {
            runtime.block_on(engine.run());
            runtime.shutdown_timeout(ENGINE_STOP_TIMEOUT);
            if stopped_sender.send(()).is_err() {
                debug!("demo: quit before the engine stopped");
            }
        })
        .map_err(|err| format!("cannot start the engine: {err}"))?;

    let platform = Platform::new();
    let size = BubbleSize::M;
    let result = eframe::run_native(
        TITLE,
        crate::native_options(overlay::root_builder(size), mode),
        Box::new(move |creation_context| {
            creation_context
                .egui_ctx
                .set_fonts(system_fonts.definitions);
            theme::apply(&creation_context.egui_ctx, mode);
            repaint.set(&creation_context.egui_ctx);
            let overlay = Overlay::new(
                platform,
                I18n::new(locale),
                size,
                animations,
                UiState::default(),
                true,
            );
            let mut host = SettingsHost::new(Settings::default(), None, Look { mode, locale });
            host.set_token_tail("demo".to_owned());
            Ok(Box::new(Demo {
                overlay,
                engine: handle,
                host,
                shell_started: false,
                shell: None,
                root_visible: None,
            }))
        }),
    );
    // The app is gone with its engine handle: the engine stops at its next step.
    match stopped.recv_timeout(ENGINE_STOP_TIMEOUT) {
        Ok(()) => debug!("demo: the engine stopped"),
        Err(RecvTimeoutError::Timeout) => error!("demo: the engine did not stop in time"),
        Err(RecvTimeoutError::Disconnected) => error!("demo: the engine thread failed"),
    }
    result.map_err(|err| err.to_string())
}

/// The demo never signs in: there is no token to store.
struct NoVault;

impl TokenVault for NoVault {
    fn save(&self, _token: &ApiToken) -> Result<(), String> {
        Err("the demo stores no token".to_owned())
    }

    fn delete(&self) -> Result<(), String> {
        Err("the demo has no token to delete".to_owned())
    }
}

struct Demo {
    overlay: Overlay,
    engine: EngineHandle,
    /// The settings in memory and their window.
    host: SettingsHost,
    shell_started: bool,
    shell: Option<Shell>,
    root_visible: Option<bool>,
}

impl Demo {
    fn send_commands(&mut self) {
        for command in self.overlay.take_commands() {
            if self.engine.commands.send(command).is_err() {
                error!("demo: the engine stopped, a command is lost");
            }
        }
    }

    /// The engine's state as the demo shows it: without a token the engine never reaches Todoist,
    /// so the demo shows it as offline.
    fn snapshot(&self) -> Snapshot {
        let mut snapshot = self.engine.snapshots.borrow().clone();
        snapshot.offline = true;
        snapshot
    }

    /// The tray icon and the default hotkey, at the first frame.
    fn start_shell(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.shell_started, true) {
            return;
        }
        let hotkey = match Hotkey::parse(&self.host.settings().hotkey) {
            Ok(hotkey) => hotkey,
            Err(err) => {
                error!("demo: no tray icon nor hotkey, the default hotkey is unreadable: {err}");
                return;
            }
        };
        let snapshot = self.snapshot();
        let look = self.host.look();
        let shell = Shell::start(
            ctx,
            hotkey,
            (look.mode, look.locale),
            &snapshot,
            self.overlay.show_bubble(),
            false,
        );
        self.overlay.set_menu_info(shell.hotkey_shown(), false);
        self.host
            .set_hotkey_taken(shell.hotkey_unavailable().map(str::to_owned));
        self.shell = Some(shell);
    }

    /// The settings window's changes, applied in memory; Replace and Sign out are disabled.
    fn handle_settings_actions(&mut self, ctx: &egui::Context) {
        let actions = self.host.take_actions();
        if actions.is_empty() {
            return;
        }
        for action in actions {
            let followup = self
                .host
                .apply(ctx, action, &mut self.overlay, self.shell.as_mut());
            if let Some(followup) = followup {
                debug!("demo: {followup:?} ignored");
            }
        }
        ui::wake_root(ctx);
    }

    /// Show bubble lasts until the demo quits; it has no logs folder.
    fn handle_requests(&mut self, ctx: &egui::Context) {
        for request in self.overlay.take_requests() {
            match request {
                Request::ShowBubble(on) => {
                    self.host.show_bubble(on, self.shell.as_mut());
                    ui::wake_root(ctx);
                }
                Request::OpenSettings => {
                    self.host.open(ctx);
                    ui::wake_root(ctx);
                }
                Request::OpenLogs => debug!("demo: no logs folder to open"),
                Request::Quit => {
                    info!("demo: quit chosen in a menu");
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for Demo {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        loop {
            match self.engine.events.try_recv() {
                Ok(Event::Lists(lists)) => self.overlay.set_lists(lists),
                Ok(event) => debug!("demo: {event:?} ignored"),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    error!("demo: the engine stopped");
                    break;
                }
            }
        }
        self.start_shell(ctx);
        let snapshot = self.snapshot();
        if let Some(shell) = &mut self.shell {
            if shell.dispatch(&mut self.overlay) {
                ui::wake_root(ctx);
            }
            shell.update(&snapshot);
        }
        self.handle_settings_actions(ctx);
        self.handle_requests(ctx);
        self.send_commands();
        self.overlay.poll_fullscreen(ctx);
        if self.root_visible != Some(self.overlay.bubble_visible()) {
            ui::wake_root(ctx);
        }
        let snapshot = self.snapshot();
        self.host.sync(ctx, snapshot.queued + snapshot.failed);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let snapshot = self.snapshot();
        self.overlay.ui(ui, &snapshot);
        self.send_commands();
        self.handle_requests(&ctx);
        let visible = self.overlay.bubble_visible();
        if self.root_visible != Some(visible) {
            ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
            self.root_visible = Some(visible);
        }
        self.host.show(&ctx);
    }
}

/// A cache in memory holding the samples around `now`, read by an account in `language`, such
/// as `en`, in UTC.
pub fn sample_store(now: DateTime<Utc>, language: &str) -> Result<Store, String> {
    let response: SyncResponse = serde_json::from_value(sample_sync(now.date_naive(), language))
        .map_err(|err| format!("invalid sample sync: {err}"))?;
    let mut store =
        Store::open_in_memory().map_err(|err| format!("cannot open the sample cache: {err}"))?;
    store
        .apply_sync(&response, now, &[])
        .map_err(|err| format!("cannot fill the sample cache: {err}"))?;
    Ok(store)
}

/// The mockups' tasks around `today` as a full sync: two overdue, five due today, six in the next
/// days; with a subproject and personal labels for the editor's lists.
fn sample_sync(today: NaiveDate, language: &str) -> Value {
    let day = |offset: i64| {
        let shifted = if offset < 0 {
            today.checked_sub_days(Days::new(offset.unsigned_abs()))
        } else {
            today.checked_add_days(Days::new(offset.unsigned_abs()))
        };
        shifted.unwrap_or(today)
    };
    let projects = [
        ("inbox", "Inbox", None),
        ("work", "Work", None),
        ("personal", "Personal", None),
        ("home", "Home", None),
        ("side", "Side projects", None),
        ("release", "Release", Some("side")),
        ("health", "Health", None),
    ];
    let labels = ["code", "errands", "groceries", "calls", "waiting"];
    let samples = [
        Sample::new("Send the Q4 expense report", 1, "work", day(-1)).at("17:00"),
        Sample::new("Renew passport photos", 2, "personal", day(-3)).labelled("errands"),
        Sample::new(
            "Review pull request #128 for the sync engine",
            1,
            "work",
            today,
        )
        .at("09:30")
        .labelled("code")
        .ordered(1),
        Sample::new(
            "Call the dentist to move the appointment",
            3,
            "personal",
            today,
        )
        .at("11:00")
        .described("Ask for a Friday afternoon slot.")
        .labelled("calls")
        .ordered(2),
        Sample::new("Water the plants", 4, "home", today)
            .recurring()
            .ordered(3),
        Sample::new("Draft the release notes", 2, "side", today)
            .under("ship")
            .ordered(4),
        Sample::new("Buy oat milk", 4, "inbox", today)
            .labelled("groceries")
            .ordered(5),
        Sample::new("Collect topics for the team retro", 2, "work", day(1)).at("10:00"),
        Sample::new(
            "Pick up the bike from the repair shop",
            4,
            "personal",
            day(1),
        )
        .labelled("errands"),
        Sample::new("Pay the electricity bill", 1, "home", day(2)).recurring(),
        Sample::new("Prepare the offline queue demo", 3, "side", day(3))
            .at("14:00")
            .under("ship"),
        Sample::new("Long run, 12 km", 4, "health", day(5))
            .at("08:00")
            .recurring(),
        Sample::new("Book train tickets for the holidays", 2, "personal", day(7)),
    ];
    let mut items: Vec<Value> = samples
        .iter()
        .enumerate()
        .map(|(index, sample)| sample.item(&format!("demo-{index}"), language))
        .collect();
    items.push(Sample::undated("Ship v0.1", 4, "side").item("ship", language));
    json!({
        "sync_token": "demo",
        "full_sync": true,
        "user": {
            "id": "demo",
            "lang": language,
            "inbox_project_id": "inbox",
            "tz_info": {"timezone": "UTC", "gmt_string": "+00:00", "hours": 0, "minutes": 0, "is_dst": 0}
        },
        "projects": projects
            .iter()
            .enumerate()
            .map(|(order, (id, name, parent))| json!({
                "id": id,
                "name": name,
                "color": "charcoal",
                "parent_id": parent,
                "child_order": order,
                "is_archived": false,
                "is_deleted": false
            }))
            .collect::<Vec<_>>(),
        "labels": labels
            .iter()
            .enumerate()
            .map(|(order, name)| json!({
                "id": format!("label-{name}"),
                "name": name,
                "color": "charcoal",
                "item_order": order,
                "is_deleted": false,
                "is_favorite": false
            }))
            .collect::<Vec<_>>(),
        "items": items
    })
}

/// One sample task: `priority` is the UI number, 1 for `p1`.
struct Sample {
    title: &'static str,
    description: &'static str,
    priority: u8,
    project: &'static str,
    day: Option<NaiveDate>,
    time: Option<&'static str>,
    recurring: bool,
    labels: Vec<&'static str>,
    parent: Option<&'static str>,
    day_order: i64,
}

impl Sample {
    fn new(title: &'static str, priority: u8, project: &'static str, day: NaiveDate) -> Self {
        Self {
            day: Some(day),
            ..Self::undated(title, priority, project)
        }
    }

    fn undated(title: &'static str, priority: u8, project: &'static str) -> Self {
        Self {
            title,
            description: "",
            priority,
            project,
            day: None,
            time: None,
            recurring: false,
            labels: Vec::new(),
            parent: None,
            day_order: -1,
        }
    }

    /// Due at this time, `HH:MM`, floating.
    fn at(mut self, time: &'static str) -> Self {
        self.time = Some(time);
        self
    }

    fn recurring(mut self) -> Self {
        self.recurring = true;
        self
    }

    fn described(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    fn labelled(mut self, label: &'static str) -> Self {
        self.labels.push(label);
        self
    }

    fn under(mut self, parent: &'static str) -> Self {
        self.parent = Some(parent);
        self
    }

    /// Its place in the day, as set in Todoist's Today view.
    fn ordered(mut self, day_order: i64) -> Self {
        self.day_order = day_order;
        self
    }

    /// The task as the Sync API sends it, with the priority inverted.
    fn item(&self, id: &str, language: &str) -> Value {
        let due = self.day.map(|day| {
            let date = match self.time {
                Some(time) => format!("{day}T{time}:00"),
                None => day.to_string(),
            };
            json!({
                "date": date,
                "timezone": null,
                "string": if self.recurring { "every day" } else { "" },
                "lang": language,
                "is_recurring": self.recurring
            })
        });
        json!({
            "id": id,
            "user_id": "demo",
            "project_id": self.project,
            "section_id": null,
            "parent_id": self.parent,
            "content": self.title,
            "description": self.description,
            "priority": 5 - self.priority,
            "due": due,
            "labels": self.labels,
            "child_order": 1,
            "day_order": self.day_order,
            "checked": false,
            "is_deleted": false,
            "responsible_uid": null,
            "added_by_uid": "demo",
            "added_at": "2025-01-01T08:00:00.000000Z"
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn the_samples_fill_both_tabs() {
        let now = Utc
            .with_ymd_and_hms(2025, 12, 15, 8, 0, 0)
            .single()
            .expect("valid test instant");
        let store = sample_store(now, "fr").expect("the samples load");
        let lists = store.lists(now).expect("the lists read");
        assert_eq!(lists.language.as_deref(), Some("fr"));
        assert_eq!(lists.today.overdue.len(), 2);
        let today: Vec<&str> = lists
            .today
            .today
            .iter()
            .map(|task| task.content.as_str())
            .collect();
        assert_eq!(
            today,
            [
                "Review pull request #128 for the sync engine",
                "Call the dentist to move the appointment",
                "Water the plants",
                "Draft the release notes",
                "Buy oat milk"
            ]
        );
        assert_eq!(
            lists.today.today[3].parent_content.as_deref(),
            Some("Ship v0.1")
        );
        assert_eq!(lists.upcoming.len(), 7);
        assert!(lists.upcoming[3].tasks.is_empty(), "a day with nothing due");
        let upcoming: usize = lists.upcoming.iter().map(|day| day.tasks.len()).sum();
        assert_eq!(upcoming, 6);
        assert_eq!(store.badge_count(now).expect("the badge counts"), 7);
    }
}

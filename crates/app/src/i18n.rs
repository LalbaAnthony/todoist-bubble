//! UI strings (docs/specs.md, section 4.13): Fluent catalogs in English and French, built into the
//! binary from `crates/app/i18n/`, and the language picked from the settings or the OS locale.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use tracing::{error, warn};
use unic_langid::LanguageIdentifier;

/// A UI language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    English,
    French,
}

impl Locale {
    pub const ALL: [Self; 2] = [Self::English, Self::French];

    /// The settings' choice, or the OS locale for `system`: French for any `fr` locale, English
    /// otherwise.
    pub fn resolve(setting: bubble_core::Language, os: impl FnOnce() -> Option<String>) -> Self {
        match setting {
            bubble_core::Language::English => Self::English,
            bubble_core::Language::French => Self::French,
            bubble_core::Language::System => os().map_or(Self::English, |tag| Self::from_tag(&tag)),
        }
    }

    /// The language of a locale tag such as `fr-FR`, `fr_CA.UTF-8` or `en-US`.
    pub fn from_tag(tag: &str) -> Self {
        let language = tag.split(['-', '_', '.', '@']).next().unwrap_or_default();
        if language.eq_ignore_ascii_case("fr") {
            Self::French
        } else {
            Self::English
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::French => "fr",
        }
    }

    fn catalog(self) -> &'static str {
        match self {
            Self::English => include_str!("../i18n/en/app.ftl"),
            Self::French => include_str!("../i18n/fr/app.ftl"),
        }
    }
}

/// The OS locale, such as `fr-FR`.
pub fn os_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// Every message of the catalogs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Close,
    Quit,
    SignInHeading,
    SignInIntro,
    SignInLink,
    SignInTokenRejected,
    SignInTokenLabel,
    SignInShow,
    SignInHide,
    SignInConnect,
    SignInChecking,
    SignInRefused,
    SignInUnreachable,
    /// Takes `error`.
    SignInFailed,
    /// Takes `name`.
    SignInCredit,
    ErrorKeyringHeading,
    ErrorKeyringWindows,
    ErrorKeyringLinux,
    ErrorSettingsHeading,
    /// Takes `path`.
    ErrorSettingsText,
    ErrorStartHeading,
    ErrorEngineStopped,
    QuickAddLabel,
    QuickAddHint,
    /// Takes `example`.
    QuickAddHintExample,
    TabToday,
    TabUpcoming,
    SectionOverdue,
    SectionToday,
    SectionPending,
    PendingOffline,
    PendingOnline,
    PendingNotParsed,
    RowWaiting,
    /// Takes `title`.
    RowComplete,
    DayYesterday,
    DayTomorrow,
    ListNothingDue,
    ListAllClear,
    ListSeeUpcoming,
    /// Takes `time`.
    FooterSynced,
    FooterSyncing,
    FooterOffline,
    /// Takes `count`, a number.
    FooterOfflineQueued,
    FooterAuthError,
    FooterNotSynced,
    /// Takes `title`.
    RowEdit,
    EditorLabel,
    EditorTitle,
    EditorDescription,
    EditorDue,
    EditorDueEmpty,
    EditorPickDate,
    EditorPriority,
    /// Takes `level`: 1 to 4.
    EditorPriorityLevel,
    EditorProject,
    EditorLabels,
    EditorLabelsEmpty,
    EditorHint,
    EditorCancel,
    EditorSave,
    /// Takes `month` (`jan` to `dec`) and `year`.
    PickerMonth,
    /// Takes `day`: `mon` to `sun`.
    PickerWeekday,
    PickerPrevious,
    PickerNext,
    PickerTime,
    PickerTimeHint,
    PickerRecurring,
    /// Takes `count`, a number.
    FooterFailed,
    FailedTitle,
    FailedBack,
    FailedKindQuickAdd,
    /// Takes `fields`, the `FailedField` names joined.
    FailedKindEdit,
    /// Takes `field`: `title`, `description`, `due`, `priority` or `labels`.
    FailedField,
    /// Takes `project`.
    FailedKindMove,
    FailedKindMoveUnknown,
    FailedKindComplete,
    FailedDiscard,
    FailedRetry,
    FailedUnknownTask,
    /// Takes `message`, Todoist's, in English.
    FailedRefused,
    FailedBehind,
    FailedOtherAccount,
    FailedNoTask,
    FailedMaybeApplied,
    /// Takes `day`: `mon` to `sun`.
    Weekday,
    /// Takes `day`: `mon` to `sun`.
    WeekdayShort,
    /// Takes `month`: `jan` to `dec`.
    MonthShort,
    /// Takes `weekday`, `day` (a number) and `month`.
    DateWeekdayDayMonth,
    /// Takes `day` (a number) and `month`.
    DateDayMonth,
    /// Takes `hour12`, `hour24`, `minute` and `period` (`am` or `pm`).
    Time,
    /// Takes `weekday`, `day` (a number), `month` and `year`.
    DateFull,
    /// Takes `date` and `time`.
    DateTime,
    MenuOpenPanel,
    MenuQuickAdd,
    MenuShowBubble,
    MenuOpenLogs,
    /// Takes `count`, a number.
    TrayTasksToday,
    TrayNothingToday,
    /// Takes `hotkey`.
    TrayHotkeyUnavailable,
    MenuSettings,
    SettingsTitle,
    SettingsAccount,
    SettingsToken,
    SettingsReplace,
    SettingsSignOut,
    SettingsGeneral,
    SettingsHotkey,
    SettingsRecording,
    /// Takes `hotkey`.
    SettingsHotkeyTaken,
    SettingsStartAtLogin,
    SettingsShowBubble,
    SettingsAppearance,
    SettingsBubbleSize,
    SettingsTheme,
    SettingsThemeSystem,
    SettingsThemeLight,
    SettingsThemeDark,
    SettingsLanguage,
    SettingsLanguageSystem,
    SettingsLanguageEn,
    SettingsLanguageFr,
    SettingsAdvanced,
    SettingsLogLevel,
    SettingsOpenLogs,
    /// Takes `error`.
    SettingsSaveFailed,
    /// Takes `error`.
    SettingsStartAtLoginFailed,
    /// Takes `count`, a number.
    SettingsSignOutLost,
    SettingsSignOutCache,
    SettingsCancel,
    /// Takes `error`.
    SettingsSignOutFailed,
    /// Takes `version` and `name`.
    SettingsAbout,
}

impl Msg {
    pub const ALL: [Self; 132] = [
        Self::Close,
        Self::Quit,
        Self::SignInHeading,
        Self::SignInIntro,
        Self::SignInLink,
        Self::SignInTokenRejected,
        Self::SignInTokenLabel,
        Self::SignInShow,
        Self::SignInHide,
        Self::SignInConnect,
        Self::SignInChecking,
        Self::SignInRefused,
        Self::SignInUnreachable,
        Self::SignInFailed,
        Self::SignInCredit,
        Self::ErrorKeyringHeading,
        Self::ErrorKeyringWindows,
        Self::ErrorKeyringLinux,
        Self::ErrorSettingsHeading,
        Self::ErrorSettingsText,
        Self::ErrorStartHeading,
        Self::ErrorEngineStopped,
        Self::QuickAddLabel,
        Self::QuickAddHint,
        Self::QuickAddHintExample,
        Self::TabToday,
        Self::TabUpcoming,
        Self::SectionOverdue,
        Self::SectionToday,
        Self::SectionPending,
        Self::PendingOffline,
        Self::PendingOnline,
        Self::PendingNotParsed,
        Self::RowWaiting,
        Self::RowComplete,
        Self::DayYesterday,
        Self::DayTomorrow,
        Self::ListNothingDue,
        Self::ListAllClear,
        Self::ListSeeUpcoming,
        Self::FooterSynced,
        Self::FooterSyncing,
        Self::FooterOffline,
        Self::FooterOfflineQueued,
        Self::FooterAuthError,
        Self::FooterNotSynced,
        Self::RowEdit,
        Self::EditorLabel,
        Self::EditorTitle,
        Self::EditorDescription,
        Self::EditorDue,
        Self::EditorDueEmpty,
        Self::EditorPickDate,
        Self::EditorPriority,
        Self::EditorPriorityLevel,
        Self::EditorProject,
        Self::EditorLabels,
        Self::EditorLabelsEmpty,
        Self::EditorHint,
        Self::EditorCancel,
        Self::EditorSave,
        Self::PickerMonth,
        Self::PickerWeekday,
        Self::PickerPrevious,
        Self::PickerNext,
        Self::PickerTime,
        Self::PickerTimeHint,
        Self::PickerRecurring,
        Self::FooterFailed,
        Self::FailedTitle,
        Self::FailedBack,
        Self::FailedKindQuickAdd,
        Self::FailedKindEdit,
        Self::FailedField,
        Self::FailedKindMove,
        Self::FailedKindMoveUnknown,
        Self::FailedKindComplete,
        Self::FailedDiscard,
        Self::FailedRetry,
        Self::FailedUnknownTask,
        Self::FailedRefused,
        Self::FailedBehind,
        Self::FailedOtherAccount,
        Self::FailedNoTask,
        Self::FailedMaybeApplied,
        Self::Weekday,
        Self::WeekdayShort,
        Self::MonthShort,
        Self::DateWeekdayDayMonth,
        Self::DateDayMonth,
        Self::Time,
        Self::DateFull,
        Self::DateTime,
        Self::MenuOpenPanel,
        Self::MenuQuickAdd,
        Self::MenuShowBubble,
        Self::MenuOpenLogs,
        Self::TrayTasksToday,
        Self::TrayNothingToday,
        Self::TrayHotkeyUnavailable,
        Self::MenuSettings,
        Self::SettingsTitle,
        Self::SettingsAccount,
        Self::SettingsToken,
        Self::SettingsReplace,
        Self::SettingsSignOut,
        Self::SettingsGeneral,
        Self::SettingsHotkey,
        Self::SettingsRecording,
        Self::SettingsHotkeyTaken,
        Self::SettingsStartAtLogin,
        Self::SettingsShowBubble,
        Self::SettingsAppearance,
        Self::SettingsBubbleSize,
        Self::SettingsTheme,
        Self::SettingsThemeSystem,
        Self::SettingsThemeLight,
        Self::SettingsThemeDark,
        Self::SettingsLanguage,
        Self::SettingsLanguageSystem,
        Self::SettingsLanguageEn,
        Self::SettingsLanguageFr,
        Self::SettingsAdvanced,
        Self::SettingsLogLevel,
        Self::SettingsOpenLogs,
        Self::SettingsSaveFailed,
        Self::SettingsStartAtLoginFailed,
        Self::SettingsSignOutLost,
        Self::SettingsSignOutCache,
        Self::SettingsCancel,
        Self::SettingsSignOutFailed,
        Self::SettingsAbout,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Quit => "quit",
            Self::SignInHeading => "sign-in-heading",
            Self::SignInIntro => "sign-in-intro",
            Self::SignInLink => "sign-in-link",
            Self::SignInTokenRejected => "sign-in-token-rejected",
            Self::SignInTokenLabel => "sign-in-token-label",
            Self::SignInShow => "sign-in-show",
            Self::SignInHide => "sign-in-hide",
            Self::SignInConnect => "sign-in-connect",
            Self::SignInChecking => "sign-in-checking",
            Self::SignInRefused => "sign-in-refused",
            Self::SignInUnreachable => "sign-in-unreachable",
            Self::SignInFailed => "sign-in-failed",
            Self::SignInCredit => "sign-in-credit",
            Self::ErrorKeyringHeading => "error-keyring-heading",
            Self::ErrorKeyringWindows => "error-keyring-windows",
            Self::ErrorKeyringLinux => "error-keyring-linux",
            Self::ErrorSettingsHeading => "error-settings-heading",
            Self::ErrorSettingsText => "error-settings-text",
            Self::ErrorStartHeading => "error-start-heading",
            Self::ErrorEngineStopped => "error-engine-stopped",
            Self::QuickAddLabel => "quick-add-label",
            Self::QuickAddHint => "quick-add-hint",
            Self::QuickAddHintExample => "quick-add-hint-example",
            Self::TabToday => "tab-today",
            Self::TabUpcoming => "tab-upcoming",
            Self::SectionOverdue => "section-overdue",
            Self::SectionToday => "section-today",
            Self::SectionPending => "section-pending",
            Self::PendingOffline => "pending-offline",
            Self::PendingOnline => "pending-online",
            Self::PendingNotParsed => "pending-not-parsed",
            Self::RowWaiting => "row-waiting",
            Self::RowComplete => "row-complete",
            Self::DayYesterday => "day-yesterday",
            Self::DayTomorrow => "day-tomorrow",
            Self::ListNothingDue => "list-nothing-due",
            Self::ListAllClear => "list-all-clear",
            Self::ListSeeUpcoming => "list-see-upcoming",
            Self::FooterSynced => "footer-synced",
            Self::FooterSyncing => "footer-syncing",
            Self::FooterOffline => "footer-offline",
            Self::FooterOfflineQueued => "footer-offline-queued",
            Self::FooterAuthError => "footer-auth-error",
            Self::FooterNotSynced => "footer-not-synced",
            Self::RowEdit => "row-edit",
            Self::EditorLabel => "editor-label",
            Self::EditorTitle => "editor-title",
            Self::EditorDescription => "editor-description",
            Self::EditorDue => "editor-due",
            Self::EditorDueEmpty => "editor-due-empty",
            Self::EditorPickDate => "editor-pick-date",
            Self::EditorPriority => "editor-priority",
            Self::EditorPriorityLevel => "editor-priority-level",
            Self::EditorProject => "editor-project",
            Self::EditorLabels => "editor-labels",
            Self::EditorLabelsEmpty => "editor-labels-empty",
            Self::EditorHint => "editor-hint",
            Self::EditorCancel => "editor-cancel",
            Self::EditorSave => "editor-save",
            Self::PickerMonth => "picker-month",
            Self::PickerWeekday => "picker-weekday",
            Self::PickerPrevious => "picker-previous",
            Self::PickerNext => "picker-next",
            Self::PickerTime => "picker-time",
            Self::PickerTimeHint => "picker-time-hint",
            Self::PickerRecurring => "picker-recurring",
            Self::FooterFailed => "footer-failed",
            Self::FailedTitle => "failed-title",
            Self::FailedBack => "failed-back",
            Self::FailedKindQuickAdd => "failed-kind-quick-add",
            Self::FailedKindEdit => "failed-kind-edit",
            Self::FailedField => "failed-field",
            Self::FailedKindMove => "failed-kind-move",
            Self::FailedKindMoveUnknown => "failed-kind-move-unknown",
            Self::FailedKindComplete => "failed-kind-complete",
            Self::FailedDiscard => "failed-discard",
            Self::FailedRetry => "failed-retry",
            Self::FailedUnknownTask => "failed-unknown-task",
            Self::FailedRefused => "failed-refused",
            Self::FailedBehind => "failed-behind",
            Self::FailedOtherAccount => "failed-other-account",
            Self::FailedNoTask => "failed-no-task",
            Self::FailedMaybeApplied => "failed-maybe-applied",
            Self::Weekday => "weekday",
            Self::WeekdayShort => "weekday-short",
            Self::MonthShort => "month-short",
            Self::DateWeekdayDayMonth => "date-weekday-day-month",
            Self::DateDayMonth => "date-day-month",
            Self::Time => "time",
            Self::DateFull => "date-full",
            Self::DateTime => "date-time",
            Self::MenuOpenPanel => "menu-open-panel",
            Self::MenuQuickAdd => "menu-quick-add",
            Self::MenuShowBubble => "menu-show-bubble",
            Self::MenuOpenLogs => "menu-open-logs",
            Self::TrayTasksToday => "tray-tasks-today",
            Self::TrayNothingToday => "tray-nothing-today",
            Self::TrayHotkeyUnavailable => "tray-hotkey-unavailable",
            Self::MenuSettings => "menu-settings",
            Self::SettingsTitle => "settings-title",
            Self::SettingsAccount => "settings-account",
            Self::SettingsToken => "settings-token",
            Self::SettingsReplace => "settings-replace",
            Self::SettingsSignOut => "settings-sign-out",
            Self::SettingsGeneral => "settings-general",
            Self::SettingsHotkey => "settings-hotkey",
            Self::SettingsRecording => "settings-recording",
            Self::SettingsHotkeyTaken => "settings-hotkey-taken",
            Self::SettingsStartAtLogin => "settings-start-at-login",
            Self::SettingsShowBubble => "settings-show-bubble",
            Self::SettingsAppearance => "settings-appearance",
            Self::SettingsBubbleSize => "settings-bubble-size",
            Self::SettingsTheme => "settings-theme",
            Self::SettingsThemeSystem => "settings-theme-system",
            Self::SettingsThemeLight => "settings-theme-light",
            Self::SettingsThemeDark => "settings-theme-dark",
            Self::SettingsLanguage => "settings-language",
            Self::SettingsLanguageSystem => "settings-language-system",
            Self::SettingsLanguageEn => "settings-language-en",
            Self::SettingsLanguageFr => "settings-language-fr",
            Self::SettingsAdvanced => "settings-advanced",
            Self::SettingsLogLevel => "settings-log-level",
            Self::SettingsOpenLogs => "settings-open-logs",
            Self::SettingsSaveFailed => "settings-save-failed",
            Self::SettingsStartAtLoginFailed => "settings-start-at-login-failed",
            Self::SettingsSignOutLost => "settings-sign-out-lost",
            Self::SettingsSignOutCache => "settings-sign-out-cache",
            Self::SettingsCancel => "settings-cancel",
            Self::SettingsSignOutFailed => "settings-sign-out-failed",
            Self::SettingsAbout => "settings-about",
        }
    }

    /// A value for every argument of the catalogs, for the gallery and the tests.
    pub fn sample_args() -> FluentArgs<'static> {
        let mut args = FluentArgs::new();
        args.set("error", "timeout");
        args.set("path", "settings.toml");
        args.set("time", "2:32 PM");
        args.set("day", 15);
        args.set("weekday", "Mon");
        args.set("month", "dec");
        args.set("hour12", "2");
        args.set("hour24", "14");
        args.set("minute", "32");
        args.set("period", "pm");
        args.set("example", "Call the bank tomorrow 10am #Personal p2");
        args.set("title", "Water the plants");
        args.set("count", 3);
        args.set("level", 1);
        args.set("fields", "title, due date");
        args.set("field", "due");
        args.set("project", "Work");
        args.set("message", "NOT_FOUND: Task not found");
        args.set("year", "2025");
        args.set("date", "Wed 17 Dec 2025");
        args.set("hotkey", "Ctrl+Alt+Space");
        args.set("name", crate::widgets::AUTHOR_NAME);
        args.set("version", "0.1.0");
        args
    }

    /// The keyring explanation of this OS.
    pub fn keyring_text() -> Self {
        if cfg!(windows) {
            Self::ErrorKeyringWindows
        } else {
            Self::ErrorKeyringLinux
        }
    }
}

/// The strings of one language.
pub struct I18n {
    locale: Locale,
    bundle: FluentBundle<FluentResource>,
}

impl I18n {
    pub fn new(locale: Locale) -> Self {
        let resource = FluentResource::try_new(locale.catalog().to_owned()).unwrap_or_else(
            |(resource, errors)| {
                error!(
                    "the {} catalog has syntax errors, its broken messages are skipped: {errors:?}",
                    locale.code()
                );
                resource
            },
        );
        let language: LanguageIdentifier = locale.code().parse().unwrap_or_default();
        let mut bundle = FluentBundle::new_concurrent(vec![language]);
        // egui would draw the Unicode isolation marks Fluent puts around arguments.
        bundle.set_use_isolating(false);
        if let Err(errors) = bundle.add_resource(resource) {
            error!(
                "the {} catalog defines messages twice: {errors:?}",
                locale.code()
            );
        }
        Self { locale, bundle }
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    pub fn text(&self, msg: Msg) -> String {
        self.format(msg, None)
    }

    /// The message with its arguments, such as `[("path", "…")]`.
    pub fn text_with(&self, msg: Msg, args: &[(&str, &str)]) -> String {
        let mut fluent_args = FluentArgs::new();
        for (name, value) in args {
            fluent_args.set(*name, *value);
        }
        self.format(msg, Some(&fluent_args))
    }

    /// The message with arguments of any type, such as numbers that select a variant.
    pub fn text_args(&self, msg: Msg, args: &FluentArgs<'_>) -> String {
        self.format(msg, Some(args))
    }

    /// The message, or its id when the catalog lacks it: a test keeps both catalogs complete.
    fn format(&self, msg: Msg, args: Option<&FluentArgs<'_>>) -> String {
        let Some(pattern) = self
            .bundle
            .get_message(msg.id())
            .and_then(|message| message.value())
        else {
            warn!(
                "message {} missing from the {} catalog",
                msg.id(),
                self.locale.code()
            );
            return msg.id().to_owned();
        };
        let mut errors = Vec::new();
        let text = self.bundle.format_pattern(pattern, args, &mut errors);
        if !errors.is_empty() {
            warn!(
                "message {} of the {} catalog: {errors:?}",
                msg.id(),
                self.locale.code()
            );
        }
        text.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fluent_bundle::FluentResource;
    use fluent_bundle::concurrent::FluentBundle;

    use super::*;

    /// The ids of the catalog's messages: every message of ours fits on one `id = value` line.
    fn ids(locale: Locale) -> BTreeSet<&'static str> {
        locale
            .catalog()
            .lines()
            .filter(|line| line.starts_with(|c: char| c.is_ascii_lowercase()))
            .filter_map(|line| line.split_once(" = ").map(|(id, _)| id))
            .collect()
    }

    #[test]
    fn both_catalogs_hold_exactly_the_messages_of_msg() {
        let expected: BTreeSet<&str> = Msg::ALL.iter().map(|msg| msg.id()).collect();
        for locale in Locale::ALL {
            assert!(
                FluentResource::try_new(locale.catalog().to_owned()).is_ok(),
                "the {} catalog parses",
                locale.code()
            );
            assert_eq!(ids(locale), expected, "{} catalog", locale.code());
        }
    }

    #[test]
    fn every_message_formats_without_errors() {
        for locale in Locale::ALL {
            let mut bundle = FluentBundle::new_concurrent(vec![
                locale.code().parse().expect("a valid language"),
            ]);
            bundle.set_use_isolating(false);
            bundle
                .add_resource(FluentResource::try_new(locale.catalog().to_owned()).expect("parses"))
                .expect("no message is defined twice");
            let args = Msg::sample_args();
            for msg in Msg::ALL {
                let pattern = bundle
                    .get_message(msg.id())
                    .and_then(|message| message.value())
                    .unwrap_or_else(|| panic!("{} has no value in {}", msg.id(), locale.code()));
                let mut errors = Vec::new();
                let text = bundle.format_pattern(pattern, Some(&args), &mut errors);
                assert!(errors.is_empty(), "{}: {errors:?}", msg.id());
                assert!(!text.trim().is_empty(), "{} is empty", msg.id());
            }
        }
    }

    #[test]
    fn arguments_are_inserted_without_isolation_marks() {
        let french = I18n::new(Locale::French);
        assert_eq!(
            french.text_with(Msg::SignInFailed, &[("error", "timeout")]),
            "La connexion a échoué\u{a0}: timeout"
        );
        let english = I18n::new(Locale::English);
        assert_eq!(
            english.text_with(Msg::ErrorSettingsText, &[("path", "/x/settings.toml")]),
            "Fix or delete /x/settings.toml, then start Bubble for Todoist again."
        );
        assert_eq!(english.text(Msg::SignInConnect), "Connect");
    }

    #[test]
    fn the_credit_lines_name_the_author_once_in_both_languages() {
        let name = crate::widgets::AUTHOR_NAME;
        for locale in Locale::ALL {
            let i18n = I18n::new(locale);
            for msg in [Msg::SignInCredit, Msg::SettingsAbout] {
                let text = i18n.text_with(msg, &[("name", name), ("version", "1.2.3")]);
                assert_eq!(
                    text.matches(name).count(),
                    1,
                    "{} in {}: {text}",
                    msg.id(),
                    locale.code()
                );
            }
        }
        assert_eq!(
            I18n::new(Locale::French)
                .text_with(Msg::SettingsAbout, &[("name", name), ("version", "1.2.3")]),
            "Bubble for Todoist 1.2.3 \u{b7} Fait par Anthony Lalba"
        );
        assert_eq!(
            I18n::new(Locale::English).text_with(Msg::SignInCredit, &[("name", name)]),
            "Made by Anthony Lalba"
        );
    }

    #[test]
    fn the_language_follows_the_settings_then_the_os() {
        use bubble_core::Language;
        let os = |tag: &str| {
            let tag = tag.to_owned();
            move || Some(tag)
        };
        assert_eq!(
            Locale::resolve(Language::English, os("fr-FR")),
            Locale::English
        );
        assert_eq!(
            Locale::resolve(Language::French, os("en-US")),
            Locale::French
        );
        assert_eq!(
            Locale::resolve(Language::System, os("fr-FR")),
            Locale::French
        );
        assert_eq!(
            Locale::resolve(Language::System, os("fr_CA.UTF-8")),
            Locale::French
        );
        assert_eq!(Locale::resolve(Language::System, os("FR")), Locale::French);
        assert_eq!(
            Locale::resolve(Language::System, os("de-DE")),
            Locale::English
        );
        assert_eq!(
            Locale::resolve(Language::System, os("fry")),
            Locale::English
        );
        assert_eq!(Locale::resolve(Language::System, || None), Locale::English);
    }
}

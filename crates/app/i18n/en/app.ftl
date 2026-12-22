# Bubble for Todoist, English catalog. Every message here exists in fr/app.ftl too.

## Window controls

close = Close
quit = Quit

## First-run window (docs/specs.md, section 4.11)

sign-in-heading = Connect to Todoist
sign-in-intro = Bubble for Todoist needs your personal API token. Copy it from Todoist: Settings, Integrations, Developer.
sign-in-link = Open Todoist integrations settings
sign-in-token-rejected = Todoist no longer accepts the saved token. Enter a new one.
sign-in-token-label = API token
sign-in-show = Show
sign-in-hide = Hide
sign-in-connect = Connect
sign-in-checking = Checking…
sign-in-refused = Todoist refused this token. Check that you copied all of it.
sign-in-unreachable = Cannot reach Todoist. Check your connection and try again.
# $error: the error, in English.
sign-in-failed = Sign-in failed: { $error }
# Under Connect. $name: the author's name, drawn as a link.
sign-in-credit = Made by { $name }

## Error windows

error-keyring-heading = System keyring unavailable
error-keyring-windows = Bubble for Todoist keeps your Todoist token in Windows Credential Manager, which returned an error.
error-keyring-linux = Bubble for Todoist keeps your Todoist token in the system keyring, through the Secret Service. Start and unlock a Secret Service provider, such as GNOME Keyring or KWallet, then start Bubble for Todoist again.
error-settings-heading = Cannot read the settings
# $path: the settings file.
error-settings-text = Fix or delete { $path }, then start Bubble for Todoist again.
error-start-heading = Bubble for Todoist cannot start
error-engine-stopped = The sync engine stopped.

## Panel (docs/specs.md, sections 4.3, 4.5, 4.6, 4.7 and 4.12)

# The quick-add input's name for screen readers.
quick-add-label = Quick add
# The quick-add placeholder when the Todoist account's language has no example.
quick-add-hint = Add a task
# $example: a quick-add text in the Todoist account's language, which Todoist parses.
quick-add-hint-example = Add a task: { $example }
tab-today = Today
tab-upcoming = Upcoming
section-overdue = Overdue
section-today = Today
section-pending = Pending
# Pending section subtitle, offline.
pending-offline = Sent to Todoist when back online
# Pending section subtitle, online.
pending-online = Waiting for Todoist
pending-not-parsed = Not parsed yet
# The mark of a row whose change waits for Todoist.
row-waiting = Waiting to sync
# $title: the task's title. The checkbox's name for screen readers.
row-complete = Complete { $title }
day-yesterday = Yesterday
day-tomorrow = Tomorrow
list-nothing-due = Nothing due
list-all-clear = Nothing left for today.
list-see-upcoming = See upcoming tasks
# $time: the time of the last sync, formatted by the time message.
footer-synced = Synced at { $time }
footer-syncing = Syncing…
footer-offline = Offline
# $count: the number of changes waiting for Todoist, 1 or more.
footer-offline-queued = { $count ->
    [one] Offline, 1 change queued
   *[other] Offline, { $count } changes queued
}
footer-auth-error = Authentication error
footer-not-synced = Not synced yet

# $count: the number of failed changes, 1 or more. Opens the failed changes list.
footer-failed = { $count ->
    [one] 1 failed change
   *[other] { $count } failed changes
}

## Inline editor and date picker (docs/specs.md, section 4.8)

# $title: the task's title. Screen readers: a click on the row opens the editor.
row-edit = Edit { $title }
editor-label = Edit task
editor-title = Title
editor-description = Description
editor-due = Due date
editor-due-empty = No date
editor-pick-date = Pick a date
editor-priority = Priority
# $level: 1 to 4. The tooltip and screen reader name of each priority button.
editor-priority-level = Priority { $level }
editor-project = Project
editor-labels = Labels
editor-labels-empty = No labels
editor-hint = Enter saves, Esc cancels
editor-cancel = Cancel
editor-save = Save
# $month: jan to dec; $year: the year.
picker-month = { $month ->
    [jan] January
    [feb] February
    [mar] March
    [apr] April
    [may] May
    [jun] June
    [jul] July
    [aug] August
    [sep] September
    [oct] October
    [nov] November
   *[dec] December
} { $year }
# $day: mon, tue, wed, thu, fri, sat or sun. The heads of the picker's columns.
picker-weekday = { $day ->
    [mon] Mo
    [tue] Tu
    [wed] We
    [thu] Th
    [fri] Fr
    [sat] Sa
   *[sun] Su
}
picker-previous = Previous month
picker-next = Next month
picker-time = Time
picker-time-hint = 9:30 AM
picker-recurring = A fixed date removes the recurrence.

## Failed changes (docs/specs.md, section 4.12)

failed-title = Failed changes
failed-back = Back to the task list
failed-kind-quick-add = Quick add
# $fields: the changed fields, failed-field values joined with commas.
failed-kind-edit = Edit: { $fields }
# $field: title, description, due, priority or labels.
failed-field = { $field ->
    [title] title
    [description] description
    [due] due date
    [priority] priority
   *[labels] labels
}
# $project: the project's name.
failed-kind-move = Move to { $project }
failed-kind-move-unknown = Move to another project
failed-kind-complete = Complete
failed-discard = Discard
failed-retry = Retry
failed-unknown-task = Unknown task
# $message: Todoist's message, in English.
failed-refused = Todoist refused the change: { $message }
failed-behind = Waits behind the refused change.
failed-other-account = Made with another Todoist account than the one signed in.
failed-no-task = Its task was never created.
failed-maybe-applied = Todoist may have added it already: Retry looks for it first.

## Dates and times (docs/specs.md, section 4.13)

# $day: mon, tue, wed, thu, fri, sat or sun. Upcoming section names.
weekday = { $day ->
    [mon] Monday
    [tue] Tuesday
    [wed] Wednesday
    [thu] Thursday
    [fri] Friday
    [sat] Saturday
   *[sun] Sunday
}
# $day: as for weekday.
weekday-short = { $day ->
    [mon] Mon
    [tue] Tue
    [wed] Wed
    [thu] Thu
    [fri] Fri
    [sat] Sat
   *[sun] Sun
}
# $month: jan, feb, mar, apr, may, jun, jul, aug, sep, oct, nov or dec.
month-short = { $month ->
    [jan] Jan
    [feb] Feb
    [mar] Mar
    [apr] Apr
    [may] May
    [jun] Jun
    [jul] Jul
    [aug] Aug
    [sep] Sep
    [oct] Oct
    [nov] Nov
   *[dec] Dec
}
# Today and Tomorrow section dates: Mon 15 Dec. $day: the day of the month, a number; $weekday and $month: weekday-short and month-short.
date-weekday-day-month = { $weekday } { $day } { $month }
# Other dates: 17 Dec.
date-day-month = { $day } { $month }
# 12-hour format. $hour12: 1 to 12; $hour24: 00 to 23; $minute: 00 to 59; $period: am or pm.
time = { $hour12 }:{ $minute } { $period ->
    [am] AM
   *[pm] PM
}
# A date from the date picker: Wed 17 Dec 2025. $weekday and $month: weekday-short and month-short; $day: a number; $year: the year.
date-full = { $weekday } { $day } { $month } { $year }
# A date from the date picker with its time: Wed 17 Dec 2025 11:00 AM.
date-time = { $date } { $time }

## Tray and bubble menus (docs/specs.md, section 4.10)

menu-open-panel = Open panel
# Opens the hotkey overlay.
menu-quick-add = Quick add
menu-show-bubble = Show bubble
menu-open-logs = Open logs folder
# Tray tooltip. $count: the badge count, 1 or more.
tray-tasks-today = { $count ->
    [one] 1 task for today
   *[other] { $count } tasks for today
}
# Tray tooltip when the badge count is 0.
tray-nothing-today = Nothing left for today
# Tray tooltip. $hotkey: the hotkey as written in the settings.
tray-hotkey-unavailable = Hotkey { $hotkey } unavailable
menu-settings = Settings

## Settings window (docs/specs.md, section 4.9)

# The window's heading and, before " – Bubble for Todoist", its title in the taskbar.
settings-title = Settings
settings-account = Account
settings-token = API token
settings-replace = Replace
settings-sign-out = Sign out
settings-general = General
settings-hotkey = Global hotkey
# In the hotkey field while it records.
settings-recording = Press a shortcut…
# $hotkey: the hotkey as written in the settings.
settings-hotkey-taken = { $hotkey } is already used by another application.
settings-start-at-login = Start at login
settings-show-bubble = Show bubble
settings-appearance = Appearance
settings-bubble-size = Bubble size
settings-theme = Theme
settings-theme-system = System
settings-theme-light = Light
settings-theme-dark = Dark
settings-language = Language
settings-language-system = System
# Language names are written in their own language.
settings-language-en = English
settings-language-fr = Français
settings-advanced = Advanced
settings-log-level = Log level
settings-open-logs = Open logs folder
# $error: from the OS, in English.
settings-save-failed = Cannot save the settings: { $error }
settings-start-at-login-failed = Cannot change Start at login: { $error }
# Sign-out confirmation. $count: the queued and failed changes, 1 or more.
settings-sign-out-lost = { $count ->
    [one] 1 unsent change will be lost.
   *[other] { $count } unsent changes will be lost.
}
settings-sign-out-cache = The local cache will be cleared.
settings-cancel = Cancel
settings-sign-out-failed = Cannot delete the token from the keyring: { $error }
# Under the settings. $version: the application's version; $name: the author's name, drawn as a link.
settings-about = Bubble for Todoist { $version } · Made by { $name }

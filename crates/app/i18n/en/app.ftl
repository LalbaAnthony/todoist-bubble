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

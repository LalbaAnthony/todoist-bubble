# Bubble for Todoist: specifications

Version 0.1 of the specification, written on 2026-12-15. It covers v1 of the application. Every decision below was made with the project owner; the few defaults first set without an explicit decision (the Pending section of offline tasks, the hotkey overlay closing on focus loss, `Ctrl+Enter` in the description, task content logged at `debug` and `trace` only) were confirmed on 2026-12-21.

## 1. Overview

Bubble for Todoist is a small desktop overlay for Todoist, written in Rust. It shows a floating bubble with a count of due tasks, a compact panel with the Today and Upcoming lists, a tray icon and a global hotkey that opens a quick-add overlay from any application. It works offline: changes are queued and replayed when the connection returns.

The application is unofficial and not affiliated with Doist. The README states this, and no Todoist logo or brand asset is used. The repository, crate and binary names stay `todoist-bubble`; the user-facing name is "Bubble for Todoist".

## 2. Scope

### 2.1 In v1

- Quick-add with Todoist's quick-add syntax (dates, `#project`, `@label`, `p1`–`p4`), parsed by Todoist.
- Today list (overdue and due today) and Upcoming list (the next 7 days).
- Completing a task, without undo.
- Editing a task: title, description, due date, priority, project, labels.
- Floating bubble, tray icon, global hotkey overlay.
- Full offline mode: local cache, queue of changes, replay on reconnection.
- Settings window, English and French UI, light and dark themes following the OS.

### 2.2 Out of v1

- Browsing projects, labels and saved filters.
- Desktop notifications and reminders.
- Undo of a completion.
- Deleting, reordering or creating subtasks; comments, attachments, sections display, assignment.
- Creating projects or labels.
- OAuth2 sign-in.
- macOS, native Wayland, arm64.
- Code signing and update checks.
- Tests against the live Todoist API.

## 3. Platforms and compatibility

| Item          | Support                                                                                                                                      |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Windows       | Windows 10 and 11, x86_64, target `x86_64-pc-windows-gnu` (mingw-w64)                                                                        |
| Linux         | x86_64, target `x86_64-unknown-linux-gnu`, glibc 2.36 or later: Debian 12, Ubuntu 24.04 and later                                            |
| Linux display | X11 only. On Wayland sessions the application runs through XWayland                                                                          |
| Linux keyring | A running Secret Service provider (gnome-keyring, KWallet) is required                                                                       |
| Linux tray    | A StatusNotifierItem host. GNOME needs the AppIndicator extension; without one, the tray icon is absent and the bubble and hotkey still work |
| Architectures | x86_64 only                                                                                                                                  |

## 4. User experience

This section defines the windows, their layout and their behavior. Their look (colors, type, spacing, radius, shadows, motion, icons, component styles) is defined in `docs/design.md`.

### 4.1 Entry points

The application has three entry points, all active at the same time:

- The floating bubble, which opens the panel.
- The tray icon, which opens the panel on left click and the menu on right click, on Windows and Linux alike.
- The global hotkey, default `Ctrl+Alt+Space`, which opens the hotkey overlay, and closes it when it is open.

The tray icon and the hotkey come with the bubble, once the user is signed in: the first-run window has neither.

Only one instance runs at a time: launching the application again brings the running instance's first-run window to the front when it is open, opens its panel otherwise, next to the bubble, or, when the bubble is hidden, in the corner of the primary monitor's work area nearest the pointer, and exits. The instances meet on a named pipe on Windows and an abstract Unix socket on Linux, both per user.

### 4.2 Floating bubble

- A round, borderless, transparent, always-on-top window with no taskbar entry, showing the application icon.
- Badge: the number of open tasks due today or overdue, counting only tasks assigned to the user or unassigned. Shown as `99+` above 99, hidden at 0.
- Status marks: a red dot (the theme's `danger`) while Todoist refuses the token, an orange dot while failed changes exist, a grey dot while offline; when several apply, the first of this order shows.
- Size: setting S, M or L (40, 52, 64 px, scaled by the OS display scaling), default M. A change in the settings keeps the bubble on its edge of the work area (the side of the work area's center its disc is on) with the same vertical center, kept inside the work area, and saves that position.
- Left click opens the panel, a second click closes it. A press followed by a move of more than 4 px is a drag.
- Dragging moves the bubble; on release it snaps to the nearest left or right edge of the monitor's work area, keeping its vertical position.
- The position is remembered as the monitor's system name and the disc's offset in physical pixels from the top-left corner of that monitor's work area, and kept inside the work area at startup. Without a saved position, or when that monitor is gone at startup, the bubble goes to the bottom-right corner of the primary monitor's work area.
- Right click opens the bubble menu: the tray menu's items (4.10), drawn by the application on Windows and Linux alike, at the pointer, flipped to the left or upward when it would leave the monitor's work area. `Up` and `Down` move its highlight and `Enter` chooses; it closes on a choice, a click elsewhere or `Esc`. A right click while the panel is open closes the panel and opens the menu. Open panel opens the panel next to the bubble.
- Hidden while the foreground window covers the whole monitor the bubble is on (fullscreen game, video, presentation), shown again afterward, checked every 500 ms. The desktop and the taskbar never count. On Windows, a window with a title bar does not count either, so that a maximized window over an auto-hidden taskbar keeps the bubble; on X11, the window must also be in the fullscreen state (`_NET_WM_STATE_FULLSCREEN`). An open panel, hotkey overlay or bubble menu stays open, and the bubble hides once it closes. The tray and the hotkey keep working.
- "Show bubble" toggle in the tray menu, the bubble menu and the settings, on by default. A change applies at once and is written to `settings.toml` (`show_bubble`); when the file cannot be written, the error is logged and the change holds until the application quits. When off, the application is reached through the tray and the hotkey.

### 4.3 Panel

- Borderless, always-on-top window.
- Opened from the bubble, it is anchored next to the bubble, on the side facing the center of the screen, kept inside the monitor's work area. Opened from the tray (a left click or Open panel), it goes in the corner of the work area nearest the pointer, on the monitor under the pointer, 8 px from the edges.
- Layout from top to bottom: quick-add input, tabs `Today | Upcoming`, the active list, a footer with the sync status and the failed changes entry.
- Resizable from its edges and corners, through the OS; the size is remembered and kept inside the work area. Default 380×560 px, minimum 320×400 px.
- Closes on focus loss, on `Esc`, or on a click on the bubble or on the tray icon.
- Opens on the tab shown last in the panel or the hotkey overlay, scrolled to the top, with the keyboard focus in the quick-add input and the lists of the cache; it starts a sync (5.2), and the lists are read again after each sync and each change while it is open.

### 4.4 Hotkey overlay

- Opened by the global hotkey and by Quick add in the menus, centered in the work area of the monitor under the mouse cursor, with focus in the quick-add input. Borderless, always on top, without a taskbar entry.
- Same content as the panel: quick-add input, tabs `Today | Upcoming`, list, footer; it opens like the panel (4.3), on the same last tab and with the same text not added yet, and starts a sync.
- Keyboard navigation goes through four zones: the quick-add input, the tabs, the rows and the failed changes entry. `Tab` goes to the next zone and `Shift+Tab` to the previous one, skipping the rows when the list is empty and the entry when no change failed. `Down` in the input or on the tabs goes to the first row; `Up` and `Down` move between rows, `Up` on the first row goes back to the tabs and `Up` on the tabs to the input; `Home` and `End` go to the first and last row; `Left` and `Right` on the tabs switch tab. `Space` completes the selected task and `Enter` opens its editor; a row of the Pending section completes with `Space` and has no editor. `Enter` or `Space` on the failed changes entry opens the list. While the editor is open, `Tab` moves between its fields. A letter typed outside the input does nothing.
- The selection follows its task when the lists change; when the task leaves the list, the row at the same place is selected, or the last one. It stays on its row after the editor closes. The panel has none of this navigation.
- `Enter` in the quick-add input adds the task and closes the overlay.
- Resizable from its edges and corners, through the OS; the size is remembered and kept inside the work area. Default 560×480 px, minimum 480×320 px.
- Closes on focus loss, on `Esc`, on the hotkey, or on a click on the bubble.

### 4.5 Task lists

- Today tab: an Overdue section, then a Today section. Upcoming tab: one section per day, from tomorrow to 7 days ahead.
- "Today" is computed in the timezone of the Todoist account (`user.tz_info.timezone`), as in the Todoist apps.
- Tasks shown and counted: open tasks whose `responsible_uid` is empty or equal to the user's id. Tasks assigned to someone else are hidden.
- Order: Todoist's order: tasks with a `day_order` first, by that order, then tasks without one (a negative `day_order`, `-1` in practice); ties by project, in the sidebar order with the Inbox first, then by position in the project (`child_order` along the parent chain, a subtask right after its parent). The Overdue section is ordered by due day first.
- Overdue holds the tasks due on previous days: a task due earlier today stays in the Today section until midnight.
- Subtasks are flat rows with a small `↳ parent title` hint, left out when the parent is not in the cache.
- A row shows: a checkbox colored by priority, the title on one line, and a meta line with the due date or time, a recurring mark, the labels, the parent hint and the project name. Overdue rows show the day only (`Yesterday`, then the date), never the time; Today and Upcoming rows show the due time, if any, since their section header gives the day. When the meta line is too narrow, the parent hint is shortened then dropped, then the labels go from the last one; the date, the recurring mark and the project stay. A row whose change waits for Todoist shows a pending-sync mark, `Waiting to sync` after the date, once the change has waited 1 s, so that a quick answer does not flicker; the subtasks a change moves or hides with it do not. A due date Todoist has not parsed yet shows, once its change has waited 1 s, in place of the date and the recurring mark: the sync icon and the raw text, muted, without the `Waiting to sync` mark.
- A click on a row opens its editor (4.8); under the pointer, a row takes a sunken background and the pointer stays an arrow, the hand being the checkbox's. The rows of the Pending section have no editor.
- Tasks added by quick-add that Todoist has not created yet appear, once they have waited 1 s, in a Pending section at the top of the Today tab, with their raw text and `Not parsed yet`. The section header reads `Pending`, followed by `Sent to Todoist when back online` while offline and `Waiting for Todoist` otherwise. These tasks live in the queue only, not in the cache: a later edit of the title replaces the text shown, and completing one removes it from the section. They count neither in the Today tab nor in the badge, and an empty Today tab keeps its empty state under the section.
- An Upcoming day with no task keeps its header and shows "Nothing due". An empty Today tab shows "Nothing left for today." with a button that opens the Upcoming tab.

### 4.6 Quick-add

- One-line input at the top of the panel and of the hotkey overlay. Its placeholder is `Add a task: ` followed by an example in the language of the Todoist account, which parses it: `Call the bank tomorrow 10am #Personal p2` in English, `Appeler la banque demain 10h #Perso p2` in French; for another language, and before the first sync, the placeholder is `Add a task` alone. Screen readers name it `Quick add`.
- In the panel, `Enter` adds the task and closes the panel; on an empty or blank input it does nothing. Text not added yet is kept in memory for the next opening, of the panel or of the hotkey overlay, which share it.
- The text is sent unchanged to Todoist's quick-add endpoint, which parses dates, `#project`, `@label` and `p1`–`p4`. Without a `#project`, the task goes to the Inbox.
- When Todoist has not created the task 1 s later, offline or on a slow connection, it appears in the Pending section with its raw text; offline, it is sent when the connection returns.

### 4.7 Completing

- Clicking the checkbox sends the completion at once. The row stays in place, struck through, for 1.5 s, then collapses; meanwhile the panel holds the newer lists and shows them once the row is gone. There is no undo. Screen readers name the checkbox `Complete` followed by the task title.
- A recurring task is hidden after completion until the next sync brings back its next occurrence, which appears in Upcoming when it falls within 7 days.
- Completing a task that does not recur hides its subtasks too, as Todoist completes them with it.
- Offline, the completion is queued like any other change.

### 4.8 Editing

- Clicking a task expands its row in place into an editor: title, description, due date, priority, project, labels. The editor scrolls into view when it opens. The description grows with its text from 2 to 6 lines, then scrolls.
- Due date: a text field sent to Todoist as natural language, in the language of the Todoist account, which handles recurring dates; emptying it removes the due date. A calendar button opens a date picker: a month grid that starts on the first day of the week of the Todoist account (`user.start_day`, Monday when Todoist does not say), the previous and next month buttons, and an optional time field. A click on a day closes the picker and writes the date, and the time if one was typed, in the due date field in the UI language (`Wed 17 Dec 2025 11:00 AM`, `mer. 17 déc. 2025 11:00`); saving sends it as a fixed date, a full-day date or a floating date and time. Typing in the field again makes it natural-language text. A time that is not one marks the time field and keeps the picker open, the click ignored; times are read as `9`, `9:30`, `09h30`, `9h`, `9:30 PM`. When the task is recurring, the picker shows a warning that a fixed date removes the recurrence. The field shows the due date as Todoist wrote it (`string`), or the text waiting for Todoist.
- Priority: `p1` to `p4`.
- Project: a list of the open projects, archived ones and their subprojects left out, in the sidebar order with the Inbox first, subprojects indented. As in Todoist, a moved task takes its subtasks along, and a moved subtask leaves its parent.
- Labels: picked among the personal labels, with the task's other labels, such as shared ones, so that saving keeps them; new labels cannot be created. Closed, the list shows the first label and how many more (`health +2`).
- `Enter` in the title or in the due date field, `Ctrl+Enter` in the description, the Save button, a click outside the editor, or closing the panel saves; `Esc` or the Cancel button cancels. With a list or the picker open, `Esc` or a click outside it only closes it. A click on another row saves and closes the editor only: a second click opens that row's editor. Only the fields that changed are sent: the fields in one `item_update`, then a project change as an `item_move`.
- An empty or blank title cannot be saved: the Save button is disabled and `Enter` does nothing; a click outside or closing the panel then cancels the editor.
- The lists keep updating while the editor is open: the editor follows its task to another section or tab, and when the task leaves the lists, the editor closes and its input is lost.
- Offline, a natural-language due date is queued as raw text and shown as pending until Todoist parses it; meanwhile the task stays on its previous date, and a task that had no due date stays out of the lists. A date from the picker moves the task at once.

### 4.9 Settings window

Opened from the tray menu, the bubble menu and the settings button of the panel footer, or brought to the front when already open. The window is borderless, with the application's frame, its own close button and drag area, a taskbar entry and no always-on-top; it opens centered in the work area of the monitor under the pointer, 480 px wide and as tall as its content, and cannot be resized. Its title is `Settings – Bubble for Todoist`, translated, and follows a language change at once. `Esc` closes it, unless a list is open or a hotkey is being recorded. Opened from the panel, the panel closes as it loses the focus.

| Setting           | Values                          | Default              |
| ----------------- | ------------------------------- | -------------------- |
| API token         | masked; Replace, Sign out       | entered at first run |
| Global hotkey     | key recorder                    | `Ctrl+Alt+Space`     |
| Start at login    | on, off                         | on                   |
| Show bubble       | on, off                         | on                   |
| Bubble size       | S, M, L                         | M                    |
| Theme             | System, Light, Dark             | System               |
| Language          | System, English, Français       | System               |
| Log level         | error, warn, info, debug, trace | info                 |

- The settings are in four groups, one row per setting: Account (API token, then Sign out on its own row), General (Global hotkey, Start at login, Show bubble), Appearance (Bubble size, Theme, Language) and Advanced (Log level, then Open logs folder on its own row).
- There is no Save or Cancel: a change applies at once and is written to `settings.toml`. When the file cannot be written, the error is logged, the change holds until the application quits, and `Cannot save the settings: <error>` shows under the title until a write succeeds.
- API token: dots and the token's last 4 characters, such as `•••••••• a1b2`. Replace opens the first-run window (4.11), with its texts unchanged, while sync goes on with the stored token; a token that passes the full sync replaces it, and closing the window keeps it.
- Sign out asks for a confirmation in its row: `N unsent changes will be lost.`, counting the queued and the failed changes, or `The local cache will be cleared.` when there are none, with Cancel and Sign out. It then deletes the token from the keyring and clears the cache and the queue, failed changes included; the UI state (bubble position, panel and overlay sizes, tab) stays. The bubble, the tray icon and the hotkey go, the settings window closes and the first-run window opens; closing it quits the application. When the keyring keeps the token, nothing changes and the row says `Cannot delete the token from the keyring: <error>`.
- Global hotkey: a click on the recorder shows `Press a shortcut…` and suspends the current hotkey. The first valid combination is saved and registered at once: `Ctrl`, `Alt` or `Super` with a key, or `F1` to `F24` alone, among the keys `global-hotkey` reads (letters, digits, `F1` to `F24`, arrows, `Space`, `Tab`, `Backspace`, `Enter`, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown` and the punctuation keys, recorded by their US position when `Shift` changes the character). `Esc`, a click elsewhere or the focus leaving the window cancels. When the OS refuses it, taken by another application, the previous hotkey works again, nothing is written and the row says `<hotkey> is already used by another application.`; the row says the same when the stored hotkey could not be registered at startup, as does the tray tooltip, and the application keeps running. The hotkey cannot be turned off.
- Start at login writes or removes the autostart entry (6.5) at once; when the OS refuses, the switch goes back, nothing is written and the row says `Cannot change Start at login: <error>`. Every launch other than `--demo`, `--gallery` and `--spike` writes or removes the entry again to match the setting, pointing at the running executable; a failure there is only logged.
- Show bubble, the bubble size (4.2), the theme, the language (4.13) and the log level (6.6) apply at once.
- Under the Advanced group, the credit line `Bubble for Todoist <version> · Made by Anthony Lalba` (`Fait par Anthony Lalba` in French), the name a link to `https://anthonylalba.com/`.
- The refresh interval is fixed at 60 s and is not a setting.
- `settings.toml` holds one flat key per setting, the token excepted: `hotkey` (text such as `"Ctrl+Alt+Space"`, read by the `global-hotkey` crate: modifiers among `Ctrl` or `Control`, `Alt` or `Option`, `Shift`, `Super`, `Cmd` or `Command`, then one key such as `A` or `KeyA`, `0` or `Digit0`, `Space`, `F1` to `F24`, joined by `+`, case ignored), `start_with_os`, `show_bubble`, `bubble_size` (`S`, `M`, `L`), `theme` (`system`, `light`, `dark`), `language` (`system`, `en`, `fr`) and `log_level`. The first launch writes it with the defaults, under a header and with the allowed values in a comment after each key.
- A change edits the file in place: only the changed key is rewritten, and the comments, the order and the unknown keys stay; a missing key is added, with its comment, only when its value differs from the default. The file is written through a temporary file, and written again from the template when it is gone.
- A missing key takes its default, and an unknown key is ignored with a warning in the log. A syntax error or an invalid value, a hotkey that cannot be read included, stops the start: an error window names the file to fix or delete.

### 4.10 Tray icon and menu

- Left click opens the panel in the tray corner (4.3), or closes it when it is open. Right click opens the menu, a native OS menu: Open panel, Quick add (opens the hotkey overlay), a separator, Show bubble (check item), a separator, Settings, Open logs folder, a separator, Quit. The hotkey shows as Quick add's accelerator, unless it could not be registered; the menu follows a new hotkey and a language change at once.
- Open logs folder opens the logs folder in the file manager (Explorer on Windows, `xdg-open` on Linux). Quit closes the application.
- The tooltip has one line per item: `Bubble for Todoist`; the badge count, `3 tasks for today` or `Nothing left for today`; then, when they apply, the footer's `Offline` with its queued changes, `Authentication error` and `N failed changes`, and `Hotkey Ctrl+Alt+Space unavailable` when the hotkey could not be registered. On Windows, the tooltip keeps the whole lines that fit in 127 characters; on Linux, the first line is the item's title and the others its tooltip text.
- The icon is the bubble's disc and mark, drawn by the application at the system's small icon size, in the theme's colors, with the bubble's status dot (4.2) and no badge.

### 4.11 First run and authentication

- With no token in the keyring, a first-run window asks for the personal API token, with a link to the Todoist integrations settings page (`https://app.todoist.com/app/settings/integrations`).
- The first-run window is borderless, with the application's frame, its own close button and drag area, and keeps a taskbar entry. It opens centered in the work area of the primary monitor, 420 px wide and as tall as its content, and cannot be resized. The token field is masked, with a Show/Hide text button inside its right end; the entered text is trimmed.
- The token is checked by a full sync, while the Connect button reads `Checking…`. When it succeeds, the token is stored in the keyring and the bubble appears. Otherwise the window stays open with the reason: Todoist refused the token, Todoist cannot be reached, or the error.
- Under Connect, the credit line `Made by Anthony Lalba` (`Fait par Anthony Lalba` in French), the name a link to `https://anthonylalba.com/`, in every mode of the window; the error windows have none.
- Closing the first-run window at first launch, or after a sign-out, quits the application.
- When the keyring is unavailable or fails (Linux without Secret Service, a Credential Manager error), at startup or when the token is stored, a window explains the requirement and the application exits.
- Every other startup failure (a settings file that cannot be read, a cache that cannot be opened) shows an error window with the same frame, the error and a Quit button.
- When Todoist answers HTTP 401 later on, sync and replay pause, the queue is kept and the token stays in the keyring. The first-run window comes back and says that Todoist no longer accepts the saved token; a token that passes the full sync replaces the old one and sync resumes. Closing that window only closes it: the application keeps running, paused, and the window comes back at the next launch. The bubble shows the error mark, and the panel footer offers to replace the token. An HTTP 403 refuses one change only and is handled as a permanent error (5.4).

### 4.12 Sync status and failed changes

- The panel footer shows the first that applies of: `Authentication error` while Todoist refuses the token; `Syncing…` once a request to Todoist (a sync, the replay of queued changes, the check of a new token) has lasted 1 s, so that a quick one does not flicker; `Offline`, followed by `, N changes queued` when changes wait; `Synced at HH:MM`, in the account timezone; `Not synced yet` before the first successful sync.
- A change that Todoist refuses for good moves to the failed changes list, opened from the footer entry `N failed changes`, on the right. Nothing is dropped without the user's action.
- The list replaces the quick-add input, the tabs and the lists: a back button, the title and the number of failed changes, then one card per task: the task's title (`Unknown task` when it is not in the cache), each of its failed changes with its kind (`Quick add`, `Edit: title, due date`, `Move to Work`, `Complete`) and why it failed, then Discard on the left and Retry on the right, which act on all the failed changes of the task. Todoist's message, in English, follows a prefix in the UI language (`Todoist refused the change: …`); a change behind a refused one reads `Waits behind the refused change.`; the application's own reasons are translated; a quick-add Todoist may have created adds that Retry looks for it first.
- `Esc` or the back button returns to the tabs, and so does an emptied list, by itself. The panel opens on the tabs.
- The task of a failed change shows Todoist's state, without the failed change and the changes behind it. A change made later on that task joins the failed list behind it, without an error of its own. Retry puts the failed changes of the task back in the queue together, in their order; Discard drops them together.

### 4.13 Theme and language

- The theme follows the OS light or dark setting, with the override in the settings. The OS setting is read at startup (the Windows registry, the XDG desktop portal on Linux), and again when System is chosen in the settings: any other change made while the application runs applies at the next launch. When the OS gives no answer (no portal, no preference, an unreadable registry), the theme is dark.
- Every window carries the application mark in the theme's colors as its icon, shown in the taskbar and Alt+Tab by the windows that have an entry there, and changed with the theme. The executable, the installer and the Linux packages carry the packaged icon instead (section 7.5), which does not follow the theme.
- The UI is in English and French, chosen from the OS locale with the override in the settings; any other locale falls back to English. A change of theme or language in the settings applies at once to every window. All strings live in Fluent catalogs. Error details that come from the OS or a library stay in English, as in the log.
- Times are shown in 24-hour format in French (`09:30`) and 12-hour format in English (`9:30 AM`). Dates are abbreviated: `lun. 15 déc.` and `Mon 15 Dec` in section headers, with the full weekday name for the days after tomorrow (`Mercredi 17 déc.`, `Wednesday 17 Dec`), and `12 déc.`, `1er déc.`, `12 Dec` in rows.
- The OS animation setting (Windows "Animation effects", GNOME "Animations" through the XDG desktop portal) is read once at startup too; when the OS gives no answer, the windows animate.

## 5. Todoist integration

### 5.1 API

- Todoist API v1, base URL `https://api.todoist.com/api/v1`. The former REST v2 and Sync v9 APIs are shut down.
- Authentication by personal API token, header `Authorization: Bearer <token>`.
- HTTPS through rustls with the OS certificate verifier (`rustls-platform-verifier`), so that corporate proxies with a private CA work. The standard proxy environment variables are honored, then, on Windows, the system proxy settings.
- Timeouts: 5 s to connect, 30 s for the whole request. Responses are gzip-compressed. Requests carry `User-Agent: todoist-bubble/<version>`.

### 5.2 Reading

- `POST /api/v1/sync` with `resource_types` `["items", "projects", "labels", "user"]`.
- First sync with `sync_token` `*` (full sync), then incremental syncs with the last `sync_token`.
- Triggers: application start, opening the panel or the hotkey overlay, every 60 s in the background, and right after a replay. Opening the panel or the overlay starts the 60 s count again; it does not sync without a token or while a `retry_after` from Todoist runs.
- A failed background sync is tried again at the next 60 s tick, or later when Todoist sends `retry_after`. A permanent error is tried again every 60 s too, and is logged when it first appears or changes. A network error marks the application offline until a sync succeeds.
- The badge and the lists are read from the local cache only.
- Tasks, projects and labels are kept with the full JSON Todoist sent. The `user` object is not, since it contains the API token.
- A response with an object that does not match the expected model (a missing field, another type, an unknown timezone) fails the whole sync as a permanent error: the cache is left unchanged.

### 5.3 Writing

Every change goes through the local queue, online or offline; online, the queue is drained at once. Mapping to the API:

| Change                                         | API call                                                                                   |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------ |
| Quick-add                                      | `POST /api/v1/tasks/quick` with `text`                                                     |
| Edit title, description, priority, labels, due | Sync command `item_update` with only the changed fields                                    |
| Due date as natural language                   | `item_update` with `due: {"string": "<text>", "lang": "<account language>"}`               |
| Due date from the picker                       | `item_update` with `due: {"date": "<date or datetime>"}`                                   |
| Change project                                 | Sync command `item_move` with `project_id`                                                 |
| Complete                                       | Sync command `item_close` (archives a task, moves a recurring task to its next occurrence) |

- Priority mapping: UI `p1` is API `4`, UI `p4` is API `1`.
- `item_update` with `labels` replaces the whole list.

### 5.4 Offline queue and replay

- Each change is stored as an operation with a stable `uuid`, generated when the change is made and reused on every retry, so a Sync command is applied at most once (Todoist keeps successful uuids for at least 14 days).
- The cache shows the effect of queued operations at once (optimistic update). The raw JSON of each task stays as Todoist sent it; after each sync, each failed change and each discard, the task is computed again from it and the operations not failed are reapplied in queue order. An operation Todoist accepted stays applied until the first read sync started after the acceptance, so that the task does not flicker back to its old state.
- Replay keeps the order of the queue and sends each change as it was made: operations are never merged. Consecutive Sync commands are sent in batches of up to 100, in a request without a read; a read sync follows the replay. A quick-add flushes the pending batch first; when it returns, the real task id replaces the local id in every later operation of the queue.
- One request to Todoist runs at a time; changes made meanwhile are queued and shown at once, and the answer is applied when it arrives.
- Conflicts, field level, local wins: an `item_update` carries only the fields changed locally, which overwrite the remote values; other fields keep their remote values. For labels, the whole list is the field.
- Error classes:
  - Transient (network error, timeout, HTTP 5xx, HTTP 429, a `sync_status` error with an `http_code` of 429 or 5xx, a command missing from `sync_status`): retry with exponential backoff from 5 s to 5 min, honoring `retry_after` when given. A sync that succeeds, or opening the panel or the overlay, sends the waiting changes at once and starts the backoff again from 5 s, unless a `retry_after` runs.
  - Authentication (HTTP 401): pause the queue, see 4.11.
  - Permanent (HTTP 403 and the other 4xx, a `sync_status` error with another `http_code` or none, a response that does not match the expected model): move the operation to the failed changes list. Later operations that depend on it (same task) move with it, and so does a change made on that task until the failed changes are retried or discarded (4.12).
- Quick-add duplicate guard: the quick-add endpoint has no idempotency key. A quick-add is uncertain when it may have created its task without an answer: a timeout or a connection lost after the request was sent, an HTTP 5xx, or the application stopping while it was in flight. The next attempt of an uncertain quick-add first runs an incremental sync and looks for a task added by the user since 2 minutes before the uncertain attempt, whose content is contained in the raw text and which is not linked to another operation; among several, the longest content wins, then the most recent. If one is found, the operation is linked to it and not resent; otherwise it is resent. When that sync fails for good, the quick-add moves to the failed changes list. A quick-add whose answer does not match the expected model moves there too, marked as possibly applied: Retry then runs the same search before resending it.
- Local ids: a pending quick-add has a local task id until Todoist answers. The link from a local id to the real one is kept 14 days, so that a change made from a list shown before the answer reaches the right task, then purged at startup. A change on a local id whose quick-add was discarded is ignored and logged.
- Another account: when a token of another account than the cached one passes the full sync (4.11), every change not yet sent moves to the failed changes list, with an error saying it was made with another Todoist account.

### 5.5 Rate limits

Todoist allows 100 full syncs and 1000 incremental syncs per user per 15 minutes; a batch of up to 100 commands counts as one request. The 60 s background sync uses 15 incremental syncs per 15 minutes. A full sync is only run at first launch, after sign-in, or when Todoist asks for one.

## 6. Architecture

### 6.1 Cargo workspace

| Crate            | Path                 | Kind                    | Role                                                                                                                                                       |
| ---------------- | -------------------- | ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `todoist-api`    | `crates/todoist-api` | library                 | Typed client for Todoist API v1: sync read, sync commands, quick-add, models, error classes. No knowledge of the cache or the UI                           |
| `bubble-core`    | `crates/core`        | library                 | SQLite store, sync engine, operation queue and replay, domain queries (Today, Upcoming, badge), settings model. No GUI dependency, fully testable headless |
| `todoist-bubble` | `crates/app`         | binary `todoist-bubble` | egui windows, tray, global hotkey, keyring, autostart, fullscreen detection, i18n, logging setup                                                           |

All crates use edition 2024 and `publish = false`. The Rust version is pinned in `rust-toolchain.toml`.

### 6.2 Threads

- Main thread: the eframe event loop, with one viewport per window (bubble, panel, hotkey overlay, bubble menu, settings, first run). The tray icon and the hotkey registration are created on this thread; on Windows, their events arrive through its message loop.
- Engine thread: a current-thread tokio runtime running the sync engine, the HTTP client, the timers, the single-instance listener and the only SQLite connection. Keyring calls run on its blocking pool, or on the main thread at startup.
- The UI sends commands to the engine through a channel; the engine publishes state snapshots and events back and asks egui for a repaint. The engine keeps handling commands while a request to Todoist runs, and applies the answer when it arrives.
- On Linux, the tray (tray-icon's `ksni` backend) and the X11 hotkey listener run on their own threads. On both systems, tray and hotkey events go to the UI through a channel and a repaint of the main viewport.

### 6.3 Main dependencies

| Need                | Crate                                                                                                    |
| ------------------- | -------------------------------------------------------------------------------------------------------- |
| GUI                 | `eframe` with its wgpu renderer, `egui`, `egui_extras` (date picker)                                     |
| Icons               | `egui-phosphor` (Phosphor, regular weight)                                                               |
| HTTP                | `reqwest` with rustls and the OS certificate verifier                                                    |
| Async runtime       | `tokio`                                                                                                  |
| Serialization       | `serde`, `serde_json`, `toml`, `toml_edit` (settings edited in place)                                    |
| Local store         | `rusqlite` with the `bundled` feature, `rusqlite_migration`                                              |
| Dates and timezones | `chrono`, `chrono-tz`                                                                                    |
| Ids                 | `uuid`                                                                                                   |
| Errors              | `thiserror` in libraries, `anyhow` in the binary                                                         |
| Tray                | `tray-icon` without its default features, with its `ksni` backend on Linux (no GTK); menus by `muda`     |
| Global hotkey       | `global-hotkey`                                                                                          |
| Keyring             | `keyring-core`, `windows-native-keyring-store`, `zbus-secret-service-keyring-store` (tokio, Rust crypto) |
| Autostart           | `auto-launch`                                                                                            |
| Single instance     | `tokio::net`: a named pipe on Windows, an abstract Unix socket on Linux                                  |
| i18n                | Fluent (`fluent-bundle`, `unic-langid`) with `sys-locale`                                                |
| OS theme            | `dark-light`, without its default features                                                               |
| OS animations       | `zbus` on Linux, the XDG desktop portal's blocking client, in the version `dark-light` uses              |
| Paths               | `directories`                                                                                            |
| Logging             | `tracing`, `tracing-subscriber`, `tracing-appender`                                                      |
| Executable icon     | `resvg`, in the build script, without its default features                                               |
| Tests               | `wiremock`, `tokio` test runtime                                                                         |

### 6.4 Local store

One SQLite database in WAL mode. Schema migrations, written with `rusqlite_migration`, are applied at startup. There are no foreign keys: Todoist keeps the data consistent. Booleans are 0 or 1, times are RFC 3339 text in UTC; the times of the queue (`operations`, `id_map`) are to the millisecond, since the 1 s rules of the panel compare them.

| Table        | Content                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `sync_state` | one row: `sync_token`, time of the last full and incremental sync                                                                                                                                                                                                                                                                                                                                                                                                             |
| `user`       | one row: id, timezone, language, Inbox project id, first day of the week (1 is Monday)                                                                                                                                                                                                                                                                                                                                                                                        |
| `items`      | open tasks: id, project, parent, content, description, priority (UI number: 1 is `p1`), labels (JSON list of names), `child_order`, `day_order`, assignee, creator, creation time, due date and timezone as Todoist sends them, due string, language and recurrence flag, `due_day` (the due day in the account timezone, indexed), raw JSON; queue state: hidden flag (completed by a queued change), pending raw due text, pending-sync mark, recomputed-from-raw-JSON flag |
| `projects`   | id, name, parent, `child_order`, archived and Inbox flags, raw JSON                                                                                                                                                                                                                                                                                                                                                                                                           |
| `labels`     | personal labels: id, name, `item_order`, raw JSON                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `operations` | queued and failed changes: id (the queue order), `uuid`, kind (`quick_add`, `item_update`, `item_move`, `item_close`), JSON payload, task id (local until its quick-add returns), state (`queued`, `in_flight`, `uncertain`, `failed`, `done`), attempts, last error, possibly-applied flag, creation, sending and update times                                                                                                                                               |
| `id_map`     | local task id to Todoist id, with the time of the link                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `kv`         | UI state: `bubble_position` (JSON: monitor name, offset in physical pixels), `panel_size` and `overlay_size` (JSON: width and height in logical pixels), `panel_tab` (`today` or `upcoming`, shared by the panel and the hotkey overlay)                                                                                                                                                                                                                                      |

- A sync removes closed and deleted tasks, deleted projects and deleted labels; archived projects stay, for their names.
- `due_day` is computed at sync time and computed again for every task when the account timezone changes.
- A migration that adds a field Todoist sends clears `sync_state`, so that the next sync is a full sync that fills it: the one that added the first day of the week did.
- An operation is `in_flight` while its request runs; at startup, an `in_flight` quick-add becomes `uncertain` and any other `in_flight` operation is queued again. An accepted operation is `done` until the first read sync started after its acceptance, then deleted; a quick-add is deleted once linked to its task.

### 6.5 Files

| File      | Windows                                                           | Linux                                           |
| --------- | ----------------------------------------------------------------- | ----------------------------------------------- |
| Settings  | `%APPDATA%\todoist-bubble\config\settings.toml`                   | `$XDG_CONFIG_HOME/todoist-bubble/settings.toml` |
| Cache     | `%LOCALAPPDATA%\todoist-bubble\data\cache.sqlite3`                | `$XDG_DATA_HOME/todoist-bubble/cache.sqlite3`   |
| Logs      | `%LOCALAPPDATA%\todoist-bubble\data\logs\`                        | `$XDG_STATE_HOME/todoist-bubble/logs/`          |
| Token     | Credential Manager, service `todoist-bubble`, account `api-token` | Secret Service, same service and account        |
| Autostart | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`              | `~/.config/autostart/todoist-bubble.desktop`    |

### 6.6 Logging

- A log file rotated daily in the logs folder, 7 files kept, plus stderr in debug builds or when launched from a terminal.
- On Windows, debug builds use the console subsystem, so stderr shows in a console window; release builds use the GUI subsystem and open no console, but write to the console they were launched from, if any.
- Level from the settings, default `info`, for the application's crates; dependencies log at that level or `warn`, whichever is lower. A change in the settings applies at once.
- Lines carry the local time with its offset; files rotate at midnight UTC and are named after the UTC date. A panic is logged before the application stops.
- The token and the `Authorization` header are never logged. Task content is logged only at `debug` and `trace`.

### 6.7 Security

- The token lives only in the keyring and in memory: never in the settings, the cache, the logs or an image.
- No secret is needed to build the application.

## 7. Docker

### 7.1 Role

Docker holds the whole toolchain: Rust is not installed on the host. The overlay is a desktop application and always runs natively on the host; it never runs in a container. Docker is used for:

- Development: a container that watches the source, cross-compiles the Windows debug executable into a host folder, and runs the tests and lints on every change.
- Production: a multi-stage build that produces the release packages and exports them to `./dist`.

### 7.2 Deviations from the docker-project conventions

The project follows the team's Docker conventions where they apply, with these deliberate deviations, all due to the application not being a service:

- The `prod` profile of `docker-compose.yml` has no service: release packages are built with `docker buildx build` and the BuildKit local output, which Compose cannot do.
- `Dockerfile.prod` has no runtime stage and no non-root `USER`: its last stage is `FROM scratch` and holds files only, no process runs.
- No registry image, no `image:` key, no healthcheck, no published port, no `restart:` policy.
- A bind mount `./dist/dev` receives the Windows debug executable, besides the source.
- No variable is needed, so there is no `.env` and no `.env.example`, and the README quick start has no `cp .env.example .env` step.

### 7.3 Files

| File                   | Role                                                                           |
| ---------------------- | ------------------------------------------------------------------------------ |
| `docker-compose.yml`   | `name: todoist-bubble`, one service `app-dev` in the `dev` profile             |
| `Dockerfile.dev`       | Dev toolchain image                                                            |
| `Dockerfile.prod`      | Release build and packaging                                                    |
| `.dockerignore`        | Shared by both: excludes `.git`, `.env*`, `target`, `dist` and local artifacts |
| `docker/dev-watch.sh`  | Build, test and lint loop run by `app-dev`                                     |
| `packaging/package.sh` | The packaging run by the `package` stage of `Dockerfile.prod`                  |

### 7.4 Development

- Start: `docker compose --profile dev up --build --watch`, in the first 20 lines of the README.
- Base image `rust:<pinned version>-slim-bookworm`, the version matching `rust-toolchain.toml`, with mingw-w64, the X11 and OpenGL development libraries, the `x86_64-pc-windows-gnu` target, clippy, rustfmt and watchexec at a pinned version, installed from its release archive checked against its SHA-256.
- Hot reload through Compose `develop.watch`: `sync` of `./crates`, `sync+restart` of `docker/dev-watch.sh`, `rebuild` on `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` and `Dockerfile.dev`. Files are written inside the container, so watchexec gets native file events without polling on the Windows host. The image contains the source, as `develop.watch` requires.
- On each change, `docker/dev-watch.sh` runs in order: the Windows debug build of `todoist-bubble`, a copy of `todoist-bubble.exe` to `/out` (bind mount of `./dist/dev`), the tests of `todoist-api` and `bubble-core`, `cargo fmt --check`, and clippy with `-D warnings` for the Linux and Windows targets.
- Every step runs even when an earlier one fails, except the copy when the build failed, and the pass ends with an OK or FAIL line per step. A change during a pass cancels it and starts a new one.
- Every cargo build runs with `--locked`. Since `develop.watch` never copies files from the container to the host, `Cargo.lock` is updated by a one-off `docker compose run` that mounts the repository, listed in `AGENTS.md`.
- Windows locks a running executable: while the application runs, the copy step waits and prints a message until the file is free. The developer closes the running application and starts the new `dist/dev/todoist-bubble.exe` from the host.
- Named volumes for the Cargo registry and the `target` folder, for speed and so that build output stays off the Windows file system.
- `init: true`; no healthcheck (the service serves nothing and nothing depends on it); no `restart:` policy.

### 7.5 Production build

- Command: `docker buildx build -f Dockerfile.prod --target artifacts --output type=local,dest=dist .`
- Stages:
  - `builder`: `rust:<pinned version>-slim-bookworm` (glibc 2.36), mingw-w64, the X11 and OpenGL development libraries, NSIS, zip, librsvg's `rsvg-convert` and icoutils' `icotool` for the icons, dpkg-dev for cargo-deb's `$auto` dependencies, cargo-deb at a pinned version. Dependency manifests first, `cargo fetch`, then the source; release builds for both targets with BuildKit cache mounts for the registry and the target folder, the two binaries then copied out of the cache. Cargo runs four jobs, the CPU count of GitHub's runners, so that a 4 GB Docker VM on a many-core host does not run out of memory.
  - `package`: copies the README, the licenses and `packaging/` after the builds, so that changing them rebuilds no binary, and runs `packaging/package.sh`, which builds the packages and a `SHA256SUMS` file into `/dist`.
  - `artifacts`: `FROM scratch`, holding only `/dist`.
- The binaries use wgpu, the renderer kept after the window spike (section 11).
- The release profile strips the symbols from the binaries (`strip = "symbols"`): 39.5 MB instead of 51.9 MB, at the cost of the function names in panic backtraces.
- Packages:

| File                                                    | Content                                                                                                                                                                              |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `bubble-for-todoist-<version>-windows-x86_64.zip`       | a `bubble-for-todoist-<version>-windows-x86_64` folder: `todoist-bubble.exe`, licenses, README                                                                                       |
| `bubble-for-todoist-<version>-windows-x86_64-setup.exe` | NSIS installer, described below                                                                                                                                                      |
| `bubble-for-todoist-<version>-linux-x86_64.tar.gz`      | a `bubble-for-todoist-<version>-linux-x86_64` folder: binary, `.desktop` file, the icon as SVG and as a 256 px PNG, licenses, README                                                 |
| `todoist-bubble_<version>_amd64.deb`                    | cargo-deb package: binary, `.desktop` file, icons in the hicolor theme, README; X11, EGL, fontconfig and D-Bus runtime dependencies; recommends a Secret Service provider and Vulkan |
| `SHA256SUMS`                                            | checksums of the files above                                                                                                                                                         |

- The file names carry the SemVer version; inside the `.deb`, a pre-release is written as Debian sorts it (`0.1.0~rc.1`). The `.deb`'s maintainer is `Anthony Lalba <anthony.lalba@proton.me>`.
- The icon of the packages, `crates/app/assets/todoist-bubble.svg` (`docs/design.md`, Icons), is the only source: the build script draws it into the Windows executable's icon resource with resvg and links it through mingw-w64's windres, and `packaging/package.sh` draws the Linux PNG sizes and the installer's ICO file with `rsvg-convert` and `icotool`.
- The `.desktop` file: name `Bubble for Todoist`, comment `Unofficial desktop overlay for Todoist` (French: `Surcouche de bureau non officielle pour Todoist`), category Utility, `StartupWMClass=todoist-bubble`.
- The NSIS installer (`packaging/windows/installer.nsi`), in English or in French after the Windows language, with the package icon:
  - Installs for the current user in `%LOCALAPPDATA%\Programs\Bubble for Todoist`, without elevation, or, for an administrator who chooses it on its first page (current user preselected), for all users in `C:\Program Files\Bubble for Todoist`. An administrator gets the UAC prompt when the installer starts. A new version finds the previous install's mode and folder again.
  - Writes the executable, the licenses, the README and `uninstall.exe`; a Start menu entry `Bubble for Todoist` and no desktop shortcut; the uninstall key `todoist-bubble`, in HKCU or HKLM after the mode, with the publisher `Anthony Lalba`, the version, the icon and the repository URL.
  - Before writing, and before uninstalling, it checks whether the application runs: the folder's executable locked, or a single-instance pipe `todoist-bubble-*` present. Then it says `Bubble for Todoist is open. Quit it from its menu, then click Retry.` (`Bubble for Todoist est ouvert. Quittez-le depuis son menu, puis cliquez sur Réessayer.`) with Retry and Cancel; Cancel stays on the page. Nothing is closed by force.
  - The finish page offers to start the application, ticked, through Explorer, so that it never runs with the installer's elevation.
  - The uninstaller removes the files, the Start menu entry, the uninstall key and the autostart entry of the user who runs it (the Run value and its StartupApproved state). Its confirmation page has an unticked checkbox `Also delete my settings, cache, logs and saved token` (`Supprimer aussi mes réglages, le cache, les logs et le jeton enregistré`): ticked, it deletes that user's `%APPDATA%\todoist-bubble` and `%LOCALAPPDATA%\todoist-bubble` folders and the token from the Credential Manager.
- MSI is not produced: WiX needs Windows.

## 8. CI and releases

- GitHub Actions, workflow files named after the team convention: `*.flow.yml` for triggered workflows, `*.inc.yml` for reusable ones.
- `ci.flow.yml`, on every push and pull request: builds the `Dockerfile.dev` image and runs `cargo fmt --check`, clippy for both targets with `-D warnings`, and the tests (`checks.inc.yml`); then runs the production build and keeps `dist/` as the `packages` workflow artifact (`build.inc.yml`), which the manual checks use. BuildKit layer cache in the GitHub Actions cache.
- `release.flow.yml`, on a `v*` tag: the same checks, a check that the tag matches the version in the workspace `Cargo.toml` (the job fails otherwise), the production build, release notes generated by git-cliff for that version, and a GitHub Release titled `Bubble for Todoist <version>` with the packages and `SHA256SUMS`. A tag with a pre-release part (`v0.1.0-rc.1`) makes a pre-release, whose notes are the changes since the last release.
- Versioning: SemVer, one version for the whole workspace. It stays `0.0.0` until the first pre-release of v0.1.0 (`0.1.0-rc.1`), which tests the release pipeline: a pre-release bumps the workspace version like a release, since its tag must match it too (owner decision on 2026-12-21).
- Changelog: `CHANGELOG.md` generated by git-cliff from the Conventional Commits history, configured in `cliff.toml`, run through its Docker image at a pinned version. Every commit type is listed, grouped as Features, Bug fixes, Performance, Refactoring, Documentation, Build, CI, Tests and Chores; `chore(release)` commits are left out, and pre-release tags fold into the next release.
- Release procedure: bump the workspace version and update `Cargo.lock`, regenerate `CHANGELOG.md`, commit `chore(release): vX.Y.Z`, tag `vX.Y.Z`, push the commit and the tag. A pre-release follows the same steps without regenerating `CHANGELOG.md`, where pre-releases fold into the next release.
- Releases are unsigned: Windows SmartScreen shows an "unknown publisher" warning.

## 9. Testing

- `todoist-api`: tests against a wiremock server with Todoist API v1 payloads written from the documentation, stored under `crates/todoist-api/tests/fixtures/`. No real account data.
- `bubble-core`: tests on in-memory SQLite: Today, Upcoming and badge queries, including timezone and day-boundary cases and the assignee filter; queue replay: batching, local id rewriting, error classes, backoff, the quick-add duplicate guard; field-level updates; reapplying queued operations after a sync.
- `todoist-bubble`: logic kept out of the views and unit-tested; the windows themselves have no automated tests in v1.
- No test calls the live Todoist API.
- All tests run in Docker, in the dev watch loop and in CI.

## 10. Repository layout

```text
.
├── Cargo.toml              workspace, shared version and dependencies
├── Cargo.lock
├── rust-toolchain.toml
├── crates/
│   ├── todoist-api/
│   ├── core/
│   └── app/
│       ├── assets/         packaged icon (SVG)
│       ├── build.rs        icon resource of the Windows executable
│       └── i18n/           en/, fr/ Fluent catalogs
├── packaging/
│   ├── package.sh          packaging, run by Dockerfile.prod
│   ├── windows/            NSIS script
│   └── linux/              .desktop file
├── docker/
│   └── dev-watch.sh
├── docker-compose.yml
├── Dockerfile.dev
├── Dockerfile.prod
├── .dockerignore
├── .github/workflows/
├── cliff.toml
├── docs/
│   ├── specs.md
│   └── design.md
├── CHANGELOG.md
├── LICENSE-MIT
├── LICENSE-APACHE
└── README.md
```

License: MIT OR Apache-2.0.

## 11. Known limitations and risks

- XWayland: always-on-top, free positioning and the global hotkey depend on the compositor; they work on GNOME and KDE XWayland in most setups but are not guaranteed.
- Window transparency depends on the GPU driver and, on X11, on a running compositor. Without one, the bubble shows a square background.
- Windows frame (window spike, Windows 11 build 26300, AMD Radeon 780M, monitors at 100 % and 125 %): egui asks winit for its undecorated shadow, so winit keeps `WS_CAPTION` and a 1 px non-client strip at the top, which Windows 11 turns into a shadow, a 1 px border and rounded corners around the transparent margin. The application subclasses its windows to keep `WS_CAPTION` off and the whole window as client area, without a classic title bar repainted on deactivation, removes the DWM border and keeps the corners square, before the first frame is presented. Turning off DWM non-client rendering instead paints a classic title bar.
- Renderer: on Windows, wgpu picks Vulkan by default, which offers no transparent surface and freezes when the panel opens; GL through wgpu freezes too. wgpu therefore runs on DX12 with DirectComposition presentation, whose swap chain sits over a white GDI surface that the application paints black, which winit's blur-behind turns transparent. glow (OpenGL 3.3 core) needs no such workaround and shows its first frame sooner: 310 to 340 ms against 530 to 720 ms in debug builds. Both renderers pass the Windows checks; wgpu is kept, alone (owner decision on 2026-12-21): the release packages were checked with it on Windows and Linux.
- Checked on Windows with both renderers: no taskbar button and no Alt+Tab entry, always on top, manual and OS drag, edge snap on both monitors with the right size across scales, panel placed exactly next to the bubble and closed on a click elsewhere, Esc or a bubble click, soft shadows, clicks through the transparent margin. The panel's first frame takes about 200 ms in debug builds.
- Checked on Linux by the owner with the release packages, under X11 and under XWayland on GNOME and KDE, fonts included: nothing to report.
- Fonts on Windows 11: fontique's `system-ui` resolves to Segoe UI (static `SEGOEUI.TTF` and `SEGUISB.TTF`), not to Segoe UI Variable, which is installed too. The application therefore asks for Segoe UI Variable Text by name, and falls back to `system-ui` where it is absent (Windows 10).
- The quick-add duplicate guard can link the wrong task if the same text was added elsewhere in the same 2-minute window.
- Label edits replace the whole list: a label change made elsewhere on the same task while a local label edit was queued is lost.
- Mocked tests cannot detect a change in the Todoist API. A response that no longer matches the expected model stops sync until the application is updated.
- Linux binaries need glibc 2.36 or later: Ubuntu 22.04 is not supported.
- Unsigned Windows binaries trigger SmartScreen warnings.
- The Windows installer finds the single-instance pipe of any user: while another session runs the application, it asks to quit it all the same.
- An all-users uninstall removes the autostart entry, and on request the data, of the user who runs it only: other users keep theirs. An administrator who elevates with another account's credentials installs and uninstalls with that account's per-user folders.
- The name "Bubble for Todoist" and the README note avoid presenting the application as a Doist product; no Todoist logo is used.

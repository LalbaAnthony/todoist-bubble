# Bubble for Todoist

An unofficial desktop overlay for Todoist on Windows and Linux: a floating bubble with the count of due tasks, a compact Today and Upcoming panel, a tray icon, a global quick-add hotkey and full offline support.

Download it from the [latest release](https://github.com/LalbaAnthony/todoist-bubble/releases/latest); see [Installation](#installation) and [Usage](#usage).

## Quick start

To work on the application: Docker with Compose v2.22 or later is required, and Rust is not needed on the host, as Docker holds the whole toolchain.

```bash
docker compose --profile dev up --build --watch
```

The container cross-compiles the Windows debug build to `dist/dev/todoist-bubble.exe`, then runs the tests, `cargo fmt --check` and clippy, and starts again on every change under `crates/`. The application runs on the host: start `dist/dev/todoist-bubble.exe`, and close it when a change is made so that the new build can replace it. The other commands are in [AGENTS.md](AGENTS.md).

## Installation

Each release has a Windows installer, a Windows zip, a Linux `.deb` package, a Linux archive and their `SHA256SUMS`. To check the downloads on Linux, run `sha256sum --check --ignore-missing SHA256SUMS` in their folder; on Windows, compare the output of `Get-FileHash <file>` with its line in `SHA256SUMS`.

### Windows

Windows 10 or 11, x86_64.

- Installer, `bubble-for-todoist-<version>-windows-x86_64-setup.exe`: installs for the current user without administrator rights, or for all users when an administrator chooses it, and adds a `Bubble for Todoist` entry to the Start menu. Uninstall it from the installed apps; its confirmation page can also delete your settings, cache, logs and saved token.
- Zip, `bubble-for-todoist-<version>-windows-x86_64.zip`: extract it anywhere and start `todoist-bubble.exe`.

The releases are not signed: SmartScreen warns about an unknown publisher on the first start. Choose More info, then Run anyway.

### Linux

x86_64 with glibc 2.36 or later (Debian 12, Ubuntu 24.04 and later), an X11 session or a Wayland session with XWayland, and a running Secret Service keyring such as gnome-keyring or KWallet: without one, the application explains why and exits. The tray icon needs a StatusNotifierItem host; on GNOME, install the AppIndicator extension.

- Debian and Ubuntu: `sudo apt install ./todoist-bubble_<version>_amd64.deb`, which adds the application to the menu.
- Other distributions: extract `bubble-for-todoist-<version>-linux-x86_64.tar.gz` and start `todoist-bubble` from the folder it creates. For a menu entry, copy `todoist-bubble` to `~/.local/bin`, `todoist-bubble.desktop` to `~/.local/share/applications` and `todoist-bubble.png` to `~/.local/share/icons/hicolor/256x256/apps`.

## Usage

On the first start, paste your personal API token, found in Todoist under [Settings, Integrations, Developer](https://app.todoist.com/app/settings/integrations). It is checked against Todoist, then kept in the OS keyring only: the Credential Manager on Windows, the Secret Service on Linux.

- The bubble floats above your windows and shows the number of tasks due today or overdue. Click it to open the panel, drag it to move it: it snaps to the nearest left or right edge of the screen. Right click opens its menu. It hides while a fullscreen window covers its screen.
- The panel has a quick-add field, the Today and Upcoming tabs, and a footer with the sync status. Click a checkbox to complete a task, click a row to edit its title, description, due date, priority, project or labels.
- Quick-add sends the text to Todoist as it is typed in Todoist itself: dates, `#project`, `@label` and `p1` to `p4` are understood, and a task without a project goes to the Inbox.
- The global hotkey, `Ctrl+Alt+Space` by default, opens the same content in the middle of the screen, ready for a quick add and usable from the keyboard alone.
- The tray icon opens the panel on a left click and its menu on a right click: Open panel, Quick add, Show bubble, Settings, Open logs folder and Quit.
- Offline, the lists come from the local cache and every change is queued, then sent when the connection returns. A change Todoist refuses is kept in the failed changes list, opened from the panel footer.
- The settings window holds the token, the hotkey, start at login, the bubble's visibility and size, the theme, the language (English or French) and the log level. Every change applies at once.

The application keeps its files in these places:

| File     | Windows                                            | Linux                                         |
| -------- | -------------------------------------------------- | --------------------------------------------- |
| Settings | `%APPDATA%\todoist-bubble\config\settings.toml`    | `~/.config/todoist-bubble/settings.toml`      |
| Cache    | `%LOCALAPPDATA%\todoist-bubble\data\cache.sqlite3` | `~/.local/share/todoist-bubble/cache.sqlite3` |
| Logs     | `%LOCALAPPDATA%\todoist-bubble\data\logs\`         | `~/.local/state/todoist-bubble/logs/`         |

## Known limitations

- Linux support is X11 only. On Wayland sessions the application runs through XWayland, where always-on-top, free positioning and the global hotkey depend on the compositor: they work on GNOME and KDE in most setups, without guarantee.
- Window transparency depends on the GPU driver and, on X11, on a running compositor: without one, the bubble shows a square background.
- The quick-add duplicate guard can link the wrong task when the same text was added elsewhere within the same 2 minutes.
- A label change made elsewhere on a task is lost when a label edit of the same task was waiting in the offline queue.
- A change in the Todoist API that the application does not expect stops sync until the application is updated.
- Ubuntu 22.04 and other systems with glibc older than 2.36 are not supported, nor are architectures other than x86_64.
- The Windows installer asks to quit the application while any user runs it. An all-users uninstall removes the start at login entry, and on request the data, of the user who runs it only.

The complete specification is in [docs/specs.md](docs/specs.md), the visual design in [docs/design.md](docs/design.md), the delivery plan in [docs/plan.md](docs/plan.md) and the changes of each release in [CHANGELOG.md](CHANGELOG.md).

## Not affiliated with Doist

Bubble for Todoist is an independent project. It is not affiliated with, endorsed by or sponsored by Doist, and it uses no Todoist logo or brand asset. Todoist is a trademark of Doist.

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.

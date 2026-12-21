# Bubble for Todoist: delivery plan

Version 0.1 of the plan, written on 2026-12-15 with the project owner. It splits v1 of `docs/specs.md` into lots, ordered risk first: the overlay windows are validated before anything is built on them, and a first usable, read-only version comes at lot 5, before writing and offline support.

## Progress

- [x] Lot 0: scaffold
- [ ] Lot 1: window spike
- [x] Lot 2: Todoist API client
- [x] Lot 3: core, store and read sync
- [x] Lot 4a: app runtime
- [ ] Lot 4b: app look
- [ ] Lot 5: read-only panel
- [ ] Lot 6: core, offline queue
- [ ] Lot 7a: quick-add and completion
- [ ] Lot 7b: inline editor and failed changes
- [ ] Lot 8: hotkey, tray and menus
- [ ] Lot 9: settings and OS integration
- [ ] Lot 10: release pipeline
- [ ] Lot 11: finish and v0.1.0

## Workflow

- `develop` is the integration branch; `main` only receives releases.
- Each lot has its own branch, created from an up-to-date `develop` when the lot starts.
- Commits are atomic and follow Conventional Commits. They are made when the owner asks, and the lot branch is pushed after each commit.
- There is no pull request: the finished lot is merged into `develop` locally, `develop` is pushed and the lot branch is deleted.
- A lot is done when the Docker dev loop and CI are green (format, clippy for both targets, tests), the docs it makes stale are updated, and, for lots marked "Linux check", the owner has run it on their Linux machine.
- From lot 0, CI keeps the Windows and Linux release binaries of each push as workflow artifacts: the Linux checks use them. They are built with the dev image, with each renderer, until lot 1 settles the renderer; from lot 10, CI also keeps every release package of each push as the `packages` artifact. The Linux binary loses its executable bit in the artifact zip: run `chmod +x todoist-bubble` after downloading it.
- The code of lot 1 is merged into `develop` on the owner's decision, before the manual checks of the lot. Its findings land in the docs through a separate `docs/window-spike-findings` branch, which is merged.
- A decision that `docs/specs.md` or `docs/design.md` does not settle is asked to the owner when the lot reaches it. The known ones are listed under each lot.

## Overview

| Lot | Branch                       | Goal                                             | Linux check |
| --- | ---------------------------- | ------------------------------------------------ | ----------- |
| 0   | `chore/scaffold`             | Workspace, Docker dev loop, CI checks            | No          |
| 1   | `spike/windows`              | Validate the overlay windows                     | Yes         |
| 2   | `feat/todoist-api`           | Todoist API v1 client                            | No          |
| 3   | `feat/core-sync-read`        | SQLite cache, read sync, Today and Upcoming      | No          |
| 4a  | `feat/app-runtime`           | Engine thread, settings, keyring, first run      | Yes         |
| 4b  | `feat/app-theme`             | Theme tokens, fonts, icons, English and French   | Yes         |
| 5   | `feat/panel-read`            | Bubble and read-only panel: first usable version | Yes         |
| 6   | `feat/core-offline-queue`    | Offline queue and replay                         | No          |
| 7a  | `feat/ui-quick-add-complete` | Quick-add, completion, pending tasks             | No          |
| 7b  | `feat/ui-editor`             | Inline editor, failed changes list               | No          |
| 8   | `feat/hotkey-tray`           | Hotkey overlay, tray, menus                      | Yes         |
| 9   | `feat/settings`              | Settings window, OS integration                  | Yes         |
| 10  | `ci/release`                 | Release build, packages, release workflow        | Yes         |
| 11  | `chore/release-0.1.0`        | Manual tests, README, v0.1.0                     | Yes         |

## Lot 0: scaffold

Goal: an empty but complete project that builds in Docker and in CI.

- [x] Cargo workspace: shared version and dependencies, crates `todoist-api` and `bubble-core` (libraries) and `todoist-bubble` (binary opening a minimal eframe window).
- [x] `rust-toolchain.toml` pinning the Rust version, the `x86_64-pc-windows-gnu` target, clippy and rustfmt.
- [x] `.gitattributes` forcing LF line endings, `.gitignore` (`target`, `dist`, `.env`, `docker-compose.override.yml`).
- [x] `Dockerfile.dev`, `docker-compose.yml` (`app-dev`, `develop.watch`), `docker/dev-watch.sh`, `.dockerignore` (specs, section 7).
- [x] `ci.flow.yml` and its reusable workflow: format, clippy for both targets, tests, builds of both targets kept as artifacts.
- [x] `LICENSE-MIT`, `LICENSE-APACHE`, README with the quick start in its first 20 lines and the "not affiliated with Doist" note.
- [x] `AGENTS.md`: commands section.

Done when: `docker compose --profile dev up --build --watch` writes `dist/dev/todoist-bubble.exe`, which opens a window on Windows; a source change rebuilds it; CI is green on the branch.

## Lot 1: window spike

Goal: settle the technical risks of specs section 11 before building the UI.

- [ ] Borderless, transparent, always-on-top bubble without a taskbar entry, on Windows and on X11.
- [ ] Drag, snap to the edge of the work area, multi-monitor coordinates.
- [ ] Second viewport for the panel, anchored to the bubble, closed on focus loss.
- [ ] Two-layer shadow and transparent margin: do clicks in the margin reach the window below on Windows and X11?
- [ ] Renderer choice: glow or wgpu, on both targets.
- [ ] System font loading: Segoe UI files on Windows, fontconfig on Linux.
- [ ] Linux: X11 with and without a compositor, XWayland on GNOME and KDE.

Done when: the findings are written in specs section 11 and `docs/design.md` (Elevation), through the `docs/window-spike-findings` branch.

Since lot 4a, the spike runs with `todoist-bubble --spike`, without settings, keyring or sync; `--spike --smoke` opens and closes the panel, saves the report next to the binary and quits.

## Lot 2: Todoist API client

Goal: the `todoist-api` crate, complete and tested against a mock server.

- [x] Models: task, project, label, user, due date; priority mapping (UI `p1` is API `4`).
- [x] Sync read: full and incremental, resource types `items`, `projects`, `labels`, `user`.
- [x] Sync commands with `uuid` and `temp_id`: `item_update` with changed fields only, `item_move`, `item_close`; `sync_status` parsing.
- [x] Quick-add endpoint.
- [x] Error classes: transient, authentication, permanent, with `retry_after`.
- [x] HTTP client: rustls with the OS certificate verifier, timeouts, proxy variables and Windows proxy settings, gzip.
- [x] Fixtures written from the API documentation, wiremock tests.

Done when: the tests pass in Docker and CI.

## Lot 3: core, store and read sync

Goal: the cache and every query the UI reads.

- [x] SQLite schema and migrations: `sync_state`, `user`, `items`, `projects`, `labels`, `kv`.
- [x] Read sync: full then incremental, deleted and closed tasks removed.
- [x] Queries: Today (overdue, today) in the Todoist account's timezone, Upcoming for the next 7 days by day, badge count, assignee filter, Todoist order, parent hints.
- [x] Tests on in-memory SQLite, including timezone and day-boundary cases.

Done when: the tests pass in Docker and CI.

## Lot 4a: app runtime

Goal: the application starts, signs in and keeps its cache in sync, with no real UI yet.

- [x] Engine thread with its tokio runtime, command and event channels, repaint requests.
- [x] Logging: daily rotated file kept 7 days, stderr when available, level from the settings.
- [x] Paths, `settings.toml` load and save.
- [x] Single instance: a second launch signals the first one and exits.
- [x] Token in the keyring; first-run window with validation by a full sync; error window when no keyring is available.
- [x] Background sync every 60 s; pause on HTTP 401.

Done when: from a clean machine, entering a token fills the cache and the logs, on Windows and Linux.

Until lot 5, the spike bubble and its diagnostic panel stand in for the UI once a token is accepted.

## Lot 4b: app look

Goal: everything `docs/design.md` defines, available to the windows.

- [x] `crates/app/src/theme.rs`: every token, light and dark.
- [x] OS theme detection and override.
- [x] System font loading, regular and semibold, with fallbacks.
- [x] Phosphor icons through `egui-phosphor`.
- [x] Fluent catalogs in English and French, locale detection and override.
- [x] Shared widgets: primary and secondary buttons, field, switch, segmented control, dropdown.

Done when: the first-run window uses the tokens, in light and dark, in English and French, on Windows and Linux.

`todoist-bubble --gallery` shows every shared widget in each state, the first-run and error windows and every token, with Light/Dark and English/Français switches, without settings, keyring or sync. It is the check of this lot, and stays as a developer tool for the next ones.

## Lot 5: read-only panel

Goal: the first usable version: the bubble shows the count and the panel lists the real tasks.

- [x] Bubble window: disc, mark, badge, status dots, sizes S, M and L.
- [x] Drag, snap, position saved, fallback when its monitor is gone.
- [x] Panel anchored to the bubble, resizable with its size saved, closed on focus loss, `Esc` or a bubble click.
- [x] Tabs Today and Upcoming with counts, section headers, task rows, empty states.
- [x] Footer with the sync status.
- [x] Refresh when the panel opens and every 60 s.
- [x] Open and close motion, off when the OS disables animations.

Done when: the panel matches the mockups with real data, on Windows and Linux.

## Lot 6: core, offline queue

Goal: every write goes through a queue that survives being offline.

- [x] `operations` and `id_map` tables.
- [x] Enqueueing quick-add, partial update, move and close.
- [x] Optimistic update of the cache, reapplied after each sync.
- [x] Replay: queue order, batches of up to 100 commands, quick-add flushing the batch, local ids replaced by real ids.
- [x] Error classes, backoff from 5 s to 5 min, pause on authentication errors.
- [x] Quick-add duplicate guard (`uncertain` state, sync check before resending).
- [x] Failed changes: dependent operations, Retry and Discard.
- [x] Tests for each of the above.

Done when: the tests pass in Docker and CI.

## Lot 7a: quick-add and completion

Goal: adding and completing tasks, online and offline.

- [x] Quick-add input in the panel, wired to the queue.
- [x] Pending section for tasks not yet parsed.
- [x] Completion: strike-through for 1.5 s, then the row is removed; recurring tasks hidden until the next sync.
- [x] Pending-sync marks on rows, offline footer, offline dot on the bubble.

Decision to take at the start: what `Enter` does in the panel's quick-add input. The spec only defines the hotkey overlay (add and close). Decided: it adds the task and closes the panel (`docs/specs.md`, section 4.6).

Done when: adding and completing work online and offline, and the queue replays on reconnection.

## Lot 7b: inline editor and failed changes

Goal: editing tasks and handling refused changes.

- [x] Inline editor: title, description, due date, priority, project, labels; keyboard shortcuts, Save and Cancel.
- [x] Due date as text sent in the account's language, and calendar picker with the recurrence warning.
- [x] Only the changed fields are queued; a project change becomes `item_move`.
- [x] Failed changes list with Retry and Discard, footer entry, orange dot.

Decisions taken at the start: what closing the panel, a click on another row and a blank title do to the editor; live lists while editing; the picker's week start, time field and result; the bubble dot when both marks apply; one card per task in the failed list and its error texts. They are recorded in `docs/specs.md`, sections 4.2, 4.5, 4.8 and 4.12.

Done when: every field can be edited online and offline, and a refused change shows in the list.

## Lot 8: hotkey, tray and menus

Goal: the three entry points.

- [x] Global hotkey, default `Ctrl+Alt+Space`, with registration failures reported.
- [x] Hotkey overlay: on the monitor under the cursor, add and close on `Enter`, keyboard navigation, closed on focus loss.
- [x] Tray on Windows with `tray-icon`: left click opens the panel, right click opens the menu, icon variants, tooltip.
- [x] Tray on Linux with `tray-icon`'s `ksni` backend: same behavior.
- [x] Bubble right-click menu; "Show bubble" toggle; "Open logs folder".

Decisions taken at the start: on Linux, a native context menu for the bubble needs GTK, which the application does not use; the bubble menu is drawn with egui on Windows and Linux, and the Linux tray uses `tray-icon`'s `ksni` backend, without GTK. Also decided: the tray icon drawn by the application in the theme's colors, the menus' items, texts and separators, Settings left out of the menus until lot 9, the tooltip's lines, the tray corner, the authentication error dot, the hotkey toggling the overlay, the tray and the hotkey only once signed in, the overlay's placement and keyboard zones, the draft and tab shared by the panel and the overlay, and an unreadable hotkey stopping the start. They are recorded in `docs/specs.md`, sections 4.1 to 4.4, 4.6, 4.9, 4.10 and 6, and in `docs/design.md`.

Done when: the three entry points work on Windows and Linux.

## Lot 9: settings and OS integration

Goal: every setting of specs section 4.9 and the remaining OS behaviors.

- [x] Settings window with every row, opened from the menus and the panel footer.
- [x] Hotkey recorder and re-registration.
- [x] Start at login, written again at every launch to match the setting.
- [x] Theme, language, bubble size and log level applied at once.
- [x] Sign out with its confirmation.
- [x] Settings item in the tray and bubble menus, between Show bubble and Open logs folder.
- [x] Bubble hidden over fullscreen windows, on Windows and X11.
- [x] `--demo` with a live settings window, `--gallery` with its states.

Decisions taken at the start: the settings window in the application's frame on the monitor under the pointer, with a translated title; every change applied and written at once, `settings.toml` edited in place; its groups and rows; the masked token with its last 4 characters; Replace through the first-run window; Sign out confirmed in its row, clearing the queue and the failed changes but not the UI state, then the first-run window; the hotkey recorder, its valid combinations and the refused hotkey; Start at login written again at every launch; the fullscreen rule; Settings and Open logs folder in the menus and the settings button in the footer; System re-reading the OS theme; the resized bubble keeping its edge and center; and the failure messages. They are recorded in `docs/specs.md`, sections 4.2, 4.9, 4.10, 4.13, 6.3 and 6.6, and in `docs/design.md`.

Done when: every setting works and survives a restart, on Windows and Linux.

## Lot 10: release pipeline

Goal: a `v*` tag produces a GitHub Release with every package.

- [x] `Dockerfile.prod`: `builder`, `package` and `artifacts` stages (specs, section 7.5).
- [x] `packaging/windows/` NSIS script: Start menu entry, uninstaller that removes the autostart entry.
- [x] `packaging/linux/` `.desktop` file and icon; cargo-deb metadata with dependencies.
- [x] Package names and `SHA256SUMS`.
- [x] `cliff.toml` and `CHANGELOG.md`.
- [x] `release.flow.yml`: checks, tag and version match, build, release notes, GitHub Release.

Decisions taken at the start: the packages built with the default renderer, wgpu, and the CI's per-renderer binaries kept until lot 1 settles it; the installer for the current user or, at an administrator's choice, for all users; its languages, Start menu entry, no desktop shortcut and finish page starting the application; the running application detected and the user asked to quit it, never closed by force; the uninstaller's unticked checkbox deleting the settings, cache, logs and token, the autostart entry removed in every case; the `.deb`'s maintainer and the installer's publisher; every commit type in the changelog; the version bumped to `0.1.0-rc.1` for the pre-release that tests the pipeline; and the icons: the packaged icon, light with a ring, embedded in the executable, and the window icon drawn in the theme's colors in place of eframe's default one. They are recorded in `docs/specs.md`, sections 4.13, 6.3, 7.3, 7.5, 8, 10 and 11, and in `docs/design.md`.

Done when: the prod build writes every package to `dist/` locally, the `.deb` and the archive install on the Linux machine, and a pre-release tag produces a GitHub Release.

## Lot 11: finish and v0.1.0

Goal: the first public release.

- [ ] Manual test checklist run on Windows 10 or 11 and on Linux (X11, and XWayland on GNOME or KDE).
- [ ] README: installation, usage, known limitations.
- [ ] Specs section 12 defaults confirmed or changed.
- [ ] Version bump, changelog, tag `v0.1.0`.

Done when: v0.1.0 is published on GitHub Releases.

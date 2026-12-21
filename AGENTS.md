# AGENTS.md

## Overview

Bubble for Todoist (repository, crates and binary `todoist-bubble`): an unofficial Rust desktop overlay for Todoist on Windows and Linux, with a floating bubble, a tray icon, a global hotkey overlay and full offline support. Progress is tracked in `docs/plan.md`.

## Commands

Rust is not installed on the host: every command runs in Docker. A one-off command mounts the repository over the image's copy of the source with `-v .:/app`, so it sees the current files and writes back to them.

- Dev loop: `docker compose --profile dev up --build --watch`. Each pass builds `dist/dev/todoist-bubble.exe` (Windows debug), runs the tests of `todoist-api` and `bubble-core`, `cargo fmt --check` and clippy for both targets, then prints an OK/FAIL line per step; a change under `crates/` cancels the pass and starts a new one.
- One pass, without watching: `docker compose --profile dev run --rm -v .:/app app-dev bash docker/dev-watch.sh --once`.
- Any cargo command, for example a single test: `docker compose --profile dev run --rm -v .:/app app-dev cargo test -p bubble-core <name>`.
- Format: `docker compose --profile dev run --rm -v .:/app app-dev cargo fmt --all`.
- Update `Cargo.lock` after changing a dependency or the workspace version: `docker compose --profile dev run --rm -v .:/app app-dev cargo update --workspace`. Every build runs with `--locked`, so the dev loop and CI fail until `Cargo.lock` is updated. When the dev image does not exist yet, Compose builds it first, and that build fails on the stale `Cargo.lock` (its `cargo fetch --locked`): update it with the toolchain image instead, at the version of `rust-toolchain.toml`: `docker run --rm -e RUSTUP_TOOLCHAIN=1.100.1 -v .:/app -w /app -v todoist-bubble_cargo-registry:/usr/local/cargo/registry rust:1.100.1-slim-bookworm cargo update --workspace`.
- Lint the workflows: `docker run --rm -v .:/repo -w /repo rhysd/actionlint:1.7.12`.
- Release packages and `SHA256SUMS` into `dist/`: `docker buildx build -f Dockerfile.prod --target artifacts --output type=local,dest=dist .`. The first run takes a long time: two release builds, kept in BuildKit cache mounts afterwards.
- Changelog, at release time: `docker run --rm -v .:/app -w /app orhunp/git-cliff:2.14.2 --tag vX.Y.Z --output CHANGELOG.md`; the release procedure is in `docs/specs.md`, section 8.

## Structure

- `crates/todoist-api` (library `todoist-api`), `crates/core` (library `bubble-core`), `crates/app` (binary `todoist-bubble`): the Cargo workspace, described in `docs/specs.md`, section 6.1.
- `crates/app/assets/todoist-bubble.svg`: the packaged icon, the source of the executable's icon resource (`crates/app/build.rs`) and of the packages' icons.
- `docker/dev-watch.sh`: the dev loop run by the `app-dev` service.
- `Dockerfile.prod` and `packaging/`: the release build; `packaging/package.sh` writes the packages, from the NSIS script in `packaging/windows/`, the `.desktop` file in `packaging/linux/` and the cargo-deb metadata of `crates/app/Cargo.toml`.
- `.github/workflows/`: `ci.flow.yml` and `release.flow.yml`, which include `checks.inc.yml` and `build.inc.yml`.
- `cliff.toml`: the git-cliff configuration of `CHANGELOG.md` and the release notes.
- `docs/specs.md`: the v1 specification, the source of truth for scope, UX, Todoist integration, architecture, Docker, CI and testing.
- `docs/design.md`: the visual design: color, type, spacing, radius, elevation and motion tokens, icons and component styles.
- `docs/plan.md`: the delivery plan: lots, their branches, tasks and done criteria, with the progress checklist.

## Workflows

- Every decision not settled in `docs/specs.md` belongs to the project owner: ask before implementing, with the options and their tradeoffs. The points under "Defaults to confirm" in `docs/specs.md` stay open until the owner confirms them.
- A change that alters a decision in `docs/specs.md` updates the spec in the same change.
- Work follows the lots of `docs/plan.md`: one branch per lot, named in the plan, created from `develop`; no pull request, finished lots are merged into `develop` locally. `main` only receives releases. Tick the lot's tasks in `docs/plan.md` as they are done.
- Commit messages follow Conventional Commits: the changelog is generated from them by git-cliff (see `docs/specs.md`, section 8).

## Anti-patterns

- Do not use Todoist REST API v2 or Sync API v9: both are shut down. Use Todoist API v1 (`https://api.todoist.com/api/v1`).
- Do not write the Todoist API token anywhere but the OS keyring: not in the settings file, the SQLite cache, the logs or a Docker image.
- Do not retry a quick-add blindly: `POST /api/v1/tasks/quick` has no idempotency key, so follow the duplicate guard of `docs/specs.md`, section 5.4.
- Do not use the Todoist logo or present the application as a Doist product: the user-facing name is "Bubble for Todoist".
- Do not try to run the overlay in a container: Docker holds the toolchain and the release build only; the application always runs natively on the host.

## Gotchas

- Linux support is X11 only (XWayland on Wayland sessions), and the application refuses to start without a Secret Service keyring.
- Todoist API priority is inverted: UI `p1` is API `4`. The cache stores the UI number (`items.priority` 1 is `p1`).
- The Sync API `user` object carries the API token in its `token` field: never store or log its raw JSON.
- "Today" is computed in the Todoist account's timezone (`user.tz_info.timezone`), not the OS timezone.
- From Git Bash on Windows, prefix Docker commands that name container paths with `MSYS_NO_PATHCONV=1`: otherwise `/app/...` is rewritten into a Windows path.
- The application runs one instance per user: a new launch only brings the running one forward and exits, so close it before trying a new build. A plain launch reads and writes the real settings, cache, logs, keyring entry and autostart entry of the user; `todoist-bubble --spike` runs the lot 1 window spike alone, `todoist-bubble --gallery` shows every shared widget, window content and design token in light and dark, in English and French, and `todoist-bubble --demo` runs the real bubble, panel, hotkey overlay, menus and engine with sample tasks in a cache in memory, without a token and so always offline, its position, sizes and settings kept in memory, all three without any of them. `--demo` also shows a tray icon and registers the default hotkey, which fails while another instance holds it; its settings window applies every change, re-registering a recorded hotkey, without writing a file or an autostart entry, and disables Replace and Sign out.
- `develop.watch` is one-way: files written in the container (`Cargo.lock`, `cargo fmt` output) never reach the host. Use the one-off commands above, which mount the repository.

## References

- `docs/specs.md`: read it before any change; it describes what to build and how.
- `docs/design.md`: read it before writing or changing any UI; components use its tokens only, never a raw color, size, radius or shadow.
- `docs/plan.md`: read it at the start of each lot, for its branch, tasks, done criteria and the decisions to take first.

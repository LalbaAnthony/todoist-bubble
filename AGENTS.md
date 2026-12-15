# AGENTS.md

## Overview

Bubble for Todoist (repository, crates and binary `todoist-bubble`): an unofficial Rust desktop overlay for Todoist on Windows and Linux, with a floating bubble, a tray icon, a global hotkey overlay and full offline support. The project is at the specification stage: there is no code, manifest or Docker file yet.

## Structure

- `docs/specs.md`: the v1 specification, the source of truth for scope, UX, Todoist integration, architecture, Docker, CI and testing.
- `docs/design.md`: the visual design: color, type, spacing, radius, elevation and motion tokens, icons and component styles.
- `docs/plan.md`: the delivery plan: lots, their branches, tasks and done criteria, with the progress checklist.

## Workflows

- Every decision not settled in `docs/specs.md` belongs to the project owner: ask before implementing, with the options and their tradeoffs. The points under "Defaults to confirm" in `docs/specs.md` stay open until the owner confirms them.
- A change that alters a decision in `docs/specs.md` updates the spec in the same change.
- Work follows the lots of `docs/plan.md`: one branch per lot, named in the plan, created from `main`; no pull request, the owner merges finished lots into `main` locally. Tick the lot's tasks in `docs/plan.md` as they are done.
- Commit messages follow Conventional Commits: the changelog is generated from them by git-cliff (see `docs/specs.md`, section 8).

## Anti-patterns

- Do not use Todoist REST API v2 or Sync API v9: both are shut down. Use Todoist API v1 (`https://api.todoist.com/api/v1`).
- Do not write the Todoist API token anywhere but the OS keyring: not in the settings file, the SQLite cache, the logs or a Docker image.
- Do not retry a quick-add blindly: `POST /api/v1/tasks/quick` has no idempotency key, so follow the duplicate guard of `docs/specs.md`, section 5.4.
- Do not use the Todoist logo or present the application as a Doist product: the user-facing name is "Bubble for Todoist".
- Do not try to run the overlay in a container: Docker holds the toolchain and the release build only; the application always runs natively on the host.

## Gotchas

- Linux support is X11 only (XWayland on Wayland sessions), and the application refuses to start without a Secret Service keyring.
- Todoist API priority is inverted: UI `p1` is API `4`.
- "Today" is computed in the Todoist account's timezone (`user.tz_info.timezone`), not the OS timezone.

## References

- `docs/specs.md`: read it before any change; it describes what to build and how.
- `docs/design.md`: read it before writing or changing any UI; components use its tokens only, never a raw color, size, radius or shadow.
- `docs/plan.md`: read it at the start of each lot, for its branch, tasks, done criteria and the decisions to take first.

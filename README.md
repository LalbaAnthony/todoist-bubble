# Bubble for Todoist

An unofficial desktop overlay for Todoist on Windows and Linux: a floating bubble with the count of due tasks, a compact Today and Upcoming panel, a tray icon, a global quick-add hotkey and full offline support.

## Quick start

Requires Docker with Compose v2.22 or later. Rust is not needed on the host: Docker holds the whole toolchain.

```bash
docker compose --profile dev up --build --watch
```

The container cross-compiles the Windows debug build to `dist/dev/todoist-bubble.exe`, then runs the tests, `cargo fmt --check` and clippy, and starts again on every change under `crates/`. The application runs on the host: start `dist/dev/todoist-bubble.exe`, and close it when a change is made so that the new build can replace it.

## Not affiliated with Doist

Bubble for Todoist is an independent project. It is not affiliated with, endorsed by or sponsored by Doist, and it uses no Todoist logo or brand asset. Todoist is a trademark of Doist.

## Status

In development, no release yet. The scope is in [docs/specs.md](docs/specs.md), the visual design in [docs/design.md](docs/design.md) and the delivery plan in [docs/plan.md](docs/plan.md).

## License

Licensed under either of the [MIT license](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.

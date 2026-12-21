# abar

The binary: reads the command line, the config and the theme, resolves them into the
bar's settings, and runs the bar.

May depend on: `abar-core`, `abar-gui-ui`, `abar-wayland`; restricted libraries: `clap`,
`toml`, `tracing-subscriber` ([docs/CRATES.md](../../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `cli` | The command line |
| `config` | `config.toml`: the layout, the modules, their events |
| `theme` | `theme.toml`: colors, font, spacing |
| `settings` | Config, theme and flags resolved into the bar's spec and the modules' configs |
| `logger` | Logs to stderr, `RUST_LOG` to filter |
| `app` | Start-up (the modules' tasks, the compositor) and the loop's real ports (`ports`) |
| `ui` | The loop over its ports: the shell, the modules' feed, commands, the time, the clock module |
| `screens::bar` | The bar: its state answering events with requests; `view_model` (layout, hit-testing, the model as the design system's values); `view` (painting with `abar-gui-ui`) |
| `widgets` | What a module shows beyond the design system: a tray item's icon |
| `testing` | Fakes of the loop's ports, for tests |
| `error` | What stops start-up, naming its input |

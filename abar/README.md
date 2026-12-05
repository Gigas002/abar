# abar

The binary: reads the command line, the config and the theme, resolves them into the
bar's settings, and runs the bar.

May depend on: `libabar`, `abar-gui-ui`, `abar-wayland`; restricted libraries: `clap`,
`toml`, `tracing-subscriber` ([docs/CRATES.md](../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `cli` | The command line |
| `config` | `config.toml`: the layout, the modules, their events |
| `theme` | `theme.toml`: colors, font, spacing |
| `settings` | Config, theme and flags resolved into the bar's spec and the modules' configs |
| `logger` | Logs to stderr, `RUST_LOG` to filter |
| `app` | Runs the bar: the loop over `abar-wayland` (`bar`), the layout, hit-testing, painting with `abar-gui-ui`, clicks, the tray's icons |
| `error` | What stops start-up, naming its input |

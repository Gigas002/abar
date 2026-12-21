# abar-core

The bar's domain: islands of segments and the commands their clicks and wheel run, the
modules (the clock, and the scripts behind workspaces, the window title, the keyboard
layout, media and the tray), the tasks that run them and the mailbox they post their
updates to, the updates applied to the bar, and running commands. Headless: no Wayland,
no drawing, no config files, no command line.

May depend on: no workspace crate; restricted libraries: `serde_json`
([docs/CRATES.md](../../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `model` | The bar: islands, segments, their commands, colors and spacing |
| `modules` | The modules, their configs, the mailbox, and an update applied to the bar (`apply_update`; the tray's `TrayLayout`) |
| `tasks` | The modules' scripts and the clock started for the modules on the bar, and quitting on a signal |
| `input` | Clicks and wheel steps, and the command each runs |
| `exec` | Running the modules' scripts and reading their lines |
| `spawn` | The async runtime; shell commands run without waiting |
| `error` | What can stop the bar's tasks |

# libabar

The bar's domain: islands of segments and the commands their clicks and wheel run, the
modules (the clock, and the scripts behind workspaces, the window title, the keyboard
layout, media and the tray), the mailbox they post their updates to, and running commands.
No config files, no command line.

May depend on: no workspace crate; restricted libraries: `serde_json`
([docs/CRATES.md](../docs/CRATES.md)). Until the refactor of [docs/PLAN.md](../docs/PLAN.md)
moves them out, it also holds the layout and the Wayland loop, and paints with
`abar-gui-ui`.

| Module | What |
| ------ | ---- |
| `model` | The bar: islands, segments, their commands, colors and spacing |
| `modules` | The modules, their configs and the mailbox |
| `exec` | Running the modules' scripts and reading their lines |
| `spawn` | The async runtime; shell commands run without waiting |
| `error` | What can stop the bar |
| `layout`, `hit_test`, `input` | Islands placed on the bar, the segment under the pointer, clicks and wheel steps (moving to abar) |
| `render` | The model's colors, spacing and islands as `abar-gui-ui`'s values, painted (moving to abar) |
| `wayland` | The Wayland loop (moving to abar-wayland and abar) |

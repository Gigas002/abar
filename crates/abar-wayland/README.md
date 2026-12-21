# abar-wayland

abar's Wayland connection: a layer-shell bar on every output, drawn at the output's
scale (fractional or integer), popups under a bar (a tooltip, or a menu that grabs the
pointer and takes the keyboard), and pointer, wheel and Esc as plain events. It knows no
module, no segment and no look: the frontend paints images and decides what each event
does.

May depend on: no workspace crate; restricted libraries: `wayland-client`,
`wayland-protocols`, `wayland-protocols-wlr` ([docs/CRATES.md](../../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `lib` | `Shell`: connect, dispatch into `Event`s, wait on the connection and other descriptors, show a bar, open, show and close popups |
| `state` | The bound globals, outputs, bars and popups; the protocol's events |
| `scroll` | Wheel and touchpad scrolling collected into notches |
| `error` | `ShellError` |

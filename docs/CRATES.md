# The crates

Every crate of abar, what it may depend on and what it owns. **This structure is a
rule**: a change to it needs a reason, the user's agreement, and lands here first. The
template's `scripts/check_crates.py` (the `crates` gate) checks every manifest against the
table and the diagram below. The layers and why they exist are in
[ARCHITECTURE.md](ARCHITECTURE.md) §1 and §14; what the code doesn't follow yet is in its
§0, "Migration pending".

The crates sit at the repository root, each in the folder of its name (planned ones
included), not in `crates/`.

## The graph

Arrows point from a crate to what it may depend on. Dependencies point down only.

```mermaid
flowchart TD
    subgraph l0 [Frontends: binaries]
        abar[abar]
    end
    subgraph l1 [Design system: no domain logic]
        abar_gui_ui[abar-gui-ui: planned]
    end
    subgraph l2 [Platform: the Wayland connection]
        abar_wayland[abar-wayland: planned]
    end
    subgraph l3 [Domain and use cases]
        libabar[libabar]
    end

    abar --> libabar
    abar --> abar_wayland
    abar --> abar_gui_ui
```

## The rules

<!-- crates:begin -->
| Crate | Depends on | Tests also use | Restricted dependencies |
| ----- | ---------- | -------------- | ----------------------- |
| `libabar` |  |  | `serde_json` |
| `abar-wayland` |  |  | `wayland-client`, `wayland-protocols`, `wayland-protocols-wlr` |
| `abar-gui-ui` |  |  | `parley`, `resvg`, `vello_cpu` |
| `abar` | `abar-gui-ui`, `abar-wayland`, `libabar` | `wayland-client`, `wayland-protocols-wlr` | `clap`, `toml`, `tracing-subscriber` |
<!-- crates:end -->

- **Depends on**: the workspace crates a crate may use; **Tests also use**: the workspace
  crates and restricted libraries its tests may add (`[dev-dependencies]`: a live test
  driving a compositor or a bus). Anything else is an error.
- **Restricted dependencies** are the libraries that decide a terminal, a toolkit, a
  display protocol, a command line, a file format or a backend. Each may appear only in the
  crates that list it; every other library is free to use by the rules of ARCHITECTURE.md
  §10. The restricted libraries:
  <!-- restricted:begin -->
  `clap`, `crossterm`, `dirs`, `parley`, `ratatui`, `resvg`, `serde_json`, `toml`, `tracing-subscriber`, `vello_cpu`, `wayland-client`, `wayland-protocols`, `wayland-protocols-wlr`
  <!-- restricted:end -->
- A table lists what is **allowed**, not what is used: an edge can be added here before
  its first use.

## Who owns what

| Crate | Layer | Owns | Never |
| ----- | ----- | ---- | ----- |
| `libabar` | Domain and use cases | The bar's model and its modules (clock, workspaces, window, keyboard, tray, mpris), running and spawning commands; headless | Wayland, drawing |
| `abar-wayland` (planned) | Platform (Wayland) | The Wayland connection: layer-shell surfaces, buffers, outputs and scaling, pointer and keyboard input as plain events (today `libabar/src/wayland`, `input/`) | the bar's model, the look |
| `abar-gui-ui` (planned) | Design system | The look: tokens (colours, fonts, spacing), atoms and molecules (text, icons, a module's pill) drawn on a canvas it is given (today `libabar/src/render`, `icon/`, `color/`) | domain types, the Wayland connection |
| `abar` | Frontend | The binary: cli, config, settings, logger, the loop wiring the three crates, the bar's screen (state, view model, view: layout and hit-testing) and its module widgets | the bar's rules, protocol code |

**Headless first**: everything abar does runs without a UI, so every frontend and the
tests share it and behave the same; a frontend only reads input and draws.

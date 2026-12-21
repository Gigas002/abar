# Plan: abar

## Goal

Bring abar onto the layered architecture of [ARCHITECTURE.md](ARCHITECTURE.md) (§0,
"Migration pending") without changing anything a user sees: the same bar pixel for pixel
on every output and scale, the same hover and pressed states, tooltips and submenus, the
same commands run for each click, wheel notch and menu item, the same config, theme,
flags and exit codes. Done when §0 lists no pending item and `scripts/gates.sh`, with the
`crates` gate, passes.

## Decisions

Asked (the user, 2026-12-05, QA selector): the full migration, not boundaries only;
dependencies to their latest versions, majors included; dependabot groups all updates
into one pull request.

Chosen (details in [DECISIONS.md](DECISIONS.md)):

- `abar-gui-ui` draws from plain values: the look (colors, font, spacing) and the
  pills to draw, each with its place, its segments (label, markup or not, icon, what is
  shown) and whether it is hovered or pressed; and a popup's rows. It owns the renderer
  (text, markup, measuring, painting), the icons (lookup in the themes and decoding) and
  the colors (`#RRGGBBAA` to BGRA).
- `abar-wayland` owns the connection: a layer surface per output, its size, scale
  (fractional or integer) and buffers; popups under a bar (a tooltip, or a menu with a
  grab and the keyboard); pointer, wheel and Esc as plain events. It knows nothing of
  modules or segments.
- libabar keeps the domain: the bar's model, the modules and their scripts, the
  mailbox they post to, and running commands.
- abar's loop takes its ports: the shell, the mailbox, the commands it runs and the
  clock (the tooltip's delay). Its one screen, the bar, holds the layout, the hovered
  and pressed segments, the open menu and tooltip; the view model places the pills
  (layout and hit-testing move here from libabar) and the view paints them.

## Interface

Unchanged: [README.md](../README.md), the config and theme (`examples/`). Logs keep their
messages; their targets name the new crates (`abar_wayland`, `abar::…`).

## Architecture

| Crate | Module | Responsibility |
| ----- | ------ | -------------- |
| libabar | `model/`, `modules/`, `exec/`, `spawn/`, `error` | The bar's segments and their commands; the modules, their scripts and the mailbox; running commands |
| abar-gui-ui | `tokens/` | Colors and the look |
| abar-gui-ui | `atoms/` | Text (fonts, markup, layout), icons, shapes |
| abar-gui-ui | `molecules/` | A bar of pills painted; a popup's rows painted |
| abar-wayland | `lib` | Outputs, layer surfaces, scale, buffers, popups; pointer, wheel and keyboard events |
| abar | `ui/` | The loop over its ports |
| abar | `screens/bar/` | State (layout, hover, pressed, menu, tooltip); `view_model/` (pills placed, hit-testing); `view/` (the painted bar and popups) |
| abar | `app/` | Start-up (modules' tasks, signals), the real ports |

**Crate rules**: [CRATES.md](../crates/README.md) as agreed; no change.

**Screens**: one, the bar (its popups are part of it).

## Risks and unknowns

| Risk | Check | Decides |
| ---- | ----- | ------- |
| The renderer's move changes the bar | 14 bars (every region, narrow, markup and broken markup, unicode, right-to-left, icons and a missing one, sizes, fonts, hover colors), plain, hovered and pressed at scales 1, 1.5 and 2, and a submenu in 8 states: 282 outputs, before and after | Nothing ships until identical |
| The loop's move changes what is shown or run | abar in a headless sway: whole-screen screenshots of the bar, hover, tooltips, submenu and its hovered item, scales 2 and 1.5, a second output and its removal, a script's labels and tray items; every command run; before and after (36 outputs); the 12 live tests | Same |

## Milestones and steps

### 1. The layered architecture

- [x] 1.1 Dependencies updated (parley 0.14), dependabot grouped (ee2eb06).
- [x] 1.2 Workspace lints; public items documented; module folders; crate READMEs.
- [x] 1.3 `abar-gui-ui`: the renderer, icons and colors, on plain values. Done when the
      282 outputs are identical.
- [x] 1.4 `abar-wayland`: the surfaces, popups and their events. Done when the live
      screens and commands are identical.
- [x] 1.5 abar: the loop with its ports, `screens/bar` as state + view model + view, the
      start-up. Done when the live screens and commands are identical.
- [x] 1.6 The template's scripts and the `crates` gate in CI; AGENTS.md's commands; §0's
      Migration pending emptied.

## Progress

- 1.1 ee2eb06: parley 0.13 to 0.14; all 282 render outputs identical.
- 1.2: workspace lints (`missing_docs`, `unsafe_code` forbidden); 140 public items
  documented; `error`, `tray::ipc` and config's `events`, `layout` and `modules` in
  folders with their tests beside them; 7 new tests (147 in all); crate READMEs.
- 1.3: `abar-gui-ui` with `tokens/` (palette, look, colors), `atoms/` (canvas, text and
  markup, icons, shapes), `molecules/` (the bar's pills, a popup's rows) and a `testing`
  feature; libabar's `render` turns the model into its values (until 1.5). 282 render
  outputs and the 36 live ones identical; 19 new tests (166 in all).
- 1.4: `abar-wayland` (`Shell`: bars, popups, events; the scroll accumulator); the loop
  in abar's `app/bar`, with the layout, hit-testing, painting and the tray's icons moved
  from libabar into `app/`; libabar's `tasks` (the modules' start-up, signals),
  `apply_update` and `TrayLayout`; libabar has no workspace or Wayland dependency left.
  The 36 live outputs, the 282 render outputs and five start-up failures identical; 14
  new tests (180 in all).
- 1.5: abar's `ui/` loop over five ports (shell, feed, commands, timer, clock module),
  with real ones in `app/ports` and fakes in `testing.rs`; `screens/bar` as state
  (events in, requests out), `view_model/` (layout, hit-testing, `command_at`, the
  design system's values) and `view/` (`Painter`); `widgets/tray_icon`; `RunError` in
  `error`. Clicks are now tested without spawning. The 36 live outputs, the 282 render
  outputs and five start-up failures identical; 29 new tests (209 in all).
- 1.6: `scripts/` from the template (`gates.sh` with the `crates` gate, `stress.sh`,
  `coverage.sh`, `measure.py`, `check_crates.py`); CI checks the crate rules; release
  builds stripped; §0 lists the crates with nothing pending. `scripts/gates.sh` passes
  ("4 crates follow docs/CRATES.md"); `scripts/stress.sh 20` with the live tests: 120
  runs, 0 failures (after 7900594).

# Decisions

Why abar is the way it is. One entry per decision: dependencies above all
(ARCHITECTURE.md §10.2), but also layouts, formats and trade-offs a newcomer would
question. Newest last. When a decision is reversed, add a new entry and point the old one
to it; don't delete history.

Format:

```markdown
## <YYYY-MM-DD> <short title>

**Decision**: <what>. **Why**: <the reason, the constraint>. **Alternatives**: <what else
was considered, and why not>. **Cost**: <weight, binary size, lock-in>, if any.
```

---

## 2026-12-05 The target architecture, from the rust template

### Layers and crate rules

**Decision** (the user, through the QA selector): abar follows the rust template's layers
(ARCHITECTURE.md §1.1): `libabar` holds the domain and the use cases together (one
frontend shares them, so a separate use-case crate would add nothing yet); the look is the
design system `abar-gui-ui`; the Wayland connection is the platform crate `abar-wayland`.
The crate rules are [CRATES.md](../crates/README.md), checked by the template's
`scripts/check_crates.py`; the crates stay at the repository root and keep their names.
**Why**: the frontends only read input and draw, so behaviour is the same everywhere and
tested without a UI; the compiler enforces the boundaries. **Alternatives**: moving every
crate into `crates/` (path churn for CI and packaging), a use-case crate in every
repository (busywork for one frontend). **Cost**: the refactor in ARCHITECTURE.md §0.

### UI: design system, screens as state + view model + view

**Decision** (the user): the UI's look lives in its own design system crate (tokens, atoms,
molecules; plain values, no domain), and each screen is state, a pure view model and a pure
view; widgets are props and render (ARCHITECTURE.md §4.1). **Why**: what a screen says is
tested without a terminal, its layout from a view model built by hand; the look is set in
one place. **Alternatives**: a design-system module inside the frontend (nothing stops
domain types leaking in), draw functions reading state directly (every test through the
screen).

### The Wayland connection in a platform crate

**Decision** (the user): the Wayland connection, surfaces, buffers, outputs and input are
`abar-wayland`, a library of their own: neither in the headless `libabar` nor in the binary
(ARCHITECTURE.md §4.1). **Why**: the domain stays testable without a compositor, and the
protocol plumbing, the look and the screens change and are tested apart. **Alternatives**:
Wayland in the library (not headless), or in the binary (protocol, look and screens mixed).

### Fakes at ports, no mock library

**Decision**: what tests can't use for real (time, input, a terminal, a service) sits behind
a port with a hand-written fake (ARCHITECTURE.md §7.7). **Why**: mocks pin how code works
inside and break on every refactor; fakes are asserted on results.

### Questions through the QA selector, up front

**Decision** (the user): agents ask every open question before a job, in the question
selector, each option with its pros and cons, the recommended one first (AGENTS.md rule
9); a point enters the docs only once agreed there (rule 12). **Why**: the user decides
what matters once, with the trade-offs in view, instead of finding a guess in the code.

### Dependabot: one grouped pull request

**Decision** (the user): dependabot groups every Cargo update, majors included, into one
weekly pull request, and every GitHub Actions update into another. **Why**: one pull
request a week to review, and the lockfile moves as a whole. **Alternatives**: majors in
pull requests of their own (more pull requests). **Cost**: a major that breaks the build
holds the whole group until it's fixed in that pull request.

## 2026-12-06 The migration

### Workspace lints

**Decision**: the workspace warns on `missing_docs` and forbids `unsafe_code` (each crate
forbade it already). **Why**: one place for the lints every crate follows; the gates treat
warnings as errors.

### abar-gui-ui draws from plain values

**Decision**: the design system paints a bar from its own types: a `Palette` (the
colors), a `Look` (the font's size, padding, radius and gaps) and `Pill`s placed on the
bar, each segment with its label, markup or not, icon and what it shows (`Shows`); a
popup from its rows' text. It owns the icons (found in the XDG themes and decoded: `resvg`
is its library) and the colors' parsing, which abar's settings use directly. Until the
loop leaves libabar (steps 1.4 and 1.5), libabar depends on it, and its `render` module
turns the model into these values. **Why**: CRATES.md gives the design system no
workspace dependency, so it cannot name a segment or its commands; the frontend's view
model turns the bar into pills. **Alternatives**: the design system depends on libabar
(the look would follow the domain's types; the rules forbid it).

### A testing feature on the design system

**Decision**: `abar-gui-ui`'s `testing` feature exposes a PNG writer for tests; libabar
(and later abar) turn it on in `[dev-dependencies]` only. **Why**: tests that find icons in
a theme need real PNG files, and the encoder is vello_cpu, which only the design system may
use. **Alternatives**: committed PNG fixtures (one per size the tests need).

### abar-wayland hands out events and takes images

**Decision**: the platform crate's `Shell` connects, dispatches the protocol into plain
`Event`s (a bar configured, rescaled or gone; the pointer entering, leaving, moving, a
button, wheel notches; Esc; a popup configured or dismissed), waits on the connection and
the descriptors it is given, and takes requests: show an `Image` on a bar, open a popup
(tooltip or menu) under an anchor, show or close it, take a bar down. It acknowledges
configures itself, holds the serial a menu's grab needs, and keeps the protocol's debug
logs. Everything the bar decides (hover, press, tooltips, menus, what a click runs) is in
the frontend. **Why**: CRATES.md gives the platform no workspace dependency, so it cannot
name a segment; events and images keep it testable by the frontend's fakes in step 1.5.
**Alternatives**: callbacks into the frontend from the dispatch handlers (the frontend's
state would live inside the platform's dispatch loop).

### libabar keeps the modules' start-up and updates

**Decision**: libabar's `tasks::start` spawns the modules' scripts, the clock and the
quit-on-signal task (stopping the scripts when dropped); `modules::apply_update` and the
tray's `TrayLayout::apply` apply an update to the bar's layout, asking the frontend
through a closure whether an icon can be drawn. The layout, hit-testing, painting and the
tray's icon choice move to abar, which owns `abar-gui-ui`. `paint_bar` (layout and paint
with a font of its own) is kept for abar's tests only. **Why**: these are rules of the bar,
headless, which a second frontend would share; the icon lookup needs the design system,
which libabar may not use. **Cost**: libabar's public API loses `run_bar`, `layout`,
`hit_test`, `render` and `wayland` (a breaking change for the published crate, in the
CHANGELOG).

### The bar's screen answers events with requests

**Decision**: `screens/bar`'s `BarScreen` takes the compositor's events and returns
`Request`s (paint a bar or every bar, open or paint a tooltip or menu, close a popup, run
a command, act where the pointer is), which `ui/` carries out in order through its ports:
the shell, the modules' feed, commands, the time and the clock module. Popups the shell
opens come back to the screen (`tooltip_opened`, `menu_opened`), and so does each bar's
layout (`laid_out`). A bar going away is the loop's to check against the shell
(`bar_gone`). The font and the icons live in the view's `Painter`. **Why**: the state is
tested without a compositor, fonts or time (15 tests), and the loop with fakes at its
ports (11 tests), as ARCHITECTURE.md §7.8 asks; the order of requests keeps the
compositor seeing what it saw before (the live golden is identical). **Alternatives**:
the screen calling the ports itself (its tests would need every fake); the loop deciding
(no screen to test).

## 2026-12-21 Quick gate per commit, all gates before a push

**Decision**: every commit passes `scripts/gates.sh quick` (formatting, clippy and tests at
the default level); the full `scripts/gates.sh` runs once, before a push and before an
agent reports a job done (AGENTS.md rule 1, ARCHITECTURE.md §11). **Why**: the full run
builds clippy and the tests three times, too slow for small commits; the quick gate still
keeps each commit building and passing its tests, so commits can be cherry-picked and
bisected. **Alternatives**: the full gates on every commit (slow, and it pushes towards
bigger commits); only `cargo check` and fmt per commit (a commit with a failing test can
land). **Cost**: a failure at another feature level, in the docs or in `cargo deny` shows
up at the end of a job instead of at the commit that caused it.

## 2026-12-21 `cargo update` at the start of every job

**Decision**: every job starts with `cargo update`; a changed `Cargo.lock` passes the quick
gate and is committed on its own, `chore: bump deps`, before any other change (AGENTS.md
rule 7, WORKFLOW.md phase 0). **Why**: the work is built and tested against current
dependencies, and the bump can be cherry-picked or reverted apart from the work.
**Alternatives**: updating once before a push (the work was tested against stale
dependencies; a break shows up late); folding the lock into the first change (unrelated
churn in that commit). **Cost**: one more commit in most jobs.

## 2026-12-21 Manual upgrades weighed, never silent

**Decision**: after `cargo update`, agents check what it could not apply (new majors) and
new APIs of updated crates; each that would improve the project goes to the user in the QA
selector with its pros, cons and price, and is done only if picked (AGENTS.md rule 7,
WORKFLOW.md phase 0). **Why**: a major upgrade can remove code or speed things up, but it
can also break an interface or raise the MSRV; the user decides with the trade-off in
front of them. **Alternatives**: waiting for dependabot's weekly pull request (no
assessment of what the upgrade buys); upgrading majors without asking (surprise breakage).
**Cost**: one more question in jobs where an upgrade is worth it.

## 2026-12-21 Smallest commits, one changelog commit per job

**Decision**: each commit is the smallest change that stands on its own (builds, passes the
quick gate, carries its tests and the docs it makes true); CHANGELOG lines are written
together in one `docs: update changelog` commit before a push (AGENTS.md rule 2,
WORKFLOW.md § Commits). **Why**: small commits can be cherry-picked onto other branches and
reverted alone; a CHANGELOG line in each commit makes nearly every cherry-pick conflict on
`CHANGELOG.md`. **Alternatives**: the changelog line in each commit (complete commits, but
conflicting cherry-picks); tests, code and docs in separate commits (a fix could be picked
without its regression test, and a test-only commit fails on its own). **Cost**: a
cherry-picked change needs its changelog line picked or written by hand.

## 2026-12-21 The user picks the branch

**Decision**: agents always ask, in the QA selector, which branch a change goes into (a new
branch, the current one, or another), even when nothing else is open (AGENTS.md rule 9).
**Why**: where a change lands (a pull request, a release branch, straight onto the default
branch) is the user's decision, and a wrong guess means moving commits around.
**Alternatives**: always a new `feat/`/`fix/` branch (wrong when the user works on one
branch, or wants the change on an existing one). **Cost**: one question in every job.

## 2026-12-21 Skills in `.agents/skills`, linked for Claude Code

**Decision**: the skills live in `.agents/skills/`, which Codex and Antigravity read; the
symbolic link `.claude/skills` points there for Claude Code, which reads only
`.claude/skills/`. **Why**: one copy of each skill for every agent; the vendor-neutral path
is read by two of the three without help. **Alternatives**: a copy per agent (they drift
apart); `.claude/skills` as the real directory and `.agents/skills` as the link (the same,
with the link on the side of the agents that read the shared path). **Cost**: a Windows
clone without symbolic links enabled (`core.symlinks`) gets a text file instead of the
link, and Claude Code finds no skills there.

## 2026-12-21 One `AGENTS.md` for every coding agent

**Decision**: `AGENTS.md` holds the instructions for every agent, with a table of what
each one reads, where its skills are and which tool is its QA selector (Claude Code
`AskUserQuestion`, Codex `request_user_input`, Antigravity `ask_question`), and how to
ask without one. `CLAUDE.md` only imports it (`@AGENTS.md`), because Claude Code reads
`AGENTS.md` itself only when there is no `CLAUDE.md`. **Why**: Codex, Antigravity and most
other agents read `AGENTS.md`; one file means no two agents follow different rules
(AGENTS.md rule 12). Procedures stay in `docs/agents/` and the skills, so `AGENTS.md`
stays short, well under Codex's 32 KiB and Antigravity's 24 KB per-file limits.
**Alternatives**: a file per agent (`CLAUDE.md`, `GEMINI.md`, ...) with copied rules
(they drift apart); a symbolic link `CLAUDE.md` → `AGENTS.md` (no place for lines only
Claude Code needs, and Claude Code's editing tools refuse to write through it).

## 2026-12-21 Crates in `crates/`

**Decision**: the crates sit in `crates/`, each in the folder of its name, as in the
template; they were at the repository root. **Why**: the user asked for it: the root keeps
the workspace, docs and scripts apart from the crates, and the layout matches the
template's other projects. **Alternatives**: the crates at the root (the old layout).

## 2026-12-21 `libabar` is `abar-core`

**Decision**: the domain crate is `abar-core` (folder `crates/abar-core`, Rust path
`abar_core`), the template's name for it, instead of `libabar`. **Why**: the user chose
the template's names for this project. crates.io keeps `libabar` at its last version;
`abar-core` is a new name there. **Alternatives**: keep `libabar` (no rename for
dependents, but unlike the template).

## 2026-12-21 crates.io publishing off for now

**Decision**: `deploy.yml`'s crates.io job is commented out; a tag makes the GitHub
release only. **Why**: the user stopped crates.io publishing until they decide what
happens there to the renamed crates. **Alternatives**: keep publishing (it would publish
the new names before that decision).

## 2026-12-21 The crate rules in `crates/README.md`

**Decision**: the crate rules (the graph, what each crate may depend on, who owns what)
moved from `docs/CRATES.md` to `crates/README.md`, where the template keeps them.
**Why**: the user asked for a README at the `crates/` level, as in the way* projects; the
rules are what that README says, so one file holds them. **Alternatives**: keep
`docs/CRATES.md` and add a short `crates/README.md` pointing to it (two files to keep in
step).

## 2026-12-22 The Wayland connection on smithay-client-toolkit

**Decision** (the user, through the QA selector): `abar-wayland` is built on
`smithay-client-toolkit` 0.21 (default features off: no calloop, no xkbcommon) where it
has a module (registry, compositor, outputs, seat and pointer, layer shell, xdg popups,
shared memory, cursor shape), and dispatches the rest raw: `wp_fractional_scale_v1`,
`wp_viewporter` (sctk has neither) and `wl_keyboard` (sctk's needs xkbcommon; abar reads
only Esc). Globals are bound at sctk's highest versions: `wl_compositor` 6 (was 5),
`xdg_wm_base` 6 (was 3), `wl_seat` 10 (was 8); `zwlr_layer_shell_v1` 4 and `wl_output`
4 as before. `xdg_wm_base` is bound directly, not through sctk's `XdgShell`, whose bind
also needs a window handler.

What changes with it:
- **Buffers**: one shared-memory pool (memfd) for every surface, its slots reused once the
  compositor releases them, and a released buffer of the same size refilled instead of a
  new one. Before, each paint made a file in `/dev/shm`, a pool and a buffer.
- **Integer scale** follows the surface (`wl_surface.preferred_buffer_scale`, or the
  outputs it is on, as sctk tracks it), not its output's `wl_output.scale`.
- **Cursor**: on enter, the pointer is set to the default arrow through
  `wp_cursor_shape_v1` when the compositor has it; before, the bar set none and showed
  whatever cursor the pointer came with.
- **Startup**: the compositor, the layer shell and `wl_shm` are required at connect (an
  error names the missing one); before, a missing layer shell left abar running with no
  bar. Every global is bound before the first configure, so a configure can no longer
  wait for `wl_shm` (`Event::Configure` lost its `late` field).

**Why**: the user's choice: less protocol code to keep (sctk does the binding, the
configure acks and the pointer frames), at sctk's protocol versions. **Alternatives**:
keeping the raw `wayland-client` code. **Cost**: a dependency with its own release pace;
`abar-wayland` no longer depends on `tempfile` or `wayland-protocols-wlr`.

## 2026-12-22 Bars at any edge and in any layer

**Decision** (the user, through the QA selector): `[base]` gains `position` (`top`,
`bottom`, `left`, `right`; default `top`), `layer` (`background`, `bottom`, `top`,
`overlay`; default `top`) and `width` (a side bar's, in logical pixels). Defaults keep
the bar as it was. A left or right bar lays out vertically: the layout's left, center and
right regions become its top, middle and bottom, islands are stacked and span the bar,
and an island's segments are stacked and centred across it. `width` absent is the
widest island's need; a label wider than the bar is cut. Popups open away from the
bar's edge (beside a side bar, above a bottom one), slid along it and flipped by the
compositor when they would leave the output.

How (internal): `abar-wayland` has its own `Placement` (it depends on no workspace
crate); the frontend maps the model's `BarPlacement` to it at connect. A configure now
carries the height too, and the frontend takes the bar's length from the width or the
height by its edge. Popup anchors are the segment's rectangle; the shell stretches it
across the bar's thickness. **Why**: the user asked for layers and the four positions.
**Alternatives**: rotating the horizontal layout (unreadable text), or a side bar that
lays its segments out side by side (too wide). **Cost**: a second layout pass to keep.


## 2026-12-22 A side bar keeps its first width

**Decision** (the user, after seeing the side bars in a headless sway): a left or right
bar without `width` takes its widest island's width at its first layout and keeps it, and
a label wider than its island ends in "…" (markup labels, which a cut could split, are
clipped to their slot). Refines the entry above, where `width` absent followed the widest
island on every repaint and a wider label was drawn past its island. **Why**: following
the widest island resized the bar, and made the compositor re-tile every window, each
time the focused window's title changed (244 to 602 pixels for one long title). **How**
(internal): `BarScreen` keeps each bar's first vertical width and the frontend passes it
to `compute_bar`; a segment down a side is no wider than its island less its padding; the
painter cuts plain labels by a binary search on their characters. **Alternatives**:
growing only (a single long title widens the bar for good), or a default width (wrong for
every font size). **Cost**: a bar's width depends on what it shows when it first draws;
`width` fixes it.

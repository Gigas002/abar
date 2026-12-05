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
The crate rules are [CRATES.md](CRATES.md), checked by the template's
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

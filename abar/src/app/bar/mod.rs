//! The bar while it runs: the modules' updates laid out and painted on every output's bar,
//! hover and press shown, clicks and the wheel run commands, tooltips after a pause, and
//! submenus. The Wayland side is `abar-wayland`'s [`Shell`]; this decides what it shows.

use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use abar_gui_ui::IconCache;
use abar_wayland::{
    BarId, Button, Event, Image, PopupId, PopupKind, PopupSpec, Shell, Target, Waited,
};
use libabar::PointerAction;
use libabar::model::{BarSpec, SubmenuItemConfig};
use libabar::modules::{Mailbox, ModuleConfigs, ModuleUpdate, apply_update};
use libabar::tasks::{self, Tasks};
use tracing::{debug, warn};

use super::error::RunError;
use super::layout::{ComputedBar, compute_bar};
use super::paint::{FontContext, Frame, paint_computed, paint_submenu};

/// How long the pointer rests on a segment before its tooltip shows.
const TOOLTIP_DELAY: Duration = Duration::from_millis(500);

/// Blocks until every bar is closed, `SIGTERM`/`SIGINT`/`SIGHUP` arrives, or an
/// unrecoverable error occurs. Exec scripts are stopped on every one of these paths.
pub fn run_bar(spec: BarSpec, modules: ModuleConfigs) -> Result<(), RunError> {
    let runtime = libabar::spawn::ensure_runtime()?;

    let io_err = |source| RunError::Io {
        path: "wakeup socket".into(),
        source,
    };
    let (wakeup_rx, wakeup_tx) = UnixStream::pair().map_err(io_err)?;
    wakeup_rx.set_nonblocking(true).map_err(io_err)?;
    let mailbox = Arc::new(Mailbox::new(wakeup_tx).map_err(io_err)?);

    let shell = Shell::connect()?;

    let icon_mode = if spec.style.icon_prefer_theme {
        abar_gui_ui::IconLookupMode::PreferTheme
    } else {
        abar_gui_ui::IconLookupMode::Exact
    };
    let tasks = tasks::start(runtime, modules, &spec.layout, &mailbox);

    let mut app = App {
        running: true,
        spec,
        shell,
        bars: Vec::new(),
        pointer: PointerState::default(),
        submenu: None,
        tooltip: None,
        icon_cache: IconCache::with_mode(icon_mode),
        font: None,
        mailbox,
        tasks,
    };

    loop {
        for event in app.shell.dispatch()? {
            app.handle(event);
        }

        if app.mailbox.quit_requested() {
            debug!("termination signal received");
            app.running = false;
        }

        // Apply everything the background tasks posted, then repaint once.
        if let Err(e) = app.apply_pending() {
            warn!(error = %e, "module update repaint failed");
        }

        if !app.running {
            break;
        }

        // Wake up when a pending tooltip is due.
        let timeout = app
            .pointer
            .tooltip_due
            .map(|(due, ..)| due.saturating_duration_since(Instant::now()));
        match app.shell.wait(&[wakeup_rx.as_fd()], timeout)? {
            Waited::Pending | Waited::Interrupted => continue,
            Waited::Polled(_) => {}
        }

        // Drain the wakeup socket so it doesn't stay readable forever.
        let mut buf = [0u8; 256];
        while matches!((&wakeup_rx).read(&mut buf), Ok(n) if n > 0) {}

        app.show_due_tooltip();
    }

    Ok(())
}

/// The pixels of `frame`, for the shell.
fn image(frame: Frame) -> Image {
    Image {
        width: frame.width,
        height: frame.height,
        stride: frame.stride,
        data: frame.data,
    }
}

#[derive(Default)]
struct PointerState {
    /// The bar the pointer is currently over, if any.
    active_bar: Option<BarId>,
    x: f64,
    y: f64,
    /// `(island_index, segment_index)` of the segment currently under the pointer.
    hovered: Option<(usize, usize)>,
    /// `(island_index, segment_index)` of the segment being pressed.
    pressed: Option<(usize, usize)>,
    /// True when the pointer is over the open submenu surface.
    on_submenu: bool,
    submenu_x: f64,
    submenu_y: f64,
    /// When to show the tooltip of `(bar, (island, segment))`.
    tooltip_due: Option<(Instant, BarId, (usize, usize))>,
}

/// A shown tooltip: a popup under its segment that takes no input and goes away when
/// the pointer moves off the segment.
struct TooltipState {
    popup: PopupId,
    lines: Vec<SubmenuItemConfig>,
    line_height: f64,
    width: u32,
}

/// An open submenu: the compositor closes it when the user clicks anywhere else.
struct SubmenuState {
    popup: PopupId,
    items: Vec<SubmenuItemConfig>,
    hovered: Option<usize>,
    item_height: f64,
    width: u32,
}

/// A painted bar: its logical width and where its segments landed.
struct BarView {
    id: BarId,
    width: u32,
    computed: Option<ComputedBar>,
}

struct App {
    running: bool,
    spec: BarSpec,
    shell: Shell,
    /// The bars the compositor has sized.
    bars: Vec<BarView>,
    pointer: PointerState,
    submenu: Option<SubmenuState>,
    tooltip: Option<TooltipState>,
    icon_cache: IconCache,
    font: Option<FontContext>,
    /// Updates posted by background tasks (exec scripts, clock).
    mailbox: Arc<Mailbox>,
    /// The modules' tasks; dropping them stops the scripts.
    #[cfg_attr(
        not(any(feature = "clock", feature = "tray")),
        expect(dead_code, reason = "held so the scripts stop when the bar does")
    )]
    tasks: Tasks,
}

impl App {
    fn handle(&mut self, event: Event) {
        match event {
            Event::Configure { bar, width, late } => {
                if let Err(e) = self.resize_and_paint(bar, width) {
                    if late {
                        warn!(error = %e, "failed to apply pending layer configure");
                    } else {
                        warn!(error = %e, "configure handling failed");
                    }
                    self.running = false;
                }
            }
            Event::Rescaled { bar } => self.repaint_painted(bar, "repaint for a new scale failed"),
            Event::BarGone { bar, closed } => {
                let removed = self.remove_bar(bar);
                if closed {
                    // Only stop the whole app once every bar has been closed (e.g. the
                    // compositor shutting down), not just because one monitor went away.
                    if self.shell.bars().is_empty() {
                        self.running = false;
                    }
                } else if removed {
                    debug!(output_name = bar.0, "bar removed for disconnected output");
                }
            }
            Event::Enter { target, x, y } => {
                self.pointer.active_bar = match target {
                    Target::Bar(bar) => Some(bar),
                    _ => None,
                };
                self.pointer.on_submenu = self.is_submenu(target);
                if self.pointer.on_submenu {
                    self.pointer.submenu_x = x;
                    self.pointer.submenu_y = y;
                    self.update_submenu_hover();
                } else if self.pointer.active_bar.is_some() {
                    self.pointer.x = x;
                    self.pointer.y = y;
                    self.update_hover();
                }
            }
            Event::Leave { target } => {
                if let Target::Bar(bar) = target {
                    self.pointer.active_bar = None;
                    self.clear_interaction(bar);
                }
                if self.is_submenu(target) {
                    self.pointer.on_submenu = false;
                    if let Some(sm) = self.submenu.as_mut()
                        && sm.hovered.is_some()
                    {
                        sm.hovered = None;
                        if let Err(e) = self.repaint_submenu() {
                            warn!(error = %e, "submenu leave repaint failed");
                        }
                    }
                }
            }
            Event::Motion { x, y } => {
                if self.pointer.on_submenu {
                    self.pointer.submenu_x = x;
                    self.pointer.submenu_y = y;
                    self.update_submenu_hover();
                } else {
                    self.pointer.x = x;
                    self.pointer.y = y;
                    self.update_hover();
                }
            }
            Event::Button { button, pressed } => self.on_button(button, pressed),
            Event::Scroll { steps } => {
                let action = if steps < 0 {
                    PointerAction::ScrollUp
                } else {
                    PointerAction::ScrollDown
                };
                for _ in 0..steps.unsigned_abs() {
                    self.dispatch_pointer_action(action);
                }
            }
            // Esc closes any open submenu.
            Event::Escape => self.close_submenu(),
            Event::PopupConfigure { popup } => {
                let result = if self.is_tooltip(popup) {
                    self.repaint_tooltip()
                } else {
                    self.repaint_submenu()
                };
                if let Err(e) = result {
                    warn!(error = %e, "popup configure repaint failed");
                }
            }
            Event::PopupDone { popup } => {
                if self.is_tooltip(popup) {
                    self.hide_tooltip();
                } else {
                    debug!("submenu dismissed");
                    self.close_submenu();
                }
            }
        }
    }

    fn is_submenu(&self, target: Target) -> bool {
        matches!((target, &self.submenu), (Target::Popup(id), Some(sm)) if id == sm.popup)
    }

    fn is_tooltip(&self, popup: Option<PopupId>) -> bool {
        self.tooltip
            .as_ref()
            .is_some_and(|t| Some(t.popup) == popup)
    }

    fn on_button(&mut self, button: Button, pressed: bool) {
        if pressed {
            self.hide_tooltip();
            if self.pointer.on_submenu {
                // Click inside submenu: run the hovered item's action then close.
                if button == Button::Left {
                    let action = self
                        .submenu
                        .as_ref()
                        .and_then(|sm| sm.hovered.map(|idx| sm.items[idx].action.clone()));
                    self.close_submenu();
                    if let Some(cmd) = action {
                        libabar::spawn::spawn_shell_command(&cmd);
                    }
                }
            } else if self.submenu.is_some() {
                // Click outside the submenu (on bar or elsewhere): just close it.
                self.close_submenu();
            } else {
                // Normal bar button press.
                self.pointer.pressed = self.pointer.hovered;
                if let Some(bar) = self.pointer.active_bar {
                    self.repaint(bar, "press repaint failed");
                }
                let action = match button {
                    Button::Left => Some(PointerAction::LeftClick),
                    Button::Right => Some(PointerAction::RightClick),
                    Button::Middle => Some(PointerAction::MiddleClick),
                    Button::Other(_) => None,
                };
                if let Some(action) = action {
                    self.dispatch_pointer_action(action);
                }
            }
        } else if self.pointer.pressed.is_some() {
            self.pointer.pressed = None;
            if let Some(bar) = self.pointer.active_bar {
                self.repaint(bar, "release repaint failed");
            }
        }
    }

    fn view(&self, bar: BarId) -> Option<&BarView> {
        self.bars.iter().find(|b| b.id == bar)
    }

    fn computed(&self, bar: BarId) -> Option<&ComputedBar> {
        self.view(bar)?.computed.as_ref()
    }

    /// Repaint `bar` at its width, if the compositor sized it; `what` is logged on failure.
    fn repaint(&mut self, bar: BarId, what: &str) {
        let Some(width) = self.view(bar).map(|v| v.width) else {
            return;
        };
        if let Err(e) = self.resize_and_paint(bar, width) {
            warn!(error = %e, "{what}");
        }
    }

    /// Repaint `bar` if it was painted before; `what` is logged on failure.
    fn repaint_painted(&mut self, bar: BarId, what: &str) {
        if self.computed(bar).is_some() {
            self.repaint(bar, what);
        }
    }

    /// Take down `bar`; `false` when it was already gone.
    fn remove_bar(&mut self, bar: BarId) -> bool {
        if !self.shell.bars().contains(&bar) {
            return false;
        }
        self.hide_tooltip();
        self.shell.remove_bar(bar);
        self.bars.retain(|b| b.id != bar);
        if self.pointer.active_bar == Some(bar) {
            self.pointer.active_bar = None;
            self.pointer.hovered = None;
            self.pointer.pressed = None;
        }
        true
    }

    /// Recompute hovered segment from current pointer position and repaint if it changed.
    fn update_hover(&mut self) {
        let Some(bar) = self.pointer.active_bar else {
            return;
        };
        if self.view(bar).is_none() {
            return;
        }
        let (x, y) = (self.pointer.x, self.pointer.y);
        let new_hover = self
            .computed(bar)
            .and_then(|c| super::hit_test::segment_coords_at(c, x, y));
        if new_hover != self.pointer.hovered {
            self.pointer.hovered = new_hover;
            self.hide_tooltip();
            self.pointer.tooltip_due = new_hover
                .filter(|_| self.submenu.is_none())
                .map(|key| (Instant::now() + TOOLTIP_DELAY, bar, key));
            self.repaint(bar, "hover repaint failed");
        }
    }

    /// Clear hover and pressed state on pointer leave, repaint if needed.
    fn clear_interaction(&mut self, bar: BarId) {
        self.hide_tooltip();
        let had = self.pointer.hovered.is_some() || self.pointer.pressed.is_some();
        self.pointer.hovered = None;
        self.pointer.pressed = None;
        if had {
            self.repaint(bar, "leave repaint failed");
        }
    }

    /// Measure `lines` as popup rows: (width, height, row height), logical.
    fn measure_rows(&self, lines: &[SubmenuItemConfig]) -> Option<(u32, u32, f64)> {
        let font = self.font.as_ref()?;
        let rows: Vec<String> = lines.iter().map(|l| l.content.clone()).collect();
        Some(abar_gui_ui::measure_rows(
            &rows,
            &super::paint::look(&self.spec.style),
            font,
        ))
    }

    /// Cancel a pending tooltip and close a shown one.
    fn hide_tooltip(&mut self) {
        self.pointer.tooltip_due = None;
        if let Some(tip) = self.tooltip.take() {
            self.shell.close_popup(tip.popup);
        }
    }

    /// Show the pending tooltip once its delay has passed.
    fn show_due_tooltip(&mut self) {
        let Some((due, bar, (island_idx, seg_idx))) = self.pointer.tooltip_due else {
            return;
        };
        if Instant::now() < due {
            return;
        }
        self.pointer.tooltip_due = None;
        if self.submenu.is_some() || self.pointer.active_bar != Some(bar) {
            return;
        }
        let Some((text, seg_x, seg_right)) = self
            .computed(bar)
            .and_then(|c| c.islands.get(island_idx)?.segments.get(seg_idx))
            .and_then(|seg| Some((seg.tooltip.clone()?, seg.x, seg.x + seg.width)))
        else {
            return;
        };
        let lines: Vec<SubmenuItemConfig> = text
            .lines()
            .map(|l| SubmenuItemConfig {
                content: l.to_owned(),
                action: String::new(),
            })
            .collect();
        if lines.is_empty() {
            return;
        }
        let Some((width, height, line_height)) = self.measure_rows(&lines) else {
            return;
        };
        let spec = PopupSpec {
            kind: PopupKind::Tooltip,
            anchor_x: seg_x,
            anchor_right: seg_right,
            width,
            height,
        };
        let Some(popup) = self.shell.open_popup(bar, spec) else {
            return;
        };
        debug!(lines = lines.len(), "tooltip shown");
        self.tooltip = Some(TooltipState {
            popup,
            lines,
            line_height,
            width,
        });
    }

    fn repaint_tooltip(&mut self) -> Result<(), RunError> {
        let (Some(tip), Some(font)) = (self.tooltip.as_ref(), self.font.as_ref()) else {
            return Ok(());
        };
        let scale = self.shell.popup_scale(tip.popup);
        let frame = paint_submenu(
            &tip.lines,
            &self.spec.style,
            &self.spec.colors,
            None,
            tip.line_height,
            font,
            scale,
        )?;
        let logical_height = ((tip.line_height * tip.lines.len() as f64).ceil() as u32).max(1);
        self.shell
            .show_popup(tip.popup, tip.width, logical_height, &image(frame))?;
        Ok(())
    }

    fn open_submenu(
        &mut self,
        items: Vec<SubmenuItemConfig>,
        seg_x: f64,
        seg_right: f64,
        bar: BarId,
    ) {
        self.close_submenu();
        self.hide_tooltip();

        let Some((width, height, item_height)) = self.measure_rows(&items) else {
            return;
        };
        let spec = PopupSpec {
            kind: PopupKind::Menu,
            anchor_x: seg_x,
            anchor_right: seg_right,
            width,
            height,
        };
        let Some(popup) = self.shell.open_popup(bar, spec) else {
            return;
        };
        self.submenu = Some(SubmenuState {
            popup,
            items,
            hovered: None,
            item_height,
            width,
        });
    }

    fn close_submenu(&mut self) {
        if let Some(sm) = self.submenu.take() {
            self.shell.close_popup(sm.popup);
        }
        self.pointer.on_submenu = false;
    }

    fn repaint_submenu(&mut self) -> Result<(), RunError> {
        let (Some(sm), Some(font)) = (self.submenu.as_ref(), self.font.as_ref()) else {
            return Ok(());
        };
        let scale = self.shell.popup_scale(sm.popup);
        let frame = paint_submenu(
            &sm.items,
            &self.spec.style,
            &self.spec.colors,
            sm.hovered,
            sm.item_height,
            font,
            scale,
        )?;
        let logical_height = ((sm.item_height * sm.items.len() as f64).ceil() as u32).max(1);
        self.shell
            .show_popup(sm.popup, sm.width, logical_height, &image(frame))?;
        Ok(())
    }

    fn update_submenu_hover(&mut self) {
        let x = self.pointer.submenu_x;
        let y = self.pointer.submenu_y;
        let Some(sm) = self.submenu.as_mut() else {
            return;
        };
        let idx = (y / sm.item_height) as usize;
        let new_hovered =
            (x >= 0.0 && x <= sm.width as f64 && y >= 0.0 && idx < sm.items.len()).then_some(idx);
        if sm.hovered != new_hovered {
            sm.hovered = new_hovered;
            if let Err(e) = self.repaint_submenu() {
                warn!(error = %e, "submenu hover repaint failed");
            }
        }
    }

    fn dispatch_pointer_action(&mut self, action: PointerAction) {
        let Some(bar) = self.pointer.active_bar else {
            return;
        };
        if self.computed(bar).is_none() {
            return;
        }
        let (x, y) = (self.pointer.x, self.pointer.y);

        // On the clock, scrolling cycles timezones and a right click cycles
        // formats (when more than one is configured).
        #[cfg(feature = "clock")]
        if let Some(clock) = self.tasks.clock.clone() {
            let clock_hit = self
                .computed(bar)
                .and_then(|c| super::hit_test::hit_test(c, x, y))
                .is_some_and(|s| s.module_id == "clock");
            let cycled = clock_hit
                && match action {
                    PointerAction::ScrollUp => clock.cycle_timezone(false),
                    PointerAction::ScrollDown => clock.cycle_timezone(true),
                    PointerAction::RightClick => clock.cycle_format(),
                    _ => false,
                };
            if cycled {
                self.set_module(ModuleUpdate::text("clock", clock.label()));
                if let Err(e) = self.repaint_all_bars() {
                    warn!(error = %e, "clock update repaint failed");
                }
                return;
            }
        }

        // Left click on a segment with a submenu opens/closes it instead of running on_left_click.
        if matches!(action, PointerAction::LeftClick) {
            let submenu_info = self.computed(bar).and_then(|computed| {
                let (island_idx, seg_idx) = super::hit_test::segment_coords_at(computed, x, y)?;
                let seg = &computed.islands[island_idx].segments[seg_idx];
                (!seg.submenu.is_empty()).then(|| (seg.submenu.clone(), seg.x, seg.x + seg.width))
            });
            if let Some((items, seg_x, seg_right)) = submenu_info {
                if self.submenu.is_some() {
                    self.close_submenu();
                } else {
                    self.open_submenu(items, seg_x, seg_right, bar);
                }
                return;
            }
        }

        if let Some(computed) = self.computed(bar) {
            super::input::dispatch_pointer_action(computed, x, y, action);
        }
    }

    /// Apply everything waiting in the mailbox and repaint once if anything changed.
    fn apply_pending(&mut self) -> Result<(), RunError> {
        let pending = self.mailbox.take();
        let mut changed = false;
        for update in pending.modules {
            changed |= self.set_module(update);
        }
        #[cfg(feature = "tray")]
        if let Some(items) = pending.tray {
            changed |= self.set_tray(items);
        }
        if changed {
            self.repaint_all_bars()?;
        }
        Ok(())
    }

    /// Store a module's new label; `false` when nothing visible changed.
    fn set_module(&mut self, update: ModuleUpdate) -> bool {
        let size = self.spec.style.font_size.round() as u32;
        let icons = &mut self.icon_cache;
        apply_update(&mut self.spec.layout, update, |name| {
            icons.get(name, size).is_some()
        })
    }

    /// Replace the tray's segments with one per visible item; `false` when nothing
    /// visible changed or the bar has no tray.
    #[cfg(feature = "tray")]
    fn set_tray(&mut self, items: Vec<libabar::modules::tray::ipc::MinimalTrayItem>) -> bool {
        let Some(tray) = self.tasks.tray.as_mut() else {
            return false;
        };
        let size = self.spec.style.font_size.round() as u32;
        let theme = tray.app_icon_theme();
        let icons = &mut self.icon_cache;
        tray.apply(&mut self.spec.layout, items, |item| {
            super::tray_icon::choose_icon(item, size, theme, icons)
        })
    }

    /// Repaint every bar that has already been painted at least once, preserving each
    /// bar's own width. Called after the shared `spec` changes (module label/tray
    /// updates) so every connected output picks up the change.
    fn repaint_all_bars(&mut self) -> Result<(), RunError> {
        for bar in self.shell.bars() {
            let Some(width) = self
                .view(bar)
                .filter(|v| v.computed.is_some())
                .map(|v| v.width)
            else {
                continue;
            };
            self.resize_and_paint(bar, width)?;
        }
        Ok(())
    }

    fn resize_and_paint(&mut self, bar: BarId, width: u32) -> Result<(), RunError> {
        if !self.shell.bars().contains(&bar) {
            return Ok(());
        }
        match self.bars.iter_mut().find(|b| b.id == bar) {
            Some(view) => view.width = width,
            None => self.bars.push(BarView {
                id: bar,
                width,
                computed: None,
            }),
        }

        // Initialise the font context once; avoids fontconfig rescanning on every repaint.
        if self.font.is_none() {
            self.font = Some(FontContext::new(
                &self.spec.style.font_name,
                self.spec.style.font_size,
            )?);
        }
        let Some(font) = self.font.as_ref() else {
            return Ok(());
        };

        let computed = compute_bar(&self.spec, width, &|text, is_markup| {
            if is_markup {
                font.measure_markup(text)
            } else {
                font.measure(text)
            }
        });
        // Only the bar currently under the pointer should show hover/press state.
        let is_active = self.pointer.active_bar == Some(bar);
        let hovered = self.pointer.hovered.filter(|_| is_active);
        let pressed = self.pointer.pressed.filter(|_| is_active);
        let scale = self.shell.scale(bar);
        let frame = paint_computed(
            &self.spec,
            &computed,
            font,
            &mut self.icon_cache,
            hovered,
            pressed,
            scale,
        )?;
        let logical_height = computed.height.max(1);
        if let Some(view) = self.bars.iter_mut().find(|b| b.id == bar) {
            view.computed = Some(computed);
        }
        let (buffer_width, buffer_height) = (frame.width, frame.height);
        self.shell
            .show_bar(bar, width, logical_height, &image(frame))?;
        debug!(
            output_name = bar.0,
            width,
            height = logical_height,
            scale,
            buffer_width,
            buffer_height,
            "bar painted"
        );
        Ok(())
    }
}

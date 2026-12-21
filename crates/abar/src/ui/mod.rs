//! The loop over its ports: it hands the compositor's events to the bar's screen and
//! carries out what the screen asks (paint, open and close popups, run commands), takes
//! in what the modules posted, and shows a tooltip when it is due. Each port has a real
//! implementation in `app` and a fake in `testing`.

use std::time::{Duration, Instant};

use abar_core::modules::Pending;
use abar_wayland::{BarId, Event, Image, PopupId, PopupKind, PopupSpec};
use tracing::{debug, warn};

use crate::error::RunError;
use crate::screens::bar::view::{Frame, Painter};
use crate::screens::bar::{BarScreen, ClockControl, Menu, Request, Tooltip};

#[cfg(test)]
mod tests;

/// The compositor: bars on the outputs, popups under them, and what the user does.
pub trait Shell {
    /// Sends what is queued and hands out what happened since the last call.
    ///
    /// # Errors
    ///
    /// When the connection fails; the loop ends with it.
    fn dispatch(&mut self) -> Result<Vec<Event>, RunError>;
    /// Waits until the compositor or the modules have something, or `timeout` passes.
    ///
    /// # Errors
    ///
    /// When the connection fails; the loop ends with it.
    fn wait(&mut self, timeout: Option<Duration>) -> Result<(), RunError>;
    /// The bars, in the order they were made.
    fn bars(&self) -> Vec<BarId>;
    /// The scale `bar` is drawn at.
    fn scale(&self, bar: BarId) -> f64;
    /// The scale `popup` is drawn at.
    fn popup_scale(&self, popup: PopupId) -> f64;
    /// Shows `image` on `bar`, `width` × `height` logical.
    ///
    /// # Errors
    ///
    /// When the image cannot be handed over.
    fn show_bar(
        &mut self,
        bar: BarId,
        width: u32,
        height: u32,
        image: &Image,
    ) -> Result<(), RunError>;
    /// Takes `bar` down.
    fn remove_bar(&mut self, bar: BarId);
    /// Opens a popup under `bar`; `None` when it cannot.
    fn open_popup(&mut self, bar: BarId, spec: PopupSpec) -> Option<PopupId>;
    /// Shows `image` on `popup`, `width` × `height` logical.
    ///
    /// # Errors
    ///
    /// When the image cannot be handed over.
    fn show_popup(
        &mut self,
        popup: PopupId,
        width: u32,
        height: u32,
        image: &Image,
    ) -> Result<(), RunError>;
    /// Closes `popup`.
    fn close_popup(&mut self, popup: PopupId);
}

/// What the modules posted.
pub trait Feed {
    /// The updates since the last call.
    fn take(&mut self) -> Pending;
    /// Whether abar was asked to stop (a signal).
    fn quit_requested(&self) -> bool;
}

/// Shell commands.
pub trait Commands {
    /// Runs `command` without waiting for it.
    fn run(&mut self, command: &str);
}

/// The time, for the tooltip's delay.
pub trait Timer {
    /// Now.
    fn now(&self) -> Instant;
}

/// The loop's ports.
pub struct Ports<'a> {
    /// The compositor.
    pub shell: &'a mut dyn Shell,
    /// What the modules posted.
    pub feed: &'a mut dyn Feed,
    /// Shell commands.
    pub commands: &'a mut dyn Commands,
    /// The time.
    pub timer: &'a dyn Timer,
    /// The clock module.
    pub clock: &'a mut dyn ClockControl,
}

/// Runs the bar until every bar is closed or the feed says to stop (`Ok`), or the shell
/// fails.
///
/// # Errors
///
/// The shell's.
pub fn run(
    screen: &mut BarScreen,
    painter: &mut Painter,
    ports: Ports<'_>,
) -> Result<(), RunError> {
    let mut lp = Loop {
        screen,
        painter,
        ports,
        running: true,
    };
    loop {
        for event in lp.ports.shell.dispatch()? {
            lp.event(event);
        }

        if lp.ports.feed.quit_requested() {
            debug!("termination signal received");
            lp.running = false;
        }

        // Apply everything the modules posted, then repaint once.
        lp.take_feed();

        if !lp.running {
            return Ok(());
        }

        let timeout = lp.screen.tooltip_timeout(lp.ports.timer.now());
        lp.ports.shell.wait(timeout)?;

        let due = lp.screen.due_tooltip(lp.ports.timer.now());
        lp.carry_out(due);
    }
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

struct Loop<'s, 'p> {
    screen: &'s mut BarScreen,
    painter: &'s mut Painter,
    ports: Ports<'p>,
    running: bool,
}

impl Loop<'_, '_> {
    fn event(&mut self, event: Event) {
        match event {
            Event::Configure { bar, .. } if !self.ports.shell.bars().contains(&bar) => {}
            Event::BarGone { bar, closed } => {
                if self.ports.shell.bars().contains(&bar) {
                    let requests = self.screen.bar_gone(bar);
                    self.carry_out(requests);
                    self.ports.shell.remove_bar(bar);
                    if !closed {
                        debug!(output_name = bar.0, "bar removed for disconnected output");
                    }
                }
                // Only stop once every bar has been closed (e.g. the compositor shutting
                // down), not just because one monitor went away.
                if closed && self.ports.shell.bars().is_empty() {
                    self.running = false;
                }
            }
            event => {
                let now = self.ports.timer.now();
                let requests = self.screen.handle(event, now);
                self.carry_out(requests);
            }
        }
    }

    fn take_feed(&mut self) {
        let pending = self.ports.feed.take();
        if self.screen.apply(pending, self.painter.icons()) {
            self.paint_all("module update repaint failed");
        }
    }

    fn carry_out(&mut self, requests: Vec<Request>) {
        for request in requests {
            self.request(request);
        }
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Paint {
                bar,
                failure,
                fatal,
            } => {
                if let Err(e) = self.paint(bar) {
                    warn!(error = %e, "{failure}");
                    if fatal {
                        self.running = false;
                    }
                }
            }
            Request::PaintAll { failure } => self.paint_all(failure),
            Request::Pointer(action) => {
                let requests = self.screen.pointer_action(action, self.ports.clock);
                self.carry_out(requests);
            }
            Request::OpenTooltip {
                bar,
                lines,
                anchor_x,
                anchor_right,
            } => {
                let style = &self.screen.spec().style;
                let Some((width, height, line_height)) = self.painter.measure_rows(&lines, style)
                else {
                    return;
                };
                let spec = PopupSpec {
                    kind: PopupKind::Tooltip,
                    anchor_x,
                    anchor_right,
                    width,
                    height,
                };
                let Some(popup) = self.ports.shell.open_popup(bar, spec) else {
                    return;
                };
                debug!(lines = lines.len(), "tooltip shown");
                self.screen.tooltip_opened(Tooltip {
                    popup,
                    lines,
                    line_height,
                    width,
                });
            }
            Request::OpenMenu {
                bar,
                items,
                anchor_x,
                anchor_right,
            } => {
                let rows: Vec<String> = items.iter().map(|i| i.content.clone()).collect();
                let style = &self.screen.spec().style;
                let Some((width, height, item_height)) = self.painter.measure_rows(&rows, style)
                else {
                    return;
                };
                let spec = PopupSpec {
                    kind: PopupKind::Menu,
                    anchor_x,
                    anchor_right,
                    width,
                    height,
                };
                let Some(popup) = self.ports.shell.open_popup(bar, spec) else {
                    return;
                };
                self.screen.menu_opened(Menu {
                    popup,
                    items,
                    hovered: None,
                    item_height,
                    width,
                });
            }
            Request::PaintTooltip { failure } => {
                if let Err(e) = self.paint_tooltip() {
                    warn!(error = %e, "{failure}");
                }
            }
            Request::PaintMenu { failure } => {
                if let Err(e) = self.paint_menu() {
                    warn!(error = %e, "{failure}");
                }
            }
            Request::ClosePopup(popup) => self.ports.shell.close_popup(popup),
            Request::Run(command) => self.ports.commands.run(&command),
        }
    }

    /// Repaints every painted bar, stopping at the first failure.
    fn paint_all(&mut self, failure: &str) {
        for bar in self.ports.shell.bars() {
            if !self.screen.painted(bar) {
                continue;
            }
            if let Err(e) = self.paint(bar) {
                warn!(error = %e, "{failure}");
                return;
            }
        }
    }

    /// Lays out and paints `bar` at its width, if the compositor sized it.
    fn paint(&mut self, bar: BarId) -> Result<(), RunError> {
        if !self.ports.shell.bars().contains(&bar) {
            return Ok(());
        }
        let Some(width) = self.screen.width(bar) else {
            return Ok(());
        };
        let spec = self.screen.spec();
        let computed = self.painter.layout(spec, width)?;
        let highlight = self.screen.highlight(bar);
        let scale = self.ports.shell.scale(bar);
        let frame =
            self.painter
                .paint_bar(spec, &computed, highlight.hovered, highlight.pressed, scale)?;
        let height = computed.height.max(1);
        self.screen.laid_out(bar, computed);
        let (buffer_width, buffer_height) = (frame.width, frame.height);
        self.ports
            .shell
            .show_bar(bar, width, height, &image(frame))?;
        debug!(
            output_name = bar.0,
            width, height, scale, buffer_width, buffer_height, "bar painted"
        );
        Ok(())
    }

    fn paint_tooltip(&mut self) -> Result<(), RunError> {
        let Some(tip) = self.screen.tooltip() else {
            return Ok(());
        };
        let spec = self.screen.spec();
        let scale = self.ports.shell.popup_scale(tip.popup);
        let Some(frame) = self.painter.paint_rows(
            &tip.lines,
            &spec.style,
            &spec.colors,
            None,
            tip.line_height,
            scale,
        )?
        else {
            return Ok(());
        };
        let height = ((tip.line_height * tip.lines.len() as f64).ceil() as u32).max(1);
        self.ports
            .shell
            .show_popup(tip.popup, tip.width, height, &image(frame))
    }

    fn paint_menu(&mut self) -> Result<(), RunError> {
        let Some(menu) = self.screen.menu() else {
            return Ok(());
        };
        let spec = self.screen.spec();
        let rows: Vec<String> = menu.items.iter().map(|i| i.content.clone()).collect();
        let scale = self.ports.shell.popup_scale(menu.popup);
        let Some(frame) = self.painter.paint_rows(
            &rows,
            &spec.style,
            &spec.colors,
            menu.hovered,
            menu.item_height,
            scale,
        )?
        else {
            return Ok(());
        };
        let height = ((menu.item_height * menu.items.len() as f64).ceil() as u32).max(1);
        self.ports
            .shell
            .show_popup(menu.popup, menu.width, height, &image(frame))
    }
}

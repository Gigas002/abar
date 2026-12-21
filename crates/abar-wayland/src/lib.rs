//! abar's Wayland connection, on smithay-client-toolkit: a layer-shell bar on every output
//! (anchored at the top, reserving its height), drawn at the surface's scale (fractional
//! through `wp_fractional_scale_v1` and `wp_viewporter`, or integer), and popups under a bar: a
//! tooltip, or a menu that grabs the pointer and takes the keyboard. Pointer, wheel and
//! Esc come out as plain [`Event`]s. It knows nothing of modules, segments or the look:
//! the frontend paints [`Image`]s and decides what each event does.

use std::os::fd::BorrowedFd;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, poll};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::KeyboardInteractivity;
use smithay_client_toolkit::shell::xdg::XdgPositioner;
use smithay_client_toolkit::shell::xdg::popup::Popup as XdgPopup;
use tracing::warn;
use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, EventQueue};
use wayland_protocols::xdg::shell::client::xdg_positioner::{
    Anchor as PopupAnchor, ConstraintAdjustment, Gravity,
};

pub mod error;
pub mod scroll;
mod state;

#[cfg(test)]
mod tests;

pub use error::ShellError;

use state::{Popup, State, present, set_buffer_size};

/// A bar: the output (its registry name) it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BarId(pub u32);

/// An open popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PopupId(pub u32);

/// What a popup is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupKind {
    /// Centred under its anchor; no grab, so it takes no input.
    Tooltip,
    /// Under its anchor, left edges aligned; grabs the pointer (the compositor closes it
    /// on a click elsewhere) and takes the keyboard while open (for Esc).
    Menu,
}

/// A pointer button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// The left button.
    Left,
    /// The right button.
    Right,
    /// The middle button.
    Middle,
    /// Another button, by its evdev code.
    Other(u32),
}

/// A surface the pointer entered or left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A bar.
    Bar(BarId),
    /// A popup.
    Popup(PopupId),
    /// Something abar no longer knows.
    Other,
}

/// What happened since the last [`Shell::dispatch`].
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The compositor sized bar `bar` (acknowledged): paint it `width` wide.
    Configure {
        /// The bar.
        bar: BarId,
        /// Its logical width.
        width: u32,
    },
    /// The scale of `bar`'s output changed (it may not have a bar, or not be painted).
    Rescaled {
        /// The bar (its output).
        bar: BarId,
    },
    /// `bar`'s output went away (`closed: false`) or the compositor closed it (`true`);
    /// [`Shell::remove_bar`] takes it down.
    BarGone {
        /// The bar.
        bar: BarId,
        /// Whether the compositor closed the surface.
        closed: bool,
    },
    /// The pointer entered `target` at (`x`, `y`), surface-local.
    Enter {
        /// What it entered.
        target: Target,
        /// Surface-local x.
        x: f64,
        /// Surface-local y.
        y: f64,
    },
    /// The pointer left `target`.
    Leave {
        /// What it left.
        target: Target,
    },
    /// The pointer moved to (`x`, `y`) on the surface it is on.
    Motion {
        /// Surface-local x.
        x: f64,
        /// Surface-local y.
        y: f64,
    },
    /// A button was pressed or released.
    Button {
        /// Which.
        button: Button,
        /// Pressed, or released.
        pressed: bool,
    },
    /// The wheel or touchpad moved `steps` notches over a pointer frame; negative is up.
    Scroll {
        /// Notches, at most 10 either way.
        steps: i32,
    },
    /// Esc was pressed (only an open menu has the keyboard).
    Escape,
    /// A popup was configured (acknowledged): paint it. `None` for one already closed.
    PopupConfigure {
        /// The popup.
        popup: Option<PopupId>,
    },
    /// The compositor dismissed a popup (a click outside a menu, a refused grab).
    PopupDone {
        /// The popup; `None` for one already closed.
        popup: Option<PopupId>,
    },
}

/// Pixels to show: BGRA (`wl_shm` ARGB8888), row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width, in buffer pixels.
    pub width: u32,
    /// Height, in buffer pixels.
    pub height: u32,
    /// Bytes per row.
    pub stride: i32,
    /// The pixels.
    pub data: Vec<u8>,
}

/// Where a popup goes and how big it is, in the bar's logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopupSpec {
    /// Tooltip or menu.
    pub kind: PopupKind,
    /// The left edge of what it hangs under.
    pub anchor_x: f64,
    /// The right edge of what it hangs under.
    pub anchor_right: f64,
    /// Its width.
    pub width: u32,
    /// Its height.
    pub height: u32,
}

/// How [`Shell::wait`] returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Waited {
    /// Events were already queued; nothing was polled.
    Pending,
    /// A signal interrupted the poll.
    Interrupted,
    /// The poll returned (an event, a descriptor, or the timeout); for each descriptor
    /// passed, whether it is readable.
    Polled(Vec<bool>),
}

/// The connection, its bars and popups.
pub struct Shell {
    queue: EventQueue<State>,
    state: State,
    _conn: Connection,
}

impl Shell {
    /// Connects to the compositor of `WAYLAND_DISPLAY` and binds its globals (the
    /// compositor, the layer shell and `wl_shm` are required); bars appear as outputs are
    /// announced.
    pub fn connect() -> Result<Self, ShellError> {
        let conn = Connection::connect_to_env()?;
        let (globals, queue) = registry_queue_init::<State>(&conn)
            .map_err(|e| ShellError::Protocol(format!("registry: {e}")))?;
        let state = State::bind(&globals, &queue.handle())?;
        Ok(Self {
            queue,
            state,
            _conn: conn,
        })
    }

    /// Sends what is queued, handles what arrived, and hands out the events.
    pub fn dispatch(&mut self) -> Result<Vec<Event>, ShellError> {
        self.queue
            .flush()
            .map_err(|e| ShellError::Protocol(format!("flush failed: {e}")))?;
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| ShellError::Protocol(format!("dispatch failed: {e}")))?;
        Ok(std::mem::take(&mut self.state.events))
    }

    /// Sends what is queued, then waits until the compositor or one of `others` has
    /// something, or `timeout` passes (`None`: no limit), and reads what came.
    pub fn wait(
        &mut self,
        others: &[BorrowedFd<'_>],
        timeout: Option<Duration>,
    ) -> Result<Waited, ShellError> {
        // Flush any surface commits queued since the last dispatch before blocking in
        // poll; without this the compositor would not see the updated buffer until the
        // next Wayland event (e.g. pointer motion) triggered another flush.
        self.queue
            .flush()
            .map_err(|e| ShellError::Protocol(format!("flush failed: {e}")))?;

        // Acquire the Wayland read lock; if events are already pending, return at once.
        let Some(read_guard) = self.queue.prepare_read() else {
            return Ok(Waited::Pending);
        };

        let mut pollfds = vec![PollFd::from_borrowed_fd(
            read_guard.connection_fd(),
            PollFlags::IN,
        )];
        pollfds.extend(
            others
                .iter()
                .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN)),
        );
        let timeout = timeout.map(|left| rustix::event::Timespec {
            tv_sec: left.as_secs() as _,
            tv_nsec: left.subsec_nanos() as _,
        });
        match poll(&mut pollfds, timeout.as_ref()) {
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => return Ok(Waited::Interrupted),
            Err(e) => return Err(ShellError::Protocol(format!("poll: {e}"))),
        }
        let wayland_ready = pollfds[0].revents().contains(PollFlags::IN);
        let readable = pollfds[1..]
            .iter()
            .map(|fd| fd.revents().contains(PollFlags::IN))
            .collect();
        drop(pollfds);

        if wayland_ready {
            match read_guard.read() {
                Ok(_) => {}
                // Readable without a complete message yet; read again later.
                Err(wayland_client::backend::WaylandError::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => {
                    return Err(ShellError::Protocol(format!("read events failed: {e}")));
                }
            }
        }
        Ok(Waited::Polled(readable))
    }

    /// The bars, in the order they were made.
    pub fn bars(&self) -> Vec<BarId> {
        self.state
            .bars
            .iter()
            .map(|b| BarId(b.output_name))
            .collect()
    }

    /// The scale `bar` is drawn at: the compositor's preferred fractional scale when it
    /// sends one, otherwise its output's integer scale; 1 for a bar that is gone.
    pub fn scale(&self, bar: BarId) -> f64 {
        self.state.bar_scale(bar)
    }

    /// The scale `popup` is drawn at: its bar's, or 1 when the bar is gone.
    pub fn popup_scale(&self, popup: PopupId) -> f64 {
        match self.state.popups.iter().find(|p| p.id == popup) {
            Some(p) if self.state.bar(p.bar).is_some() => self.state.bar_scale(p.bar),
            _ => 1.0,
        }
    }

    /// Shows `image` (drawn at [`scale`](Self::scale)) on `bar`, `width` × `height`
    /// logical, reserving `height` at the top of the output.
    pub fn show_bar(
        &mut self,
        bar: BarId,
        width: u32,
        height: u32,
        image: &Image,
    ) -> Result<(), ShellError> {
        let scale = self.state.bar_scale(bar);
        let state = &mut self.state;
        let Some(b) = state.bars.iter_mut().find(|b| b.output_name == bar.0) else {
            return Ok(());
        };
        b.shown_height = Some(height);
        b.layer.set_exclusive_zone(height as i32);
        b.layer.set_size(0, height);
        let viewport = b.fractional.as_ref().map(|(_, v)| v);
        set_buffer_size(b.layer.wl_surface(), viewport, scale, width, height);
        present(&mut state.pool, &mut b.buffer, b.layer.wl_surface(), image)
    }

    /// Takes `bar` down (after its output went away or it was closed).
    pub fn remove_bar(&mut self, bar: BarId) {
        if let Some(idx) = self.state.bars.iter().position(|b| b.output_name == bar.0) {
            self.state.bars.remove(idx).destroy();
        }
    }

    /// Opens a popup under `bar` as `spec` says; it is painted once configured
    /// ([`Event::PopupConfigure`]). `None` when the compositor lacks what it needs
    /// (`xdg_wm_base`, and a seat for a menu) or the bar is gone.
    pub fn open_popup(&mut self, bar: BarId, spec: PopupSpec) -> Option<PopupId> {
        let qh = self.queue.handle();
        let state = &mut self.state;
        let Some(xdg_shell) = state.xdg_shell.as_ref() else {
            if spec.kind == PopupKind::Menu {
                warn!("compositor lacks xdg_wm_base or a seat; cannot open submenu");
            }
            return None;
        };
        if spec.kind == PopupKind::Menu && state.seat.is_none() {
            warn!("compositor lacks xdg_wm_base or a seat; cannot open submenu");
            return None;
        }
        let b = state.bar(bar)?;
        let bar_height = b.shown_height.unwrap_or(1);
        let surface = state.compositor.create_surface(&qh);
        // Drawn at its bar's scale; a viewport maps fractional scales back.
        let viewport = b
            .fractional
            .as_ref()
            .and(state.viewporter.as_ref())
            .map(|v| v.get_viewport(&surface, &qh, ()));

        // Below the anchor; the compositor slides it back on screen when it would
        // overflow the output.
        let positioner = XdgPositioner::new(xdg_shell).ok()?;
        positioner.set_size(spec.width as i32, spec.height as i32);
        let (x, y, w, h) = anchor_rect(&spec, bar_height);
        positioner.set_anchor_rect(x, y, w, h);
        match spec.kind {
            PopupKind::Tooltip => {
                positioner.set_anchor(PopupAnchor::Bottom);
                positioner.set_gravity(Gravity::Bottom);
            }
            PopupKind::Menu => {
                positioner.set_anchor(PopupAnchor::BottomLeft);
                positioner.set_gravity(Gravity::BottomRight);
            }
        }
        positioner
            .set_constraint_adjustment(ConstraintAdjustment::SlideX | ConstraintAdjustment::FlipY);
        let popup = match XdgPopup::from_surface(None, &positioner, &qh, surface, xdg_shell) {
            Ok(popup) => popup,
            Err(e) => {
                warn!(%e, "cannot create a popup");
                if let Some(viewport) = viewport {
                    viewport.destroy();
                }
                return None;
            }
        };
        match spec.kind {
            PopupKind::Tooltip => b.layer.get_popup(popup.xdg_popup()),
            PopupKind::Menu => {
                // Take keyboard focus (for Esc) only while the menu is open. The grab
                // ends on any click elsewhere, which also gives focus back.
                b.layer
                    .set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
                b.layer.commit();
                b.layer.get_popup(popup.xdg_popup());
                if let Some(seat) = state.seat.as_ref() {
                    popup.xdg_popup().grab(seat, state.button_serial);
                }
            }
        }
        drop(positioner);
        popup.wl_surface().commit();

        let id = PopupId(state.next_popup);
        state.next_popup = state.next_popup.wrapping_add(1);
        state.popups.push(Popup {
            id,
            kind: spec.kind,
            popup,
            bar,
            buffer: None,
            viewport,
        });
        Some(id)
    }

    /// Shows `image` (drawn at [`popup_scale`](Self::popup_scale)) on `popup`, `width` ×
    /// `height` logical.
    pub fn show_popup(
        &mut self,
        popup: PopupId,
        width: u32,
        height: u32,
        image: &Image,
    ) -> Result<(), ShellError> {
        let scale = self.popup_scale(popup);
        let state = &mut self.state;
        let Some(p) = state.popups.iter_mut().find(|p| p.id == popup) else {
            return Ok(());
        };
        set_buffer_size(p.surface(), p.viewport.as_ref(), scale, width, height);
        present(&mut state.pool, &mut p.buffer, p.popup.wl_surface(), image)
    }

    /// Closes `popup`; a menu gives the keyboard back to its bar.
    pub fn close_popup(&mut self, popup: PopupId) {
        let Some(idx) = self.state.popups.iter().position(|p| p.id == popup) else {
            return;
        };
        let p = self.state.popups.remove(idx);
        if p.kind == PopupKind::Menu
            && let Some(bar) = self.state.bar(p.bar)
        {
            bar.layer
                .set_keyboard_interactivity(KeyboardInteractivity::None);
            bar.layer.commit();
        }
        p.destroy();
    }
}

/// The rectangle a popup hangs under: its anchor's columns, whole pixels at least one
/// wide, over the bar's full height.
fn anchor_rect(spec: &PopupSpec, bar_height: u32) -> (i32, i32, i32, i32) {
    (
        spec.anchor_x.floor() as i32,
        0,
        ((spec.anchor_right - spec.anchor_x).ceil() as i32).max(1),
        bar_height as i32,
    )
}

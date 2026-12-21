//! The loop's real ports: the compositor through `abar-wayland`, the modules' mailbox,
//! shell commands, the system's clock, and the clock module.

use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use abar_core::PointerAction;
use abar_core::modules::{Mailbox, Pending};
use abar_wayland::{BarId, Event, Image, PopupId, PopupSpec, Waited};

use crate::error::RunError;
use crate::screens::bar::ClockControl;
use crate::ui::{Commands, Feed, Shell, Timer};

#[cfg(test)]
mod tests;

/// The compositor, woken also by the modules' mailbox.
pub struct WaylandShell {
    shell: abar_wayland::Shell,
    wakeup: UnixStream,
}

impl WaylandShell {
    /// `shell`, waiting also on `wakeup` (the mailbox's socket, non-blocking).
    pub fn new(shell: abar_wayland::Shell, wakeup: UnixStream) -> Self {
        Self { shell, wakeup }
    }
}

/// Reads everything waiting on `socket` (non-blocking), so it doesn't stay readable.
fn drain(mut socket: &UnixStream) {
    let mut buf = [0u8; 256];
    while matches!(socket.read(&mut buf), Ok(n) if n > 0) {}
}

impl Shell for WaylandShell {
    fn dispatch(&mut self) -> Result<Vec<Event>, RunError> {
        Ok(self.shell.dispatch()?)
    }

    fn wait(&mut self, timeout: Option<Duration>) -> Result<(), RunError> {
        if let Waited::Polled(_) = self.shell.wait(&[self.wakeup.as_fd()], timeout)? {
            drain(&self.wakeup);
        }
        Ok(())
    }

    fn bars(&self) -> Vec<BarId> {
        self.shell.bars()
    }

    fn scale(&self, bar: BarId) -> f64 {
        self.shell.scale(bar)
    }

    fn popup_scale(&self, popup: PopupId) -> f64 {
        self.shell.popup_scale(popup)
    }

    fn show_bar(
        &mut self,
        bar: BarId,
        width: u32,
        height: u32,
        image: &Image,
    ) -> Result<(), RunError> {
        Ok(self.shell.show_bar(bar, width, height, image)?)
    }

    fn remove_bar(&mut self, bar: BarId) {
        self.shell.remove_bar(bar);
    }

    fn open_popup(&mut self, bar: BarId, spec: PopupSpec) -> Option<PopupId> {
        self.shell.open_popup(bar, spec)
    }

    fn show_popup(
        &mut self,
        popup: PopupId,
        width: u32,
        height: u32,
        image: &Image,
    ) -> Result<(), RunError> {
        Ok(self.shell.show_popup(popup, width, height, image)?)
    }

    fn close_popup(&mut self, popup: PopupId) {
        self.shell.close_popup(popup);
    }
}

/// The modules' mailbox.
pub struct MailboxFeed(Arc<Mailbox>);

impl MailboxFeed {
    /// Reads `mailbox`.
    pub fn new(mailbox: Arc<Mailbox>) -> Self {
        Self(mailbox)
    }
}

impl Feed for MailboxFeed {
    fn take(&mut self) -> Pending {
        self.0.take()
    }

    fn quit_requested(&self) -> bool {
        self.0.quit_requested()
    }
}

/// Shell commands, run on the modules' runtime without waiting.
pub struct SpawnCommands;

impl Commands for SpawnCommands {
    fn run(&mut self, command: &str) {
        abar_core::spawn::spawn_shell_command(command);
    }
}

/// The system's monotonic clock.
pub struct SystemTimer;

impl Timer for SystemTimer {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The clock module, when it runs.
pub struct ClockModule {
    #[cfg(feature = "clock")]
    clock: Option<Arc<abar_core::modules::clock::ClockState>>,
}

impl ClockModule {
    /// The running `clock`, if any.
    pub fn new(
        #[cfg(feature = "clock")] clock: Option<Arc<abar_core::modules::clock::ClockState>>,
    ) -> Self {
        Self {
            #[cfg(feature = "clock")]
            clock,
        }
    }
}

impl ClockControl for ClockModule {
    #[cfg(feature = "clock")]
    fn cycle(&mut self, action: PointerAction) -> Option<String> {
        let clock = self.clock.as_ref()?;
        let cycled = match action {
            PointerAction::ScrollUp => clock.cycle_timezone(false),
            PointerAction::ScrollDown => clock.cycle_timezone(true),
            PointerAction::RightClick => clock.cycle_format(),
            _ => false,
        };
        cycled.then(|| clock.label())
    }

    #[cfg(not(feature = "clock"))]
    fn cycle(&mut self, _action: PointerAction) -> Option<String> {
        None
    }
}

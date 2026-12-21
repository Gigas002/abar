//! Hand-written fakes of the loop's ports, and fixtures, for tests.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use abar_core::PointerAction;
use abar_core::model::{BarColors, BarLayout, BarSpec, BarStyle};
use abar_core::modules::Pending;
use abar_wayland::{BarId, Event, Image, PopupId, PopupSpec};

use crate::error::RunError;
use crate::screens::bar::ClockControl;
use crate::ui::{Commands, Feed, Shell, Timer};

/// A clock that moves only when told: shared by [`FakeTimer`] and [`FakeShell`], whose
/// waits pass their whole timeout.
#[derive(Clone)]
pub struct FakeTime(Rc<Cell<Instant>>);

impl FakeTime {
    pub fn new() -> Self {
        Self(Rc::new(Cell::new(Instant::now())))
    }

    pub fn now(&self) -> Instant {
        self.0.get()
    }

    pub fn advance(&self, by: Duration) {
        self.0.set(self.0.get() + by);
    }
}

/// The time, from a [`FakeTime`].
pub struct FakeTimer(pub FakeTime);

impl Timer for FakeTimer {
    fn now(&self) -> Instant {
        self.0.now()
    }
}

/// A compositor that hands out scripted batches of events, one per dispatch, and records
/// what it is asked. It fails once the script runs out, so a test that forgets to close
/// its bars ends instead of spinning.
pub struct FakeShell {
    /// The batches still to hand out.
    pub batches: VecDeque<Vec<Event>>,
    /// The bars it has.
    pub bars: Vec<BarId>,
    /// Every bar's and popup's scale.
    pub scale: f64,
    /// Bars shown: the bar, its logical size, and the image's size.
    pub shown: Vec<(BarId, u32, u32, u32, u32)>,
    /// Popups opened.
    pub opened: Vec<(BarId, PopupSpec, PopupId)>,
    /// Popups shown: the popup, its logical size.
    pub popups_shown: Vec<(PopupId, u32, u32)>,
    /// Popups closed.
    pub closed: Vec<PopupId>,
    /// Bars taken down.
    pub removed: Vec<BarId>,
    /// Each wait's timeout.
    pub waits: Vec<Option<Duration>>,
    /// Whether popups are refused (no `xdg_wm_base`).
    pub refuse_popups: bool,
    time: FakeTime,
    next_popup: u32,
}

impl FakeShell {
    /// Bars `bars`, scale 1, handing out `batches`; waits move `time` on.
    pub fn new(bars: &[u32], batches: Vec<Vec<Event>>, time: &FakeTime) -> Self {
        Self {
            batches: batches.into(),
            bars: bars.iter().map(|b| BarId(*b)).collect(),
            scale: 1.0,
            shown: Vec::new(),
            opened: Vec::new(),
            popups_shown: Vec::new(),
            closed: Vec::new(),
            removed: Vec::new(),
            waits: Vec::new(),
            refuse_popups: false,
            time: time.clone(),
            next_popup: 0,
        }
    }
}

impl Shell for FakeShell {
    fn dispatch(&mut self) -> Result<Vec<Event>, RunError> {
        self.batches.pop_front().ok_or_else(|| RunError::Io {
            path: "fake shell".into(),
            source: std::io::Error::other("the script ran out"),
        })
    }

    fn wait(&mut self, timeout: Option<Duration>) -> Result<(), RunError> {
        self.waits.push(timeout);
        if let Some(timeout) = timeout {
            self.time.advance(timeout);
        }
        Ok(())
    }

    fn bars(&self) -> Vec<BarId> {
        self.bars.clone()
    }

    fn scale(&self, _bar: BarId) -> f64 {
        self.scale
    }

    fn popup_scale(&self, _popup: PopupId) -> f64 {
        self.scale
    }

    fn show_bar(
        &mut self,
        bar: BarId,
        width: u32,
        height: u32,
        image: &Image,
    ) -> Result<(), RunError> {
        self.shown
            .push((bar, width, height, image.width, image.height));
        Ok(())
    }

    fn remove_bar(&mut self, bar: BarId) {
        self.bars.retain(|b| *b != bar);
        self.removed.push(bar);
    }

    fn open_popup(&mut self, bar: BarId, spec: PopupSpec) -> Option<PopupId> {
        if self.refuse_popups {
            return None;
        }
        let id = PopupId(self.next_popup);
        self.next_popup += 1;
        self.opened.push((bar, spec, id));
        Some(id)
    }

    fn show_popup(
        &mut self,
        popup: PopupId,
        width: u32,
        height: u32,
        _image: &Image,
    ) -> Result<(), RunError> {
        self.popups_shown.push((popup, width, height));
        Ok(())
    }

    fn close_popup(&mut self, popup: PopupId) {
        self.closed.push(popup);
    }
}

/// The modules' updates, one batch per take, and whether to quit.
#[derive(Default)]
pub struct FakeFeed {
    /// The batches still to hand out.
    pub pending: VecDeque<Pending>,
    /// Whether abar was asked to stop.
    pub quit: bool,
}

impl Feed for FakeFeed {
    fn take(&mut self) -> Pending {
        self.pending.pop_front().unwrap_or_default()
    }

    fn quit_requested(&self) -> bool {
        self.quit
    }
}

/// The commands run.
#[derive(Default)]
pub struct FakeCommands(pub Vec<String>);

impl Commands for FakeCommands {
    fn run(&mut self, command: &str) {
        self.0.push(command.to_owned());
    }
}

/// A clock module that answers every cycle with `label`, and records the actions.
#[derive(Default)]
pub struct FakeClock {
    /// The label a cycle gives; `None`: nothing to cycle.
    pub label: Option<String>,
    /// The actions it was asked to cycle for.
    pub cycled: Vec<PointerAction>,
}

impl ClockControl for FakeClock {
    fn cycle(&mut self, action: PointerAction) -> Option<String> {
        self.cycled.push(action);
        self.label.clone()
    }
}

/// A bar of `layout` in the default look, drawn with the system's sans-serif.
pub fn spec(layout: BarLayout) -> BarSpec {
    BarSpec::new(BarColors::default(), BarStyle::default(), layout)
}

/// What the modules posted: `modules`' updates.
pub fn pending(modules: Vec<abar_core::modules::ModuleUpdate>) -> Pending {
    Pending {
        modules,
        #[cfg(feature = "tray")]
        tray: None,
    }
}

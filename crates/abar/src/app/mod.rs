//! Start-up: the modules' tasks, the compositor, and the loop with its real ports.

use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::sync::Arc;

use abar_core::model::BarSpec;
use abar_core::modules::{Mailbox, ModuleConfigs};
use abar_gui_ui::{IconCache, IconLookupMode};

use crate::error::RunError;
use crate::screens::bar::BarScreen;
use crate::screens::bar::view::Painter;
use crate::settings::Settings;
use crate::ui::{self, Ports};

mod ports;

use ports::{ClockModule, MailboxFeed, SpawnCommands, SystemTimer, WaylandShell};

/// Runs the bar until every bar is closed or abar is signalled; logs why it failed.
pub fn run(settings: Settings) -> ExitCode {
    match start(settings.bar, settings.modules) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(%err, "Wayland session ended with an error");
            ExitCode::from(1)
        }
    }
}

/// Starts the modules' tasks, connects, and runs the loop. Exec scripts are stopped on
/// every way out.
fn start(spec: BarSpec, modules: ModuleConfigs) -> Result<(), RunError> {
    let runtime = abar_core::spawn::ensure_runtime()?;

    let io_err = |source| RunError::Io {
        path: "wakeup socket".into(),
        source,
    };
    let (wakeup_rx, wakeup_tx) = UnixStream::pair().map_err(io_err)?;
    wakeup_rx.set_nonblocking(true).map_err(io_err)?;
    let mailbox = Arc::new(Mailbox::new(wakeup_tx).map_err(io_err)?);

    let shell = abar_wayland::Shell::connect(placement(spec.placement))?;

    let icon_mode = if spec.style.icon_prefer_theme {
        IconLookupMode::PreferTheme
    } else {
        IconLookupMode::Exact
    };
    #[allow(
        unused_mut,
        reason = "the tray is taken out only with the tray feature"
    )]
    let mut tasks = abar_core::tasks::start(runtime, modules, &spec.layout, &mailbox);

    let mut screen = BarScreen::new(
        spec,
        #[cfg(feature = "tray")]
        tasks.tray.take(),
    );
    let mut painter = Painter::new(IconCache::with_mode(icon_mode));
    let mut shell = WaylandShell::new(shell, wakeup_rx);
    let mut feed = MailboxFeed::new(mailbox);
    let mut clock = ClockModule::new(
        #[cfg(feature = "clock")]
        tasks.clock.clone(),
    );
    let result = ui::run(
        &mut screen,
        &mut painter,
        Ports {
            shell: &mut shell,
            feed: &mut feed,
            commands: &mut SpawnCommands,
            timer: &SystemTimer,
            clock: &mut clock,
        },
    );
    drop(tasks);
    result
}

/// Where the shell puts the bars: the model's placement, in its terms.
fn placement(placement: abar_core::BarPlacement) -> abar_wayland::Placement {
    use abar_core::{BarEdge, BarLayer};
    use abar_wayland::{Edge, Layer};

    abar_wayland::Placement {
        edge: match placement.edge {
            BarEdge::Top => Edge::Top,
            BarEdge::Bottom => Edge::Bottom,
            BarEdge::Left => Edge::Left,
            BarEdge::Right => Edge::Right,
        },
        layer: match placement.layer {
            BarLayer::Background => Layer::Background,
            BarLayer::Bottom => Layer::Bottom,
            BarLayer::Top => Layer::Top,
            BarLayer::Overlay => Layer::Overlay,
        },
    }
}

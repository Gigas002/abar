//! The bar's background work while it runs: the modules' scripts and the clock, posting
//! to the [`Mailbox`](crate::modules::Mailbox), and a quit request on `SIGTERM`, `SIGINT`
//! or `SIGHUP`. Scripts run only for modules on the bar, and stop when
//! [`Tasks`](crate::tasks::Tasks) is dropped.

use std::sync::Arc;

use tracing::warn;

use crate::model::BarLayout;
use crate::modules::{Mailbox, ModuleConfigs, ModuleUpdate};

#[cfg(test)]
mod tests;

/// The running tasks, and what the bar needs from them.
pub struct Tasks {
    /// The clock, when on: a right click and the wheel cycle it.
    #[cfg(feature = "clock")]
    pub clock: Option<Arc<crate::modules::clock::ClockState>>,
    /// The tray, when on the bar.
    #[cfg(feature = "tray")]
    pub tray: Option<crate::modules::tray::TrayLayout>,
    _stop: StopScripts,
}

/// Stops the exec scripts when the bar ends, however it ends.
struct StopScripts;

impl Drop for StopScripts {
    fn drop(&mut self) {
        crate::exec::stop_scripts();
    }
}

/// Starts the tasks for `modules` on `runtime`, for the modules `layout` shows, posting
/// to `mailbox`.
pub fn start(
    runtime: &tokio::runtime::Handle,
    modules: ModuleConfigs,
    layout: &BarLayout,
    mailbox: &Arc<Mailbox>,
) -> Tasks {
    let tasks = Tasks {
        #[cfg(feature = "clock")]
        clock: None,
        #[cfg(feature = "tray")]
        tray: None,
        _stop: StopScripts,
    };
    // Read before the per-feature blocks below move fields out of it.
    let _ = &modules;
    #[allow(unused_mut)]
    let mut tasks = tasks;

    runtime.spawn(quit_on_signal(Arc::clone(mailbox)));

    // Spawn clock background task.
    #[cfg(feature = "clock")]
    if let Some(clock_cfg) = modules.clock {
        let clock = Arc::new(crate::modules::clock::ClockState::new(clock_cfg));
        tasks.clock = Some(Arc::clone(&clock));
        runtime.spawn(clock_task(Arc::clone(mailbox), clock));
    }

    // Exec-driven modules run only when they are on the bar.
    let on_bar = |module: &str| on_bar(layout, module);
    let text_module = |module: &'static str, max_length: usize| {
        let mailbox = Arc::clone(mailbox);
        move |line: crate::modules::ScriptLine| {
            let mut update = ModuleUpdate::from_script(module, line);
            if max_length > 0 {
                update.text = crate::modules::truncate_title(&update.text, max_length);
            }
            mailbox.post(update);
        }
    };
    let _ = &text_module;

    #[cfg(feature = "keyboard")]
    if let Some(cmd) = modules.keyboard.and_then(|k| k.exec)
        && on_bar("keyboard")
    {
        let mailbox = Arc::clone(mailbox);
        runtime.spawn(crate::exec::run_exec_handler(
            "keyboard".into(),
            cmd,
            Vec::new(),
            move |data: crate::modules::keyboard::KeyboardData| {
                mailbox.post(ModuleUpdate::text("keyboard", data.label));
            },
        ));
    }

    #[cfg(feature = "workspaces")]
    if let Some(cfg) = modules.workspaces
        && let Some(cmd) = cfg.exec.clone()
        && on_bar("workspaces")
    {
        let ws_env = cfg.env();
        runtime.spawn(crate::exec::run_exec_handler(
            "workspaces".into(),
            cmd,
            ws_env,
            text_module("workspaces", 0),
        ));
    }

    #[cfg(feature = "window")]
    if let Some(cfg) = modules.window
        && let Some(cmd) = cfg.exec
        && on_bar("window")
    {
        runtime.spawn(crate::exec::run_exec_handler(
            "window".into(),
            cmd,
            Vec::new(),
            text_module("window", cfg.max_length),
        ));
    }

    #[cfg(feature = "mpris")]
    if let Some(cfg) = modules.mpris
        && let Some(cmd) = cfg.exec
        && on_bar("mpris")
    {
        runtime.spawn(crate::exec::run_exec_handler(
            "mpris".into(),
            cmd,
            Vec::new(),
            text_module("mpris", cfg.max_length),
        ));
    }

    #[cfg(feature = "tray")]
    if let Some(tray_cfg) = modules.tray
        && let Some(cmd) = tray_cfg.exec.clone()
        && on_bar("tray")
    {
        tasks.tray = Some(crate::modules::tray::TrayLayout::new(&tray_cfg));
        let mailbox = Arc::clone(mailbox);
        runtime.spawn(crate::exec::run_exec_handler(
            "tray".into(),
            cmd,
            Vec::new(),
            move |items: Vec<crate::modules::tray::ipc::MinimalTrayItem>| mailbox.post_tray(items),
        ));
    }

    // Keep the bindings used when no module features are active.
    let _ = &on_bar;
    tasks
}

/// Whether a segment of `layout` shows `module`.
fn on_bar(layout: &BarLayout, module: &str) -> bool {
    layout
        .left
        .iter()
        .chain(&layout.center)
        .chain(&layout.right)
        .flat_map(|island| &island.segments)
        .any(|seg| seg.module_id == module)
}

/// Ask the loop to stop on `SIGTERM`, `SIGINT` or `SIGHUP`.
async fn quit_on_signal(mailbox: Arc<Mailbox>) {
    use tokio::signal::unix::{SignalKind, signal};

    let (Ok(mut term), Ok(mut int), Ok(mut hup)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
        signal(SignalKind::hangup()),
    ) else {
        warn!("cannot listen for termination signals");
        return;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = int.recv() => {}
        _ = hup.recv() => {}
    }
    mailbox.request_quit();
}

/// Check the clock label every second and post it when it changes, so the
/// bar wakes once a minute for `%H:%M` and every second only for formats
/// that show seconds.
#[cfg(feature = "clock")]
async fn clock_task(mailbox: Arc<Mailbox>, clock: Arc<crate::modules::clock::ClockState>) {
    use tokio::time::{Duration, sleep};

    let mut last = String::new();
    loop {
        let ms = crate::modules::clock::ms_until_next_second();
        sleep(Duration::from_millis(ms)).await;

        let label = clock.label();
        if label != last {
            last.clone_from(&label);
            mailbox.post(ModuleUpdate::text("clock", label));
        }
    }
}

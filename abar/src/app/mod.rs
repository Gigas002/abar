//! Start-up and the running bar: the layout, painting, input and the loop over
//! `abar-wayland`.

use std::process::ExitCode;

use crate::settings::Settings;

mod bar;
mod error;
mod hit_test;
mod input;
mod layout;
mod paint;
#[cfg(feature = "tray")]
mod tray_icon;

pub fn run(settings: Settings) -> ExitCode {
    match bar::run_bar(settings.bar, settings.modules) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(%err, "Wayland session ended with an error");
            ExitCode::from(1)
        }
    }
}

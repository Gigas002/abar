//! abar's domain: the bar's model (islands of segments and what clicking them runs), its
//! modules (the clock, and scripts for workspaces, the window title, the keyboard layout,
//! media and the tray), the mailbox they post updates to, the tasks that run them, and
//! running commands. Headless: no Wayland, no drawing.

/// What can stop the bar.
pub mod error;
/// Running the modules' scripts and reading their lines.
pub mod exec;
/// Clicks and wheel steps, and the commands they run.
pub mod input;
/// The bar: islands, segments, colors, spacing.
pub mod model;
/// The modules and the mailbox they post to.
pub mod modules;
/// The async runtime and shell commands.
pub mod spawn;
/// The modules' tasks while the bar runs.
pub mod tasks;

pub use error::AbarError;
pub use input::PointerAction;
pub use model::{
    BarColors, BarEdge, BarLayer, BarLayout, BarPlacement, BarSpec, BarStyle, DisplayMode, Island,
    Segment, SegmentEvents, SubmenuItemConfig,
};
#[cfg(feature = "workspaces")]
pub use modules::workspaces::{
    VisibilityMode as WorkspaceVisibilityMode, WorkspacesConfig, trim_alpha,
};
pub use modules::{ModuleConfigs, ModuleUpdate, ScriptLine};
pub use spawn::{ensure_runtime, spawn_shell_command};

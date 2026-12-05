//! abar's domain: the bar's model (islands of segments and what clicking them runs), its
//! modules (the clock, and scripts for workspaces, the window title, the keyboard layout,
//! media and the tray), the mailbox they post updates to, and running commands. For now
//! also the renderer, the icons and the Wayland loop, which move out (docs/PLAN.md).

/// Colors: `#RRGGBBAA` to BGRA.
pub mod color;
/// What can stop the bar.
pub mod error;
/// Running the modules' scripts and reading their lines.
pub mod exec;
/// Which segment is under the pointer.
pub mod hit_test;
/// Icons: lookup in the themes, decoding PNG and SVG.
pub mod icon;
/// Clicks and wheel steps, and the commands they run.
pub mod input;
/// Islands measured and placed on the bar.
pub mod layout;
/// The bar: islands, segments, colors, spacing.
pub mod model;
/// The modules and the mailbox they post to.
pub mod modules;
/// Drawing the bar and its popups.
pub mod render;
/// The async runtime and shell commands.
pub mod spawn;
/// The Wayland loop: surfaces, input, popups.
pub mod wayland;

pub use color::{ParseHexRgbaError, parse_hex_rgba, parse_hex_rgba_to_bgra, rgba_to_bgra};
pub use error::AbarError;
pub use icon::{IconCache, IconLookupMode, default_search_dirs, resolve_icon};
pub use input::PointerAction;
pub use model::{
    BarColors, BarLayout, BarSpec, BarStyle, DisplayMode, Island, Segment, SegmentEvents,
    SubmenuItemConfig,
};
#[cfg(feature = "workspaces")]
pub use modules::workspaces::{
    VisibilityMode as WorkspaceVisibilityMode, WorkspacesConfig, trim_alpha,
};
pub use modules::{ModuleConfigs, ModuleUpdate, ScriptLine};
pub use render::{FontContext, Frame, PaintOutput, paint_bar};
pub use spawn::{ensure_runtime, spawn_shell_command};
pub use wayland::run_bar;

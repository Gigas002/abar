use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;

use crate::model::{BarLayout, DisplayMode};

/// Newline-delimited JSON record emitted by an exec script to update a module.
///
/// Unknown fields are silently ignored so scripts can include extra metadata.
#[derive(Debug, Clone, Deserialize)]
pub struct ScriptLine {
    /// The text shown.
    pub text: String,
    /// When true, `text` is treated as Pango markup.
    #[serde(default)]
    pub markup: bool,
    /// Optional FreeDesktop icon name or absolute path.
    pub icon: Option<String>,
    /// Optional tooltip, shown while the pointer rests on the module.
    #[serde(default)]
    pub tooltip: Option<String>,
}

/// Internal channel message sent from background tasks (exec handlers or built-in timers)
/// to the Wayland run loop.
#[derive(Debug, Clone)]
pub struct ModuleUpdate {
    /// Identifies which segment to update (matches `Segment::module_id`).
    pub module_id: String,
    /// Text to display (may contain Pango markup when `use_markup` is true).
    pub text: String,
    /// Whether `text` contains Pango markup.
    pub use_markup: bool,
    /// Optional icon override; `None` leaves the segment icon unchanged.
    pub icon: Option<String>,
    /// Tooltip text; `None` shows no tooltip.
    pub tooltip: Option<String>,
}

impl ModuleUpdate {
    /// Create a plain-text update (no markup, no icon).
    pub fn text(module_id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            module_id: module_id.into(),
            text: text.into(),
            use_markup: false,
            icon: None,
            tooltip: None,
        }
    }

    /// Create a markup-enabled update (no icon).
    pub fn markup(module_id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            module_id: module_id.into(),
            text: text.into(),
            use_markup: true,
            icon: None,
            tooltip: None,
        }
    }

    /// Build from a deserialized exec-script line.
    pub fn from_script(module_id: impl Into<String>, line: ScriptLine) -> Self {
        Self {
            module_id: module_id.into(),
            text: line.text,
            use_markup: line.markup,
            icon: line.icon,
            tooltip: line.tooltip.filter(|t| !t.trim().is_empty()),
        }
    }
}

/// Updates waiting for the Wayland loop: the latest one per module.
///
/// Background tasks [`post`](Self::post) into it and the loop
/// [`take`](Self::take)s everything at once. Posting replaces an unread
/// update for the same module, so a burst of script output never loses the
/// final state, never queues stale ones, and costs one repaint.
#[derive(Debug)]
pub struct Mailbox {
    pending: Mutex<Pending>,
    quit: AtomicBool,
    wakeup: UnixStream,
}

/// Everything posted since the last [`Mailbox::take`].
#[derive(Debug, Default)]
pub struct Pending {
    /// The latest update of each module, in the order they first came.
    pub modules: Vec<ModuleUpdate>,
    /// The tray's latest items.
    #[cfg(feature = "tray")]
    pub tray: Option<Vec<tray::ipc::MinimalTrayItem>>,
}

impl Pending {
    /// Whether nothing was posted.
    pub fn is_empty(&self) -> bool {
        #[cfg(feature = "tray")]
        if self.tray.is_some() {
            return false;
        }
        self.modules.is_empty()
    }
}

impl Mailbox {
    /// `wakeup` is the write end of the socket the Wayland loop polls; it is
    /// made non-blocking so a busy loop never stalls a background task.
    pub fn new(wakeup: UnixStream) -> std::io::Result<Self> {
        wakeup.set_nonblocking(true)?;
        Ok(Self {
            pending: Mutex::new(Pending::default()),
            quit: AtomicBool::new(false),
            wakeup,
        })
    }

    /// Posts `update`, replacing an unread one for the same module, and wakes the loop.
    pub fn post(&self, update: ModuleUpdate) {
        {
            let mut pending = self.lock();
            match pending
                .modules
                .iter_mut()
                .find(|u| u.module_id == update.module_id)
            {
                Some(slot) => *slot = update,
                None => pending.modules.push(update),
            }
        }
        self.wake();
    }

    /// Posts the tray's items, replacing unread ones, and wakes the loop.
    #[cfg(feature = "tray")]
    pub fn post_tray(&self, items: Vec<tray::ipc::MinimalTrayItem>) {
        self.lock().tray = Some(items);
        self.wake();
    }

    /// Ask the Wayland loop to stop (e.g. on `SIGTERM`).
    pub fn request_quit(&self) {
        self.quit.store(true, Ordering::Relaxed);
        self.wake();
    }

    /// Whether a stop was asked for.
    pub fn quit_requested(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    /// Everything posted since the last call.
    pub fn take(&self) -> Pending {
        std::mem::take(&mut *self.lock())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wake(&self) {
        // A full socket already holds a pending wakeup; nothing to add.
        let _ = (&self.wakeup).write(&[0u8]);
    }
}

/// Truncate a title to at most `max_length` Unicode scalar values, appending "…" if cut.
///
/// When `max_length` is zero the title is returned unchanged.
pub fn truncate_title(title: &str, max_length: usize) -> String {
    if max_length == 0 {
        return title.to_string();
    }
    let mut chars = title.chars();
    let truncated: String = chars.by_ref().take(max_length).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

/// Stores `update` in the segment of its module; `false` when nothing visible changed (or
/// no segment shows that module). `has_icon` says whether an icon can be drawn: a script's
/// `icon` is shown when it can, and only the text otherwise.
pub fn apply_update(
    layout: &mut BarLayout,
    update: ModuleUpdate,
    mut has_icon: impl FnMut(&str) -> bool,
) -> bool {
    let found = layout
        .left
        .iter_mut()
        .chain(layout.center.iter_mut())
        .chain(layout.right.iter_mut())
        .flat_map(|island| island.segments.iter_mut())
        .find(|seg| seg.module_id == update.module_id);

    let Some(seg) = found else {
        return false;
    };
    // A script's `icon` is shown when it can be found; otherwise only the text.
    let icon = update.icon.filter(|name| has_icon(name));
    let mode = match (&icon, update.text.is_empty()) {
        (None, _) => DisplayMode::TextOnly,
        (Some(_), true) => DisplayMode::IconOnly,
        (Some(_), false) => DisplayMode::IconText,
    };
    if seg.label == update.text
        && seg.use_markup == update.use_markup
        && seg.icon_name == icon
        && seg.display_mode == mode
        && seg.tooltip == update.tooltip
    {
        return false;
    }
    seg.tooltip = update.tooltip;
    seg.label = update.text;
    seg.use_markup = update.use_markup;
    seg.icon_name = icon;
    seg.display_mode = mode;
    true
}

/// Per-module runtime configuration passed into the Wayland run loop.
#[derive(Debug, Default)]
pub struct ModuleConfigs {
    /// The clock, when on.
    #[cfg(feature = "clock")]
    pub clock: Option<clock::ClockConfig>,
    /// The keyboard layout, when on.
    #[cfg(feature = "keyboard")]
    pub keyboard: Option<keyboard::KeyboardConfig>,
    /// The workspaces, when on.
    #[cfg(feature = "workspaces")]
    pub workspaces: Option<workspaces::WorkspacesConfig>,
    /// The focused window's title, when on.
    #[cfg(feature = "window")]
    pub window: Option<window::WindowConfig>,
    /// The media player, when on.
    #[cfg(feature = "mpris")]
    pub mpris: Option<mpris::MprisConfig>,
    /// The tray, when on.
    #[cfg(feature = "tray")]
    pub tray: Option<tray::TrayConfig>,
}

/// The clock: formats and time zones.
#[cfg(feature = "clock")]
pub mod clock;
/// The keyboard layout, from a script.
#[cfg(feature = "keyboard")]
pub mod keyboard;
/// The media player, from a script.
#[cfg(feature = "mpris")]
pub mod mpris;
/// The tray, from a script (`trayd`): items, icons, tooltips.
#[cfg(feature = "tray")]
pub mod tray;
/// The focused window's title, from a script.
#[cfg(feature = "window")]
pub mod window;
/// The workspaces, from a script.
#[cfg(feature = "workspaces")]
pub mod workspaces;

#[cfg(test)]
mod tests;

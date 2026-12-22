/// A single item in a custom module's popup submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmenuItemConfig {
    /// The item's text.
    pub content: String,
    /// The shell command picking it runs.
    pub action: String,
}

/// Optional shell commands for pointer actions on a module segment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SegmentEvents {
    /// Run on a left click.
    pub on_left_click: Option<String>,
    /// Run on a right click.
    pub on_right_click: Option<String>,
    /// Run on a middle click.
    pub on_middle_click: Option<String>,
    /// Run once per wheel notch up.
    pub on_scroll_up: Option<String>,
    /// Run once per wheel notch down.
    pub on_scroll_down: Option<String>,
}

impl SegmentEvents {
    /// The left click's command.
    pub fn on_left_click(&self) -> Option<&str> {
        self.on_left_click.as_deref()
    }

    /// The right click's command.
    pub fn on_right_click(&self) -> Option<&str> {
        self.on_right_click.as_deref()
    }

    /// The middle click's command.
    pub fn on_middle_click(&self) -> Option<&str> {
        self.on_middle_click.as_deref()
    }

    /// The command for a notch up.
    pub fn on_scroll_up(&self) -> Option<&str> {
        self.on_scroll_up.as_deref()
    }

    /// The command for a notch down.
    pub fn on_scroll_down(&self) -> Option<&str> {
        self.on_scroll_down.as_deref()
    }
}

/// Whether a segment paints its icon, its text label, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    /// The label only.
    #[default]
    TextOnly,
    /// The icon only.
    IconOnly,
    /// The icon, then the label (set when an exec script sends both).
    IconText,
}

/// One module segment inside a grouped island.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// The module it shows: `clock`, a custom module's name, `tray:<app id>`, …
    pub module_id: String,
    /// The text shown.
    pub label: String,
    /// FreeDesktop icon name; required when `display_mode` is `IconOnly`.
    pub icon_name: Option<String>,
    /// Icon, text or both.
    pub display_mode: DisplayMode,
    /// The commands its clicks and wheel run.
    pub events: SegmentEvents,
    /// When true, `label` is treated as Pango markup (e.g. `<span foreground="…">…</span>`).
    pub use_markup: bool,
    /// Popup submenu items; non-empty means a left click opens the submenu instead of
    /// executing `events.on_left_click`.
    pub submenu: Vec<SubmenuItemConfig>,
    /// Shown in a popup while the pointer rests on the segment; lines are
    /// separated by `\n`.
    pub tooltip: Option<String>,
}

impl Segment {
    /// Construct a text-only segment with no icon.
    pub fn new(module_id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            module_id: module_id.into(),
            label: label.into(),
            icon_name: None,
            display_mode: DisplayMode::TextOnly,
            events: SegmentEvents::default(),
            use_markup: false,
            submenu: Vec::new(),
            tooltip: None,
        }
    }

    /// Construct an icon-only segment for a custom module.
    pub fn icon_only(module_id: impl Into<String>, icon_name: impl Into<String>) -> Self {
        let id = module_id.into();
        Self {
            label: id.clone(),
            module_id: id,
            icon_name: Some(icon_name.into()),
            display_mode: DisplayMode::IconOnly,
            events: SegmentEvents::default(),
            use_markup: false,
            submenu: Vec::new(),
            tooltip: None,
        }
    }

    /// Enable Pango markup rendering for this segment.
    pub fn with_markup(mut self) -> Self {
        self.use_markup = true;
        self
    }
}

/// Rounded background region with one or more segments (left to right).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Island {
    /// Its segments, left to right.
    pub segments: Vec<Segment>,
}

/// Three logical bar regions; each entry is one island.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BarLayout {
    /// Islands at the left edge.
    pub left: Vec<Island>,
    /// Islands centered.
    pub center: Vec<Island>,
    /// Islands at the right edge.
    pub right: Vec<Island>,
}

/// Colors in **BGRA** byte order for `WL_SHM_FORMAT_ARGB8888` buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BarColors {
    /// Islands' background.
    pub background: [u8; 4],
    /// Text.
    pub foreground: [u8; 4],
    /// Island background when the pointer is hovering over it.
    pub hover_background: Option<[u8; 4]>,
    /// Island background while a pointer button is held down on it.
    pub active_background: Option<[u8; 4]>,
}

/// Spacing and typography for layout and paint.
#[derive(Debug, Clone, PartialEq)]
pub struct BarStyle {
    /// The font family.
    pub font_name: String,
    /// The font size, in points.
    pub font_size: f64,
    /// Space between the screen's edges and the outer islands.
    pub bar_padding_x: f64,
    /// Space above and below the islands.
    pub bar_padding_y: f64,
    /// Space between an island's sides and its segments.
    pub island_padding_x: f64,
    /// Space above and below an island's text.
    pub island_padding_y: f64,
    /// An island's corner radius.
    pub island_radius: f64,
    /// Space between islands.
    pub island_gap: f64,
    /// Space between segments of one island.
    pub segment_gap: f64,
    /// When `true`, prefer the user's icon theme even if it requires stripping
    /// trailing `-` segments from icon names (e.g. `-mute-symbolic`). When `false`
    /// (default), follow strict FreeDesktop spec ordering.
    pub icon_prefer_theme: bool,
}

impl Default for BarStyle {
    fn default() -> Self {
        Self {
            font_name: "sans-serif".to_string(),
            font_size: 14.0,
            bar_padding_x: 8.0,
            bar_padding_y: 4.0,
            island_padding_x: 12.0,
            island_padding_y: 4.0,
            island_radius: 12.0,
            island_gap: 8.0,
            segment_gap: 8.0,
            icon_prefer_theme: false,
        }
    }
}

/// The screen edge a bar runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BarEdge {
    /// Across the top.
    #[default]
    Top,
    /// Across the bottom.
    Bottom,
    /// Down the left side.
    Left,
    /// Down the right side.
    Right,
}

impl BarEdge {
    /// Whether the bar runs down a side: its regions, islands and segments are stacked
    /// top to bottom.
    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// The layer-shell layer a bar is drawn in, from the bottom up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BarLayer {
    /// Under everything, with the wallpaper.
    Background,
    /// Under windows.
    Bottom,
    /// Over windows, under fullscreen ones.
    #[default]
    Top,
    /// Over everything, fullscreen windows included.
    Overlay,
}

/// Where the bar sits.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BarPlacement {
    /// The edge.
    pub edge: BarEdge,
    /// The layer.
    pub layer: BarLayer,
    /// A left or right bar's width, logical; `None` for its widest island and the bar's
    /// padding at its first layout, kept after. A top or bottom bar's height always
    /// follows its islands.
    pub width: Option<f64>,
}

/// Fully resolved bar description for one paint pass.
#[derive(Debug, Clone, PartialEq)]
pub struct BarSpec {
    /// The colors.
    pub colors: BarColors,
    /// Fonts and spacing.
    pub style: BarStyle,
    /// What is shown where.
    pub layout: BarLayout,
    /// Where the bar sits.
    pub placement: BarPlacement,
}

impl BarSpec {
    /// A bar of `layout` at the top, drawn in `colors` and `style`.
    pub fn new(colors: BarColors, style: BarStyle, layout: BarLayout) -> Self {
        Self {
            colors,
            style,
            layout,
            placement: BarPlacement::default(),
        }
    }

    /// The same bar, placed as `placement` says.
    #[must_use]
    pub fn with_placement(mut self, placement: BarPlacement) -> Self {
        self.placement = placement;
        self
    }
}

#[cfg(test)]
mod tests;

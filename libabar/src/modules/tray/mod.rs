use crate::model::{BarLayout, SegmentEvents};

/// What the tray script prints.
pub mod ipc;

/// Whether the icons an app ships (its SNI `IconThemePath`) are used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AppIconTheme {
    /// Only when nothing in the user's icon themes matches (default): the
    /// user's theme always wins.
    #[default]
    Fallback,
    /// Before the user's icon themes.
    Prefer,
    /// Never.
    Never,
}

/// A tray item's tooltip: its tooltip title (or title) over its description,
/// with the HTML-like markup SNI allows in descriptions removed.
pub fn tooltip(item: &ipc::MinimalTrayItem) -> Option<String> {
    let title = item
        .tooltip_title
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .or(item.title.as_deref());
    let description = item.tooltip_description.as_deref().map(strip_tags);
    let lines: Vec<&str> = [title, description.as_deref()]
        .into_iter()
        .flatten()
        .flat_map(str::lines)
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Drop `<…>` tags (`<br>` becomes a line break) and decode the basic
/// entities.
fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = &rest[start..];
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        if tag.starts_with("br") || tag == "/p" {
            out.push('\n');
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Runtime configuration for the tray module passed into the Wayland run loop.
#[derive(Debug, Clone, Default)]
pub struct TrayConfig {
    /// Optional exec command (`sh -c <exec>`) whose stdout drives this module.
    /// Each stdout line must be a JSON array of `MinimalTrayItem`.
    pub exec: Option<String>,
    /// When `true`, each item's `app_id` is appended to every configured `on_*`
    /// handler when tray segments are rebuilt, e.g. `tray-menu.sh <app_id>`.
    pub feed_id: bool,
    /// Pointer-action handlers applied to every tray item segment.
    pub events: SegmentEvents,
    /// Whether the icons apps ship are used.
    pub app_icon_theme: AppIconTheme,
}

/// The tray on the bar: its items' commands, and the slot it fills, remembered so an
/// empty update (trayd restarting) does not lose it.
#[derive(Debug, Clone, Default)]
pub struct TrayLayout {
    events: SegmentEvents,
    feed_id: bool,
    app_icon_theme: AppIconTheme,
    /// `(region, island, first segment)` of the last placement.
    slot: Option<(usize, usize, usize)>,
}

impl TrayLayout {
    /// The tray of `config`, not placed yet.
    pub fn new(config: &TrayConfig) -> Self {
        Self {
            events: config.events.clone(),
            feed_id: config.feed_id,
            app_icon_theme: config.app_icon_theme,
            slot: None,
        }
    }

    /// Whether the icons apps ship are used.
    pub fn app_icon_theme(&self) -> AppIconTheme {
        self.app_icon_theme
    }

    /// Replaces the tray's segments in `layout` with one per visible item; `false` when
    /// nothing visible changed or the layout has no tray. `icon_for` names the icon to
    /// draw for an item, or `None` to show its title.
    pub fn apply(
        &mut self,
        layout: &mut BarLayout,
        items: Vec<ipc::MinimalTrayItem>,
        mut icon_for: impl FnMut(&ipc::MinimalTrayItem) -> Option<String>,
    ) -> bool {
        use crate::model::Segment;
        use ipc::TrayItemStatus;

        // Build one segment per visible item.
        // Icon: see `choose_icon`; text when none is found.
        // Events from config; when feed_id is set, each configured on_* command gets ` <app_id>` appended.
        let tray_feed_id = self.feed_id;
        let tray_events = self.events.clone();
        let mut new_segs: Vec<Segment> = Vec::new();
        for i in items.iter().filter(|i| i.status != TrayItemStatus::Passive) {
            let icon_name = icon_for(i);
            let mut seg = match icon_name {
                Some(name) => Segment::icon_only(format!("tray:{}", i.app_id), name),
                None => {
                    // No resolvable icon: show tooltip_title/title/app_id as text.
                    let label = i
                        .tooltip_title
                        .as_deref()
                        .or(i.title.as_deref())
                        .unwrap_or(&i.app_id)
                        .to_string();
                    Segment::new(format!("tray:{}", i.app_id), label)
                }
            };
            let mut events = tray_events.clone();
            if tray_feed_id {
                // The id comes from the app; quote it so it stays one argument.
                let id = ipc::shell_quote(&i.app_id);
                let append = |opt: Option<String>| opt.map(|cmd| format!("{cmd} {id}"));
                events.on_left_click = append(events.on_left_click);
                events.on_right_click = append(events.on_right_click);
                events.on_middle_click = append(events.on_middle_click);
                events.on_scroll_up = append(events.on_scroll_up);
                events.on_scroll_down = append(events.on_scroll_down);
            }
            seg.events = events;
            seg.tooltip = tooltip(i);
            new_segs.push(seg);
        }

        // Locate the island that holds the "tray" placeholder or existing "tray:*" segments.
        // Fall back to the cached position from a previous update so the slot survives a
        // clear (when items == [] removes all tray:* segments from the island).
        let pos = {
            let zones: [&Vec<crate::model::Island>; 3] =
                [&layout.left, &layout.center, &layout.right];
            let mut found = None;
            'find: for (zi, zone) in zones.iter().enumerate() {
                for (ii, island) in zone.iter().enumerate() {
                    if island
                        .segments
                        .iter()
                        .any(|s| s.module_id == "tray" || s.module_id.starts_with("tray:"))
                    {
                        found = Some((zi, ii));
                        break 'find;
                    }
                }
            }
            found
        };

        // If the live search found the island, update the cache with the current tray_start
        // so we know exactly where to splice on future updates (including after a clear).
        // If not found, fall back to the cached slot — this happens after an empty-item
        // update wiped all tray:* segments and trayd has now restarted with new items.
        let (zone_idx, island_idx, tray_start) = if let Some((zi, ii)) = pos {
            let zone = match zi {
                0 => &layout.left,
                1 => &layout.center,
                _ => &layout.right,
            };
            let ts = zone[ii]
                .segments
                .iter()
                .position(|s| s.module_id == "tray" || s.module_id.starts_with("tray:"))
                .unwrap_or(0);
            self.slot = Some((zi, ii, ts));
            (zi, ii, ts)
        } else if let Some(cached) = self.slot {
            cached
        } else {
            return false;
        };

        // Splice the new segments into the island at the cached tray position.
        let zone = match zone_idx {
            0 => &mut layout.left,
            1 => &mut layout.center,
            _ => &mut layout.right,
        };
        let island = &mut zone[island_idx];
        let tray_count = island
            .segments
            .iter()
            .filter(|s| s.module_id == "tray" || s.module_id.starts_with("tray:"))
            .count();
        let old = &island.segments[tray_start..tray_start + tray_count];
        if old == new_segs.as_slice() {
            return false;
        }
        island
            .segments
            .splice(tray_start..tray_start + tray_count, new_segs);
        true
    }
}

#[cfg(test)]
mod tests;

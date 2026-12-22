use abar_core::model::{BarSpec, BarStyle, DisplayMode, Island, Segment};

/// Measured island before placement on the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct IslandMetrics {
    /// Width, padding included.
    pub width: f64,
    /// Height, padding included.
    pub height: f64,
    /// Each segment's width, in order.
    pub segment_widths: Vec<f64>,
    /// Each segment's height, in order (a side bar stacks them).
    pub segment_heights: Vec<f64>,
}

/// Island ready to paint with absolute coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedIsland {
    /// Left edge, from the bar's left.
    pub x: f64,
    /// Top edge, from the bar's top.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
    /// Its segments, left to right.
    pub segments: Vec<PlacedSegment>,
}

/// A segment placed on the bar: what it shows and does, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedSegment {
    /// The module it shows (`Segment::module_id`).
    pub module_id: String,
    /// The text.
    pub label: String,
    /// The icon, by name or path.
    pub icon_name: Option<String>,
    /// Icon, text or both.
    pub display_mode: DisplayMode,
    /// The commands its clicks and wheel run.
    pub events: abar_core::model::SegmentEvents,
    /// Whether `label` is Pango markup.
    pub use_markup: bool,
    /// Its menu; empty for none.
    pub submenu: Vec<abar_core::model::SubmenuItemConfig>,
    /// Its tooltip, lines split on `\n`.
    pub tooltip: Option<String>,
    /// Left edge, from the bar's left.
    pub x: f64,
    /// Top edge, from the bar's top.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// A bar laid out: its size and its islands, in logical pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedBar {
    /// Width.
    pub width: u32,
    /// Height: the tallest island and the bar's padding (a top or bottom bar), or the
    /// compositor's (a side bar).
    pub height: u32,
    /// Every island, left (or top) region first.
    pub islands: Vec<PlacedIsland>,
    /// Whether the bar runs down a side: regions, islands and segments stacked top to
    /// bottom.
    pub vertical: bool,
}

/// One bar region's islands and their measured sizes.
pub struct RegionLayout<'a> {
    /// The region's islands.
    pub islands: &'a [Island],
    /// Their sizes, in the same order.
    pub metrics: &'a [IslandMetrics],
}

/// Lay out islands for a bar of `bar_width` pixels using pre-measured sizes.
pub fn layout_regions(
    bar_width: u32,
    style: &BarStyle,
    left: RegionLayout<'_>,
    center: RegionLayout<'_>,
    right: RegionLayout<'_>,
) -> ComputedBar {
    let bar_width = f64::from(bar_width);
    let inner_height = region_inner_height(left.metrics, center.metrics, right.metrics);
    let bar_height = inner_height + 2.0 * style.bar_padding_y;

    let mut islands = Vec::new();

    let center_total = row_width(center.metrics, style.island_gap);
    let right_total = row_width(right.metrics, style.island_gap);

    let x = style.bar_padding_x;
    place_row(
        &mut islands,
        x,
        style,
        bar_height,
        inner_height,
        left.islands,
        left.metrics,
    );

    let center_x = ((bar_width - center_total) / 2.0).max(style.bar_padding_x);
    place_row(
        &mut islands,
        center_x,
        style,
        bar_height,
        inner_height,
        center.islands,
        center.metrics,
    );

    let right_x = (bar_width - style.bar_padding_x - right_total).max(style.bar_padding_x);
    place_row(
        &mut islands,
        right_x,
        style,
        bar_height,
        inner_height,
        right.islands,
        right.metrics,
    );

    ComputedBar {
        width: bar_width.round() as u32,
        height: bar_height.round() as u32,
        islands,
        vertical: false,
    }
}

/// Lay out islands down a side bar `bar_height` tall: the top, center and bottom regions
/// (the layout's left, center and right), each island the bar's width less its padding
/// and its segments stacked, centred across it, each no wider than its island less its
/// padding. `bar_width` `None` is the widest island's need and the bar's padding.
pub fn layout_column(
    bar_height: u32,
    bar_width: Option<f64>,
    style: &BarStyle,
    top: RegionLayout<'_>,
    center: RegionLayout<'_>,
    bottom: RegionLayout<'_>,
) -> ComputedBar {
    let bar_height = f64::from(bar_height);
    let needed = [top.metrics, center.metrics, bottom.metrics]
        .into_iter()
        .flatten()
        .map(|m| column_width(m, style))
        .fold(0.0_f64, f64::max);
    let bar_width = bar_width.unwrap_or(needed + 2.0 * style.bar_padding_x);
    let island_width = (bar_width - 2.0 * style.bar_padding_x).max(1.0);

    let column = |metrics: &[IslandMetrics]| {
        let heights: Vec<f64> = metrics.iter().map(|m| column_height(m, style)).collect();
        let total =
            heights.iter().sum::<f64>() + style.island_gap * metrics.len().saturating_sub(1) as f64;
        (heights, total)
    };
    let (top_heights, _) = column(top.metrics);
    let (center_heights, center_total) = column(center.metrics);
    let (bottom_heights, bottom_total) = column(bottom.metrics);

    let mut islands = Vec::new();
    let top_y = style.bar_padding_y;
    let center_y = ((bar_height - center_total) / 2.0).max(style.bar_padding_y);
    let bottom_y = (bar_height - style.bar_padding_y - bottom_total).max(style.bar_padding_y);
    for (region, heights, y) in [
        (&top, &top_heights, top_y),
        (&center, &center_heights, center_y),
        (&bottom, &bottom_heights, bottom_y),
    ] {
        let mut y = y;
        for ((island, metric), &height) in region.islands.iter().zip(region.metrics).zip(heights) {
            islands.push(place_island_vertical(
                style.bar_padding_x,
                y,
                island_width,
                height,
                metric,
                style,
                &island.segments,
            ));
            y += height + style.island_gap;
        }
    }

    ComputedBar {
        width: bar_width.round().max(1.0) as u32,
        height: bar_height.round() as u32,
        islands,
        vertical: true,
    }
}

/// An island's side padding, from its measured width (icon-only islands pad to a square).
fn island_pad_x(metric: &IslandMetrics, style: &BarStyle) -> f64 {
    let gaps = style.segment_gap * metric.segment_widths.len().saturating_sub(1) as f64;
    let inner_w: f64 = metric.segment_widths.iter().sum::<f64>() + gaps;
    (metric.width - inner_w) / 2.0
}

/// The width an island needs with its segments stacked: the widest and its side padding.
fn column_width(metric: &IslandMetrics, style: &BarStyle) -> f64 {
    let widest = metric
        .segment_widths
        .iter()
        .copied()
        .fold(0.0_f64, f64::max);
    widest + 2.0 * island_pad_x(metric, style)
}

/// An island's height with its segments stacked: theirs, the gaps between, and padding.
fn column_height(metric: &IslandMetrics, style: &BarStyle) -> f64 {
    if metric.segment_heights.is_empty() {
        return metric.height;
    }
    let gaps = style.segment_gap * metric.segment_heights.len().saturating_sub(1) as f64;
    metric.segment_heights.iter().sum::<f64>() + gaps + 2.0 * style.island_padding_y
}

fn place_island_vertical(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    metric: &IslandMetrics,
    style: &BarStyle,
    segments: &[Segment],
) -> PlacedIsland {
    let mut seg_y = y + style.island_padding_y;
    let inner_w = (width - 2.0 * island_pad_x(metric, style)).max(1.0);
    let placed_segments = segments
        .iter()
        .zip(metric.segment_widths.iter().zip(&metric.segment_heights))
        .map(|(segment, (&seg_w, &seg_h))| {
            // No wider than the island less its side padding: the painter ellipsizes the rest.
            let seg_w = seg_w.min(inner_w);
            let placed = placed_segment(segment, x + (width - seg_w) / 2.0, seg_y, seg_w, seg_h);
            seg_y += seg_h + style.segment_gap;
            placed
        })
        .collect();
    PlacedIsland {
        x,
        y,
        width,
        height,
        segments: placed_segments,
    }
}

fn placed_segment(segment: &Segment, x: f64, y: f64, width: f64, height: f64) -> PlacedSegment {
    PlacedSegment {
        module_id: segment.module_id.clone(),
        label: segment.label.clone(),
        icon_name: segment.icon_name.clone(),
        display_mode: segment.display_mode,
        events: segment.events.clone(),
        use_markup: segment.use_markup,
        submenu: segment.submenu.clone(),
        tooltip: segment.tooltip.clone(),
        x,
        y,
        width,
        height,
    }
}

fn region_inner_height(
    left: &[IslandMetrics],
    center: &[IslandMetrics],
    right: &[IslandMetrics],
) -> f64 {
    left.iter()
        .chain(center)
        .chain(right)
        .map(|m| m.height)
        .fold(0.0_f64, f64::max)
}

fn row_width(islands: &[IslandMetrics], gap: f64) -> f64 {
    if islands.is_empty() {
        return 0.0;
    }
    let sum: f64 = islands.iter().map(|i| i.width).sum();
    sum + gap * (islands.len().saturating_sub(1) as f64)
}

fn place_row(
    out: &mut Vec<PlacedIsland>,
    mut x: f64,
    style: &BarStyle,
    _bar_height: f64,
    inner_height: f64,
    islands: &[Island],
    metrics: &[IslandMetrics],
) {
    for (island, metric) in islands.iter().zip(metrics) {
        let y = style.bar_padding_y + (inner_height - metric.height) / 2.0;
        let placed = place_island(x, y, metric, style, &island.segments);
        x += metric.width + style.island_gap;
        out.push(placed);
    }
}

fn place_island(
    x: f64,
    y: f64,
    metric: &IslandMetrics,
    style: &BarStyle,
    segments: &[Segment],
) -> PlacedIsland {
    // Derive pad_x from the actual measured width so placement always matches measurement,
    // regardless of whether the island uses text or icon padding.
    let mut seg_x = x + island_pad_x(metric, style);
    let inner_h = metric.height - 2.0 * style.island_padding_y;
    let seg_y = y + style.island_padding_y;

    let widths = if metric.segment_widths.is_empty() {
        vec![0.0]
    } else {
        metric.segment_widths.clone()
    };

    let placed_segments = segments
        .iter()
        .zip(widths.iter())
        .map(|(segment, &seg_w)| {
            let placed = placed_segment(segment, seg_x, seg_y, seg_w, inner_h);
            seg_x += seg_w + style.segment_gap;
            placed
        })
        .collect();

    PlacedIsland {
        x,
        y,
        width: metric.width,
        height: metric.height,
        segments: placed_segments,
    }
}

/// Measure all islands and run the layout pass for `spec` on a bar `length` long: its
/// width at the top or bottom, its height down a side. A side bar is `side_width` wide
/// when its spec sets no width: the width it was first laid out at, so it does not resize
/// (and the compositor re-tile) as its labels change.
///
/// `measure(text, is_markup)` returns `(width, height)` in pixels.  When `is_markup` is true the
/// text contains Pango markup and measurement must use `set_markup`; otherwise `set_text` is used.
pub fn compute_bar(
    spec: &BarSpec,
    length: u32,
    side_width: Option<f64>,
    measure: &impl Fn(&str, bool) -> (f64, f64),
) -> ComputedBar {
    let left_metrics = spec
        .layout
        .left
        .iter()
        .map(|i| measure_island(i, &spec.style, measure))
        .collect::<Vec<_>>();
    let center_metrics = spec
        .layout
        .center
        .iter()
        .map(|i| measure_island(i, &spec.style, measure))
        .collect::<Vec<_>>();
    let right_metrics = spec
        .layout
        .right
        .iter()
        .map(|i| measure_island(i, &spec.style, measure))
        .collect::<Vec<_>>();

    if spec.placement.edge.is_vertical() {
        return layout_column(
            length,
            spec.placement.width.or(side_width),
            &spec.style,
            RegionLayout {
                islands: &spec.layout.left,
                metrics: &left_metrics,
            },
            RegionLayout {
                islands: &spec.layout.center,
                metrics: &center_metrics,
            },
            RegionLayout {
                islands: &spec.layout.right,
                metrics: &right_metrics,
            },
        );
    }
    layout_regions(
        length,
        &spec.style,
        RegionLayout {
            islands: &spec.layout.left,
            metrics: &left_metrics,
        },
        RegionLayout {
            islands: &spec.layout.center,
            metrics: &center_metrics,
        },
        RegionLayout {
            islands: &spec.layout.right,
            metrics: &right_metrics,
        },
    )
}

/// Space between the icon and the label of an [`DisplayMode::IconText`] segment.
pub(crate) fn icon_text_gap(style: &BarStyle) -> f64 {
    abar_gui_ui::icon_text_gap(style.font_size)
}

fn measure_island(
    island: &Island,
    style: &BarStyle,
    measure: &impl Fn(&str, bool) -> (f64, f64),
) -> IslandMetrics {
    // Icon-only islands use the measured text line-height so all islands share the same bar
    // height, and derive their x-padding to make the island square (width == height).
    let all_icon = !island.segments.is_empty()
        && island
            .segments
            .iter()
            .all(|s| s.display_mode == DisplayMode::IconOnly);
    let icon_h = if all_icon {
        measure(" ", false).1
    } else {
        style.font_size
    };
    // pad_x chosen so that a single-icon island is square: font_size + 2*pad_x == island_height.
    // island_height = icon_h + 2*island_padding_y, so pad_x = (icon_h - font_size)/2 + island_padding_y.
    let pad_x = if all_icon {
        (icon_h - style.font_size) / 2.0 + style.island_padding_y
    } else {
        style.island_padding_x
    };

    let mut max_h = 0.0_f64;
    let mut segment_widths = Vec::with_capacity(island.segments.len());
    let mut segment_heights = Vec::with_capacity(island.segments.len());

    for seg in &island.segments {
        let (w, h) = match seg.display_mode {
            DisplayMode::TextOnly => measure(&seg.label, seg.use_markup),
            DisplayMode::IconOnly => (style.font_size, icon_h),
            DisplayMode::IconText => {
                let (w, h) = measure(&seg.label, seg.use_markup);
                (style.font_size + icon_text_gap(style) + w, h)
            }
        };
        max_h = max_h.max(h);
        segment_widths.push(w);
        segment_heights.push(h);
    }

    if island.segments.is_empty() {
        let (_, h) = measure(" ", false);
        max_h = h;
    }

    let gaps = style.segment_gap * segment_widths.len().saturating_sub(1) as f64;
    let inner_w: f64 = segment_widths.iter().sum::<f64>() + gaps;

    IslandMetrics {
        width: inner_w + 2.0 * pad_x,
        height: max_h + 2.0 * style.island_padding_y,
        segment_widths,
        segment_heights,
    }
}

#[cfg(test)]
mod tests;

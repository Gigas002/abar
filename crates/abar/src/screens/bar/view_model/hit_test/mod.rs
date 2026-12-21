//! The segment under the pointer, and the command a click or wheel step runs there.

use abar_core::PointerAction;

use super::layout::{ComputedBar, PlacedSegment};

fn point_in_rect(x: f64, y: f64, rx: f64, ry: f64, rw: f64, rh: f64) -> bool {
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

/// Return `(island_index, segment_index)` of the segment under `(x, y)`, if any.
pub fn segment_coords_at(computed: &ComputedBar, x: f64, y: f64) -> Option<(usize, usize)> {
    for (island_idx, island) in computed.islands.iter().enumerate() {
        if !point_in_rect(x, y, island.x, island.y, island.width, island.height) {
            continue;
        }
        for (seg_idx, seg) in island.segments.iter().enumerate() {
            if point_in_rect(x, y, seg.x, seg.y, seg.width, seg.height) {
                return Some((island_idx, seg_idx));
            }
        }
        if let Some(seg_idx) = island
            .segments
            .iter()
            .position(|s| x >= s.x && x < s.x + s.width)
        {
            return Some((island_idx, seg_idx));
        }
    }
    None
}

/// Return the segment under `(x, y)` in bar surface coordinates, if any.
pub fn hit_test(computed: &ComputedBar, x: f64, y: f64) -> Option<&PlacedSegment> {
    for island in &computed.islands {
        if !point_in_rect(x, y, island.x, island.y, island.width, island.height) {
            continue;
        }

        for segment in &island.segments {
            if point_in_rect(x, y, segment.x, segment.y, segment.width, segment.height) {
                return Some(segment);
            }
        }

        if let Some(segment) = island
            .segments
            .iter()
            .find(|s| x >= s.x && x < s.x + s.width)
        {
            return Some(segment);
        }
    }
    None
}

/// The command `action` runs on the segment under `(x, y)`, if it has one.
pub fn command_at(computed: &ComputedBar, x: f64, y: f64, action: PointerAction) -> Option<&str> {
    hit_test(computed, x, y)?.events.command_for(action)
}

#[cfg(test)]
mod tests;

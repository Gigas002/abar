//! Where a bar sits ([`Placement`]: a screen edge and a layer-shell layer) and what that
//! means for the protocol: the layer surface's anchors and size, and which way a popup
//! opens from the bar.

use smithay_client_toolkit::shell::wlr_layer::{Anchor, Layer as ShellLayer};
use wayland_protocols::xdg::shell::client::xdg_positioner::{
    Anchor as PopupAnchor, ConstraintAdjustment, Gravity,
};

use crate::PopupKind;

#[cfg(test)]
mod tests;

/// The screen edge a bar runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edge {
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

impl Edge {
    /// Whether the bar runs down a side (its thickness is its width).
    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// The layer-shell layer a bar is drawn in, from the bottom up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layer {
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

/// Where the bars go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Placement {
    /// The edge.
    pub edge: Edge,
    /// The layer.
    pub layer: Layer,
}

/// A rectangle on a bar, in its logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

pub(crate) fn shell_layer(layer: Layer) -> ShellLayer {
    match layer {
        Layer::Background => ShellLayer::Background,
        Layer::Bottom => ShellLayer::Bottom,
        Layer::Top => ShellLayer::Top,
        Layer::Overlay => ShellLayer::Overlay,
    }
}

/// The edges a bar is anchored to: its own, and the two it spans between.
pub(crate) fn anchors(edge: Edge) -> Anchor {
    match edge {
        Edge::Top => Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
        Edge::Bottom => Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
        Edge::Left => Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM,
        Edge::Right => Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM,
    }
}

/// The layer surface's requested size for a bar `thickness` thick: the compositor fills in
/// the length (0).
pub(crate) fn surface_size(edge: Edge, thickness: u32) -> (u32, u32) {
    if edge.is_vertical() {
        (thickness, 0)
    } else {
        (0, thickness)
    }
}

/// A bar's thickness, of its `width` × `height`.
pub(crate) fn thickness(edge: Edge, (width, height): (u32, u32)) -> u32 {
    if edge.is_vertical() { width } else { height }
}

/// The rectangle a popup hangs off: `anchor`'s span along the bar, in whole pixels at least
/// one long, across the bar's full `thickness`.
pub(crate) fn anchor_rect(edge: Edge, anchor: Rect, thickness: u32) -> (i32, i32, i32, i32) {
    let span = |start: f64, len: f64| (start.floor() as i32, (len.ceil() as i32).max(1));
    if edge.is_vertical() {
        let (y, h) = span(anchor.y, anchor.height);
        (0, y, thickness as i32, h)
    } else {
        let (x, w) = span(anchor.x, anchor.width);
        (x, 0, w, thickness as i32)
    }
}

/// Which way a popup opens from a bar on `edge`: away from the edge, a tooltip centred on
/// its anchor, a menu aligned with its anchor's start; the compositor slides it along the
/// bar or flips it when it would leave the output.
pub(crate) fn direction(
    edge: Edge,
    kind: PopupKind,
) -> (PopupAnchor, Gravity, ConstraintAdjustment) {
    let along_x = ConstraintAdjustment::SlideX | ConstraintAdjustment::FlipY;
    let along_y = ConstraintAdjustment::SlideY | ConstraintAdjustment::FlipX;
    match (edge, kind) {
        (Edge::Top, PopupKind::Tooltip) => (PopupAnchor::Bottom, Gravity::Bottom, along_x),
        (Edge::Top, PopupKind::Menu) => (PopupAnchor::BottomLeft, Gravity::BottomRight, along_x),
        (Edge::Bottom, PopupKind::Tooltip) => (PopupAnchor::Top, Gravity::Top, along_x),
        (Edge::Bottom, PopupKind::Menu) => (PopupAnchor::TopLeft, Gravity::TopRight, along_x),
        (Edge::Left, PopupKind::Tooltip) => (PopupAnchor::Right, Gravity::Right, along_y),
        (Edge::Left, PopupKind::Menu) => (PopupAnchor::TopRight, Gravity::BottomRight, along_y),
        (Edge::Right, PopupKind::Tooltip) => (PopupAnchor::Left, Gravity::Left, along_y),
        (Edge::Right, PopupKind::Menu) => (PopupAnchor::TopLeft, Gravity::BottomLeft, along_y),
    }
}

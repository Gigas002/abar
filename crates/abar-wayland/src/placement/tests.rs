use super::*;

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_bar_spans_between_the_edges_beside_its_own() {
    assert_eq!(
        anchors(Edge::Top),
        Anchor::TOP | Anchor::LEFT | Anchor::RIGHT
    );
    assert_eq!(
        anchors(Edge::Bottom),
        Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
    );
    assert_eq!(
        anchors(Edge::Left),
        Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM
    );
    assert_eq!(
        anchors(Edge::Right),
        Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM
    );
}

#[test]
fn the_compositor_fills_in_the_length() {
    assert_eq!(surface_size(Edge::Top, 30), (0, 30));
    assert_eq!(surface_size(Edge::Bottom, 30), (0, 30));
    assert_eq!(surface_size(Edge::Left, 48), (48, 0));
    assert_eq!(surface_size(Edge::Right, 48), (48, 0));
    assert_eq!(thickness(Edge::Bottom, (1280, 30)), 30);
    assert_eq!(thickness(Edge::Right, (48, 720)), 48);
}

#[test]
fn a_popup_hangs_off_its_anchor_s_whole_pixels_across_the_bar() {
    assert_eq!(
        anchor_rect(Edge::Top, rect(10.4, 4.0, 49.8, 20.0), 30),
        (10, 0, 50, 30)
    );
    assert_eq!(
        anchor_rect(Edge::Bottom, rect(0.0, 0.0, 0.0, 0.0), 30),
        (0, 0, 1, 30),
        "never empty"
    );
    assert_eq!(
        anchor_rect(Edge::Left, rect(6.0, 100.2, 36.0, 19.5), 48),
        (0, 100, 48, 20)
    );
}

#[test]
fn popups_open_away_from_the_bar_s_edge() {
    let (anchor, gravity, _) = direction(Edge::Top, PopupKind::Tooltip);
    assert_eq!((anchor, gravity), (PopupAnchor::Bottom, Gravity::Bottom));
    let (anchor, gravity, _) = direction(Edge::Bottom, PopupKind::Menu);
    assert_eq!((anchor, gravity), (PopupAnchor::TopLeft, Gravity::TopRight));
    let (anchor, gravity, adjust) = direction(Edge::Left, PopupKind::Tooltip);
    assert_eq!((anchor, gravity), (PopupAnchor::Right, Gravity::Right));
    assert_eq!(
        adjust,
        ConstraintAdjustment::SlideY | ConstraintAdjustment::FlipX
    );
    let (anchor, gravity, _) = direction(Edge::Right, PopupKind::Menu);
    assert_eq!(
        (anchor, gravity),
        (PopupAnchor::TopLeft, Gravity::BottomLeft)
    );
}

#[test]
fn layers_map_to_the_layer_shell_s() {
    assert_eq!(shell_layer(Layer::Background), ShellLayer::Background);
    assert_eq!(shell_layer(Layer::Bottom), ShellLayer::Bottom);
    assert_eq!(shell_layer(Layer::Top), ShellLayer::Top);
    assert_eq!(shell_layer(Layer::Overlay), ShellLayer::Overlay);
    assert_eq!(Placement::default().edge, Edge::Top);
    assert_eq!(Placement::default().layer, Layer::Top);
}

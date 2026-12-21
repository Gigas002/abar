use super::*;

#[test]
fn a_segment_shows_its_label_or_its_icon() {
    let text = Segment::new("clock", "12:00");
    assert_eq!(
        (text.module_id.as_str(), text.label.as_str()),
        ("clock", "12:00")
    );
    assert_eq!(
        (text.display_mode, text.icon_name),
        (DisplayMode::TextOnly, None)
    );
    assert!(!text.use_markup && text.submenu.is_empty() && text.tooltip.is_none());

    let icon = Segment::icon_only("power", "system-shutdown");
    assert_eq!(
        icon.label, "power",
        "the name stands in when the icon is missing"
    );
    assert_eq!(icon.icon_name.as_deref(), Some("system-shutdown"));
    assert_eq!(icon.display_mode, DisplayMode::IconOnly);

    assert!(Segment::new("m", "<b>x</b>").with_markup().use_markup);
}

#[test]
fn events_hand_out_their_commands() {
    let events = SegmentEvents {
        on_left_click: Some("l".into()),
        on_right_click: Some("r".into()),
        on_middle_click: None,
        on_scroll_up: Some("u".into()),
        on_scroll_down: Some("d".into()),
    };
    assert_eq!(events.on_left_click(), Some("l"));
    assert_eq!(events.on_right_click(), Some("r"));
    assert_eq!(events.on_middle_click(), None);
    assert_eq!(events.on_scroll_up(), Some("u"));
    assert_eq!(events.on_scroll_down(), Some("d"));
}

#[test]
fn a_spec_holds_what_it_was_given() {
    let colors = BarColors {
        background: [1, 2, 3, 4],
        ..BarColors::default()
    };
    let spec = BarSpec::new(colors, BarStyle::default(), BarLayout::default());
    assert_eq!(spec.colors, colors);
    assert_eq!(spec.style.font_name, "sans-serif");
    assert_eq!(spec.style.font_size, 14.0);
    assert!(spec.layout.left.is_empty());
}

#[test]
fn a_bar_is_at_the_top_unless_placed() {
    let spec = BarSpec::new(
        BarColors::default(),
        BarStyle::default(),
        BarLayout::default(),
    );
    assert_eq!(spec.placement.edge, BarEdge::Top);
    assert_eq!(spec.placement.layer, BarLayer::Top);
    assert!(!spec.placement.edge.is_vertical());
    let placed = spec.with_placement(BarPlacement {
        edge: BarEdge::Left,
        layer: BarLayer::Overlay,
        width: Some(40.0),
    });
    assert!(placed.placement.edge.is_vertical());
    assert!(BarEdge::Right.is_vertical());
    assert!(!BarEdge::Bottom.is_vertical());
}

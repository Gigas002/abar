use super::Config;
use super::events_for_module;

fn parse(raw: &str) -> Config {
    toml::from_str(raw).expect("config should parse")
}

const EXAMPLE_CONFIG: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/config.toml"
));

#[test]
fn events_for_module_reads_builtin_and_custom_tables() {
    let cfg = parse(EXAMPLE_CONFIG);
    assert_eq!(
        events_for_module(&cfg, "clock").on_left_click.as_deref(),
        Some("$TERMINAL -e calendar-tui")
    );
    assert_eq!(
        events_for_module(&cfg, "system_info")
            .on_left_click
            .as_deref(),
        Some("$TERMINAL -e btm")
    );
    assert!(
        events_for_module(&cfg, "workspaces")
            .on_left_click
            .is_none()
    );
}

#[test]
fn every_segment_takes_its_module_s_events() {
    let cfg = parse(EXAMPLE_CONFIG);
    let mut layout = libabar::BarLayout {
        left: vec![libabar::Island {
            segments: vec![
                libabar::Segment::new("clock", "clock"),
                libabar::Segment::new("nothing-configured", "x"),
            ],
        }],
        ..libabar::BarLayout::default()
    };
    layout.left[0].segments[1].events.on_left_click = Some("stale".into());
    super::apply_module_events(&mut layout, &cfg);
    assert_eq!(
        layout.left[0].segments[0].events,
        events_for_module(&cfg, "clock")
    );
    assert_eq!(
        layout.left[0].segments[1].events,
        libabar::SegmentEvents::default()
    );
}

mod tooltip {
    use crate::modules::tray::ipc::{MinimalTrayItem, TrayItemStatus};
    use crate::modules::tray::tooltip;

    fn item(title: Option<&str>, tip: Option<&str>, desc: Option<&str>) -> MinimalTrayItem {
        MinimalTrayItem {
            app_id: "a".into(),
            title: title.map(Into::into),
            status: TrayItemStatus::Active,
            icon_handle: None,
            tooltip_title: tip.map(Into::into),
            tooltip_description: desc.map(Into::into),
            icon_theme_path: None,
        }
    }

    #[test]
    fn title_over_description() {
        let t = tooltip(&item(
            Some("App"),
            Some("Network"),
            Some("Connected to home"),
        ));
        assert_eq!(t.as_deref(), Some("Network\nConnected to home"));
    }

    #[test]
    fn the_title_stands_in_for_an_empty_tooltip_title() {
        assert_eq!(
            tooltip(&item(Some("App"), Some(" "), None)).as_deref(),
            Some("App")
        );
        assert_eq!(tooltip(&item(None, None, None)), None);
    }

    #[test]
    fn description_markup_is_removed() {
        let t = tooltip(&item(
            None,
            Some("Mail"),
            Some("<b>3</b> unread<br/>from &lt;bob&gt; &amp; <i>alice</i>"),
        ));
        assert_eq!(t.as_deref(), Some("Mail\n3 unread\nfrom <bob> & alice"));
    }
}

mod layout {
    use crate::model::{BarLayout, Island, Segment, SegmentEvents};
    use crate::modules::tray::ipc::{MinimalTrayItem, TrayItemStatus};
    use crate::modules::tray::{TrayConfig, TrayLayout};

    fn item(app_id: &str, status: TrayItemStatus) -> MinimalTrayItem {
        MinimalTrayItem {
            app_id: app_id.into(),
            title: Some(format!("{app_id} title")),
            status,
            icon_handle: None,
            tooltip_title: None,
            tooltip_description: None,
            icon_theme_path: None,
        }
    }

    fn bar() -> BarLayout {
        BarLayout {
            right: vec![
                Island {
                    segments: vec![Segment::new("clock", "c")],
                },
                Island {
                    segments: vec![Segment::new("kb", "k"), Segment::new("tray", "tray")],
                },
            ],
            ..BarLayout::default()
        }
    }

    fn tray(feed_id: bool) -> TrayLayout {
        TrayLayout::new(&TrayConfig {
            exec: None,
            feed_id,
            events: SegmentEvents {
                on_left_click: Some("menu".into()),
                ..SegmentEvents::default()
            },
            ..TrayConfig::default()
        })
    }

    fn ids(bar: &BarLayout) -> Vec<&str> {
        bar.right[1]
            .segments
            .iter()
            .map(|s| s.module_id.as_str())
            .collect()
    }

    #[test]
    fn visible_items_take_the_tray_s_place() {
        let mut bar = bar();
        let mut tray = tray(false);
        let items = vec![
            item("a", TrayItemStatus::Active),
            item("hidden", TrayItemStatus::Passive),
            item("b", TrayItemStatus::NeedsAttention),
        ];
        assert!(tray.apply(&mut bar, items.clone(), |i| {
            (i.app_id == "a").then(|| "a-icon".into())
        }));
        assert_eq!(ids(&bar), ["kb", "tray:a", "tray:b"]);
        let a = &bar.right[1].segments[1];
        assert_eq!(a.icon_name.as_deref(), Some("a-icon"));
        assert_eq!(
            bar.right[1].segments[2].label, "b title",
            "no icon: the title"
        );
        assert_eq!(a.events.on_left_click.as_deref(), Some("menu"));
        assert!(!tray.apply(&mut bar, items, |i| {
            (i.app_id == "a").then(|| "a-icon".into())
        }));
    }

    #[test]
    fn feed_id_appends_the_quoted_app_id() {
        let mut bar = bar();
        tray(true).apply(&mut bar, vec![item("it's", TrayItemStatus::Active)], |_| {
            None
        });
        let events = &bar.right[1].segments[1].events;
        assert_eq!(events.on_left_click.as_deref(), Some(r"menu 'it'\''s'"));
        assert_eq!(events.on_right_click, None, "unset stays unset");
    }

    #[test]
    fn an_empty_update_keeps_the_slot_for_the_next() {
        let mut bar = bar();
        let mut tray = tray(false);
        tray.apply(&mut bar, vec![item("a", TrayItemStatus::Active)], |_| None);
        assert!(tray.apply(&mut bar, Vec::new(), |_| None));
        assert_eq!(ids(&bar), ["kb"]);
        assert!(tray.apply(&mut bar, vec![item("b", TrayItemStatus::Active)], |_| None));
        assert_eq!(ids(&bar), ["kb", "tray:b"]);
    }

    #[test]
    fn a_bar_without_a_tray_takes_no_items() {
        let mut bar = BarLayout::default();
        assert!(!tray(false).apply(&mut bar, vec![item("a", TrayItemStatus::Active)], |_| None));
        assert!(bar.right.is_empty());
    }
}

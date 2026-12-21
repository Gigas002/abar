use super::{Layout, LayoutEntry};

#[test]
fn to_bar_layout_uses_builtin_segment_labels() {
    let layout = Layout {
        left: Some(vec![LayoutEntry::Module("keyboard".into())]),
        center: Some(vec![LayoutEntry::Module("workspaces".into())]),
        right: Some(vec![LayoutEntry::Module("clock".into())]),
    };
    let bar = layout.to_bar_layout(None);
    assert_eq!(bar.left[0].segments[0].label, "kb");
    assert_eq!(bar.center[0].segments[0].label, "ws");
    assert_eq!(bar.right[0].segments[0].label, "clock");
}

#[test]
fn to_bar_layout_nested_group_is_one_island() {
    let layout = Layout {
        right: Some(vec![LayoutEntry::Group(vec![
            "tray".into(),
            "clock".into(),
        ])]),
        ..Layout::default()
    };
    let bar = layout.to_bar_layout(None);
    assert_eq!(bar.right.len(), 1);
    assert_eq!(bar.right[0].segments.len(), 2);
    assert_eq!(bar.right[0].segments[0].module_id, "tray");
    assert_eq!(bar.right[0].segments[0].label, "tray");
    assert_eq!(bar.right[0].segments[1].label, "clock");
}

#[test]
fn layout_module_names_in_order() {
    let layout = Layout {
        left: Some(vec![LayoutEntry::Module("a".into())]),
        center: Some(vec![LayoutEntry::Group(vec!["b".into(), "c".into()])]),
        right: Some(vec![LayoutEntry::Module("d".into())]),
    };
    assert_eq!(layout.module_names_in_order(), vec!["a", "b", "c", "d"]);
}

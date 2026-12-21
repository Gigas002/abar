use super::*;

fn spec(anchor_x: f64, anchor_right: f64) -> PopupSpec {
    PopupSpec {
        kind: PopupKind::Tooltip,
        anchor_x,
        anchor_right,
        width: 100,
        height: 40,
    }
}

#[test]
fn a_popup_hangs_under_its_anchor_s_whole_columns() {
    assert_eq!(anchor_rect(&spec(10.4, 60.2), 30), (10, 0, 50, 30));
    assert_eq!(
        anchor_rect(&spec(0.0, 0.0), 30),
        (0, 0, 1, 30),
        "never empty"
    );
    assert_eq!(anchor_rect(&spec(5.0, 5.5), 1), (5, 0, 1, 1));
}

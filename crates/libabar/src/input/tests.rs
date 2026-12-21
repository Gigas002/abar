use super::PointerAction;
use crate::model::SegmentEvents;

#[test]
fn each_action_runs_its_own_command() {
    let events = SegmentEvents {
        on_left_click: Some("l".into()),
        on_right_click: Some("r".into()),
        on_middle_click: Some("m".into()),
        on_scroll_up: Some("u".into()),
        on_scroll_down: None,
    };
    assert_eq!(events.command_for(PointerAction::LeftClick), Some("l"));
    assert_eq!(events.command_for(PointerAction::RightClick), Some("r"));
    assert_eq!(events.command_for(PointerAction::MiddleClick), Some("m"));
    assert_eq!(events.command_for(PointerAction::ScrollUp), Some("u"));
    assert_eq!(events.command_for(PointerAction::ScrollDown), None);
}

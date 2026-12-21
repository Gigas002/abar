use crate::model::SegmentEvents;

/// Pointer interaction mapped from Wayland button / scroll events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerAction {
    /// The left button pressed.
    LeftClick,
    /// The right button pressed.
    RightClick,
    /// The middle button pressed.
    MiddleClick,
    /// One wheel notch up.
    ScrollUp,
    /// One wheel notch down.
    ScrollDown,
}

impl SegmentEvents {
    /// The command `action` runs, if one is set.
    pub fn command_for(&self, action: PointerAction) -> Option<&str> {
        match action {
            PointerAction::LeftClick => self.on_left_click(),
            PointerAction::RightClick => self.on_right_click(),
            PointerAction::MiddleClick => self.on_middle_click(),
            PointerAction::ScrollUp => self.on_scroll_up(),
            PointerAction::ScrollDown => self.on_scroll_down(),
        }
    }
}

#[cfg(test)]
mod tests;

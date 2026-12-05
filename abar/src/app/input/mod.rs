//! A click or a wheel step on the bar: the command of the segment under the pointer.

use libabar::PointerAction;

use super::layout::ComputedBar;

#[cfg(test)]
mod tests;

/// Hit-test `(x, y)` and spawn the configured shell command without blocking the caller.
pub fn dispatch_pointer_action(computed: &ComputedBar, x: f64, y: f64, action: PointerAction) {
    let Some(segment) = super::hit_test::hit_test(computed, x, y) else {
        return;
    };
    let Some(command) = segment.events.command_for(action) else {
        return;
    };
    libabar::spawn::spawn_shell_command(command);
}

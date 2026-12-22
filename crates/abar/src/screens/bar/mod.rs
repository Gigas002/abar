//! The bar's state: each output's bar and where its segments landed, the segment hovered
//! and pressed, the tooltip (pending or shown) and the open menu. Events from the
//! compositor come in; what to paint, open, close or run goes out as [`Request`]s, which
//! the loop carries out in order.

use std::time::{Duration, Instant};

use abar_core::PointerAction;
use abar_core::model::{BarSpec, SubmenuItemConfig};
use abar_core::modules::{ModuleUpdate, Pending, apply_update};
use abar_gui_ui::IconCache;
use abar_wayland::{BarId, Button, Event, PopupId, Rect, Target};
use tracing::debug;

use self::view_model::{ComputedBar, PlacedSegment};

pub mod view;
pub mod view_model;

/// Where `segment` is on its bar.
fn rect_of(segment: &PlacedSegment) -> Rect {
    Rect {
        x: segment.x,
        y: segment.y,
        width: segment.width,
        height: segment.height,
    }
}

#[cfg(test)]
mod tests;

/// How long the pointer rests on a segment before its tooltip shows.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);

/// The clock module, which a right click and the wheel cycle.
pub trait ClockControl {
    /// Cycles the clock for `action` (the wheel: timezones; a right click: formats);
    /// its new label when it changed, `None` when there is no clock or nothing to cycle.
    fn cycle(&mut self, action: PointerAction) -> Option<String>;
}

/// What the loop does for the bar, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Lay out and paint `bar` at its width (when the compositor sized it); on failure log
    /// `failure`, and stop when `fatal`.
    Paint {
        /// The bar.
        bar: BarId,
        /// The warning on failure.
        failure: &'static str,
        /// Whether a failure stops abar.
        fatal: bool,
    },
    /// Repaint every painted bar; on the first failure stop repainting and log `failure`.
    PaintAll {
        /// The warning on failure.
        failure: &'static str,
    },
    /// Run what `action` does where the pointer is ([`BarScreen::pointer_action`]).
    Pointer(PointerAction),
    /// Open a tooltip with `lines` off `bar`'s segment at `anchor`, then tell
    /// [`BarScreen::tooltip_opened`].
    OpenTooltip {
        /// The bar.
        bar: BarId,
        /// Its lines.
        lines: Vec<String>,
        /// The segment.
        anchor: Rect,
    },
    /// Open a menu of `items` off `bar`'s segment at `anchor`, then tell
    /// [`BarScreen::menu_opened`].
    OpenMenu {
        /// The bar.
        bar: BarId,
        /// Its items.
        items: Vec<SubmenuItemConfig>,
        /// The segment.
        anchor: Rect,
    },
    /// Paint the shown tooltip; log `failure` if it fails.
    PaintTooltip {
        /// The warning on failure.
        failure: &'static str,
    },
    /// Paint the open menu; log `failure` if it fails.
    PaintMenu {
        /// The warning on failure.
        failure: &'static str,
    },
    /// Close a popup.
    ClosePopup(PopupId),
    /// Run a shell command.
    Run(String),
}

/// A shown tooltip: a popup under its segment that takes no input and goes away when
/// the pointer moves off the segment.
#[derive(Debug, Clone, PartialEq)]
pub struct Tooltip {
    /// The popup.
    pub popup: PopupId,
    /// Its lines.
    pub lines: Vec<String>,
    /// A line's height, logical.
    pub line_height: f64,
    /// Its width, logical.
    pub width: u32,
}

/// An open menu: the compositor closes it when the user clicks anywhere else.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    /// The popup.
    pub popup: PopupId,
    /// Its items.
    pub items: Vec<SubmenuItemConfig>,
    /// The item under the pointer.
    pub hovered: Option<usize>,
    /// An item's height, logical.
    pub item_height: f64,
    /// Its width, logical.
    pub width: u32,
}

/// The segments a bar shows hovered and pressed, as `(island, segment)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Highlight {
    /// Under the pointer.
    pub hovered: Option<(usize, usize)>,
    /// Being pressed.
    pub pressed: Option<(usize, usize)>,
}

#[derive(Debug, Default)]
struct PointerState {
    /// The bar the pointer is currently over, if any.
    active_bar: Option<BarId>,
    x: f64,
    y: f64,
    /// `(island_index, segment_index)` of the segment currently under the pointer.
    hovered: Option<(usize, usize)>,
    /// `(island_index, segment_index)` of the segment being pressed.
    pressed: Option<(usize, usize)>,
    /// True when the pointer is over the open menu.
    on_menu: bool,
    menu_x: f64,
    menu_y: f64,
    /// When to show the tooltip of `(bar, (island, segment))`.
    tooltip_due: Option<(Instant, BarId, (usize, usize))>,
}

/// A bar the compositor sized: its logical length along its edge (the width of a top or
/// bottom bar, the height of a side one) and where its segments landed.
#[derive(Debug)]
struct BarView {
    id: BarId,
    length: u32,
    computed: Option<ComputedBar>,
    /// A side bar's width from its first layout, kept so it does not resize (and the
    /// compositor re-tile its windows) whenever a label changes.
    side_width: Option<f64>,
}

/// The bar's state.
pub struct BarScreen {
    spec: BarSpec,
    bars: Vec<BarView>,
    pointer: PointerState,
    tooltip: Option<Tooltip>,
    menu: Option<Menu>,
    #[cfg(feature = "tray")]
    tray: Option<abar_core::modules::tray::TrayLayout>,
}

impl BarScreen {
    /// The bar `spec` describes, on no output yet; `tray` when the tray is on it.
    pub fn new(
        spec: BarSpec,
        #[cfg(feature = "tray")] tray: Option<abar_core::modules::tray::TrayLayout>,
    ) -> Self {
        Self {
            spec,
            bars: Vec::new(),
            pointer: PointerState::default(),
            tooltip: None,
            menu: None,
            #[cfg(feature = "tray")]
            tray,
        }
    }

    /// The bar's model, as updated so far.
    pub fn spec(&self) -> &BarSpec {
        &self.spec
    }

    /// The logical length of `bar` along its edge, once the compositor sized it.
    pub fn length(&self, bar: BarId) -> Option<u32> {
        self.view(bar).map(|v| v.length)
    }

    /// Whether `bar` was painted.
    pub fn painted(&self, bar: BarId) -> bool {
        self.computed(bar).is_some()
    }

    /// The segments to show hovered and pressed on `bar`: only the bar under the pointer
    /// shows them.
    pub fn highlight(&self, bar: BarId) -> Highlight {
        if self.pointer.active_bar == Some(bar) {
            Highlight {
                hovered: self.pointer.hovered,
                pressed: self.pointer.pressed,
            }
        } else {
            Highlight::default()
        }
    }

    /// The width `bar` keeps down a side when the config sets none: its first layout's.
    pub fn side_width(&self, bar: BarId) -> Option<f64> {
        self.view(bar)?.side_width
    }

    /// `bar` was laid out as `computed` to be painted.
    pub fn laid_out(&mut self, bar: BarId, computed: ComputedBar) {
        if let Some(view) = self.bars.iter_mut().find(|b| b.id == bar) {
            if computed.vertical && view.side_width.is_none() {
                view.side_width = Some(f64::from(computed.width));
            }
            view.computed = Some(computed);
        }
    }

    /// The shown tooltip.
    pub fn tooltip(&self) -> Option<&Tooltip> {
        self.tooltip.as_ref()
    }

    /// The open menu.
    pub fn menu(&self) -> Option<&Menu> {
        self.menu.as_ref()
    }

    /// The tooltip opened for [`Request::OpenTooltip`].
    pub fn tooltip_opened(&mut self, tooltip: Tooltip) {
        self.tooltip = Some(tooltip);
    }

    /// The menu opened for [`Request::OpenMenu`].
    pub fn menu_opened(&mut self, menu: Menu) {
        self.menu = Some(menu);
    }

    /// How long until a pending tooltip is due, from `now`.
    pub fn tooltip_timeout(&self, now: Instant) -> Option<Duration> {
        self.pointer
            .tooltip_due
            .map(|(due, ..)| due.saturating_duration_since(now))
    }

    /// `bar` is going away (its output left, or the compositor closed it).
    pub fn bar_gone(&mut self, bar: BarId) -> Vec<Request> {
        let mut out = Vec::new();
        self.hide_tooltip(&mut out);
        self.bars.retain(|b| b.id != bar);
        if self.pointer.active_bar == Some(bar) {
            self.pointer.active_bar = None;
            self.pointer.hovered = None;
            self.pointer.pressed = None;
        }
        out
    }

    /// What `event` changes, as requests. A bar's going away is [`bar_gone`](Self::bar_gone).
    pub fn handle(&mut self, event: Event, now: Instant) -> Vec<Request> {
        let mut out = Vec::new();
        match event {
            Event::Configure { bar, width, height } => {
                let length = if self.spec.placement.edge.is_vertical() {
                    height
                } else {
                    width
                }
                .max(1);
                match self.bars.iter_mut().find(|b| b.id == bar) {
                    Some(view) => view.length = length,
                    None => self.bars.push(BarView {
                        id: bar,
                        length,
                        computed: None,
                        side_width: None,
                    }),
                }
                out.push(Request::Paint {
                    bar,
                    failure: "configure handling failed",
                    fatal: true,
                });
            }
            Event::Rescaled { bar } => {
                if self.painted(bar) {
                    out.push(Request::Paint {
                        bar,
                        failure: "repaint for a new scale failed",
                        fatal: false,
                    });
                }
            }
            Event::BarGone { bar, .. } => out = self.bar_gone(bar),
            Event::Enter { target, x, y } => {
                self.pointer.active_bar = match target {
                    Target::Bar(bar) => Some(bar),
                    _ => None,
                };
                self.pointer.on_menu = self.is_menu(target);
                if self.pointer.on_menu {
                    self.pointer.menu_x = x;
                    self.pointer.menu_y = y;
                    self.update_menu_hover(&mut out);
                } else if self.pointer.active_bar.is_some() {
                    self.pointer.x = x;
                    self.pointer.y = y;
                    self.update_hover(now, &mut out);
                }
            }
            Event::Leave { target } => {
                if let Target::Bar(bar) = target {
                    self.pointer.active_bar = None;
                    self.clear_interaction(bar, &mut out);
                }
                if self.is_menu(target) {
                    self.pointer.on_menu = false;
                    if let Some(menu) = self.menu.as_mut()
                        && menu.hovered.is_some()
                    {
                        menu.hovered = None;
                        out.push(Request::PaintMenu {
                            failure: "submenu leave repaint failed",
                        });
                    }
                }
            }
            Event::Motion { x, y } => {
                if self.pointer.on_menu {
                    self.pointer.menu_x = x;
                    self.pointer.menu_y = y;
                    self.update_menu_hover(&mut out);
                } else {
                    self.pointer.x = x;
                    self.pointer.y = y;
                    self.update_hover(now, &mut out);
                }
            }
            Event::Button { button, pressed } => self.on_button(button, pressed, &mut out),
            Event::Scroll { steps } => {
                let action = if steps < 0 {
                    PointerAction::ScrollUp
                } else {
                    PointerAction::ScrollDown
                };
                for _ in 0..steps.unsigned_abs() {
                    out.push(Request::Pointer(action));
                }
            }
            // Esc closes any open menu.
            Event::Escape => self.close_menu(&mut out),
            Event::PopupConfigure { popup } => {
                if self.is_tooltip(popup) {
                    out.push(Request::PaintTooltip {
                        failure: "popup configure repaint failed",
                    });
                } else {
                    out.push(Request::PaintMenu {
                        failure: "popup configure repaint failed",
                    });
                }
            }
            Event::PopupDone { popup } => {
                if self.is_tooltip(popup) {
                    self.hide_tooltip(&mut out);
                } else {
                    debug!("submenu dismissed");
                    self.close_menu(&mut out);
                }
            }
        }
        out
    }

    /// What `action` does where the pointer is: cycle the clock, open or close a menu,
    /// or run the segment's command.
    pub fn pointer_action(
        &mut self,
        action: PointerAction,
        clock: &mut dyn ClockControl,
    ) -> Vec<Request> {
        let mut out = Vec::new();
        let Some(bar) = self.pointer.active_bar else {
            return out;
        };
        let Some(computed) = self.computed(bar) else {
            return out;
        };
        let (x, y) = (self.pointer.x, self.pointer.y);

        // On the clock, scrolling cycles timezones and a right click cycles
        // formats (when more than one is configured).
        let on_clock = view_model::hit_test(computed, x, y).is_some_and(|s| s.module_id == "clock");
        let cycles = matches!(
            action,
            PointerAction::ScrollUp | PointerAction::ScrollDown | PointerAction::RightClick
        );
        if on_clock
            && cycles
            && let Some(label) = clock.cycle(action)
        {
            self.set_module(ModuleUpdate::text("clock", label), &mut |_| false);
            out.push(Request::PaintAll {
                failure: "clock update repaint failed",
            });
            return out;
        }

        let Some(computed) = self.computed(bar) else {
            return out;
        };
        // A left click on a segment with a submenu opens or closes it instead of running
        // on_left_click.
        if action == PointerAction::LeftClick {
            let submenu =
                view_model::segment_coords_at(computed, x, y).and_then(|(island_idx, seg_idx)| {
                    let seg = &computed.islands[island_idx].segments[seg_idx];
                    (!seg.submenu.is_empty()).then(|| (seg.submenu.clone(), rect_of(seg)))
                });
            if let Some((items, anchor)) = submenu {
                if self.menu.is_some() {
                    self.close_menu(&mut out);
                } else {
                    self.hide_tooltip(&mut out);
                    out.push(Request::OpenMenu { bar, items, anchor });
                }
                return out;
            }
        }

        if let Some(command) = view_model::command_at(computed, x, y, action) {
            out.push(Request::Run(command.to_owned()));
        }
        out
    }

    /// The pending tooltip, once due at `now`.
    pub fn due_tooltip(&mut self, now: Instant) -> Vec<Request> {
        let Some((due, bar, (island_idx, seg_idx))) = self.pointer.tooltip_due else {
            return Vec::new();
        };
        if now < due {
            return Vec::new();
        }
        self.pointer.tooltip_due = None;
        if self.menu.is_some() || self.pointer.active_bar != Some(bar) {
            return Vec::new();
        }
        let Some((text, anchor)) = self
            .computed(bar)
            .and_then(|c| c.islands.get(island_idx)?.segments.get(seg_idx))
            .and_then(|seg| Some((seg.tooltip.clone()?, rect_of(seg))))
        else {
            return Vec::new();
        };
        let lines: Vec<String> = text.lines().map(str::to_owned).collect();
        if lines.is_empty() {
            return Vec::new();
        }
        vec![Request::OpenTooltip { bar, lines, anchor }]
    }

    /// Takes in what the modules posted; whether anything visible changed. A script's
    /// icon shows when `icons` finds it; a tray item's comes from
    /// `widgets::tray_icon`.
    pub fn apply(&mut self, pending: Pending, icons: &mut IconCache) -> bool {
        let size = self.spec.style.font_size.round() as u32;
        let mut changed = false;
        for update in pending.modules {
            changed |= self.set_module(update, &mut |name| icons.get(name, size).is_some());
        }
        #[cfg(feature = "tray")]
        if let Some(items) = pending.tray
            && let Some(tray) = self.tray.as_mut()
        {
            let theme = tray.app_icon_theme();
            changed |= tray.apply(&mut self.spec.layout, items, |item| {
                crate::widgets::tray_icon::choose_icon(item, size, theme, icons)
            });
        }
        changed
    }

    fn set_module(&mut self, update: ModuleUpdate, has_icon: &mut dyn FnMut(&str) -> bool) -> bool {
        apply_update(&mut self.spec.layout, update, has_icon)
    }

    fn view(&self, bar: BarId) -> Option<&BarView> {
        self.bars.iter().find(|b| b.id == bar)
    }

    fn computed(&self, bar: BarId) -> Option<&ComputedBar> {
        self.view(bar)?.computed.as_ref()
    }

    fn is_menu(&self, target: Target) -> bool {
        matches!((target, &self.menu), (Target::Popup(id), Some(menu)) if id == menu.popup)
    }

    fn is_tooltip(&self, popup: Option<PopupId>) -> bool {
        self.tooltip
            .as_ref()
            .is_some_and(|t| Some(t.popup) == popup)
    }

    fn on_button(&mut self, button: Button, pressed: bool, out: &mut Vec<Request>) {
        if !pressed {
            if self.pointer.pressed.is_some() {
                self.pointer.pressed = None;
                if let Some(bar) = self.pointer.active_bar {
                    out.push(Request::Paint {
                        bar,
                        failure: "release repaint failed",
                        fatal: false,
                    });
                }
            }
            return;
        }
        self.hide_tooltip(out);
        if self.pointer.on_menu {
            // A click inside the menu runs the hovered item's action, then closes it.
            if button == Button::Left {
                let action = self
                    .menu
                    .as_ref()
                    .and_then(|m| m.hovered.map(|idx| m.items[idx].action.clone()));
                self.close_menu(out);
                if let Some(command) = action {
                    out.push(Request::Run(command));
                }
            }
        } else if self.menu.is_some() {
            // A click outside the menu (on a bar or elsewhere) just closes it.
            self.close_menu(out);
        } else {
            self.pointer.pressed = self.pointer.hovered;
            if let Some(bar) = self.pointer.active_bar {
                out.push(Request::Paint {
                    bar,
                    failure: "press repaint failed",
                    fatal: false,
                });
            }
            let action = match button {
                Button::Left => Some(PointerAction::LeftClick),
                Button::Right => Some(PointerAction::RightClick),
                Button::Middle => Some(PointerAction::MiddleClick),
                Button::Other(_) => None,
            };
            if let Some(action) = action {
                out.push(Request::Pointer(action));
            }
        }
    }

    /// Recompute the hovered segment from the pointer; repaint and restart the tooltip's
    /// delay when it changed.
    fn update_hover(&mut self, now: Instant, out: &mut Vec<Request>) {
        let Some(bar) = self.pointer.active_bar else {
            return;
        };
        if self.view(bar).is_none() {
            return;
        }
        let (x, y) = (self.pointer.x, self.pointer.y);
        let hovered = self
            .computed(bar)
            .and_then(|c| view_model::segment_coords_at(c, x, y));
        if hovered != self.pointer.hovered {
            self.pointer.hovered = hovered;
            self.hide_tooltip(out);
            self.pointer.tooltip_due = hovered
                .filter(|_| self.menu.is_none())
                .map(|key| (now + TOOLTIP_DELAY, bar, key));
            out.push(Request::Paint {
                bar,
                failure: "hover repaint failed",
                fatal: false,
            });
        }
    }

    /// Clear hover and press when the pointer leaves `bar`; repaint if either was shown.
    fn clear_interaction(&mut self, bar: BarId, out: &mut Vec<Request>) {
        self.hide_tooltip(out);
        let had = self.pointer.hovered.is_some() || self.pointer.pressed.is_some();
        self.pointer.hovered = None;
        self.pointer.pressed = None;
        if had {
            out.push(Request::Paint {
                bar,
                failure: "leave repaint failed",
                fatal: false,
            });
        }
    }

    /// Cancel a pending tooltip and close a shown one.
    fn hide_tooltip(&mut self, out: &mut Vec<Request>) {
        self.pointer.tooltip_due = None;
        if let Some(tip) = self.tooltip.take() {
            out.push(Request::ClosePopup(tip.popup));
        }
    }

    fn close_menu(&mut self, out: &mut Vec<Request>) {
        if let Some(menu) = self.menu.take() {
            out.push(Request::ClosePopup(menu.popup));
        }
        self.pointer.on_menu = false;
    }

    fn update_menu_hover(&mut self, out: &mut Vec<Request>) {
        let (x, y) = (self.pointer.menu_x, self.pointer.menu_y);
        let Some(menu) = self.menu.as_mut() else {
            return;
        };
        let idx = (y / menu.item_height) as usize;
        let hovered =
            (x >= 0.0 && x <= f64::from(menu.width) && y >= 0.0 && idx < menu.items.len())
                .then_some(idx);
        if menu.hovered != hovered {
            menu.hovered = hovered;
            out.push(Request::PaintMenu {
                failure: "submenu hover repaint failed",
            });
        }
    }
}

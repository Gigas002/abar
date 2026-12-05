//! The connection's state: bound globals, outputs, one layer surface per output, popups,
//! and the protocol's events turned into [`Event`]s. Requests the bar decides on
//! (painting, popups, removing a bar) are made by [`Shell`](crate::Shell).

use std::os::fd::AsFd;

use tracing::debug;
use wayland_client::protocol::wl_keyboard::{self, KeyState};
use wayland_client::protocol::wl_pointer::{self, Axis, ButtonState};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};
use wayland_protocols::xdg::shell::client::{
    xdg_popup::{self, XdgPopup},
    xdg_positioner::XdgPositioner,
    xdg_surface::{self, XdgSurface},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

use crate::error::ShellError;
use crate::scroll::ScrollAccumulator;
use crate::{BarId, Button, Event, Image, PopupId, PopupKind, Target};

#[cfg(test)]
mod tests;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

/// A bound Wayland output, tracked so a bar can be created/destroyed for it.
pub(crate) struct OutputInfo {
    /// Registry global name; used to correlate `GlobalRemove` events and to
    /// tie a `Bar` back to the output it was created for.
    pub(crate) name: u32,
    output: wl_output::WlOutput,
    /// `wl_output.scale`: the integer scale buffers should be drawn at when
    /// fractional scaling is not available.
    pub(crate) scale: i32,
}

/// Per-output bar surface state. One `Bar` is created for each connected
/// output so abar shows on every monitor instead of just one.
pub(crate) struct Bar {
    /// Registry global name of the `wl_output` this bar is anchored to.
    pub(crate) output_name: u32,
    pub(crate) surface: wl_surface::WlSurface,
    pub(crate) layer_surface: ZwlrLayerSurfaceV1,
    /// A configure that came before `wl_shm` was bound: `(width, serial)`.
    pending_configure: Option<(u32, u32)>,
    /// The buffer last attached; released buffers destroy themselves.
    pub(crate) buffer: Option<wl_buffer::WlBuffer>,
    /// The logical height last shown; `None` until the first paint.
    pub(crate) shown_height: Option<u32>,
    /// Fractional scaling: the compositor's preferred scale for the surface,
    /// and a viewport that maps the buffer back to the logical size.
    pub(crate) fractional: Option<(WpFractionalScaleV1, WpViewport)>,
    /// `wp_fractional_scale_v1.preferred_scale`: the scale times 120.
    preferred_scale: Option<u32>,
}

impl Bar {
    pub(crate) fn destroy(self) {
        if let Some((fractional, viewport)) = self.fractional {
            fractional.destroy();
            viewport.destroy();
        }
        self.layer_surface.destroy();
        self.surface.destroy();
        if let Some(buffer) = self.buffer {
            buffer.destroy();
        }
    }
}

/// An open popup: a tooltip (no grab, no input) or a menu (a grab and the keyboard).
pub(crate) struct Popup {
    pub(crate) id: PopupId,
    pub(crate) kind: PopupKind,
    pub(crate) surface: wl_surface::WlSurface,
    pub(crate) xdg_surface: XdgSurface,
    pub(crate) popup: XdgPopup,
    /// The bar it belongs to (a menu's keyboard focus is reset on close).
    pub(crate) bar: BarId,
    pub(crate) buffer: Option<wl_buffer::WlBuffer>,
    /// Sizes the buffer to the logical size when the scale is fractional.
    pub(crate) viewport: Option<WpViewport>,
}

impl Popup {
    pub(crate) fn destroy(self) {
        if let Some(viewport) = self.viewport {
            viewport.destroy();
        }
        self.popup.destroy();
        self.xdg_surface.destroy();
        self.surface.destroy();
        if let Some(buffer) = self.buffer {
            buffer.destroy();
        }
    }
}

/// Viewport and fractional-scale objects for `surface`, when the compositor
/// offers both protocols.
fn fractional_objects(
    viewporter: Option<&WpViewporter>,
    manager: Option<&WpFractionalScaleManagerV1>,
    surface: &wl_surface::WlSurface,
    output_name: u32,
    qh: &QueueHandle<State>,
) -> Option<(WpFractionalScaleV1, WpViewport)> {
    let (viewporter, manager) = (viewporter?, manager?);
    Some((
        manager.get_fractional_scale(surface, qh, output_name),
        viewporter.get_viewport(surface, qh, ()),
    ))
}

/// Everything bound and created, and the events not yet handed out.
#[derive(Default)]
pub(crate) struct State {
    pub(crate) compositor: Option<wl_compositor::WlCompositor>,
    pub(crate) shm: Option<wl_shm::WlShm>,
    layer_shell: Option<ZwlrLayerShellV1>,
    pub(crate) wm_base: Option<XdgWmBase>,
    pub(crate) viewporter: Option<WpViewporter>,
    fractional_scale: Option<WpFractionalScaleManagerV1>,
    pub(crate) seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    /// Every currently bound output; used to spin up a `Bar` per monitor.
    pub(crate) outputs: Vec<OutputInfo>,
    /// One bar per connected output.
    pub(crate) bars: Vec<Bar>,
    pub(crate) popups: Vec<Popup>,
    pub(crate) next_popup: u32,
    /// Vertical scroll collected over a pointer frame.
    scroll: ScrollAccumulator,
    /// Serial of the last button press, needed to grab a menu popup.
    pub(crate) button_serial: u32,
    pub(crate) events: Vec<Event>,
}

impl State {
    /// Create a `Bar` for every known output that doesn't already have one.
    /// No-op until the compositor and layer-shell globals are both bound.
    fn create_bars_for_new_outputs(&mut self, qh: &QueueHandle<Self>) {
        let Some(compositor) = self.compositor.clone() else {
            return;
        };
        let Some(layer_shell) = self.layer_shell.clone() else {
            return;
        };

        // Reuse a previously-painted height as the initial exclusive zone so a
        // newly hotplugged monitor doesn't briefly show a 1px-tall bar.
        let initial_height = self.bars.iter().find_map(|b| b.shown_height).unwrap_or(1);

        let output_names: Vec<u32> = self.outputs.iter().map(|o| o.name).collect();
        for name in output_names {
            if self.bars.iter().any(|b| b.output_name == name) {
                continue;
            }
            let Some(output) = self.outputs.iter().find(|o| o.name == name) else {
                continue;
            };

            let surface = compositor.create_surface(qh, ());
            let layer_surface = layer_shell.get_layer_surface(
                &surface,
                Some(&output.output),
                Layer::Top,
                "abar".into(),
                qh,
                name,
            );

            layer_surface.set_anchor(Anchor::Top | Anchor::Left | Anchor::Right);
            layer_surface.set_exclusive_zone(initial_height as i32);
            layer_surface.set_keyboard_interactivity(KeyboardInteractivity::None);
            layer_surface.set_size(0, initial_height);

            let fractional = fractional_objects(
                self.viewporter.as_ref(),
                self.fractional_scale.as_ref(),
                &surface,
                name,
                qh,
            );
            surface.commit();

            self.bars.push(Bar {
                output_name: name,
                surface,
                layer_surface,
                pending_configure: None,
                buffer: None,
                shown_height: None,
                fractional,
                preferred_scale: None,
            });
            debug!(output_name = name, "layer surface created for output");
        }
    }

    /// Give bars created before both scaling globals were bound their
    /// fractional-scale objects.
    fn add_fractional_scaling(&mut self, qh: &QueueHandle<Self>) {
        for bar in &mut self.bars {
            if bar.fractional.is_none() {
                bar.fractional = fractional_objects(
                    self.viewporter.as_ref(),
                    self.fractional_scale.as_ref(),
                    &bar.surface,
                    bar.output_name,
                    qh,
                );
            }
        }
    }

    pub(crate) fn bar(&self, id: BarId) -> Option<&Bar> {
        self.bars.iter().find(|b| b.output_name == id.0)
    }

    /// The scale bar `id` is drawn at: the compositor's preferred
    /// fractional scale when it sends one, otherwise its output's integer
    /// scale.
    pub(crate) fn bar_scale(&self, id: BarId) -> f64 {
        let Some(bar) = self.bar(id) else {
            return 1.0;
        };
        let output_scale = self
            .outputs
            .iter()
            .find(|o| o.name == bar.output_name)
            .map_or(1, |o| o.scale.max(1));
        match (&bar.fractional, bar.preferred_scale) {
            (Some(_), Some(scale)) if scale > 0 => f64::from(scale) / 120.0,
            _ => f64::from(output_scale),
        }
    }

    /// Acknowledge configures that came before `wl_shm`, and hand them out.
    fn flush_pending_configures(&mut self) {
        for bar in &mut self.bars {
            let Some((width, serial)) = bar.pending_configure.take() else {
                continue;
            };
            bar.layer_surface.ack_configure(serial);
            self.events.push(Event::Configure {
                bar: BarId(bar.output_name),
                width,
                late: true,
            });
        }
    }

    /// What the pointer is over.
    fn target(&self, surface: &wl_surface::WlSurface) -> Target {
        if let Some(bar) = self.bars.iter().find(|b| &b.surface == surface) {
            return Target::Bar(BarId(bar.output_name));
        }
        if let Some(popup) = self.popups.iter().find(|p| &p.surface == surface) {
            return Target::Popup(popup.id);
        }
        Target::Other
    }

    fn popup_by_xdg_surface(&self, xdg_surface: &XdgSurface) -> Option<PopupId> {
        self.popups
            .iter()
            .find(|p| &p.xdg_surface == xdg_surface)
            .map(|p| p.id)
    }
}

/// Copy `image` into a fresh shared-memory buffer.
///
/// The pool is destroyed right away (the compositor keeps the memory alive for
/// as long as the buffer exists), and the buffer destroys itself when the
/// compositor releases it (see the `wl_buffer` dispatch), so nothing piles up
/// on the compositor side however often the bar repaints.
pub(crate) fn shm_buffer(
    shm: &wl_shm::WlShm,
    image: &Image,
    qh: &QueueHandle<State>,
) -> Result<wl_buffer::WlBuffer, ShellError> {
    use std::io::Write;

    let shm_err = |source| ShellError::Io {
        path: std::path::PathBuf::from("/dev/shm"),
        source,
    };
    let size = i32::try_from(image.data.len())
        .map_err(|_| ShellError::Protocol("buffer size overflow".into()))?;
    let mut file = tempfile::tempfile_in("/dev/shm").map_err(shm_err)?;
    file.write_all(&image.data).map_err(shm_err)?;

    let pool = shm.create_pool(file.as_fd(), size, qh, ());
    let buffer = pool.create_buffer(
        0,
        image.width as i32,
        image.height as i32,
        image.stride,
        wl_shm::Format::Argb8888,
        qh,
        (),
    );
    pool.destroy();
    Ok(buffer)
}

/// Tell the compositor how the next buffer, drawn at `scale`, maps to the
/// surface's `width` × `height` logical size: through the viewport when
/// there is one (any scale), otherwise as an integer buffer scale.
pub(crate) fn set_buffer_size(
    surface: &wl_surface::WlSurface,
    viewport: Option<&WpViewport>,
    scale: f64,
    width: u32,
    height: u32,
) {
    match viewport {
        Some(viewport) => {
            surface.set_buffer_scale(1);
            viewport.set_destination(width as i32, height as i32);
        }
        None => surface.set_buffer_scale(integer_scale(scale)),
    }
}

/// The integer buffer scale for `scale` without a viewport: rounded, at least 1.
pub(crate) fn integer_scale(scale: f64) -> i32 {
    (scale.round() as i32).max(1)
}

// ---------------------------------------------------------------------------
// Wayland dispatch implementations
// ---------------------------------------------------------------------------

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" => {
                    let compositor = registry.bind::<wl_compositor::WlCompositor, _, _>(
                        name,
                        5.min(version),
                        qh,
                        (),
                    );
                    state.compositor = Some(compositor);
                    state.create_bars_for_new_outputs(qh);
                }
                "wl_shm" => {
                    let shm = registry.bind::<wl_shm::WlShm, _, _>(name, 1.min(version), qh, ());
                    state.shm = Some(shm);
                    state.flush_pending_configures();
                }
                "wp_viewporter" => {
                    state.viewporter = Some(registry.bind::<WpViewporter, _, _>(name, 1, qh, ()));
                    state.add_fractional_scaling(qh);
                }
                "wp_fractional_scale_manager_v1" => {
                    state.fractional_scale =
                        Some(registry.bind::<WpFractionalScaleManagerV1, _, _>(name, 1, qh, ()));
                    state.add_fractional_scaling(qh);
                }
                "xdg_wm_base" => {
                    state.wm_base =
                        Some(registry.bind::<XdgWmBase, _, _>(name, 3.min(version), qh, ()));
                }
                "zwlr_layer_shell_v1" => {
                    let shell =
                        registry.bind::<ZwlrLayerShellV1, _, _>(name, 4.min(version), qh, ());
                    state.layer_shell = Some(shell);
                    state.create_bars_for_new_outputs(qh);
                }
                "wl_seat" => {
                    let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, 8.min(version), qh, ());
                    state.seat = Some(seat);
                }
                "wl_output" => {
                    let output =
                        registry.bind::<wl_output::WlOutput, _, _>(name, 4.min(version), qh, name);
                    state.outputs.push(OutputInfo {
                        name,
                        output,
                        scale: 1,
                    });
                    state.create_bars_for_new_outputs(qh);
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                state.outputs.retain(|o| o.name != name);
                // The bar stays until the frontend removes it, so it can close what
                // hangs off it first.
                if state.bars.iter().any(|b| b.output_name == name) {
                    state.events.push(Event::BarGone {
                        bar: BarId(name),
                        closed: false,
                    });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        else {
            return;
        };
        if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
            state.pointer = Some(seat.get_pointer(qh, ()));
            debug!("pointer bound");
        }
        if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
            state.keyboard = Some(seat.get_keyboard(qh, ()));
            debug!("keyboard bound");
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                let target = state.target(&surface);
                state.events.push(Event::Enter {
                    target,
                    x: surface_x,
                    y: surface_y,
                });
            }
            wl_pointer::Event::Leave { surface, .. } => {
                let target = state.target(&surface);
                state.events.push(Event::Leave { target });
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.events.push(Event::Motion {
                    x: surface_x,
                    y: surface_y,
                });
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: btn_state,
                ..
            } => {
                let pressed = btn_state == WEnum::Value(ButtonState::Pressed);
                if pressed {
                    state.button_serial = serial;
                } else if btn_state != WEnum::Value(ButtonState::Released) {
                    return;
                }
                let button = match button {
                    BTN_LEFT => Button::Left,
                    BTN_RIGHT => Button::Right,
                    BTN_MIDDLE => Button::Middle,
                    other => Button::Other(other),
                };
                state.events.push(Event::Button { button, pressed });
            }
            // Scroll events are collected per frame; one action runs per
            // notch (or notch-sized touchpad distance), not per event.
            wl_pointer::Event::Axis {
                axis: WEnum::Value(Axis::VerticalScroll),
                value,
                ..
            } => {
                state.scroll.axis(value);
            }
            wl_pointer::Event::AxisDiscrete {
                axis: WEnum::Value(Axis::VerticalScroll),
                discrete,
            } => {
                state.scroll.discrete(discrete);
            }
            wl_pointer::Event::AxisValue120 {
                axis: WEnum::Value(Axis::VerticalScroll),
                value120,
            } => {
                state.scroll.value120(value120);
            }
            wl_pointer::Event::AxisStop {
                axis: WEnum::Value(Axis::VerticalScroll),
                ..
            } => {
                state.scroll.stop();
            }
            wl_pointer::Event::Frame => {
                let steps = state.scroll.frame();
                if steps != 0 {
                    state.events.push(Event::Scroll { steps });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, u32> for State {
    fn event(
        state: &mut Self,
        _layer_surface: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        data: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output_name = *data;
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, width, .. } => {
                let has_shm = state.shm.is_some();
                let Some(bar) = state.bars.iter_mut().find(|b| b.output_name == output_name) else {
                    return;
                };
                let width = width.max(1);
                if !has_shm {
                    bar.pending_configure = Some((width, serial));
                    return;
                }
                bar.layer_surface.ack_configure(serial);
                state.events.push(Event::Configure {
                    bar: BarId(output_name),
                    width,
                    late: false,
                });
            }
            zwlr_layer_surface_v1::Event::Closed => {
                debug!(output_name, "layer surface closed");
                if state.bars.iter().any(|b| b.output_name == output_name) {
                    state.events.push(Event::BarGone {
                        bar: BarId(output_name),
                        closed: true,
                    });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Esc is evdev key 1.
        if let wl_keyboard::Event::Key {
            key: 1,
            state: WEnum::Value(KeyState::Pressed),
            ..
        } = event
        {
            state.events.push(Event::Escape);
        }
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        wm_base: &XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        xdg_surface: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            let popup = state.popup_by_xdg_surface(xdg_surface);
            state.events.push(Event::PopupConfigure { popup });
        }
    }
}

impl Dispatch<XdgPopup, ()> for State {
    fn event(
        state: &mut Self,
        popup: &XdgPopup,
        event: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // The user clicked outside the menu (or the grab was refused).
        if let xdg_popup::Event::PopupDone = event {
            let id = state
                .popups
                .iter()
                .find(|p| &p.popup == popup)
                .map(|p| p.id);
            state.events.push(Event::PopupDone { popup: id });
        }
    }
}

wayland_client::delegate_noop!(State: ignore wl_compositor::WlCompositor);
wayland_client::delegate_noop!(State: ignore wl_surface::WlSurface);
wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);

impl Dispatch<wl_buffer::WlBuffer, ()> for State {
    fn event(
        state: &mut Self,
        buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            // Every buffer is attached once; when the compositor is done
            // with it, nothing will use it again.
            for slot in state
                .bars
                .iter_mut()
                .map(|b| &mut b.buffer)
                .chain(state.popups.iter_mut().map(|p| &mut p.buffer))
            {
                if slot.as_ref() == Some(buffer) {
                    *slot = None;
                }
            }
            buffer.destroy();
        }
    }
}
wayland_client::delegate_noop!(State: ignore ZwlrLayerShellV1);
wayland_client::delegate_noop!(State: ignore XdgPositioner);
wayland_client::delegate_noop!(State: ignore WpViewporter);
wayland_client::delegate_noop!(State: ignore WpViewport);
wayland_client::delegate_noop!(State: ignore WpFractionalScaleManagerV1);

impl Dispatch<wl_output::WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Scale { factor } = event
            && let Some(output) = state.outputs.iter_mut().find(|o| o.name == *name)
            && output.scale != factor
        {
            output.scale = factor;
            debug!(output_name = name, factor, "output scale");
            state.events.push(Event::Rescaled { bar: BarId(*name) });
        }
    }
}

impl Dispatch<WpFractionalScaleV1, u32> for State {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        output_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wp_fractional_scale_v1::Event::PreferredScale { scale } = event else {
            return;
        };
        let Some(bar) = state
            .bars
            .iter_mut()
            .find(|b| b.output_name == *output_name)
        else {
            return;
        };
        if bar.preferred_scale != Some(scale) {
            bar.preferred_scale = Some(scale);
            debug!(
                output_name,
                scale = f64::from(scale) / 120.0,
                "preferred scale"
            );
            state.events.push(Event::Rescaled {
                bar: BarId(*output_name),
            });
        }
    }
}

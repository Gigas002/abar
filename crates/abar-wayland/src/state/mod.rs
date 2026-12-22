//! The connection's state: the globals smithay-client-toolkit binds, one layer surface per
//! output, popups, and the protocol's events turned into [`Event`]s. Requests the bar
//! decides on (painting, popups, removing a bar) are made by [`Shell`](crate::Shell).
//!
//! sctk handles the registry, outputs, the seat and pointer, layer and xdg surfaces
//! (acknowledging their configures), shared memory and the cursor shape. Raw dispatch is
//! left for what it doesn't wrap: fractional scaling, the viewporter, and the keyboard
//! (sctk's needs xkbcommon; abar only reads Esc).

use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::error::GlobalError;
use smithay_client_toolkit::globals::{GlobalData, ProvidesBoundGlobal};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::cursor_shape::CursorShapeManager;
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    KeyboardInteractivity, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::xdg::popup::{Popup as XdgPopup, PopupConfigure, PopupHandler};
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use tracing::debug;
use wayland_client::protocol::wl_keyboard::{self, KeyState};
use wayland_client::protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    wp_fractional_scale_v1::{self, WpFractionalScaleV1},
};
use wayland_protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};
use wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase;

use crate::error::ShellError;
use crate::placement::{self, Placement};
use crate::scroll::ScrollAccumulator;
use crate::{BarId, Button, Event, Image, PopupId, PopupKind, Target};

#[cfg(test)]
mod tests;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

/// The shared-memory pool's first size: two 1920 × 32 bars at scale 2. It grows when a
/// paint needs more.
const INITIAL_POOL: usize = 2 * 3840 * 64 * 4;

/// A buffer shown on a surface, and its width: reused for the next paint of the same size
/// once the compositor has released it.
pub(crate) type Shown = Option<(Buffer, i32)>;

/// Per-output bar surface state. One `Bar` is created for each connected
/// output so abar shows on every monitor instead of just one.
pub(crate) struct Bar {
    /// Registry global name of the `wl_output` this bar is anchored to.
    pub(crate) output_name: u32,
    output: wl_output::WlOutput,
    pub(crate) layer: LayerSurface,
    pub(crate) buffer: Shown,
    /// The logical size last shown; `None` until the first paint.
    pub(crate) shown: Option<(u32, u32)>,
    /// Fractional scaling: the compositor's preferred scale for the surface,
    /// and a viewport that maps the buffer back to the logical size.
    pub(crate) fractional: Option<(WpFractionalScaleV1, WpViewport)>,
    /// `wp_fractional_scale_v1.preferred_scale`: the scale times 120.
    preferred_scale: Option<u32>,
    /// The integer scale sctk tracks for the surface (`wl_surface.preferred_buffer_scale`,
    /// or the outputs it is on), used without fractional scaling.
    integer_scale: i32,
}

impl Bar {
    pub(crate) fn destroy(self) {
        if let Some((fractional, viewport)) = self.fractional {
            fractional.destroy();
            viewport.destroy();
        }
        // The layer surface (and its wl_surface) and the buffer go with their drop.
    }
}

/// An open popup: a tooltip (no grab, no input) or a menu (a grab and the keyboard).
pub(crate) struct Popup {
    pub(crate) id: PopupId,
    pub(crate) kind: PopupKind,
    pub(crate) popup: XdgPopup,
    /// The bar it belongs to (a menu's keyboard focus is reset on close).
    pub(crate) bar: BarId,
    pub(crate) buffer: Shown,
    /// Sizes the buffer to the logical size when the scale is fractional.
    pub(crate) viewport: Option<WpViewport>,
}

impl Popup {
    pub(crate) fn surface(&self) -> &wl_surface::WlSurface {
        self.popup.wl_surface()
    }

    pub(crate) fn destroy(self) {
        if let Some(viewport) = self.viewport {
            viewport.destroy();
        }
        // The xdg_popup, xdg_surface and wl_surface go with the popup's drop.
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

/// `xdg_wm_base`, bound on its own: sctk's `XdgShell` also binds the decoration manager,
/// which needs a window handler a bar has no use for. sctk answers its pings.
pub(crate) struct WmBase(XdgWmBase);

impl ProvidesBoundGlobal<XdgWmBase, 5> for WmBase {
    fn bound_global(&self) -> Result<XdgWmBase, GlobalError> {
        Ok(self.0.clone())
    }
}

impl ProvidesBoundGlobal<XdgWmBase, 6> for WmBase {
    fn bound_global(&self) -> Result<XdgWmBase, GlobalError> {
        Ok(self.0.clone())
    }
}

/// Everything bound and created, and the events not yet handed out.
pub(crate) struct State {
    /// Where the bars go.
    pub(crate) placement: Placement,
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    pub(crate) compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    /// One pool for every buffer: slots are reused once the compositor releases them.
    pub(crate) pool: SlotPool,
    pub(crate) xdg_shell: Option<WmBase>,
    pub(crate) viewporter: Option<WpViewporter>,
    fractional_scale: Option<WpFractionalScaleManagerV1>,
    cursor_shape: Option<CursorShapeManager>,
    pub(crate) seat: Option<wl_seat::WlSeat>,
    /// The pointer, and its cursor-shape device when the compositor has the protocol.
    pointer: Option<(wl_pointer::WlPointer, Option<WpCursorShapeDeviceV1>)>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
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

/// A required global the compositor lacks.
fn missing<E: std::fmt::Display>(global: &'static str) -> impl FnOnce(E) -> ShellError {
    move |e| ShellError::Missing {
        global,
        reason: e.to_string(),
    }
}

impl State {
    /// Binds what abar needs from `globals`: the compositor, the layer shell and shared
    /// memory are required; popups, fractional scaling and cursor shapes are used when
    /// the compositor has them.
    pub(crate) fn bind(
        globals: &wayland_client::globals::GlobalList,
        qh: &QueueHandle<Self>,
        placement: Placement,
    ) -> Result<Self, ShellError> {
        let compositor = CompositorState::bind(globals, qh).map_err(missing("wl_compositor"))?;
        let layer_shell = LayerShell::bind(globals, qh).map_err(missing("zwlr_layer_shell_v1"))?;
        let shm = Shm::bind(globals, qh).map_err(missing("wl_shm"))?;
        let pool = SlotPool::new(INITIAL_POOL, &shm).map_err(|e| ShellError::Shm(e.to_string()))?;
        // sctk announces only seats that come later through `new_seat`.
        let seats = SeatState::new(globals, qh);
        let seat = seats.seats().next();
        Ok(Self {
            placement,
            registry: RegistryState::new(globals),
            outputs: OutputState::new(globals, qh),
            seats,
            compositor,
            layer_shell,
            shm,
            pool,
            xdg_shell: globals.bind(qh, 1..=6, GlobalData).ok().map(WmBase),
            viewporter: globals.bind(qh, 1..=1, ()).ok(),
            fractional_scale: globals.bind(qh, 1..=1, ()).ok(),
            cursor_shape: CursorShapeManager::bind(globals, qh).ok(),
            seat,
            pointer: None,
            keyboard: None,
            bars: Vec::new(),
            popups: Vec::new(),
            next_popup: 0,
            scroll: ScrollAccumulator::default(),
            button_serial: 0,
            events: Vec::new(),
        })
    }

    /// A bar on `output` (registry name `name`, integer scale `scale`).
    fn add_bar(
        &mut self,
        qh: &QueueHandle<Self>,
        output: wl_output::WlOutput,
        name: u32,
        scale: i32,
    ) {
        if self.bars.iter().any(|b| b.output_name == name) {
            return;
        }
        // Reuse a previously-painted thickness as the initial exclusive zone so a
        // newly hotplugged monitor doesn't briefly show a 1px-thin bar.
        let edge = self.placement.edge;
        let thickness = self
            .bars
            .iter()
            .find_map(|b| b.shown)
            .map_or(1, |size| placement::thickness(edge, size));

        let surface = self.compositor.create_surface(qh);
        let fractional = fractional_objects(
            self.viewporter.as_ref(),
            self.fractional_scale.as_ref(),
            &surface,
            name,
            qh,
        );
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            placement::shell_layer(self.placement.layer),
            Some("abar"),
            Some(&output),
        );
        layer.set_anchor(placement::anchors(edge));
        layer.set_exclusive_zone(thickness as i32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        let (width, height) = placement::surface_size(edge, thickness);
        layer.set_size(width, height);
        layer.commit();

        self.bars.push(Bar {
            output_name: name,
            output,
            layer,
            buffer: None,
            shown: None,
            fractional,
            preferred_scale: None,
            integer_scale: scale.max(1),
        });
        debug!(output_name = name, "layer surface created for output");
    }

    pub(crate) fn bar(&self, id: BarId) -> Option<&Bar> {
        self.bars.iter().find(|b| b.output_name == id.0)
    }

    /// The scale bar `id` is drawn at: the compositor's preferred
    /// fractional scale when it sends one, otherwise the surface's integer scale.
    pub(crate) fn bar_scale(&self, id: BarId) -> f64 {
        let Some(bar) = self.bar(id) else {
            return 1.0;
        };
        match (&bar.fractional, bar.preferred_scale) {
            (Some(_), Some(scale)) if scale > 0 => f64::from(scale) / 120.0,
            _ => f64::from(bar.integer_scale),
        }
    }

    /// What the pointer is over.
    fn target(&self, surface: &wl_surface::WlSurface) -> Target {
        if let Some(bar) = self.bars.iter().find(|b| b.layer.wl_surface() == surface) {
            return Target::Bar(BarId(bar.output_name));
        }
        if let Some(popup) = self.popups.iter().find(|p| p.surface() == surface) {
            return Target::Popup(popup.id);
        }
        Target::Other
    }

    fn popup_id(&self, popup: &XdgPopup) -> Option<PopupId> {
        self.popups
            .iter()
            .find(|p| p.popup.xdg_popup() == popup.xdg_popup())
            .map(|p| p.id)
    }
}

/// Shows `image` on `surface`: in the buffer it showed last when that one is released and
/// the same size, otherwise in a new one from `pool` (the old one goes back to the pool
/// once released).
pub(crate) fn present(
    pool: &mut SlotPool,
    shown: &mut Shown,
    surface: &wl_surface::WlSurface,
    image: &Image,
) -> Result<(), ShellError> {
    let (width, height) = (image.width as i32, image.height as i32);
    let buffer = match shown.take() {
        Some((buffer, w))
            if w == width
                && buffer.height() == height
                && buffer.stride() == image.stride
                && pool.canvas(&buffer).is_some() =>
        {
            buffer
        }
        _ => {
            pool.create_buffer(width, height, image.stride, wl_shm::Format::Argb8888)
                .map_err(|e| ShellError::Shm(e.to_string()))?
                .0
        }
    };
    let canvas = pool
        .canvas(&buffer)
        .ok_or_else(|| ShellError::Shm("a new buffer is in use".into()))?;
    if canvas.len() != image.data.len() {
        return Err(ShellError::Shm(format!(
            "an image of {} bytes for a {width}×{height} buffer of {} bytes",
            image.data.len(),
            canvas.len()
        )));
    }
    canvas.copy_from_slice(&image.data);
    buffer
        .attach_to(surface)
        .map_err(|e| ShellError::Shm(e.to_string()))?;
    surface.damage_buffer(0, 0, width, height);
    surface.commit();
    *shown = Some((buffer, width));
    Ok(())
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
// sctk handlers
// ---------------------------------------------------------------------------

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        factor: i32,
    ) {
        let Some(bar) = self
            .bars
            .iter_mut()
            .find(|b| b.layer.wl_surface() == surface)
        else {
            return;
        };
        if bar.integer_scale != factor {
            bar.integer_scale = factor.max(1);
            debug!(output_name = bar.output_name, factor, "integer scale");
            self.events.push(Event::Rescaled {
                bar: BarId(bar.output_name),
            });
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        let Some(info) = self.outputs.info(&output) else {
            return;
        };
        self.add_bar(qh, output, info.id, info.scale_factor);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        // The bar stays until the frontend removes it, so it can close what hangs off it
        // first.
        if let Some(bar) = self.bars.iter().find(|b| b.output == output) {
            self.events.push(Event::BarGone {
                bar: BarId(bar.output_name),
                closed: false,
            });
        }
    }
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if let Some(bar) = self.bars.iter().find(|b| &b.layer == layer) {
            debug!(output_name = bar.output_name, "layer surface closed");
            self.events.push(Event::BarGone {
                bar: BarId(bar.output_name),
                closed: true,
            });
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        // sctk has acknowledged it.
        if let Some(bar) = self.bars.iter().find(|b| &b.layer == layer) {
            let (width, height) = configure.new_size;
            self.events.push(Event::Configure {
                bar: BarId(bar.output_name),
                width,
                height,
            });
        }
    }
}

impl PopupHandler for State {
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        popup: &XdgPopup,
        _: PopupConfigure,
    ) {
        // sctk has acknowledged it.
        let popup = self.popup_id(popup);
        self.events.push(Event::PopupConfigure { popup });
    }

    fn done(&mut self, _: &Connection, _: &QueueHandle<Self>, popup: &XdgPopup) {
        // The user clicked outside the menu (or the grab was refused).
        let popup = self.popup_id(popup);
        self.events.push(Event::PopupDone { popup });
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        if self.seat.is_none() {
            self.seat = Some(seat);
        }
    }

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if self.seat.get_or_insert_with(|| seat.clone()) != &seat {
            return;
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            match self.seats.get_pointer(qh, &seat) {
                Ok(pointer) => {
                    let shape = self
                        .cursor_shape
                        .as_ref()
                        .map(|manager| manager.get_shape_device(&pointer, qh));
                    self.pointer = Some((pointer, shape));
                    debug!("pointer bound");
                }
                Err(e) => debug!(%e, "no pointer"),
            }
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = Some(seat.get_keyboard(qh, ()));
            debug!("keyboard bound");
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if self.seat.as_ref() != Some(&seat) {
            return;
        }
        if capability == Capability::Pointer
            && let Some((pointer, shape)) = self.pointer.take()
        {
            if let Some(shape) = shape {
                shape.destroy();
            }
            if pointer.version() >= 3 {
                pointer.release();
            }
        }
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
            && keyboard.version() >= 3
        {
            keyboard.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        if self.seat.as_ref() == Some(&seat) {
            self.seat = None;
        }
    }
}

impl PointerHandler for State {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            let (x, y) = event.position;
            match event.kind {
                PointerEventKind::Enter { serial } => {
                    // The cursor is the client's to set on enter; without this it keeps
                    // whatever the surface it came from showed.
                    if let Some((_, Some(shape))) = &self.pointer {
                        shape.set_shape(serial, Shape::Default);
                    }
                    let target = self.target(&event.surface);
                    self.events.push(Event::Enter { target, x, y });
                }
                PointerEventKind::Leave { .. } => {
                    let target = self.target(&event.surface);
                    self.events.push(Event::Leave { target });
                }
                PointerEventKind::Motion { .. } => self.events.push(Event::Motion { x, y }),
                PointerEventKind::Press { button, serial, .. } => {
                    self.button_serial = serial;
                    self.events.push(Event::Button {
                        button: button_of(button),
                        pressed: true,
                    });
                }
                PointerEventKind::Release { button, .. } => {
                    self.events.push(Event::Button {
                        button: button_of(button),
                        pressed: false,
                    });
                }
                // Scroll is collected per frame; one action runs per notch (or
                // notch-sized touchpad distance), not per event.
                PointerEventKind::Axis { vertical, .. } => {
                    self.scroll.value120(vertical.value120);
                    self.scroll.discrete(vertical.discrete);
                    self.scroll.axis(vertical.absolute);
                    if vertical.stop {
                        self.scroll.stop();
                    }
                }
            }
        }
        let steps = self.scroll.frame();
        if steps != 0 {
            self.events.push(Event::Scroll { steps });
        }
    }
}

/// The button an evdev code names.
fn button_of(code: u32) -> Button {
    match code {
        BTN_LEFT => Button::Left,
        BTN_RIGHT => Button::Right,
        BTN_MIDDLE => Button::Middle,
        other => Button::Other(other),
    }
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(State);
delegate_dispatch2!(State);

// ---------------------------------------------------------------------------
// Raw dispatch: what sctk doesn't wrap
// ---------------------------------------------------------------------------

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

wayland_client::delegate_noop!(State: ignore WpViewporter);
wayland_client::delegate_noop!(State: ignore WpViewport);
wayland_client::delegate_noop!(State: ignore WpFractionalScaleManagerV1);

//! The surface everything is drawn on: a render context at the output's scale, turned
//! into a BGRA frame; colors as vello paints.

use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::Affine;
use vello_cpu::{Pixmap, RenderContext};

use crate::atoms::text::FontContext;
use crate::error::RenderError;

#[cfg(test)]
mod tests;

/// ARGB8888 SHM buffer in **BGRA** byte order. `width` and `height` are in
/// buffer (physical) pixels: the logical size times the scale it was painted at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width, in pixels.
    pub width: u32,
    /// Height, in pixels.
    pub height: u32,
    /// Bytes per row.
    pub stride: i32,
    /// The pixels, BGRA, row by row.
    pub data: Vec<u8>,
}

/// The buffer size of a `logical`-pixel side drawn at `scale`.
pub fn scaled_size(logical: u32, scale: f64) -> u32 {
    ((f64::from(logical) * scale).round() as u32).max(1)
}

/// Create a render context for a `width` × `height` logical surface drawn at
/// `scale`, checking that it fits vello_cpu's `u16` dimensions. Everything
/// drawn into it is in logical pixels.
pub(crate) fn new_context(
    width: u32,
    height: u32,
    scale: f64,
) -> Result<RenderContext, RenderError> {
    let (width, height) = (scaled_size(width, scale), scaled_size(height, scale));
    let w = u16::try_from(width)
        .map_err(|_| RenderError::Render(format!("surface width {width} too large")))?;
    let h = u16::try_from(height)
        .map_err(|_| RenderError::Render(format!("surface height {height} too large")))?;
    let mut ctx = RenderContext::new(w, h);
    ctx.set_transform(Affine::scale(scale));
    Ok(ctx)
}

/// Round a logical coordinate to the nearest whole buffer pixel.
pub(crate) fn snap(v: f64, scale: f64) -> f64 {
    (v * scale).round() / scale
}

/// Rasterize `ctx` and convert vello's premultiplied RGBA to the premultiplied BGRA expected by
/// `wl_shm` ARGB8888.
pub(crate) fn finish(ctx: &mut RenderContext, font: &FontContext) -> Frame {
    let (width, height) = (u32::from(ctx.width()), u32::from(ctx.height()));
    ctx.flush();
    let mut pixmap = Pixmap::new(ctx.width(), ctx.height());
    ctx.render(&mut pixmap, &mut font.resources());

    let mut data = pixmap.take_rgba8(vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied);
    for px in data.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Frame {
        width,
        height,
        stride: (width * 4) as i32,
        data,
    }
}

/// Convert a straight-alpha BGRA color to a vello paint color.
pub(crate) fn color(bgra: [u8; 4]) -> AlphaColor<Srgb> {
    let [b, g, r, a] = bgra;
    AlphaColor::from_rgba8(r, g, b, a)
}

/// Blend each RGB channel toward 255 (white) by `amount` (0.0–1.0). Alpha is unchanged.
pub(crate) fn lighten(bgra: [u8; 4], amount: f32) -> [u8; 4] {
    let ch = |c: u8| -> u8 {
        let v = f32::from(c);
        (v + (255.0 - v) * amount).round() as u8
    };
    [ch(bgra[0]), ch(bgra[1]), ch(bgra[2]), bgra[3]]
}

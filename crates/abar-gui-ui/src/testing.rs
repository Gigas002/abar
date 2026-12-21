//! Fixtures for tests, here and in the crates that use the design system (the `testing`
//! feature).

/// Writes a solid red `size` × `size` PNG to `path`.
pub fn write_test_png(path: &std::path::Path, size: u16) {
    let red = [255u8, 0, 0, 255].repeat(usize::from(size) * usize::from(size));
    let pixmap = vello_cpu::Pixmap::from_parts(
        red,
        size,
        size,
        vello_cpu::PixelMetadata {
            may_have_transparency: false,
            alpha_type: vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied,
        },
    );
    std::fs::write(path, pixmap.into_png().unwrap()).unwrap();
}

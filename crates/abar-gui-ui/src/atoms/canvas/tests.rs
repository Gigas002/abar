use super::*;
use crate::atoms::text::FontContext;

#[test]
fn a_logical_side_drawn_at_a_scale_is_rounded_and_never_zero() {
    assert_eq!(scaled_size(100, 1.0), 100);
    assert_eq!(scaled_size(45, 1.5), 68);
    assert_eq!(scaled_size(45, 2.0), 90);
    assert_eq!(scaled_size(0, 2.0), 1);
}

#[test]
fn a_frame_is_bgra_at_the_scale_it_was_drawn() {
    let font = FontContext::new("sans-serif", 12.0).unwrap();
    let mut ctx = new_context(10, 4, 2.0).unwrap();
    ctx.set_paint(color([0x10, 0x20, 0x30, 0xff]));
    ctx.fill_rect(&vello_cpu::kurbo::Rect::new(0.0, 0.0, 10.0, 4.0));
    let frame = finish(&mut ctx, &font);
    assert_eq!((frame.width, frame.height, frame.stride), (20, 8, 80));
    assert_eq!(&frame.data[..4], &[0x10, 0x20, 0x30, 0xff]);
}

#[test]
fn a_surface_too_large_for_the_renderer_is_an_error() {
    let Err(err) = new_context(70_000, 10, 1.0) else {
        panic!("70000 pixels fit")
    };
    assert_eq!(
        err.to_string(),
        "render error: surface width 70000 too large"
    );
    assert!(new_context(10, 40_000, 2.0).is_err(), "80000 rows");
}

#[test]
fn lightening_moves_toward_white_and_keeps_alpha() {
    assert_eq!(lighten([0, 100, 255, 7], 0.5), [128, 178, 255, 7]);
    assert_eq!(lighten([10, 20, 30, 40], 0.0), [10, 20, 30, 40]);
}

#[test]
fn snapping_lands_on_whole_buffer_pixels() {
    assert_eq!(snap(10.3, 1.0), 10.0);
    assert_eq!(snap(10.3, 2.0), 10.5);
    assert_eq!(snap(10.2, 1.5), 10.0);
}

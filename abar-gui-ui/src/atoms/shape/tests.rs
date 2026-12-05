use vello_cpu::kurbo::Shape;

use super::rounded_rect;

#[test]
fn the_shape_covers_its_rectangle() {
    let bounds = rounded_rect(10.0, 5.0, 100.0, 30.0, 8.0).bounding_box();
    for (got, want) in [
        (bounds.x0, 10.0),
        (bounds.y0, 5.0),
        (bounds.x1, 110.0),
        (bounds.y1, 35.0),
    ] {
        assert!((got - want).abs() < 0.2, "{bounds:?}");
    }
}

#[test]
fn the_radius_is_clamped_to_half_the_shorter_side() {
    // A huge radius makes a stadium, not a path outside the box.
    let stadium = rounded_rect(0.0, 0.0, 100.0, 20.0, 1000.0);
    let bounds = stadium.bounding_box();
    assert!(bounds.x1 <= 100.2 && bounds.y1 <= 20.2, "{bounds:?}");
    assert!(!stadium.contains((1.0, 1.0).into()), "corners are cut");
    assert!(stadium.contains((50.0, 10.0).into()));
    // No radius, or a negative one: square corners.
    for radius in [0.0, -5.0] {
        assert!(rounded_rect(0.0, 0.0, 100.0, 20.0, radius).contains((0.5, 0.5).into()));
    }
}

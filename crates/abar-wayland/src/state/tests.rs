use super::integer_scale;

#[test]
fn without_a_viewport_the_scale_is_rounded_and_at_least_one() {
    assert_eq!(integer_scale(1.0), 1);
    assert_eq!(integer_scale(1.5), 2);
    assert_eq!(integer_scale(1.25), 1);
    assert_eq!(integer_scale(2.0), 2);
    assert_eq!(integer_scale(0.0), 1);
}

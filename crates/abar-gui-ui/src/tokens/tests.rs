use super::icon_text_gap;

#[test]
fn the_icon_label_gap_is_a_third_of_the_font_rounded() {
    assert_eq!(icon_text_gap(14.0), 5.0);
    assert_eq!(icon_text_gap(16.0), 5.0);
    assert_eq!(icon_text_gap(12.0), 4.0);
    assert_eq!(icon_text_gap(0.0), 0.0);
}

use super::*;
use crate::tokens::{Look, Palette};

const BG: [u8; 4] = [0x25, 0x19, 0x16, 255];
const HOVER: [u8; 4] = [0x40, 0x40, 0x40, 255];

fn look() -> Look {
    Look {
        font_size: 14.0,
        island_padding_x: 10.0,
        island_padding_y: 4.0,
        island_radius: 0.0,
        segment_gap: 6.0,
    }
}

fn palette() -> Palette {
    Palette {
        background: BG,
        foreground: [0xff, 0xff, 0xff, 255],
        hover_background: Some(HOVER),
        active_background: None,
    }
}

fn rows() -> Vec<String> {
    vec!["Open".into(), "A much longer entry".into(), "Quit".into()]
}

#[test]
fn a_popup_is_as_wide_as_its_widest_row_and_as_tall_as_its_rows() {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let (w, h, row) = measure_rows(&rows(), &look(), &font);
    let (widest, text_h) = font.measure("A much longer entry");
    assert_eq!(w, (widest + 20.0).ceil() as u32);
    assert_eq!(row, text_h + 8.0);
    assert_eq!(h, (row * 3.0).ceil() as u32);
    assert_eq!(measure_rows(&[], &look(), &font).0, 20, "padding only");
    assert_eq!(measure_rows(&[], &look(), &font).1, 1, "never zero high");
}

#[test]
fn rows_are_painted_with_the_hovered_one_lit() {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let (w, h, row) = measure_rows(&rows(), &look(), &font);
    let frame = paint_rows(&rows(), &look(), &palette(), Some(1), row, &font, 1.0).unwrap();
    assert_eq!((frame.width, frame.height), (w, h));
    let px = |x: u32, y: u32| {
        let i = (y * frame.width + x) as usize * 4;
        <[u8; 4]>::try_from(&frame.data[i..i + 4]).unwrap()
    };
    assert_eq!(px(2, 1), BG);
    assert_eq!(px(2, (row * 1.5) as u32), HOVER, "the second row");
    assert_eq!(px(2, (row * 2.5) as u32), BG);
    let at_2 = paint_rows(&rows(), &look(), &palette(), None, row, &font, 2.0).unwrap();
    assert_eq!((at_2.width, at_2.height), (2 * w, 2 * h));
}

#[test]
fn a_hovered_row_past_the_end_lights_nothing() {
    let font = FontContext::new("sans-serif", 14.0).unwrap();
    let (_, _, row) = measure_rows(&rows(), &look(), &font);
    let none = paint_rows(&rows(), &look(), &palette(), None, row, &font, 1.0).unwrap();
    let past = paint_rows(&rows(), &look(), &palette(), Some(9), row, &font, 1.0).unwrap();
    assert_eq!(none, past);
}

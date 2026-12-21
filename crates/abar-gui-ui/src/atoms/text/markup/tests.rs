use super::{Attr, MarkupError, parse, parse_color};

#[test]
fn plain_text_passes_through() {
    let p = parse("hello world", 16.0).unwrap();
    assert_eq!(p.text, "hello world");
    assert!(p.spans.is_empty());
}

#[test]
fn span_foreground_is_bgra() {
    let p = parse(r##"a <span foreground="#00c1e4">1</span> b"##, 16.0).unwrap();
    assert_eq!(p.text, "a 1 b");
    assert_eq!(p.spans.len(), 1);
    assert_eq!(p.spans[0].range, 2..3);
    assert_eq!(
        p.spans[0].attrs,
        vec![Attr::Foreground([0xe4, 0xc1, 0x00, 255])]
    );
}

#[test]
fn entities_are_decoded() {
    let p = parse("&lt;&amp;&gt; &#65;&#x42;", 16.0).unwrap();
    assert_eq!(p.text, "<&> AB");
}

#[test]
fn nested_spans_keep_opening_order() {
    let p = parse("<b>x<i>y</i></b>", 16.0).unwrap();
    assert_eq!(p.text, "xy");
    assert_eq!(p.spans[0].range, 0..2);
    assert_eq!(p.spans[0].attrs, vec![Attr::Weight(700.0)]);
    assert_eq!(p.spans[1].range, 1..2);
    assert_eq!(p.spans[1].attrs, vec![Attr::Italic(true)]);
}

#[test]
fn big_scales_relative_to_enclosing_size() {
    let p = parse("<big><big>x</big></big>", 10.0).unwrap();
    let Attr::Size(inner) = p.spans[1].attrs[0] else {
        panic!("expected size");
    };
    assert!((inner - 14.4).abs() < 1e-4);
}

#[test]
fn malformed_markup_is_rejected() {
    assert_eq!(
        parse("<b>x</i>", 16.0),
        Err(MarkupError::MismatchedClose("i".into()))
    );
    assert_eq!(parse("<b>x", 16.0), Err(MarkupError::Unclosed("b".into())));
    assert_eq!(
        parse("<blink>x</blink>", 16.0),
        Err(MarkupError::UnknownTag("blink".into()))
    );
    assert!(parse("&bogus;", 16.0).is_err());
}

#[test]
fn unknown_span_attributes_are_ignored() {
    let p = parse(r#"<span gravity="south" weight="bold">x</span>"#, 16.0).unwrap();
    assert_eq!(p.spans[0].attrs, vec![Attr::Weight(700.0)]);
}

#[test]
fn color_formats() {
    assert_eq!(parse_color("#f00"), Some([0, 0, 255, 255]));
    assert_eq!(parse_color("#11223380"), Some([0x33, 0x22, 0x11, 0x80]));
    assert_eq!(parse_color("#ffff00000000"), Some([0, 0, 255, 255]));
    assert_eq!(parse_color("White"), Some([255, 255, 255, 255]));
    assert_eq!(parse_color("#12"), None);
}

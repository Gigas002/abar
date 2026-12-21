use super::{FontContext, single_line};

#[test]
fn text_measures_non_zero() {
    let font = FontContext::new("sans-serif", 14.0).expect("font");
    let (w, h) = font.measure("Hello");
    assert!(w > 0.0 && h > 0.0, "got {w}x{h}");
    let (mw, _) = font.measure_markup("<b>Hello</b>");
    assert!(mw >= w * 0.9, "bold markup width {mw} vs plain {w}");
}

#[test]
fn font_description_strips_style_and_size() {
    // Unknown families still construct; parley falls back to system fonts.
    assert!(FontContext::new("Nonexistent Family Bold Italic 12", 12.0).is_ok());
    assert!(FontContext::new("", 12.0).is_err());
}

#[test]
fn text_with_newlines_stays_one_line_high() {
    let font = FontContext::new("sans-serif", 14.0).expect("font");
    let (_, one) = font.measure("line one");
    for text in [
        "line one\nline two",
        "tab\there",
        "esc\u{1b}[31m",
        "c1\u{85}next",
    ] {
        assert_eq!(font.measure(text).1, one, "{text:?}");
    }
    // Entities in markup can produce a newline too.
    assert_eq!(font.measure_markup("<b>a</b>&#10;<i>b</i>").1, one);
    assert_eq!(single_line("a\nb\u{85}c"), "a b\u{a0}c");
}

#[test]
fn fallback_scripts_keep_consistent_line_height() {
    let font = FontContext::new("sans-serif", 16.0).expect("font");
    let (_, base) = font.measure("Hello");
    for text in [
        "日本語テスト",
        "Hello — 日本語",
        "𝐇𝐎𝐋𝐋𝐎𝐖 𝐊𝐍𝐈𝐆𝐇𝐓 + 𝐒𝐈𝐋𝐊𝐒𝐎𝐍𝐆 𝐎𝐒𝐓",
    ] {
        assert_eq!(font.measure(text).1, base, "{text:?}");
    }
}

#[test]
fn mathematical_alphanumeric_symbols_do_not_render_as_notdef() {
    let font = FontContext::new("DejaVu Sans", 16.0).expect("font");
    let layout = font.layout("𝐇𝐎𝐋𝐋𝐎𝐖 𝐊𝐍𝐈𝐆𝐇𝐓", false);
    let glyph_ids: Vec<u32> = layout
        .lines()
        .flat_map(|line| line.items())
        .filter_map(|item| match item {
            parley::PositionedLayoutItem::GlyphRun(gr) => Some(gr),
            _ => None,
        })
        .flat_map(|gr| gr.positioned_glyphs().map(|g| g.id))
        .collect();
    assert!(!glyph_ids.is_empty());
    assert!(
        glyph_ids.iter().all(|&id| id != 0),
        "unexpected .notdef glyphs: {glyph_ids:?}"
    );
}

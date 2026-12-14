//! Real writer inputs for tools/acroform-reference/acrobat/rich_text.
use std::path::PathBuf;
use std::sync::Arc;

use krilla::color::rgb;
use krilla::configure::PdfVersion;
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::rich_text::{
    KerningMode, ListMarker, ListStyle, RichText, RichTextList, RichTextListItem, RichTextStyle,
    UnderlineStyle,
};
use krilla::form::variable_text::TextAlignment;
use krilla::form::{FieldTree, FormField};
use krilla::geom::Rect;
use krilla::page::PageSettings;
use krilla::text::Font;
use krilla::Document;

use super::version;
use crate::{NOTO_SANS, NOTO_SANS_ARABIC, NOTO_SANS_CJK};

fn examples(pdf: PdfVersion) -> Vec<(String, RichText)> {
    let normal = RichTextStyle::default();
    let mut cases = vec![];
    let mut add = |name: &str, style| {
        cases.push((name.to_owned(), RichText::new().with_span("AV WA", style)));
    };
    add("plain", normal);
    add("blue", normal.with_color(rgb::Color::new(0, 0, 255)));
    add("large", normal.with_font_size(20.).unwrap());
    add(
        "right",
        normal.with_paragraph_alignment(TextAlignment::Right),
    );
    add("underline", normal.with_underline(UnderlineStyle::Single));
    add("strike", normal.with_line_through(true));
    add("indent", normal.with_first_line_indent(12.).unwrap());
    add("margins", normal.with_margins(3., 4., 5., 10.).unwrap());
    add("justify", normal.with_justification(true));
    if pdf == PdfVersion::Pdf20 {
        add("tracking", normal.with_letter_spacing(3.).unwrap());
        add("relative", normal.with_letter_spacing_em(0.25).unwrap());
        add("horizontal", normal.with_font_scale(150., 100.).unwrap());
        add("vertical", normal.with_font_scale(100., 150.).unwrap());
        add("pair", normal.with_kerning(KerningMode::Pair));
        add("unpaired", normal.with_kerning(KerningMode::None));
        add("double", normal.with_underline(UnderlineStyle::Double));
        add("word", normal.with_underline(UnderlineStyle::Word));
        add(
            "doubleWord",
            normal.with_underline(UnderlineStyle::DoubleWord),
        );
        add(
            "combined",
            normal
                .with_underline(UnderlineStyle::DoubleWord)
                .with_line_through(true),
        );
    }
    cases.push((
        "spaces".into(),
        RichText::new().with_span("AV   WA", normal),
    ));
    let mut lines = RichText::new().with_span("AV", normal.with_line_height(24.).unwrap());
    lines.push_line_break();
    lines.push_span("WA", normal);
    cases.push(("lines".into(), lines));
    if pdf == PdfVersion::Pdf20 {
        let child = RichTextList::new(ListStyle::Ordered)
            .with_marker(ListMarker::LowerLatin)
            .with_item(RichTextListItem::plain("WA"));
        let mut nested = RichText::new();
        nested
            .push_rich_list(
                RichTextList::new(ListStyle::Ordered)
                    .with_start(4)
                    .with_compound(true)
                    .with_item(RichTextListItem::plain("AV").with_child(child)),
            )
            .unwrap();
        cases.push(("nested".into(), nested));
        for (name, marker) in [
            ("disc", ListMarker::Disc),
            ("circle", ListMarker::Circle),
            ("square", ListMarker::Square),
            ("none", ListMarker::None),
            ("decimal", ListMarker::Decimal),
            ("decimal-leading-zero", ListMarker::DecimalLeadingZero),
            ("lower-latin", ListMarker::LowerLatin),
            ("upper-latin", ListMarker::UpperLatin),
            ("lower-greek", ListMarker::LowerGreek),
            ("upper-greek", ListMarker::UpperGreek),
            ("lower-roman", ListMarker::LowerRoman),
            ("upper-roman", ListMarker::UpperRoman),
            ("arabic-indic", ListMarker::ArabicIndic),
            ("persian", ListMarker::Persian),
            ("khmer", ListMarker::Khmer),
            ("lao", ListMarker::Lao),
            ("thai", ListMarker::Thai),
            ("cambodian", ListMarker::Cambodian),
            ("urdu", ListMarker::Urdu),
            ("lower-alpha", ListMarker::LowerAlpha),
            ("upper-alpha", ListMarker::UpperAlpha),
            ("hangul", ListMarker::Hangul),
            ("hangul-consonant", ListMarker::HangulConsonant),
            ("hiragana", ListMarker::Hiragana),
            ("hiragana-iroha", ListMarker::HiraganaIroha),
            ("katakana", ListMarker::Katakana),
            ("katakana-iroha", ListMarker::KatakanaIroha),
            ("hebrew", ListMarker::Hebrew),
            ("japanese-formal", ListMarker::JapaneseFormal),
            ("japanese-informal", ListMarker::JapaneseInformal),
            ("simp-chinese-formal", ListMarker::SimplifiedChineseFormal),
            (
                "simp-chinese-informal",
                ListMarker::SimplifiedChineseInformal,
            ),
            ("trad-chinese-formal", ListMarker::TraditionalChineseFormal),
            (
                "trad-chinese-informal",
                ListMarker::TraditionalChineseInformal,
            ),
        ] {
            let mut list = RichText::new();
            list.push_rich_list(
                RichTextList::new(ListStyle::Ordered)
                    .with_marker(marker)
                    .with_item(RichTextListItem::plain("AV"))
                    .with_item(RichTextListItem::plain("WA")),
            )
            .unwrap();
            cases.push((format!("list-{name}"), list));
        }
    }
    cases
}

fn write_examples(pdf: PdfVersion, edition: &str) {
    let cases = examples(pdf);
    let mut doc = Document::new_with(version(pdf));
    let mut fallback = vec![
        Font::new(NOTO_SANS_CJK.clone(), 0).unwrap(),
        Font::new(NOTO_SANS_ARABIC.clone(), 0).unwrap(),
    ];
    // The Windows comparison supplies additional faces for Southeast Asian
    // and Hebrew counters. Keep platform fonts out of the regular snapshots.
    if let Some(paths) = std::env::var_os("KRILLA_RICH_FONTS") {
        for path in std::env::split_paths(&paths) {
            let bytes = Arc::new(std::fs::read(path).unwrap());
            fallback.push(Font::new(bytes.into(), 0).unwrap());
        }
    }
    doc.set_form_fallback_fonts(fallback);
    let style = TextFieldStyle::new(
        Font::new(NOTO_SANS.clone(), 0).unwrap(),
        FontSize::Fixed(12.),
    )
    .unwrap();
    let mut fields = FieldTree::new();
    for group in cases.chunks(8) {
        let mut page = doc.start_page_with(PageSettings::from_wh(612., 792.).unwrap());
        for (row, (name, value)) in group.iter().enumerate() {
            let mut field = FormField::text(name.clone())
                .with_text_style(&style)
                .with_multiline(true)
                .with_rich_value(Some(value.clone()));
            let rect = Rect::from_xywh(24., 24. + 92. * row as f32, 320., 80.).unwrap();
            let widget = field.new_widget_styled(rect);
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
        }
        page.finish();
    }
    doc.set_field_tree(fields);
    let bytes = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("/RV ").count(), cases.len());
    if let Some(dir) = std::env::var_os("KRILLA_RICH_OUT") {
        let path = PathBuf::from(dir).join(edition);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("krilla.pdf"), bytes).unwrap();
    }
}

#[test]
fn pdf17() {
    write_examples(PdfVersion::Pdf17, "1.7");
}

#[test]
fn pdf20() {
    write_examples(PdfVersion::Pdf20, "2.0");
}

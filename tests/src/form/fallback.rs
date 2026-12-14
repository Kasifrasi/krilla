use super::*;
use crate::{
    metadata_2, settings_1, settings_26, NOTO_SANS, NOTO_SANS_ARABIC, NOTO_SANS_CJK,
    NOTO_SANS_DEVANAGARI,
};
use krilla::error::KrillaError;
use krilla::form::appearance::{FontSize, TextFieldStyle};

fn arabic() -> Font {
    Font::new(NOTO_SANS_ARABIC.clone(), 0).unwrap()
}

fn document(value: &str, display: &str, fallbacks: Vec<Font>) -> Document {
    document_with(settings_1(), value, display, fallbacks)
}

fn document_with(
    settings: krilla::SerializeSettings,
    value: &str,
    display: &str,
    fallbacks: Vec<Font>,
) -> Document {
    let mut doc = Document::new_with(settings);
    let style =
        TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), FontSize::Auto).unwrap();
    let mut page = doc.start_page();
    let mut field = FormField::text("description".into())
        .with_text_style(&style)
        .with_value(Some(value.into()));
    field.set_display_value(Some(display.into()));
    let widget = field.new_widget_styled(wh_to_rect(105., 25.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field.into()],
    });
    doc.set_strict_form_appearances(true);
    doc.set_form_fallback_fonts(fallbacks);
    doc
}

#[test]
fn fallback_applies_only_to_the_initial_drawing() {
    let code = "EUR";
    let label = "EUR مبلغ";
    for fallback in [
        vec![],
        vec![super::embedded_font::with_permissions(
            NOTO_SANS_ARABIC.as_ref(),
            4,
            2,
        )],
        vec![super::embedded_font::with_permissions(
            NOTO_SANS_ARABIC.as_ref(),
            4,
            0x208,
        )],
    ] {
        assert_eq!(
            document(code, label, fallback).finish().err(),
            Some(KrillaError::InvalidTextAppearance(
                "drawing font produced a missing glyph"
            ))
        );
    }
    let pdf = document(code, label, vec![arabic()]).finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("NotoSansArabic"));
    assert!(text.contains("/V (EUR)"));
    assert!(text.contains("/DA (/ff0 0 Tf"));
    assert_eq!(
        document(label, label, vec![arabic()]).finish().err(),
        Some(KrillaError::InvalidTextAppearance(
            "editing font lacks a required character"
        ))
    );
    let original = document(code, code, vec![]).finish().unwrap();
    let unused = document(code, code, vec![arabic()]).finish().unwrap();
    assert!(original == unused);
}

#[test]
fn full_cff_fallback_depends_on_output_version() {
    let data = crate::LIBERTINUS_SERIF.as_ref();
    let full = super::embedded_font::with_permissions(data, 4, 0x108);
    let usable = Font::new(crate::LIBERTINUS_SERIF.clone(), 0).unwrap();
    // Noto Sans lacks the arrow. PDF 1.4 must skip the first candidate,
    // PDF 1.7 can embed that candidate as a complete OpenType program.
    for (settings, complete) in [(crate::settings_17(), false), (settings_1(), true)] {
        let pdf = document_with(settings, "EUR", "→", vec![full.clone(), usable.clone()])
            .finish()
            .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("LibertinusSerif"));
        assert_eq!(text.contains("/Subtype /OpenType"), complete);
        assert_eq!(text.contains("/Subtype /CIDFontType0C"), !complete);
    }
}

#[test]
fn mixed_scripts_use_matching_measurement_and_drawing() {
    let mut doc = Document::new_with(settings_26());
    doc.set_metadata(metadata_2());
    doc.set_form_fallback_fonts(vec![
        arabic(),
        Font::new(NOTO_SANS_DEVANAGARI.clone(), 0).unwrap(),
        Font::new(NOTO_SANS_CJK.clone(), 0).unwrap(),
    ]);
    let style =
        TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), FontSize::Auto).unwrap();
    let mut page = doc.start_page_with(PageSettings::from_wh(350., 212.).unwrap());
    let mut tree = FieldTree::new();
    let mut title = FormField::text("title".into())
        .with_text_style(&style)
        .with_value(Some("مبلغ 123 EUR".into()));
    for (y, width) in [(12., 315.), (56., 85.)] {
        let widget = title.new_widget_styled(Rect::from_xywh(15., y, width, 36.).unwrap());
        page.add_widget_annotation(&mut title, widget.into());
    }
    tree.push(title);
    let mut notes = FormField::text("notes".into())
        .with_text_style(&style)
        .with_multiline(true)
        .with_value(Some(
            "Latin مرحبا 123 नमस्ते العربية 456 EUR\nZwölf Euro".into(),
        ));
    let widget = notes.new_widget_styled(Rect::from_xywh(15., 100., 131., 86.).unwrap());
    page.add_widget_annotation(&mut notes, widget.into());
    tree.push(notes);
    let mut combo = FormField::combobox("language".into())
        .with_options(vec![ChoiceOption::new(
            "zh".into(),
            Some("Chinese 中文".into()),
        )])
        .with_value(Some(0))
        .with_text_style(&style);
    let widget = combo.new_widget_styled(Rect::from_xywh(175., 100., 150., 36.).unwrap());
    page.add_widget_annotation(&mut combo, widget.into());
    tree.push(combo);
    page.finish();
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("NotoSansArabic") && text.contains("NotoSansCJK"));
    // The primary Noto Sans already covers Devanagari.
    assert!(!text.contains("NotoSansDevanagari"));
    assert_eq!(text.matches("/DA (/ff0 0 Tf").count(), 3);
    assert!(text.contains("/V (zh)"));
    let streams: Vec<_> = text
        .split("/Tx BMC")
        .skip(1)
        .map(|s| s.split_once("endstream").unwrap().0)
        .collect();
    assert_eq!(streams.len(), 4);
    let mut sizes = Vec::new();
    for stream in &streams[..2] {
        let points: Vec<f32> = stream
            .lines()
            .filter(|l| l.ends_with(" Tf"))
            .map(|l| l.split_whitespace().nth(1).unwrap().parse().unwrap())
            .collect();
        assert!(
            points.len() >= 2 && points.iter().all(|s| *s == points[0]),
            "{stream}"
        );
        sizes.push(points[0]);
    }
    assert!(sizes[0] > sizes[1], "{sizes:?}");
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("mixed_scripts_A4", &pdf);
    }
}

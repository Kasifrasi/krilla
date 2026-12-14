use super::*;
use crate::{
    metadata_2, settings_1, settings_10, settings_19, settings_26, settings_27, settings_28,
    settings_30, settings_7, NOTO_SANS, NOTO_SANS_VAR,
};
use krilla::error::KrillaError;
use krilla::SerializeSettings;

fn text_form(settings: SerializeSettings, editing_font: Font) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let mut page = doc.start_page();
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let mut surface = page.surface();
    let mut builder = surface.stream_builder();
    let mut content = builder.surface_with_bbox(wh_to_rect(200.0, 24.0));
    content.start_variable_text();
    content.draw_text(
        Point::from_xy(2.0, 16.0),
        font,
        12.0,
        "123",
        false,
        TextDirection::Auto,
    );
    content.end_variable_text();
    content.finish();
    let stream = builder.finish();
    surface.finish();

    let mut fields = FieldTree::new();
    for (i, name) in ["first", "second"].into_iter().enumerate() {
        let mut field = FormField::text(name.into())
            .with_value(Some("123".into()))
            .with_appearance(VariableAppearance {
                font: FormFont::Embedded(editing_font.clone()),
                font_size: 12.0,
                ..Default::default()
            });
        let rect = Rect::from_xywh(50.0, 50.0 + i as f32 * 40.0, 200.0, 24.0).unwrap();
        let widget = field.new_widget(rect, stream.clone());
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    doc
}

#[test]
fn shared_editing_font() {
    for (name, settings) in [
        ("pdf17", settings_1()),
        ("pdf20", settings_30()),
        ("a1b", settings_19()),
        ("a2b", settings_7()),
        ("a3b", settings_10()),
        ("a4", settings_26()),
        ("a4f", settings_27()),
        ("a4e", settings_28()),
    ] {
        let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
        let pdf = text_form(settings, font).finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("embedded_font_{name}"), &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        // One subset for initial appearances and one full font shared by both fields.
        assert_eq!(text.matches("/FontFile2 ").count(), 2);
        // Editing the first field must not rewrite the second appearance in place.
        let appearances: Vec<_> = text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("/N ") && line.ends_with(" 0 R"))
            .collect();
        assert_eq!(appearances.len(), 2);
        assert_ne!(appearances[0], appearances[1]);
        assert_eq!(text.matches("/BaseFont /NotoSans-Regular").count(), 2);
        assert_eq!(text.matches("/DA (/ff0 12 Tf)").count(), 2);
        assert_eq!(text.matches("/ff0 ").count(), 3);
        assert!(text.contains(&format!("/Length1 {}", NOTO_SANS.as_ref().len())));
    }
}

#[test]
fn unsupported_editing_fonts() {
    for data in [LIBERTINUS_SERIF.clone(), NOTO_SANS_VAR.clone()] {
        let font = Font::new(data, 0).unwrap();
        let result = text_form(settings_30(), font.clone()).finish();
        assert!(matches!(result, Err(KrillaError::Font(rejected, _)) if rejected == font));
    }
}

#[test]
fn invalid_editing_font_name() {
    // Replace the first character in both UTF-16BE occurrences of the name.
    let mut bytes = NOTO_SANS.as_ref().to_vec();
    let name: Vec<_> = "NotoSans-Regular"
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    while let Some(offset) = bytes.windows(name.len()).position(|s| s == name) {
        bytes[offset + 1] = b'/';
    }
    let font = Font::new(bytes.into(), 0).unwrap();
    let error = text_form(settings_30(), font).finish().unwrap_err();
    assert!(matches!(error, KrillaError::Font(_, message) if message.contains("PostScript name")));
}

#[test]
fn choice_fields_can_use_distinct_editing_fonts() {
    let mut doc = Document::new_with(settings_30());
    doc.start_page().finish();
    let mut fields = FieldTree::new();
    let appearance = |font| VariableAppearance {
        font: FormFont::Embedded(Font::new(font, 0).unwrap()),
        font_size: 10.0,
        ..Default::default()
    };
    fields.push(
        FormField::combobox("combo".into())
            .with_edit(true)
            .with_appearance(appearance(NOTO_SANS.clone())),
    );
    fields.push(
        FormField::listbox("list".into())
            .with_options(vec![ChoiceOption::new("one".into(), None)])
            .with_appearance(appearance(crate::DEJAVU_SANS_MONO.clone())),
    );
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/FontFile2 ").count(), 2);
    assert!(text.contains("/DA (/ff0 10 Tf)"));
    assert!(text.contains("/DA (/ff1 10 Tf)"));
}

#[test]
fn comb_and_password_archival() {
    for (profile, settings) in [("A2b", settings_7()), ("A4", settings_26())] {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(metadata_2());
        let mut page = doc.start_page();
        let mut fields = FieldTree::new();
        let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
        for (i, mut field) in [
            FormField::text("code".into())
                .with_comb(true)
                .with_max_length(Some(6))
                .with_value(Some("A12".into())),
            FormField::text("password".into()).with_password(true),
        ]
        .into_iter()
        .enumerate()
        {
            field.set_alt_name(Some(["Code", "Password"][i].into()));
            field.set_appearance(VariableAppearance {
                font: FormFont::Embedded(font.clone()),
                ..Default::default()
            });
            let rect = Rect::from_xywh(20.0, 20.0 + i as f32 * 32.0, 160.0, 24.0).unwrap();
            let widget = field.new_widget_auto(
                rect,
                krilla::form::appearance::TextWidgetStyle::new(font.clone(), 12.0),
            );
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
        }
        page.finish();
        doc.set_field_tree(fields);
        let pdf = doc.finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("comb_password_{profile}"), &pdf);
        }
    }
}

#[test]
fn editing_font_needs_mapped_truetype_outlines() {
    // These fonts include glyf and loca, but the encoded characters are
    // drawn entirely via COLR or SVG. A reader using only glyf sees blank text.
    for data in [
        crate::NOTO_COLOR_EMOJI_COLR.clone(),
        crate::NOTO_COLOR_EMOJI_SVG.clone(),
    ] {
        let font = Font::new(data, 0).unwrap();
        let result = text_form(settings_30(), font.clone()).finish();
        assert!(matches!(result, Err(KrillaError::Font(rejected, _)) if rejected == font));
    }
}

#[test]
fn editing_font_maps_unused_unicode_glyphs() {
    use skrifa::{FontRef, MetadataProvider};
    // The initial appearance only contains digits. Check that the editing
    // font still maps Arabic, Devanagari and a supplementary plane digit.
    for (data, ch, encoded) in [
        (crate::NOTO_SANS_ARABIC.clone(), 'ا', "0627"),
        (crate::NOTO_SANS_DEVANAGARI.clone(), 'ह', "0939"),
        (crate::DEJAVU_SANS_MONO.clone(), '\u{1D7F6}', "D835DFF6"),
    ] {
        let gid = FontRef::from_index(data.as_ref(), 0)
            .unwrap()
            .charmap()
            .map(ch)
            .unwrap()
            .to_u32();
        let font = Font::new(data, 0).unwrap();
        let pdf = text_form(settings_30(), font).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(
            text.contains(&format!("<{gid:04X}> <{encoded}>")),
            "missing {ch} for glyph {gid}"
        );
    }
}

use super::*;
use crate::{metadata_2, settings_1, settings_7, NOTO_SANS};
use krilla::configure::{ConfigurationBuilder, PdfVersion};
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::kind::Text;
use krilla::form::rich_text::{RichText, RichTextStyle, TextDecoration};
use krilla::form::variable_text::TextAlignment;
use krilla::form::FieldGroupDefaults;
use krilla::SerializeSettings;

fn version(version: PdfVersion) -> SerializeSettings {
    SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_version(version)
            .finish()
            .unwrap(),
        ..settings_1()
    }
}

fn rich(text: &str) -> FormField<Text> {
    FormField::text("notes".into()).with_rich_value(Some(
        RichText::new().with_span(text, RichTextStyle::default()),
    ))
}

fn finish(
    settings: SerializeSettings,
    field: FormField<Text>,
    widget: bool,
) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let mut page = doc.start_page();
    let mut field = field;
    if !widget {
        // PDF 2.0 requires an embedded editing font even without an automatic appearance.
        let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
        field.set_text_style(&TextFieldStyle::new(font, FontSize::Auto)?);
    }
    if widget {
        let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
        let style = TextFieldStyle::new(font, FontSize::Auto)?.with_alignment(TextAlignment::Right);
        field.set_text_style(&style);
        let widget = field.new_widget_styled(Rect::from_xywh(10., 10., 140., 65.).unwrap());
        page.add_widget_annotation(&mut field, widget.into());
    }
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    doc.finish()
}

#[test]
fn xhtml_is_versioned_and_escapes_text_only() {
    for (v, spec) in [
        (PdfVersion::Pdf15, "2.0"),
        (PdfVersion::Pdf16, "2.2"),
        (PdfVersion::Pdf17, "2.4"),
        (PdfVersion::Pdf20, "3.3"),
    ] {
        let pdf = finish(version(v), rich("</p><script>&x;]]><a><object>"), false).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Ff 33554432"));
        assert!(text.contains("/V (</p><script>&x;]]><a><object>)"));
        assert!(!text.contains("/XFA "));
        assert!(text.contains("/DS (text-align:left;font-family:"));
        let xml = text
            .split_once("/RV (")
            .unwrap()
            .1
            .split_once("</body>")
            .unwrap()
            .0;
        assert!(xml.contains(&format!("xfa:spec=\"{spec}\"")));
        if v == PdfVersion::Pdf20 {
            assert!(!xml.contains("xfa:APIVersion"));
        } else {
            assert!(xml.contains("xfa:APIVersion=\"krilla:"));
        }
        assert!(xml.starts_with(r#"<body xmlns="http://www.w3.org/1999/xhtml" xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/" xfa:contentType="text/html" "#));
        assert!(xml.contains("<p>&lt;/p&gt;&lt;script&gt;&amp;x;]]&gt;&lt;a&gt;&lt;object&gt;</p>"));
        assert!(!xml.contains("<script>"));
    }
}

#[test]
fn rich_stream_keeps_the_rich_text_flag() {
    for v in [PdfVersion::Pdf17, PdfVersion::Pdf20] {
        let field = rich(&"a".repeat(32768)).with_appearance(VariableAppearance {
            font: FormFont::Embedded(Font::new(NOTO_SANS.clone(), 0).unwrap()),
            ..Default::default()
        });
        let bytes = finish(version(v), field, false).unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(pdf.contains("/Ff 33554432"));
        let id = pdf
            .split_once("/RV ")
            .unwrap()
            .1
            .split_once(" 0 R")
            .unwrap()
            .0;
        let stream = pdf
            .split_once(&format!("\n{id} 0 obj"))
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0;
        assert!(
            stream.contains("/Length ")
                && stream.contains("stream\n")
                && stream.contains("endstream")
        );
    }
}

#[test]
fn incompatible_fields_and_invalid_xml_fail_without_echoing_values() {
    let mut over = rich("hidden");
    over.set_display_value(Some("hidden".into()));
    let split = RichText::new()
        .with_span("hidden", RichTextStyle::default())
        .with_span(
            "\u{301}",
            RichTextStyle::default().with_decoration(TextDecoration::Underline),
        );
    for field in [
        over,
        rich("hidden\0"),
        rich("hidden\nline"),
        rich("hidden").with_max_length(Some(2)),
        rich("hidden").with_password(true),
        rich("").with_password(true),
        rich("hidden").with_comb(true).with_max_length(Some(10)),
        FormField::text("test".into()).with_rich_value(Some(split)),
    ] {
        let err = finish(settings_1(), field, false).unwrap_err();
        assert!(matches!(err, KrillaError::InvalidTextAppearance(_)));
        assert!(!err.to_string().contains("hidden"));
    }
    assert!(matches!(
        finish(version(PdfVersion::Pdf14), rich("hidden"), false),
        Err(KrillaError::InvalidTextAppearance(_))
    ));
    let pdf = finish(
        version(PdfVersion::Pdf14),
        rich("hidden").with_value(Some("plain".into())),
        false,
    )
    .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/V (plain)"));
    assert!(!text.contains("hidden") && !text.contains("/DS ") && !text.contains("/RV "));
}

#[test]
fn long_values_use_streams_only_above_the_encoded_limit() {
    for (short, long) in [
        ("a".repeat(32767), "a".repeat(32768)),
        ("é".repeat(16382), "é".repeat(16383)),
        ("同".repeat(16382), "同".repeat(16383)),
        ("🦀".repeat(8191), "🦀".repeat(8192)),
    ] {
        let plain = |value: String| FormField::text("test".into()).with_value(Some(value));
        finish(version(PdfVersion::Pdf14), plain(short.clone()), false).unwrap();
        assert!(matches!(
            finish(version(PdfVersion::Pdf14), plain(long.clone()), false),
            Err(KrillaError::InvalidTextAppearance(_))
        ));
        let pdf = finish(
            version(PdfVersion::Pdf15),
            rich(&long).with_default_value(Some(long)),
            false,
        )
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        if crate::STORE.is_some() && short.starts_with('同') {
            crate::write_snapshot_to_store("rich_text_long", &pdf);
        }
        for key in ["/V ", "/DV ", "/RV "] {
            assert!(text
                .lines()
                .map(str::trim)
                .any(|l| l.starts_with(key) && l.ends_with(" 0 R")));
        }
        let pdf = finish(version(PdfVersion::Pdf15), rich(&short), false).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/V (") || text.contains("/V <FEFF"));
        assert!(text
            .lines()
            .map(str::trim)
            .any(|l| l.starts_with("/RV ") && l.ends_with(" 0 R")));
    }
}

#[test]
fn archival_inline_values_use_the_encoded_byte_length() {
    // Three UTF-8 bytes per character, but only two in the PDF string.
    let value = "अ".repeat(10923);
    let reset = "अ".repeat(16382);
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Auto).unwrap();
    for (settings, field, has_rich_value) in [
        (
            crate::settings_19(),
            FormField::text("notes".into()).with_value(Some(value.clone())),
            false,
        ),
        (settings_7(), rich(&value), true),
    ] {
        let field = field
            .with_text_style(&style)
            .with_default_value(Some(reset.clone()));
        let pdf = finish(settings, field, false).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains(&format!("/V <FEFF{}>", "0905".repeat(10923))));
        assert!(text.contains(&format!("/DV <FEFF{}>", "0905".repeat(16382))));
        assert_eq!(text.contains("/RV <FEFF"), has_rich_value);
    }
}

#[test]
fn inherited_long_values_are_checked_and_written_once() {
    let grouped = |version_arg| {
        let mut doc = Document::new_with(version(version_arg));
        doc.start_page().finish();
        let mut group = FieldGroup::new("order".into());
        group.push(FormField::text("one".into()));
        group.push(FormField::text("two".into()));
        let mut fields = FieldTree::new();
        fields.push(group);
        doc.set_field_tree(fields);
        doc.set_field_group_defaults(
            "order".into(),
            FieldGroupDefaults::new().with_text_value("a".repeat(32768)),
        );
        doc.finish()
    };
    assert!(matches!(
        grouped(PdfVersion::Pdf14),
        Err(KrillaError::InvalidTextAppearance(_))
    ));
    let pdf = grouped(PdfVersion::Pdf15).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(
        text.lines()
            .map(str::trim)
            .filter(|l| l.starts_with("/V ") && l.ends_with(" 0 R"))
            .count(),
        1
    );
}

#[test]
fn rich_styles_reject_invalid_geometry_conflicts_and_missing_glyphs() {
    let normal = RichTextStyle::default();
    for size in [0., -1., f32::NAN, f32::INFINITY] {
        assert!(normal.with_font_size(size).is_err());
    }
    assert!(normal.with_baseline_shift(f32::NAN).is_err());
    for value in [
        RichText::new()
            .with_span("a", normal)
            .with_span("b", normal.with_paragraph_alignment(TextAlignment::Center)),
        RichText::new().with_font_span("漢", normal, Font::new(NOTO_SANS.clone(), 0).unwrap()),
    ] {
        let field = FormField::text("notes".into()).with_rich_value(Some(value));
        assert!(matches!(
            finish(settings_1(), field, false),
            Err(KrillaError::InvalidTextAppearance(_))
        ));
    }
}

#[test]
fn pdf20_preserves_space_runs_in_styled_text() {
    let style = RichTextStyle::default().with_decoration(TextDecoration::Underline);
    let value = RichText::new()
        .with_span("A  B ", style)
        .with_span(" C", RichTextStyle::default());
    assert_eq!(value.plain_text(), "A  B  C");
    let field = FormField::text("notes".into())
        .with_rich_value(Some(value))
        .with_multiline(true);
    let pdf = finish(version(PdfVersion::Pdf20), field, false).unwrap();
    let data = String::from_utf8_lossy(&pdf);
    assert!(data.contains(r#"<span style="text-decoration:underline;">A</span><span style="text-decoration:underline;xfa-spacerun:yes">&#160;&#160;</span><span style="text-decoration:underline;">B</span><span style="text-decoration:underline;xfa-spacerun:yes">&#160;</span><span style="xfa-spacerun:yes">&#160;</span>C"#));
    let pdf = finish(version(PdfVersion::Pdf17), rich("A  B"), false).unwrap();
    assert!(!String::from_utf8_lossy(&pdf).contains("xfa-spacerun"));
}

#[test]
fn tracking_requires_pdf20() {
    let normal = RichTextStyle::default();
    let v = RichText::new().with_span("AB", normal.with_letter_spacing(2.).unwrap());
    let field = || {
        FormField::text("notes".into())
            .with_multiline(true)
            .with_rich_value(Some(v.clone()))
    };
    assert!(finish(version(PdfVersion::Pdf17), field(), false).is_err());
    let pdf = finish(version(PdfVersion::Pdf20), field(), false).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains(r#"xfa:spec="3.3""#));
    assert!(normal.with_letter_spacing(f32::INFINITY).is_err());
}

#[test]
fn rich_scaling_and_kerning_require_pdf20() {
    use krilla::form::rich_text::KerningMode;
    let normal = RichTextStyle::default();
    for invalid in [0., -1., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(normal.with_font_scale(invalid, 100.).is_err());
        assert!(normal.with_font_scale(100., invalid).is_err());
    }
    for style in [
        normal.with_font_scale(100., 50.).unwrap(),
        normal.with_font_scale(150., 100.).unwrap(),
        normal.with_kerning(KerningMode::Pair),
        normal.with_kerning(KerningMode::None),
    ] {
        let value = RichText::new().with_span("AV", style);
        let field = FormField::text("notes".into()).with_rich_value(Some(value));
        assert!(matches!(
            finish(version(PdfVersion::Pdf17), field, false),
            Err(KrillaError::InvalidTextAppearance(_))
        ));
    }
}

#[test]
fn rich_decoration_keywords_and_version_limits() {
    use krilla::form::rich_text::UnderlineStyle::*;
    let normal = RichTextStyle::default();
    let strike = normal.with_line_through(true);
    assert_eq!(strike, normal.with_decoration(TextDecoration::LineThrough));
    assert_eq!(strike.with_line_through(false), normal);
    assert_eq!(
        strike.with_decoration(TextDecoration::Underline),
        normal.with_underline(Single)
    );
    for (style, css) in [
        (strike, "line-through"),
        (normal.with_underline(Single), "underline"),
        (normal.with_underline(Double), "double"),
        (normal.with_underline(Word), "word"),
        (normal.with_underline(DoubleWord), "double word"),
        (strike.with_underline(Single), "line-through underline"),
        (strike.with_underline(Double), "line-through double"),
        (strike.with_underline(Word), "line-through word"),
        (
            strike.with_underline(DoubleWord),
            "line-through double word",
        ),
    ] {
        let field = || {
            FormField::text("notes".into())
                .with_rich_value(Some(RichText::new().with_span("ab cd", style)))
        };
        for v in [
            PdfVersion::Pdf15,
            PdfVersion::Pdf16,
            PdfVersion::Pdf17,
            PdfVersion::Pdf20,
        ] {
            let result = finish(version(v), field(), false);
            if v < PdfVersion::Pdf20 && !matches!(css, "line-through" | "underline") {
                assert!(matches!(result, Err(KrillaError::InvalidTextAppearance(_))));
                continue;
            }
            let pdf = result.unwrap();
            let text = String::from_utf8_lossy(&pdf);
            assert!(text.contains(&format!(
                r#"<span style="text-decoration:{css};">ab cd</span>"#
            )));
        }
    }
}

#[test]
fn rich_defaults_resolve_the_editing_face_before_serialization() {
    use krilla::form::variable_text::{FormFont, VariableAppearance};
    let mut doc = Document::new_with(version(PdfVersion::Pdf20));
    doc.start_page().finish();
    let mut group = FieldGroup::new("order".into());
    group.push(rich("inherited"));
    let mut fields = FieldTree::new();
    fields.push(group);
    doc.set_field_tree(fields);
    doc.set_field_group_defaults(
        "order".into(),
        FieldGroupDefaults::new()
            .with_field_type(krilla::form::GroupFieldType::Text)
            .with_text_alignment(TextAlignment::Center)
            .with_appearance(VariableAppearance {
                font: FormFont::Embedded(Font::new(NOTO_SANS.clone(), 0).unwrap()),
                font_size: 11.,
                paint: Some(rgb::Color::new(0, 64, 128).into()),
                ..Default::default()
            }),
    );
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/DS (text-align:center;font-family:'Noto Sans';font-weight:400;font-style:normal;font-stretch:normal;font-size:11pt;color:#004080;)"));
    assert!(text.contains("<p>inherited</p>"));
}

#[test]
fn rich_widgets_require_manual_artwork() {
    assert!(matches!(
        finish(settings_1(), rich("styled"), true),
        Err(KrillaError::InvalidTextAppearance(
            "rich text requires manual artwork"
        ))
    ));
}

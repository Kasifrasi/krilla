mod adobe;

use super::*;
use crate::{metadata_2, settings_1, settings_26, settings_7, NOTO_SANS};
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
        let pdf = finish(
            version(v),
            rich("</p><script>&x;]]><a><object>"),
            v == PdfVersion::Pdf20,
        )
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Ff 33554432"));
        assert!(text.contains("/V (</p><script>&x;]]><a><object>)"));
        assert!(!text.contains("/XFA "));
        let alignment = if v == PdfVersion::Pdf20 {
            "right"
        } else {
            "left"
        };
        assert!(text.contains(&format!("/DS (text-align:{alignment};font-family:")));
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
fn italic_metadata_uses_longhand_css() {
    use skrifa::{raw::TableProvider, FontRef, Tag};
    // Simulate the OS/2 italic selection bit without changing the glyph outlines.
    let source = FontRef::from_index(NOTO_SANS.as_ref(), 0).unwrap();
    let offset = source
        .table_directory()
        .table_records()
        .iter()
        .find(|record| record.tag() == Tag::new(b"OS/2"))
        .unwrap()
        .offset() as usize;
    let range = source.os2().unwrap().fs_selection_byte_range();
    let mut bytes = NOTO_SANS.as_ref().to_vec();
    bytes[offset + range.start..offset + range.end].copy_from_slice(&1u16.to_be_bytes());
    let font = Font::new(bytes.into(), 0).unwrap();
    for v in [PdfVersion::Pdf17, PdfVersion::Pdf20] {
        let value = RichText::new().with_font_span("A", RichTextStyle::default(), font.clone());
        let field = FormField::text("notes".into()).with_rich_value(Some(value));
        let bytes = finish(version(v), field, true).unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        let xml = pdf
            .split_once("/RV (")
            .unwrap()
            .1
            .split_once("</body>")
            .unwrap()
            .0;
        assert!(xml.contains("font-style:italic;"), "{xml}");
        let style = pdf
            .split_once("/DS (")
            .unwrap()
            .1
            .split_once(')')
            .unwrap()
            .0;
        for css in [style, xml] {
            assert!(
                css.contains("font-family:")
                    && css.contains("font-weight:")
                    && !css.contains("font:")
            );
        }
        let ap = pdf
            .split_once("/Tx BMC")
            .unwrap()
            .1
            .split_once("EMC")
            .unwrap()
            .0;
        assert!(ap.contains(" Tf"));
    }
}

#[test]
fn paragraphs_and_colored_spans_share_the_automatic_layout() {
    for (settings, name) in [
        (settings_1(), "rich_text"),
        (settings_7(), "rich_text_A2b"),
        (settings_26(), "rich_text_A4"),
    ] {
        let value = RichText::new()
            .with_span("Total: ", RichTextStyle::default())
            .with_span(
                "42\r\nNew",
                RichTextStyle::default()
                    .with_color(rgb::Color::new(255, 0, 0))
                    .with_decoration(TextDecoration::Underline),
            )
            .with_span(
                " old",
                RichTextStyle::default()
                    .with_color(rgb::Color::new(0, 0, 255))
                    .with_decoration(TextDecoration::LineThrough),
            )
            .with_span(" end", RichTextStyle::default());
        assert_eq!(value.plain_text(), "Total: 42\nNew old end");
        let field = FormField::text("notes".into())
            .with_multiline(true)
            .with_rich_value(Some(value));
        let pdf = finish(settings, field, true).unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Ff 33558528"));
        assert!(text.contains("/DS (text-align:right;font-family:"));
        assert!(text.contains(
            "42</span></p><p><span style=\"color:#ff0000;text-decoration:underline;\">New"
        ));
        assert!(text.contains("color:#0000ff;text-decoration:line-through;"));
        assert!(text.contains("/Tx BMC"));
        assert!(text.contains("/DA "));
        if name == "rich_text" {
            let ap = text
                .split_once("/Tx BMC")
                .unwrap()
                .1
                .split_once("EMC")
                .unwrap()
                .0;
            assert!(ap.contains("1 0 0 rg"), "{ap}");
            assert!(ap.contains("0 0 1 rg"), "{ap}");
            assert!(ap.contains("0 0 0 rg") || ap.contains("0 g"), "{ap}");
        }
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
fn rich_faces_sizes_and_baselines_match_the_widget() {
    use krilla::text::Tag;

    let bold = Font::new_variable(
        crate::NOTO_SANS_VAR.clone(),
        0,
        &[(Tag::new(b"wght"), 700.), (Tag::new(b"wdth"), 75.)],
    )
    .unwrap();
    let normal = RichTextStyle::default();
    let value = RichText::new()
        .with_font_span(
            "A",
            normal
                .with_paragraph_alignment(TextAlignment::Left)
                .with_font_size(15.)
                .unwrap(),
            bold,
        )
        .with_span(
            "2",
            normal
                .with_font_size(8.)
                .unwrap()
                .with_baseline_shift(4.)
                .unwrap(),
        )
        .with_span("\n", normal)
        .with_span(
            "B",
            normal
                .with_paragraph_alignment(TextAlignment::Center)
                .with_baseline_shift(-2.5)
                .unwrap(),
        );
    let field = FormField::text("notes".into())
        .with_multiline(true)
        .with_rich_value(Some(value));
    let pdf = finish(settings_1(), field, true).unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("rich_faces", &pdf);
    }
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/DS (text-align:right;font-family:"));
    assert!(text.contains(r#"<p style="text-align:left"><span style="font-family:'Noto Sans';font-weight:700;font-style:normal;font-stretch:condensed;font-size:15pt;">A</span>"#));
    assert!(text.contains(r#"<span style="font-size:8pt;vertical-align:4pt;">2</span>"#));
    assert!(text
        .contains(r#"<p style="text-align:center"><span style="vertical-align:-2.5pt;">B</span>"#));
    let ap = text
        .split_once("/Tx BMC")
        .unwrap()
        .1
        .split_once("EMC")
        .unwrap()
        .0;
    assert!(ap.contains(" 15 Tf") && ap.contains(" 8 Tf"), "{ap}");
    let origins: Vec<_> = ap
        .lines()
        .filter_map(|line| line.trim().strip_suffix(" Tm"))
        .map(|line| {
            let mut numbers = line
                .split_whitespace()
                .rev()
                .map(|n| n.parse::<f32>().unwrap());
            let y = numbers.next().unwrap();
            (numbers.next().unwrap(), y)
        })
        .collect();
    assert_eq!(origins.len(), 3, "{ap}");
    assert_eq!(origins[0].0, 2.);
    assert!((60.0..70.0).contains(&origins[2].0), "{ap}");
    assert!(
        ((origins[1].1 - origins[0].1).abs() - 4.).abs() < 0.001,
        "{ap}"
    );
}

#[test]
fn rtl_alignment_uses_the_first_logical_span() {
    let font = Font::new(crate::NOTO_SANS_ARABIC.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Fixed(14.)).unwrap();
    let normal = RichTextStyle::default();
    let right = normal.with_paragraph_alignment(TextAlignment::Right);
    // A paragraph-only difference must not interrupt Arabic joining.
    // With different colors, the last logical span is painted first.
    for (last, expected_runs) in [
        (normal, 1),
        (normal.with_color(rgb::Color::new(0, 0, 255)), 2),
    ] {
        let value = RichText::new().with_span("بب", right).with_span("ب", last);
        let mut field = FormField::text("rtl".into())
            .with_text_style(&style)
            .with_rich_value(Some(value));
        let mut doc = Document::new_with(settings_1());
        let mut page = doc.start_page();
        let widget = field.new_widget_styled(wh_to_rect(200., 30.));
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let origins: Vec<f32> = text
            .lines()
            .filter(|line| line.ends_with(" Tm"))
            .map(|line| line.split_whitespace().nth(4).unwrap().parse().unwrap())
            .collect();
        assert_eq!(origins.len(), expected_runs, "{origins:?}");
        assert!(origins.iter().all(|x| *x > 150.), "{origins:?}");
    }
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
fn rich_single_line_reserves_fixed_width_before_autosizing() {
    // All glyphs have the same advance. Raising the fixed run by twelve
    // points should cost each of the twelve scalable glyphs one point.
    let measure = |fixed| {
        let normal = RichTextStyle::default();
        let value = RichText::new()
            .with_span("W", normal.with_font_size(fixed).unwrap())
            .with_span("WWWWWWWWWWWW", normal);
        let field = FormField::text("notes".into()).with_rich_value(Some(value));
        let pdf = finish(settings_1(), field, true).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/DA (/ff0 0 Tf"));
        let sizes: Vec<f32> = text
            .split_once("/Tx BMC")
            .unwrap()
            .1
            .split_once("EMC")
            .unwrap()
            .0
            .lines()
            .filter_map(|line| line.trim().strip_suffix(" Tf"))
            .map(|line| line.split_whitespace().last().unwrap().parse().unwrap())
            .collect();
        assert_eq!(sizes.len(), 2);
        assert_eq!(sizes[0], fixed);
        sizes[1]
    };
    assert!((measure(8.) - measure(20.) - 1.).abs() < 0.001);
}

#[test]
fn rich_family_list_selects_the_first_face_covering_the_span() {
    let mut value = RichText::new();
    let normal = RichTextStyle::default();
    let sans = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let serif = Font::new(crate::LIBERTINUS_SERIF.clone(), 0).unwrap();
    assert!(value
        .push_font_list_span("A→", normal, std::slice::from_ref(&sans))
        .is_err());
    // Only Noto Sans covers the tone bar. Only Libertinus covers the
    // arrow and the combining mark, which must stay attached to its base.
    let mixed = "A\u{02e5}→B\u{05b0}C";
    value
        .push_font_list_span(mixed, normal, &[sans, serif])
        .unwrap();
    assert_eq!(value.plain_text(), mixed);
    let field = FormField::text("notes".into()).with_rich_value(Some(value));
    let pdf = finish(settings_1(), field, true).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    // The arrow forces a UTF-16BE hex string for the rich value.
    let families: String = "font-family:'Noto Sans','Libertinus Serif'"
        .encode_utf16()
        .map(|unit| format!("{unit:04X}"))
        .collect();
    assert_eq!(text.matches(&families).count(), 3);
    assert!(text.contains("LibertinusSerif-Regular"));
    assert!(text.contains("NotoSans-Regular"));
}

#[test]
fn pdf20_preserves_space_runs_in_styled_text_and_lists() {
    let style = RichTextStyle::default().with_decoration(TextDecoration::Underline);
    let mut value = RichText::new()
        .with_span("A  B ", style)
        .with_span(" C", RichTextStyle::default());
    value
        .push_list(krilla::form::rich_text::ListStyle::Ordered, &["D  &  E"])
        .unwrap();
    assert_eq!(value.plain_text(), "A  B  C\n1. D  &  E");
    let field = FormField::text("notes".into())
        .with_rich_value(Some(value))
        .with_multiline(true);
    let pdf = finish(version(PdfVersion::Pdf20), field, true).unwrap();
    let data = String::from_utf8_lossy(&pdf);
    let two = r#"<span style="xfa-spacerun:yes">&#160;&#160;</span>"#;
    assert_eq!(data.matches(two).count(), 2);
    assert!(data.contains(r#"<span style="text-decoration:underline;">A</span><span style="text-decoration:underline;xfa-spacerun:yes">&#160;&#160;</span><span style="text-decoration:underline;">B</span><span style="text-decoration:underline;xfa-spacerun:yes">&#160;</span><span style="xfa-spacerun:yes">&#160;</span>C"#));
    assert!(data.contains(&format!("<li>D{two}&amp;{two}E</li>")));
    let pdf = finish(version(PdfVersion::Pdf17), rich("A  B"), false).unwrap();
    assert!(!String::from_utf8_lossy(&pdf).contains("xfa-spacerun"));
}

#[test]
fn rich_paragraph_geometry_and_line_breaks() {
    let normal = RichTextStyle::default();
    let first = normal
        .with_paragraph_alignment(TextAlignment::Left)
        .with_margins(2., 4., 3., 6.)
        .unwrap()
        .with_first_line_indent(10.)
        .unwrap()
        .with_line_height(15.)
        .unwrap();
    let value = || {
        let mut v = RichText::new().with_span("First", first);
        v.push_line_break();
        v.push_span("Next", normal);
        v.push_span("\n", normal);
        v.push_span("Last", normal.with_justification(true));
        FormField::text("notes".into())
            .with_multiline(true)
            .with_rich_value(Some(v))
    };
    assert!(finish(version(PdfVersion::Pdf15), value(), false).is_err());
    for v in [PdfVersion::Pdf16, PdfVersion::Pdf17, PdfVersion::Pdf20] {
        let pdf = finish(version(v), value(), true).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains(r#"<p style="text-align:left;margin-top:2pt;margin-right:4pt;margin-bottom:3pt;margin-left:6pt;text-indent:10pt;line-height:15pt">First<br/>Next</p><p style="text-align:justify-all">Last</p>"#));
        let ap = text
            .split_once("/Tx BMC")
            .unwrap()
            .1
            .split_once("EMC")
            .unwrap()
            .0;
        let origins: Vec<_> = ap
            .lines()
            .filter_map(|line| line.trim().strip_suffix(" Tm"))
            .map(|line| {
                let mut n = line
                    .split_whitespace()
                    .rev()
                    .map(|n| n.parse::<f32>().unwrap());
                let y = n.next().unwrap();
                (n.next().unwrap(), y)
            })
            .collect();
        assert_eq!(origins.len(), 3, "{ap}");
        assert_eq!((origins[0].0, origins[1].0, origins[2].0), (18., 8., 2.));
        assert!(((origins[1].1 - origins[0].1).abs() - 15.).abs() < 0.001);
    }
    assert!(normal.with_line_height(0.).is_err());
    assert!(normal.with_first_line_indent(f32::NAN).is_err());
    assert!(normal.with_margins(1., -1., 0., 1.).is_err());
    let conflict = RichText::new()
        .with_span("abc", normal)
        .with_span("d", first);
    let field = FormField::text("notes".into())
        .with_multiline(true)
        .with_rich_value(Some(conflict));
    assert!(finish(settings_1(), field, false).is_err());
}

#[test]
fn lists_and_tracking_require_pdf20() {
    use krilla::form::rich_text::ListStyle;
    let normal = RichTextStyle::default();
    let mut v = RichText::new().with_span("AB", normal.with_letter_spacing(2.).unwrap());
    assert!(v.push_list(ListStyle::Ordered, &["bad\nitem"]).is_err());
    assert_eq!(v.plain_text(), "AB");
    v.push_list(ListStyle::Ordered, &["x & y", "z < q"])
        .unwrap();
    v.push_list(ListStyle::Unordered, &["ok"]).unwrap();
    v.push_span("End", normal);
    assert_eq!(v.plain_text(), "AB\n1. x & y\n2. z < q\n• ok\nEnd");
    let field = || {
        FormField::text("notes".into())
            .with_multiline(true)
            .with_rich_value(Some(v.clone()))
    };
    assert!(finish(version(PdfVersion::Pdf17), field(), false).is_err());
    let pdf = finish(version(PdfVersion::Pdf20), field(), true).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains(r#"xfa:spec="3.3""#));
    assert!(text.contains(r#"<p><span style="letter-spacing:2pt;">AB</span></p><ol><li>x &amp; y</li><li>z &lt; q</li></ol><ul><li>ok</li></ul><p>End</p>"#));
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

fn scaled_widget(value: RichText, multiline: bool) -> String {
    let field = FormField::text("notes".into())
        .with_multiline(multiline)
        .with_rich_value(Some(value));
    let bytes = finish(version(PdfVersion::Pdf20), field, true).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn scaled_matrices(pdf: &str, operator: &str) -> Vec<[f32; 6]> {
    pdf.split_once("/Tx BMC")
        .unwrap()
        .1
        .split_once("EMC")
        .unwrap()
        .0
        .lines()
        .filter_map(|line| line.trim().strip_suffix(operator))
        .map(|line| {
            let mut numbers = line.split_whitespace().map(|n| n.parse::<f32>().unwrap());
            std::array::from_fn(|_| numbers.next().unwrap())
        })
        .collect()
}

#[test]
fn rich_scaling_preserves_baselines_and_absolute_tracking() {
    let normal = RichTextStyle::default()
        .with_font_size(10.)
        .unwrap()
        .with_letter_spacing(2.)
        .unwrap();
    let scaled = normal
        .with_font_scale(200., 50.)
        .unwrap()
        .with_paragraph_alignment(TextAlignment::Left)
        .with_baseline_shift(3.)
        .unwrap();
    let pdf = scaled_widget(
        RichText::new()
            .with_span("WW", scaled)
            .with_span("W", normal),
        false,
    );
    assert!(pdf.contains(
        "letter-spacing:2pt;xfa-font-horizontal-scale:200%;xfa-font-vertical-scale:50%;"
    ));
    let cm = scaled_matrices(&pdf, " cm");
    let tm = scaled_matrices(&pdf, " Tm");
    assert_eq!(&cm[0][..5], &[2., 0., 0., -0.5, 2.]);
    assert_eq!(&tm[0][4..], &[0., 0.]);
    // The following run retains the normal scale. Both the internal gap
    // and the gap at the style boundary cost exactly two widget points.
    assert_eq!(&cm[1][..4], &[1., 0., 0., -1.]);
    assert!((tm[1][4] - (2. + 2. * (0.93 * 20. + 2.))).abs() < 0.001);
    assert!((cm[0][5] - (65. - tm[1][5] + 3.)).abs() < 0.001);
}

#[test]
fn relative_letter_spacing_follows_automatic_size_and_wraps_at_the_same_width() {
    let relative = RichTextStyle::default()
        .with_letter_spacing_em(0.25)
        .unwrap();
    let pdf = scaled_widget(RichText::new().with_span("WWWWWWWWWW", relative), false);
    assert!(pdf.contains("letter-spacing:0.25em;"));
    let size: f32 = pdf
        .split_once("/Tx BMC")
        .unwrap()
        .1
        .lines()
        .find_map(|line| line.trim().strip_suffix(" Tf"))
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .parse()
        .unwrap();
    assert!((size * (10. * 0.93 + 9. * 0.25) - 136.).abs() < 0.01);
    let render = |style: RichTextStyle| {
        scaled_widget(
            RichText::new().with_span("WWWWWWWWWWWWW", style.with_font_size(10.).unwrap()),
            true,
        )
    };
    let em = scaled_matrices(&render(relative), " Tm");
    assert_eq!(em.len(), 2);
    assert_eq!(
        em,
        scaled_matrices(
            &render(RichTextStyle::default().with_letter_spacing(2.5).unwrap()),
            " Tm"
        )
    );
}

#[test]
fn rich_kerning_changes_the_shaped_advance() {
    use krilla::form::rich_text::KerningMode;
    let fixed = RichTextStyle::default().with_font_size(10.).unwrap();
    let style = fixed
        .with_font_scale(200., 100.)
        .unwrap()
        .with_paragraph_alignment(TextAlignment::Left);
    let measure = |style| {
        let value = RichText::new().with_span("AV", style).with_span(".", fixed);
        let pdf = scaled_widget(value, false);
        (scaled_matrices(&pdf, " Tm")[1][4], pdf)
    };
    let (natural, _) = measure(style);
    let (none, pdf) = measure(style.with_kerning(KerningMode::None));
    assert!(pdf.contains("kerning-mode:none;"));
    assert_eq!(natural, none);
    let (pair, pdf) = measure(style.with_kerning(KerningMode::Pair));
    assert!(pdf.contains("kerning-mode:pair;"));
    // Noto Sans adjusts AV by -40 units per thousand.
    assert!((none - pair - 0.8).abs() < 0.001);
}

#[test]
fn rich_fit_and_wrap_measure_scaled_glyphs_and_only_internal_gaps() {
    let measure = |text, x, y, spacing| {
        let style = RichTextStyle::default()
            .with_font_scale(x, y)
            .unwrap()
            .with_letter_spacing(spacing)
            .unwrap();
        let pdf = scaled_widget(RichText::new().with_span(text, style), false);
        pdf.split_once("/Tx BMC")
            .unwrap()
            .1
            .lines()
            .find_map(|line| line.trim().strip_suffix(" Tf"))
            .unwrap()
            .split_whitespace()
            .last()
            .unwrap()
            .parse::<f32>()
            .unwrap()
    };
    // A height-limited widget can fit four times the point size at 50%
    // compared to 200%. For a width limit, only the advances are scaled.
    assert!((measure("W", 100., 50., 0.) - 4. * measure("W", 100., 200., 0.)).abs() < 0.001);
    let size = measure("WWWWWWWW", 200., 100., 2.);
    assert!((size * 8. * 0.93 * 2. + 7. * 2. - 136.).abs() < 0.001);

    let style = RichTextStyle::default()
        .with_font_size(10.)
        .unwrap()
        .with_font_scale(200., 100.)
        .unwrap()
        .with_letter_spacing(0.9)
        .unwrap();
    let pdf = scaled_widget(RichText::new().with_span("WWWWWWWW", style), true);
    let cm = scaled_matrices(&pdf, " cm");
    // Seven glyphs and six gaps fit. Charging a seventh gap would wrap early.
    assert_eq!(cm.len(), 2);
    assert!((cm[0][4] - 2.4).abs() < 0.001);
    assert!((cm[1][4] - 119.4).abs() < 0.001);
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
            let result = finish(version(v), field(), v == PdfVersion::Pdf20);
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
fn rich_double_word_underline_skips_expanded_spaces_but_strike_is_continuous() {
    use krilla::form::rich_text::UnderlineStyle;
    let style = RichTextStyle::default()
        .with_font_size(10.)
        .unwrap()
        .with_baseline_shift(2.)
        .unwrap()
        .with_letter_spacing(1.)
        .unwrap()
        .with_justification(true)
        .with_underline(UnderlineStyle::DoubleWord)
        .with_line_through(true);
    let value = RichText::new().with_span("A  B", style);
    let field = FormField::text("notes".into())
        .with_multiline(true)
        .with_rich_value(Some(value));
    let pdf = finish(version(PdfVersion::Pdf20), field, true).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/V (A  B)"));
    let ap = text
        .split_once("/Tx BMC")
        .unwrap()
        .1
        .split_once("EMC")
        .unwrap()
        .0;
    let baseline: f32 = ap
        .lines()
        .find_map(|s| s.trim().strip_suffix(" Tm"))
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .parse()
        .unwrap();
    // Read each rectangle's top edge, skipping the widget clip.
    let edges: Vec<_> = ap
        .lines()
        .collect::<Vec<_>>()
        .windows(2)
        .filter_map(|pair| {
            let mut start = pair[0].trim().strip_suffix(" m")?.split_whitespace();
            let x: f32 = start.next()?.parse().unwrap();
            let y: f32 = start.next()?.parse().unwrap();
            let end: f32 = pair[1].split_whitespace().next()?.parse().unwrap();
            Some((x, end, y))
        })
        .skip(1)
        .collect();
    let [strike, first, first_lower, last, last_lower] = edges[..] else {
        panic!("expected a continuous strike and two double underlines: {ap}");
    };
    assert_eq!(strike.0, first.0);
    assert!(
        (strike.1 - last.1).abs() < 0.001 && last.0 - first.1 > 100.,
        "{ap}"
    );
    assert!((baseline - strike.2 - 3.).abs() < 0.001);
    for (upper, lower) in [(first, first_lower), (last, last_lower)] {
        assert_eq!((upper.0, upper.1), (lower.0, lower.1));
        assert!((upper.2 - baseline).abs() < 0.001);
        assert!((lower.2 - upper.2 - 1.).abs() < 0.001);
    }
}

#[test]
fn nested_lists_keep_rich_items_and_independent_counters() {
    use krilla::form::rich_text::{ListMarker, ListStyle, RichTextList, RichTextListItem};
    let normal = RichTextStyle::default();
    let mut label = RichText::new()
        .with_span("A&B", normal.with_color(rgb::Color::new(255, 0, 0)))
        .with_span("<x>", normal);
    label.push_line_break();
    label.push_span("C", normal);
    let nested = RichTextList::new(ListStyle::Ordered)
        .with_marker(ListMarker::LowerLatin)
        .with_item(RichTextListItem::new(label).with_value(26))
        .with_item(RichTextListItem::plain("D"));
    let list = RichTextList::new(ListStyle::Ordered)
        .with_marker(ListMarker::UpperRoman)
        .with_start(4)
        .with_compound(true)
        .with_item(RichTextListItem::plain("Parent").with_child(nested))
        .with_item(RichTextListItem::plain("Last"));
    let mut text = RichText::new();
    text.push_rich_list(list).unwrap();
    text.push_span("End", normal);
    assert_eq!(
        text.plain_text(),
        "IV. Parent\n  IV.z. A&B<x>\nC\n  IV.aa. D\nV. Last\nEnd"
    );
    let field = FormField::text("notes".into())
        .with_multiline(true)
        .with_rich_value(Some(text));
    let pdf = finish(version(PdfVersion::Pdf20), field, true).unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    assert!(pdf.contains(concat!(
        r#"<ol start="4" style="list-style-type:upper-roman;xfa-list-item-tags:compound;"><li>Parent"#,
        r#"<ol style="list-style-type:lower-latin;"><li value="26"><span style="color:#ff0000;">"#,
        "A&amp;B</span>&lt;x&gt;<br/>C</li><li>D</li></ol></li><li>Last</li></ol><p>End</p>"
    )));
    assert!(pdf.contains("1 0 0 rg"));
}

#[test]
fn list_markers_are_separate_from_wrapped_and_continuation_lines() {
    use krilla::form::rich_text::{ListMarker, ListStyle, RichTextList, RichTextListItem};
    let normal = RichTextStyle::default();
    let first = normal
        .with_margins(0., 0., 0., 6.)
        .unwrap()
        .with_first_line_indent(12.)
        .unwrap();
    let mut item = RichText::new().with_span(&"W".repeat(24), first);
    item.push_line_break();
    item.push_span("next", normal);
    let child = RichTextList::new(ListStyle::Ordered).with_item(RichTextListItem::plain("child"));
    let mut value = RichText::new();
    value
        .push_rich_list(
            RichTextList::new(ListStyle::Ordered)
                .with_item(RichTextListItem::new(item).with_child(child)),
        )
        .unwrap();
    value
        .push_rich_list(
            RichTextList::new(ListStyle::Unordered)
                .with_marker(ListMarker::None)
                .with_item(RichTextListItem::plain("hidden marker")),
        )
        .unwrap();
    let style = TextFieldStyle::new(
        Font::new(NOTO_SANS.clone(), 0).unwrap(),
        FontSize::Fixed(10.),
    )
    .unwrap();
    let mut field = FormField::text("list".into())
        .with_multiline(true)
        .with_text_style(&style)
        .with_rich_value(Some(value));
    let mut doc = Document::new_with(version(PdfVersion::Pdf20));
    let mut page = doc.start_page();
    let widget = field.new_widget_styled(wh_to_rect(140., 180.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field.into()],
    });
    let pdf = doc.finish().unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    assert!(pdf.contains(
        r#"<li style="margin-top:0pt;margin-right:0pt;margin-bottom:0pt;margin-left:6pt">WWW"#
    ));
    assert!(pdf.contains(r#"<ul style="list-style-type:none;"><li>hidden marker</li></ul>"#));
    let origins: Vec<_> = pdf
        .lines()
        .filter_map(|line| line.trim().strip_suffix(" Tm"))
        .map(|line| {
            let mut numbers = line
                .split_whitespace()
                .rev()
                .map(|n| n.parse::<f32>().unwrap());
            let y = numbers.next().unwrap();
            (numbers.next().unwrap(), y)
        })
        .collect();
    assert!(origins.len() >= 7, "{origins:?}");
    let child = origins.len() - 3;
    assert!(
        origins[0].0 < 38. && origins[0].1 == origins[1].1,
        "{origins:?}"
    );
    assert!(origins[1..child].iter().all(|p| p.0 == 44.), "{origins:?}");
    assert!(
        origins[child].0 < 68. && origins[child].1 == origins[child + 1].1,
        "{origins:?}"
    );
    assert_eq!(origins[child + 1].0, 74.);
    assert_eq!(origins[child + 2].0, 38.);
}

#[test]
fn rich_list_errors_are_atomic_and_versions_are_checked_even_without_markers() {
    use krilla::form::rich_text::{ListMarker, ListStyle, RichTextList, RichTextListItem};
    let mut value = RichText::new().with_span("keep", RichTextStyle::default());
    let list = || RichTextList::new(ListStyle::Unordered);
    for invalid in [
        list(),
        list()
            .with_start(2)
            .with_item(RichTextListItem::plain("invalid")),
        list().with_item(RichTextListItem::plain("bad\nitem")),
        list().with_item(RichTextListItem::plain("parent").with_child(list())),
    ] {
        assert!(value.push_rich_list(invalid).is_err());
        assert_eq!(value.plain_text(), "keep");
    }
    let mut single = RichText::new();
    single
        .push_rich_list(
            list()
                .with_marker(ListMarker::None)
                .with_item(RichTextListItem::plain("item")),
        )
        .unwrap();
    assert_eq!(single.plain_text(), "item");
    let field = |multi| {
        FormField::text("notes".into())
            .with_multiline(multi)
            .with_rich_value(Some(single.clone()))
    };
    assert!(finish(version(PdfVersion::Pdf17), field(true), false).is_err());
    assert!(finish(version(PdfVersion::Pdf20), field(false), true).is_err());
    finish(version(PdfVersion::Pdf20), field(true), true).unwrap();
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
    let automatic = scaled_widget(
        RichText::new().with_span("auto", RichTextStyle::default()),
        false,
    );
    assert!(automatic.contains(" 0 Tf"));
    assert!(automatic.contains("/DS (text-align:right;font-family:'Noto Sans';font-weight:400;font-style:normal;font-stretch:normal;color:#000000;)"));
}

#[test]
fn rich_defaults_apply_to_the_widget_but_leave_local_overrides_in_xhtml() {
    use krilla::form::rich_text::KerningMode;
    let normal = RichTextStyle::default();
    let defaults = normal
        .with_color(rgb::Color::new(255, 0, 0))
        .with_font_size(10.)
        .unwrap()
        .with_font_scale(150., 100.)
        .unwrap()
        .with_kerning(KerningMode::Pair)
        .with_paragraph_alignment(TextAlignment::Left)
        .with_first_line_indent(4.)
        .unwrap();
    let value = RichText::new()
        .with_default_style(defaults)
        .with_span("AV\n", normal)
        .with_span(
            "local",
            normal
                .with_color(rgb::Color::new(0, 0, 255))
                .with_font_scale(100., 100.)
                .unwrap()
                .with_first_line_indent(0.)
                .unwrap(),
        );
    let field = FormField::text("notes".into())
        .with_multiline(true)
        .with_rich_value(Some(value.clone()));
    assert!(matches!(
        finish(version(PdfVersion::Pdf17), field, true),
        Err(KrillaError::InvalidTextAppearance(_))
    ));
    let pdf = scaled_widget(value, true);
    assert!(pdf.contains("/DS (text-align:left;text-indent:4pt;font-family:'Noto Sans';"));
    assert!(pdf.contains("xfa-font-horizontal-scale:150%;xfa-font-vertical-scale:100%;kerning-mode:pair;font-size:10pt;color:#ff0000;)"));
    assert!(pdf.contains(r#"<p>AV</p><p style="text-indent:0pt"><span style="xfa-font-horizontal-scale:100%;xfa-font-vertical-scale:100%;color:#0000ff;">local</span></p>"#));
    assert_eq!(
        &scaled_matrices(&pdf, " cm")[0][..5],
        &[1.5, 0., 0., -1., 6.]
    );
    assert_eq!(scaled_matrices(&pdf, " Tm")[1][4], 2.);
    let ap = pdf.split_once("/Tx BMC").unwrap().1;
    assert!(ap.contains("1 0 0 rg") && ap.contains("0 0 1 rg"));
}

#[test]
fn strict_fit_checks_scaled_rich_defaults_in_each_widget() {
    let check = |strict, horizontal, vertical| {
        let defaults = RichTextStyle::default()
            .with_font_size(12.)
            .unwrap()
            .with_font_scale(horizontal, vertical)
            .unwrap();
        let value = RichText::new()
            .with_default_style(defaults)
            .with_span("WW", RichTextStyle::default());
        let style =
            TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), FontSize::Auto).unwrap();
        let mut field = FormField::text("notes".into())
            .with_text_style(&style)
            .with_rich_value(Some(value));
        let mut doc = Document::new_with(version(PdfVersion::Pdf20));
        doc.set_strict_form_text_fit(strict);
        let mut page = doc.start_page();
        for (x, w, h) in [(0., 110., 72.), (125., 36., 25.)] {
            let widget = field.new_widget_styled(Rect::from_xywh(x, 10., w, h).unwrap());
            page.add_widget_annotation(&mut field, widget.into());
        }
        page.finish();
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        doc.finish()
    };
    check(true, 100., 100.).unwrap();
    check(false, 200., 300.).unwrap();
    assert!(matches!(
        check(true, 200., 100.),
        Err(KrillaError::InvalidTextAppearance(
            "text exceeds available width"
        ))
    ));
    assert!(matches!(
        check(true, 100., 300.),
        Err(KrillaError::InvalidTextAppearance(
            "glyph exceeds widget bounds"
        ))
    ));
}

#[test]
fn localized_list_counters_keep_xhtml_keywords_and_plain_markers() {
    use krilla::form::rich_text::{ListMarker::*, ListStyle, RichTextList, RichTextListItem};
    let cases = [
        (Cambodian, "cambodian", 12, "១២"),
        (Urdu, "urdu", 12, "۱۲"),
        (LowerAlpha, "lower-alpha", 27, "aa"),
        (UpperAlpha, "upper-alpha", 27, "AA"),
        (Hangul, "hangul", 15, "가가"),
        (HangulConsonant, "hangul-consonant", 14, "ㅎ"),
        (Hiragana, "hiragana", 49, "ああ"),
        (HiraganaIroha, "hiragana-iroha", 47, "す"),
        (Katakana, "katakana", 48, "ン"),
        (KatakanaIroha, "katakana-iroha", 48, "イイ"),
        (Hebrew, "hebrew", 15, "טו"),
        (Hebrew, "hebrew", 1016, "א׳טז"),
        (Hebrew, "hebrew", 10999, "י׳תתקצט"),
        (Hebrew, "hebrew", 11000, "11000"),
        (JapaneseFormal, "japanese-formal", -1010, "マイナス壱阡壱拾"),
        (JapaneseInformal, "japanese-informal", 1010, "千十"),
        (JapaneseInformal, "japanese-informal", 0, "〇"),
        (
            SimplifiedChineseFormal,
            "simp-chinese-formal",
            2036,
            "贰仟零叁拾陆",
        ),
        (
            SimplifiedChineseInformal,
            "simp-chinese-informal",
            -12,
            "负十二",
        ),
        (
            SimplifiedChineseInformal,
            "simp-chinese-informal",
            1010,
            "一千零一十",
        ),
        (
            TraditionalChineseFormal,
            "trad-chinese-formal",
            2036,
            "貳仟零參拾陸",
        ),
        (
            TraditionalChineseInformal,
            "trad-chinese-informal",
            -1001,
            "負一千零一",
        ),
        (
            TraditionalChineseInformal,
            "trad-chinese-informal",
            10000,
            "一〇〇〇〇",
        ),
        (
            TraditionalChineseInformal,
            "trad-chinese-informal",
            -10000,
            "-10000",
        ),
    ];
    let mut value = RichText::new();
    for (marker, _, start, expected) in cases {
        value
            .push_rich_list(
                RichTextList::new(ListStyle::Ordered)
                    .with_marker(marker)
                    .with_start(start)
                    .with_item(RichTextListItem::plain("x")),
            )
            .unwrap();
        assert_eq!(
            value.plain_text().lines().next_back().unwrap(),
            format!("{expected}. x"),
            "{marker:?}"
        );
    }
    let plain: String = value
        .plain_text()
        .encode_utf16()
        .map(|u| format!("{u:04X}"))
        .collect();
    let style =
        TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), FontSize::Auto).unwrap();
    let field = FormField::text("notes".into())
        .with_multiline(true)
        .with_text_style(&style)
        .with_rich_value(Some(value));
    let bytes = finish(version(PdfVersion::Pdf20), field, false).unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(pdf.contains(&format!("/V <FEFF{plain}>")));
    for (_, keyword, start, _) in cases {
        assert!(pdf.contains(&format!(
            r#"<ol start="{start}" style="list-style-type:{keyword};"><li>x</li></ol>"#
        )));
    }
}

#[test]
fn compound_cjk_labels_use_the_drawing_fallback() {
    use krilla::form::rich_text::{ListMarker, ListStyle, RichTextList, RichTextListItem};
    let child = RichTextList::new(ListStyle::Ordered)
        .with_marker(ListMarker::Katakana)
        .with_item(RichTextListItem::plain("child"));
    let mut value = RichText::new();
    value
        .push_rich_list(
            RichTextList::new(ListStyle::Ordered)
                .with_compound(true)
                .with_marker(ListMarker::JapaneseInformal)
                .with_start(10)
                .with_item(RichTextListItem::plain("parent").with_child(child)),
        )
        .unwrap();
    assert_eq!(value.plain_text(), "十. parent\n  十.ア. child");
    let mut doc = Document::new_with(version(PdfVersion::Pdf20));
    doc.set_form_fallback_fonts(vec![Font::new(crate::NOTO_SANS_CJK.clone(), 0).unwrap()]);
    let style = TextFieldStyle::new(
        Font::new(NOTO_SANS.clone(), 0).unwrap(),
        FontSize::Fixed(10.),
    )
    .unwrap();
    let mut field = FormField::text("steps".into())
        .with_text_style(&style)
        .with_multiline(true)
        .with_rich_value(Some(value));
    let mut page = doc.start_page();
    let widget = field.new_widget_styled(wh_to_rect(180., 90.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field.into()],
    });
    let pdf = doc.finish().unwrap();
    let data = String::from_utf8_lossy(&pdf);
    assert!(data.contains("NotoSansCJK"));
    assert!(data.contains("list-style-type:japanese-informal;xfa-list-item-tags:compound;"));
    assert!(data.contains("list-style-type:katakana;"));
}

// Keep the document builder shared between the object and renderer tests.
#[snapshot(document)]
fn forms_rich_format(doc: &mut Document) {
    draw_rich_format(doc);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn forms_rich_format(doc: &mut Document) {
    draw_rich_format(doc);
}

fn draw_rich_format(doc: &mut Document) {
    let plain = RichTextStyle::default();
    let accent = plain
        .with_color(rgb::Color::new(0, 64, 160))
        .with_decoration(TextDecoration::Underline);
    let previous = plain.with_line_through(true);
    let value = RichText::new()
        .with_span("Total: ", plain)
        .with_span("12 EUR", accent)
        .with_span("\n", plain)
        .with_span("Previous", previous)
        .with_span(" 15", plain.with_baseline_shift(3.).unwrap());
    draw_rich_widget(doc, value);
}

fn draw_rich_widget(doc: &mut Document, value: RichText) {
    let mut field = FormField::text("notes".into())
        .with_multiline(true)
        .with_rich_value(Some(value));
    let mut page = doc.start_page_with(PageSettings::from_wh(224., 120.).unwrap());
    let rect = Rect::from_xywh(12., 12., 200., 96.).unwrap();
    let widget = field.new_widget_auto(rect, text_style());
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
}

// The list fixture embeds a complete editing font for PDF 2.0. Keep the
// object assertions above and store just the small renderer references here.
#[krilla_macros::visreg(document, pdfium, mupdf, settings_25)]
fn forms_rich_lists(doc: &mut Document) {
    use krilla::form::rich_text::{ListMarker, ListStyle, RichTextList, RichTextListItem};

    let child = RichTextList::new(ListStyle::Ordered)
        .with_marker(ListMarker::LowerLatin)
        .with_item(RichTextListItem::plain("Review"))
        .with_item(RichTextListItem::plain("Approve"));
    let mut value = RichText::new();
    value
        .push_rich_list(
            RichTextList::new(ListStyle::Ordered)
                .with_compound(true)
                .with_start(4)
                .with_item(RichTextListItem::plain("Draft").with_child(child))
                .with_item(RichTextListItem::plain("Publish")),
        )
        .unwrap();
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Fixed(14.)).unwrap();
    let mut field = FormField::text("steps".into())
        .with_text_style(&style)
        .with_multiline(true)
        .with_rich_value(Some(value));
    let mut page = doc.start_page_with(PageSettings::from_wh(224., 136.).unwrap());
    let rect = Rect::from_xywh(12., 12., 200., 112.).unwrap();
    let widget = field.new_widget_styled(rect);
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
}

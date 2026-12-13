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
            rich("</p><script>&x;]]>"),
            v == PdfVersion::Pdf20,
        )
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Ff 33554432"));
        assert!(text.contains("/V (</p><script>&x;]]>)"));
        let alignment = if v == PdfVersion::Pdf20 {
            "right"
        } else {
            "left"
        };
        assert!(text.contains(&format!("/DS (text-align:{alignment})")));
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
        assert!(xml.contains("<p>&lt;/p&gt;&lt;script&gt;&amp;x;]]&gt;</p>"));
        assert!(!xml.contains("<script>"));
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
        assert!(text.contains("/DS (text-align:right)"));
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
    assert!(text.contains("/DS (text-align:right)"));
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
    assert_eq!(data.matches(two).count(), 3);
    assert_eq!(
        data.matches(r#"<span style="xfa-spacerun:yes">&#160;</span>"#)
            .count(),
        2
    );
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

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
    ] {
        let pdf = finish(version(v), rich("</p><script>&x;]]>"), false).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Ff 33554432"));
        assert!(text.contains("/V (</p><script>&x;]]>)"));
        assert!(text.contains("/DS (text-align:left)"));
        let xml = text
            .split_once("/RV (")
            .unwrap()
            .1
            .split_once("</body>")
            .unwrap()
            .0;
        assert!(xml.contains(&format!("xfa:spec=\"{spec}\"")));
        assert!(xml.contains("xfa:APIVersion=\"krilla:"));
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

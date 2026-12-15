use super::*;
use krilla::form::appearance::{FontSize, TextWidgetStyle};

#[test]
fn single_line_editing_color_and_empty_caret() {
    for empty in [false, true] {
        let mut doc = Document::new_with(crate::settings_1());
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into());
        let mut style = text_style();
        style.fill.paint = rgb::Color::new(0, 255, 0).into();
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), style);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        if empty {
            field.set_appearance(VariableAppearance {
                paint: Some(rgb::Color::new(255, 0, 0).into()),
                font_size: 10.0,
                ..Default::default()
            });
        } else {
            field.set_value(Some("Test".into()));
        }
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let body = text
            .split_once("/Tx BMC")
            .unwrap()
            .1
            .split_once("EMC")
            .unwrap()
            .0;
        if empty {
            assert!(text.contains(r"/DA (/ff0 10 Tf\n1 0 0 rg)"));
            assert!(body.contains("BT\n/f0 10 Tf\n1 0 0 rg\nET"));
        } else {
            assert!(text.contains(r"/DA (/ff0 0 Tf\n0 1 0 rg)"));
            assert!(body.contains("BT\n0 Tr\n/f0 14 Tf\n0 1 0 rg\n"));
        }
    }
}

#[test]
fn single_line_respects_color_space_and_font_restrictions() {
    let render = |settings| {
        let mut doc = Document::new_with(settings);
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into()).with_value(Some("Test".into()));
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), text_style());
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        doc.finish()
    };
    let pdf = render(crate::settings_18()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let stream = text
        .split_once("/Tx BMC")
        .unwrap()
        .1
        .split_once("EMC")
        .unwrap()
        .0;
    // Variable text prefers device colors even when no_device_cs is requested.
    assert!(stream.contains(" Tf\n0 0 0 rg\n"));
    for settings in [crate::settings_25(), crate::settings_26()] {
        assert!(matches!(
            render(settings),
            Err(krilla::error::KrillaError::StandardFont(
                StandardFont::Helvetica
            ))
        ));
    }
}

#[test]
fn single_line_profiles_validate_the_final_display() {
    use krilla::configure::{Archival::*, ConfigurationBuilder, PdfVersion::*, ValidationError};
    use krilla::outline::Outline;
    use krilla::tagging::{Tag, TagGroup, TagTree};

    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let render = |settings, display: &str| {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(crate::metadata_2());
        doc.set_outline(Outline::new());
        let mut field = FormField::text("value".into())
            .with_alt_name(Some("Value".into()))
            .with_value(Some("1".into()));
        let mut page = doc.start_page();
        let style = TextWidgetStyle::new(font.clone(), FontSize::Auto);
        field.set_appearance(style.editing_appearance().unwrap());
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), style);
        let mut group = TagGroup::new(Tag::Form);
        group.push(page.add_widget_annotation(&mut field, widget.into()));
        page.finish();
        field.set_display_value(Some(display.into()));
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        let mut tags = TagTree::new();
        tags.push(group);
        doc.set_tag_tree(tags);
        doc.finish()
    };

    let versions =
        [Pdf14, Pdf15, Pdf16, Pdf17, Pdf20].map(|v| ConfigurationBuilder::new().with_version(v));
    let profiles = [A1_A, A1_B, A2_A, A2_B, A2_U, A3_A, A3_B, A3_U, A4, A4E, A4F]
        .map(|a| ConfigurationBuilder::new().with_archival_validator(a));
    let configurations = versions
        .into_iter()
        .chain(profiles)
        .map(|builder| builder.finish().unwrap())
        .chain([crate::settings_15().configuration]);
    for configuration in configurations {
        for display in ["", "TEST-101"] {
            render(
                krilla::SerializeSettings {
                    configuration,
                    ..crate::settings_1()
                },
                display,
            )
            .unwrap();
        }
    }
    assert_eq!(
        crate::validation_errors(render(crate::settings_7(), "你")),
        vec![ValidationError::ContainsNotDefGlyph(
            font,
            None,
            "你".into()
        )]
    );
}

#[test]
fn single_line_auto_fits_the_final_display_per_widget() {
    let mut doc = Document::new_with(crate::settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("code".into()).with_value(Some("1".into()));
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    for (x, width, style) in [
        (
            10.,
            124.,
            TextWidgetStyle::new(font.clone(), FontSize::Auto),
        ),
        (160., 46., TextWidgetStyle::new(font, 0.0)),
    ] {
        let rect = Rect::from_xywh(x, 10., width, 22.).unwrap();
        let widget = field.new_widget_auto(rect, style);
        page.add_widget_annotation(&mut field, widget.into());
    }
    page.finish();
    field.set_display_value(Some("TEST-101".into()));
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/V (1)") && text.contains("/DA (/ff0 0 Tf"));
    let mut sizes: Vec<f32> = text
        .lines()
        .filter(|line| line.ends_with(" Tf"))
        .map(|line| line.split_whitespace().nth(1).unwrap().parse().unwrap())
        .collect();
    sizes.sort_by(f32::total_cmp);
    // The narrow widget is width-limited. The wide one has 18 pt for
    // Noto Sans capitals (714 units) and descenders (293 units).
    assert_eq!(sizes.len(), 2);
    assert!((sizes[0] - 9.9644).abs() < 0.001, "{sizes:?}");
    assert!((sizes[1] - 18.0 / 1.007).abs() < 0.001, "{sizes:?}");
}

#[test]
fn single_line_display_rejects_hard_breaks() {
    for separator in [
        '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
    ] {
        let mut doc = Document::new();
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into()).with_value(Some("12".into()));
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), text_style());
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        field.set_display_value(Some(format!("1{separator}2")));
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        assert!(matches!(
            doc.finish(),
            Err(krilla::error::KrillaError::InvalidTextAppearance(
                "unexpected line break"
            ))
        ));
    }
}

pub(super) fn text_style() -> TextWidgetStyle {
    let font = Font::new(LIBERTINUS_SERIF.clone(), 0).unwrap();
    TextWidgetStyle::new(font, 14.0)
}

#[snapshot(document)]
fn forms_auto_text(d: &mut Document) {
    draw_forms_auto_text(d);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn forms_auto_text(d: &mut Document) {
    draw_forms_auto_text(d);
}

pub(super) fn draw_forms_auto_text(d: &mut Document) {
    use krilla::form::variable_text::TextAlignment;

    let mut total = FormField::text("total".into()).with_read_only(true);
    for width in [120.0, 68.0] {
        let mut page = d.start_page_with(PageSettings::from_wh(200.0, 100.0).unwrap());
        let rect = Rect::from_xywh(10.0, 10.0, width, 24.0).unwrap();
        let widget = total.new_widget_auto(rect, text_style());
        page.add_widget_annotation(&mut total, widget.into());
    }
    total.set_value(Some("5".into()));
    total.set_display_value(Some("[5]".into()));
    total.set_text_alignment(TextAlignment::Right);
    let mut group = FieldGroup::new("costs".into());
    group.push(total);
    let mut tree = FieldTree::new();
    tree.push(group);
    d.set_field_tree(tree);
}

#[snapshot(document)]
fn forms_auto_text_layout(d: &mut Document) {
    draw_forms_auto_text_layout(d);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn forms_auto_text_layout(d: &mut Document) {
    draw_forms_auto_text_layout(d);
}

fn draw_forms_auto_text_layout(d: &mut Document) {
    use krilla::form::variable_text::TextAlignment;

    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 160.0).unwrap());
    let mut tree = FieldTree::new();
    for (i, (text, alignment)) in [
        ("", TextAlignment::Left),
        ("Äpfel", TextAlignment::Center),
        ("This text overflows the widget", TextAlignment::Left),
    ]
    .into_iter()
    .enumerate()
    {
        let mut field = FormField::text(format!("field{i}")).with_text_alignment(alignment);
        let rect = Rect::from_xywh(10.0, 10.0 + 40.0 * i as f32, 80.0, 24.0).unwrap();
        let widget = field.new_widget_auto(rect, text_style());
        page.add_widget_annotation(&mut field, widget.into());
        field.set_display_value(Some("stale".into()));
        field.set_value(Some(text.into()));
        tree.push(field);
    }
    page.finish();
    d.set_field_tree(tree);
}

#[test]
fn forms_auto_text_errors() {
    use krilla::error::KrillaError;
    for case in [
        "password",
        "multiline",
        "comb",
        "newline",
        "inset",
        "negative",
        "fixed_zero",
        "owner",
        "editing_size",
        "size",
        "missing",
    ] {
        let mut d = Document::new();
        let mut page = d.start_page();
        let mut field = FormField::text("text".into()).with_value(Some("value".into()));
        let mut style = text_style();
        match case {
            "inset" => style.inset = 10.0,
            "size" => style.font_size = FontSize::Fixed(f32::NAN),
            "negative" => style.font_size = FontSize::Fixed(-1.0),
            "fixed_zero" => style.font_size = FontSize::Fixed(0.0),
            _ => {}
        }
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), style);
        if case == "owner" {
            field = FormField::text("text".into());
        }
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        match case {
            "editing_size" => field.set_appearance(VariableAppearance {
                font_size: f32::INFINITY,
                ..Default::default()
            }),
            "password" => field.set_password(true),
            "multiline" => field.set_multiline(true),
            "comb" => field.set_comb(true),
            "newline" => field.set_value(Some("a\nb".into())),
            _ => {}
        }
        if case != "missing" {
            let mut tree = FieldTree::new();
            tree.push(field);
            d.set_field_tree(tree);
        }
        assert!(
            matches!(d.finish(), Err(KrillaError::InvalidTextAppearance(_))),
            "{case}"
        );
    }
}

#[test]
fn stored_and_reset_values_are_checked_independently_of_display() {
    fn render(value: &str, reset: &str, max: Option<i32>) -> krilla::error::KrillaResult<Vec<u8>> {
        let mut doc = Document::new_with(crate::settings_1());
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into());
        let widget = field.new_widget_auto(wh_to_rect(100., 20.), text_style());
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        field.set_value(Some(value.into()));
        field.set_default_value(Some(reset.into()));
        field.set_max_length(max);
        field.set_display_value(Some("[formatted]".into()));
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        doc.finish()
    }

    let pdf = render("e\u{301}", "x", Some(1)).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/MaxLen 1") && text.contains("/DV (x)"));
    for limit in [0, 1] {
        let pdf = render("abc", "def", Some(limit)).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains(&format!("/MaxLen {limit}")));
        assert!(text.contains("/V (abc)"));
        assert!(text.contains("/DV (def)"));
    }
    for (value, reset, max) in [("ok", "a\nb", 3), ("a\rb", "ok", 3), ("", "", -1)] {
        assert!(matches!(
            render(value, reset, Some(max)),
            Err(krilla::error::KrillaError::InvalidTextAppearance(_))
        ));
    }
    for (ch, limit) in [("a", 32767), ("é", 16382)] {
        render(&ch.repeat(limit), "", None).unwrap();
        assert!(matches!(
            render("", &ch.repeat(limit + 1), None),
            Err(krilla::error::KrillaError::InvalidTextAppearance(_))
        ));
    }
}

#[test]
fn single_line_partial_names_must_be_unique_within_their_group() {
    for (group, second, valid) in [
        ("billing", "city", true),
        ("shipping", "city", false),
        ("billing", "address.city", false),
        ("billing", "", false),
    ] {
        let mut doc = Document::new();
        let mut page = doc.start_page();
        let mut tree = FieldTree::new();
        for (prefix, name) in [("shipping", "city"), (group, second)] {
            let mut field = FormField::text(name.into());
            let widget = field.new_widget_auto(wh_to_rect(100., 20.), text_style());
            page.add_widget_annotation(&mut field, widget.into());
            let mut parent = FieldGroup::new(prefix.into());
            parent.push(field);
            tree.push(parent);
        }
        page.finish();
        doc.set_field_tree(tree);
        let result = doc.finish();
        if valid {
            result.unwrap();
        } else {
            assert!(matches!(
                result,
                Err(krilla::error::KrillaError::InvalidTextAppearance(_))
            ));
        }
    }
}

#[test]
fn empty_cmyk_field_keeps_its_editing_size() {
    let mut doc = Document::new_with(crate::settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("value".into()).with_appearance(VariableAppearance {
        font_size: 11.,
        paint: Some(cmyk::Color::new(0, 0, 0, 255).into()),
        ..Default::default()
    });
    let widget = field.new_widget_auto(wh_to_rect(100., 20.), text_style());
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let bytes = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("BT\n/f0 11 Tf\nET"));
    assert!(text.contains(r"/DA (/ff0 11 Tf\n0 0 0 1 k)"));
}

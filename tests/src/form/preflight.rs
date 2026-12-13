use super::*;
use krilla::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::Node;

#[test]
fn widget_stream_resources_belong_to_the_target_document() {
    use krilla::annotation::ButtonIcons;
    use krilla::error::KrillaError;
    use krilla::form::WidgetLayout;

    let rect = wh_to_rect(50., 20.);
    let mut source = Document::new_with(crate::settings_1());
    let mut page = source.start_page();
    let mut surface = page.surface();
    let plain = square_stream(surface.stream_builder(), blue_fill(1.));
    let mut builder = surface.stream_builder();
    let mut text = builder.surface_with_bbox(rect);
    text.draw_text(
        Point::from_xy(1., 14.),
        Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
        10.,
        "Send",
        false,
        TextDirection::Auto,
    );
    text.finish();
    let foreign = builder.finish();
    surface.finish();
    page.finish();
    source.finish().unwrap();

    for layout in [WidgetLayout::Separate, WidgetLayout::MergeSingle] {
        for case in ["simple", "named", "dual", "icon", "local"] {
            let mut doc = Document::new_with(crate::settings_1());
            doc.set_widget_layout(layout);
            let mut page = doc.start_page();
            let mut tree = FieldTree::new();
            match case {
                "simple" => {
                    let mut field = FormField::signature("sign".into());
                    let widget = field.new_widget(rect, foreign.clone());
                    page.add_widget_annotation(&mut field, widget.into());
                    tree.push(field);
                }
                "dual" => {
                    let mut field = FormField::checkbox("check".into(), false);
                    let widget = field
                        .new_widget_auto(rect)
                        .with_on_rollover_appearance(Some(foreign.clone()));
                    page.add_widget_annotation(&mut field, widget.into());
                    tree.push(field);
                }
                _ => {
                    let mut field = FormField::push_button("send".into());
                    let widget = match case {
                        "named" => field.new_widget_icon(rect, foreign.clone()),
                        "icon" => field.new_widget(rect, plain.clone()).with_button_icons(
                            ButtonIcons::new(plain.clone()).with_down(foreign.clone()),
                        ),
                        _ => {
                            // Local graphics state and a foreign resource-free stream are safe.
                            let local =
                                square_stream(page.surface().stream_builder(), red_fill(0.5));
                            field
                                .new_widget_icon(rect, local)
                                .with_down_appearance(Some(plain.clone()))
                        }
                    };
                    page.add_widget_annotation(&mut field, widget.into());
                    tree.push(field);
                }
            }
            page.finish();
            doc.set_field_tree(tree);
            let result = doc.finish();
            if case == "local" {
                result.unwrap();
            } else {
                assert!(
                    matches!(result, Err(KrillaError::InvalidWidget(reason))
                    if reason.contains("another document")),
                    "{case}"
                );
            }
        }
    }
}

const MISSING: &str = "\u{10ffff}";

fn export(field: Node, strict: bool) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new();
    doc.start_page().finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field],
    });
    doc.set_strict_form_appearances(strict);
    doc.finish()
}

#[test]
fn check_editing_font_for_values_defaults_and_visible_labels() {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Auto).unwrap();
    let text = || FormField::text("answer".into()).with_text_style(&style);
    let list = || FormField::listbox("list".into()).with_text_style(&style);
    let combo = || {
        FormField::combobox("choice".into())
            .with_text_style(&style)
            .with_edit(true)
    };
    let bad_options = || vec![ChoiceOption::new("x".into(), Some(MISSING.into()))];
    for field in [
        text().with_value(Some(MISSING.into())).into(),
        text().with_default_value(Some(MISSING.into())).into(),
        list().with_options(bad_options()).into(),
        combo().with_options(bad_options()).into(),
        combo().with_custom_value(Some(MISSING.into())).into(),
        combo()
            .with_custom_default_value(Some(MISSING.into()))
            .into(),
    ] {
        assert_eq!(
            export(field, true).err(),
            Some(InvalidTextAppearance(
                "editing font lacks a required character"
            ))
        );
    }
    export(text().with_value(Some(MISSING.into())).into(), false).unwrap();
    export(
        text()
            .with_multiline(true)
            .with_value(Some("Abc\r\nÜ\u{200d}\u{fe0f}".into()))
            .into(),
        true,
    )
    .unwrap();
    // An opaque export value is never drawn in place of its label.
    let options = || vec![ChoiceOption::new(MISSING.into(), Some("Valid".into()))];
    export(
        combo().with_options(options()).with_value(Some(0)).into(),
        true,
    )
    .unwrap();
    export(
        list().with_options(options()).with_value(vec![0]).into(),
        true,
    )
    .unwrap();
}

#[test]
fn check_formatted_appearance_independently_of_editing_value() {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Auto).unwrap();
    for display in ["1.00", MISSING] {
        let mut doc = Document::new();
        let mut field = FormField::text("amount".into())
            .with_value(Some("1".into()))
            .with_text_style(&style);
        let mut page = doc.start_page();
        let widget = field.new_widget_styled(wh_to_rect(100., 24.));
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        field.set_display_value(Some(display.into()));
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        doc.set_strict_form_appearances(true);
        assert_eq!(
            doc.finish().err(),
            (display == MISSING).then_some(InvalidTextAppearance(
                "drawing font produced a missing glyph"
            ))
        );
    }
}

#[test]
fn check_replaceable_text_only_on_variable_fields() {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    for case in [
        "plain",
        "marked",
        "static",
        "background",
        "button",
        "default",
    ] {
        let mut doc = Document::new();
        let mut page = doc.start_page();
        let rect = wh_to_rect(100., 24.);
        let mut surface = page.surface();
        let mut builder = surface.stream_builder();
        let mut ap = builder.surface_with_bbox(rect);
        if case == "marked" {
            ap.start_variable_text();
        }
        if case != "background" {
            ap.draw_text(
                Point::from_xy(2., 16.),
                font.clone(),
                12.,
                "/Tx BMC",
                false,
                TextDirection::Auto,
            );
        }
        if case == "static" {
            ap.start_variable_text();
        }
        if matches!(case, "marked" | "static") {
            ap.end_variable_text();
        }
        ap.finish();
        let stream = builder.finish();
        surface.finish();
        let mut tree = FieldTree::new();
        if case == "button" {
            let mut field = FormField::push_button("button".into());
            let widget = field.new_widget(rect, stream);
            page.add_widget_annotation(&mut field, widget.into());
            tree.push(field);
        } else {
            let mut field = FormField::text("answer".into());
            let widget = field.new_widget(rect, stream);
            page.add_widget_annotation(&mut field, widget.into());
            tree.push(field);
        }
        page.finish();
        doc.set_field_tree(tree);
        if case != "default" {
            doc.set_strict_form_appearances(true);
        }
        assert_eq!(
            doc.finish().err(),
            (case == "plain").then_some(InvalidTextAppearance(
                "text in a variable field appearance needs a /Tx section"
            )),
            "{case}"
        );
    }
}

#[test]
fn ua2_label_needs_content_after_artifact_removal() {
    use krilla::annotation::{Visibility, WidgetStyle};
    use krilla::configure::{Accessibility, ConfigurationBuilder, ValidationError};
    use krilla::tagging::{ContentTag, SpanTag, Tag, TagGroup, TagTree};

    for (nested, real) in [(false, false), (true, false), (true, true)] {
        let mut settings = crate::settings_1();
        settings.configuration = ConfigurationBuilder::new()
            .with_accessibility_validator(Accessibility::UA2)
            .finish()
            .unwrap();
        let mut doc = Document::new_with(settings);
        doc.set_metadata(crate::metadata_2());
        let mut page = doc.start_page();
        let mut field = FormField::checkbox("paid".into(), false);
        let print = field
            .new_widget_auto(wh_to_rect(20., 20.))
            .with_style(WidgetStyle::new().with_visibility(Visibility::PrintOnly));
        let dummy = page.add_widget_annotation(&mut field, print.into());
        let mut label = TagGroup::new(Tag::Lbl);
        if nested {
            let mut span = TagGroup::new(Tag::Span);
            span.push(dummy);
            if real {
                let mut surface = page.surface();
                span.push(surface.start_tagged(ContentTag::Span(SpanTag::empty())));
                surface.draw_text(
                    Point::from_xy(10., 50.),
                    Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
                    12.,
                    "Paid",
                    false,
                    TextDirection::Auto,
                );
                surface.end_tagged();
            }
            label.push(span);
        } else {
            label.push(dummy);
        }
        let mut form = TagGroup::new(Tag::Form);
        form.push(label);
        let shown = field.new_widget_auto(Rect::from_xywh(50., 35., 20., 20.).unwrap());
        form.push(page.add_widget_annotation(&mut field, shown.into()));
        page.finish();
        let mut tags = TagTree::new();
        tags.push(form);
        doc.set_tag_tree(tags);
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        if real {
            doc.finish().unwrap();
        } else {
            assert_eq!(
                crate::validation_errors(doc.finish()),
                vec![ValidationError::MissingAnnotationAltText(None)]
            );
        }
    }
}

#[test]
fn text_fit_checks_each_placement_after_layout() {
    use krilla::form::kind::Text;
    let export = |mut field: FormField<Text>, strict, size, w, h| {
        let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
        let style = TextFieldStyle::new(font, size).unwrap();
        field.set_text_style(&style);
        let mut doc = Document::new_with(crate::settings_1());
        doc.set_strict_form_text_fit(strict);
        for rect in [wh_to_rect(240., 80.), wh_to_rect(w, h)] {
            let mut page = doc.start_page();
            let widget = field.new_widget_styled(rect);
            page.add_widget_annotation(&mut field, widget.into());
        }
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        doc.finish()
    };
    let field = |s: &str| FormField::text("value".into()).with_value(Some(s.into()));
    let fixed = FontSize::Fixed(12.);
    let clipped = export(field("WIDE"), false, fixed, 20., 24.).unwrap();
    assert!(String::from_utf8_lossy(&clipped).contains("/V (WIDE)"));
    export(field("WIDE"), true, FontSize::Auto, 20., 24.).unwrap();
    assert!(matches!(
        export(field("WIDE"), true, fixed, 20., 24.),
        Err(InvalidTextAppearance("text exceeds available width"))
    ));
    assert!(matches!(
        export(field("A"), true, fixed, 80., 8.),
        Err(InvalidTextAppearance("glyph exceeds widget bounds"))
    ));
    assert!(matches!(
        export(
            field("W").with_comb(true).with_max_length(Some(8)),
            true,
            fixed,
            50.,
            24.
        ),
        Err(InvalidTextAppearance("text exceeds available width"))
    ));
    for size in [fixed, FontSize::Auto] {
        assert!(matches!(
            export(field("a\n\n\nb").with_multiline(true), true, size, 90., 13.),
            Err(InvalidTextAppearance(
                "multiline text exceeds widget height"
            ))
        ));
    }
}

fn rich_fit(
    value: krilla::form::rich_text::RichText,
    strict: bool,
    fallback: Vec<Font>,
) -> KrillaResult<Vec<u8>> {
    use krilla::configure::{ConfigurationBuilder, PdfVersion};
    let mut settings = crate::settings_1();
    settings.configuration = ConfigurationBuilder::new()
        .with_version(PdfVersion::Pdf20)
        .finish()
        .unwrap();
    let mut doc = Document::new_with(settings);
    doc.set_form_fallback_fonts(fallback);
    doc.set_strict_form_text_fit(strict);
    let style = TextFieldStyle::new(
        Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
        FontSize::Fixed(12.),
    )?;
    let mut field = FormField::text("notes".into())
        .with_text_style(&style)
        .with_multiline(true)
        .with_rich_value(Some(value));
    let mut page = doc.start_page();
    let widget = field.new_widget_styled(wh_to_rect(180., 96.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field.into()],
    });
    doc.finish()
}

#[test]
fn text_fit_checks_ink_across_lines_but_keeps_word_underline_gaps() {
    use krilla::form::rich_text::{RichText, RichTextStyle, UnderlineStyle};
    let plain = RichTextStyle::default();
    let tight = plain.with_line_height(4.).unwrap();
    let pair = |style, next: &str| {
        let mut rich = RichText::new().with_span("H        H", style);
        rich.push_line_break();
        rich.push_span(next, plain);
        rich
    };
    let overlap = InvalidTextAppearance("text overlaps another line");
    rich_fit(pair(tight, "H"), false, vec![]).unwrap();
    assert_eq!(
        rich_fit(pair(tight, "H"), true, vec![]).err(),
        Some(overlap)
    );
    // The second H falls inside the first row's gap. A continuous underline
    // crosses its stem, whereas the two word-only lines leave the gap clear.
    for style in [tight, tight.with_underline(UnderlineStyle::DoubleWord)] {
        rich_fit(pair(style, "      H"), true, vec![]).unwrap();
    }
    let continuous = pair(tight.with_underline(UnderlineStyle::Single), "      H");
    assert_eq!(
        rich_fit(continuous, true, vec![]).err(),
        Some(InvalidTextAppearance("text overlaps another line"))
    );
    // An intervening empty row must not hide an overlap.
    let mut skipped = RichText::new().with_span("H", plain.with_line_height(2.).unwrap());
    skipped.push_line_break();
    skipped.push_line_break();
    skipped.push_span("H", plain);
    assert_eq!(
        rich_fit(skipped, true, vec![]).err(),
        Some(InvalidTextAppearance("text overlaps another line"))
    );
}

#[test]
fn text_fit_checks_visible_clusters_and_unsupported_artwork() {
    use krilla::form::rich_text::{ListStyle, RichText, RichTextStyle};
    let value = |text| RichText::new().with_span(text, RichTextStyle::default());
    let mut list = value(" x\u{301}  A\u{200d}\u{fe0f} B");
    list.push_list(ListStyle::Ordered, &["بب", "next"]).unwrap();
    let arabic = Font::new(crate::NOTO_SANS_ARABIC.clone(), 0).unwrap();
    rich_fit(list, true, vec![arabic]).unwrap();
    assert_eq!(
        rich_fit(value(MISSING), true, vec![]).err(),
        Some(InvalidTextAppearance(
            "drawing font produced a missing glyph"
        ))
    );
    let color = Font::new(crate::NOTO_COLOR_EMOJI_COLR.clone(), 0).unwrap();
    rich_fit(value("🎫"), false, vec![color.clone()]).unwrap();
    assert_eq!(
        rich_fit(value("🎫"), true, vec![color]).err(),
        Some(InvalidTextAppearance("cannot verify glyph bounds"))
    );
}

fn value_stream(surface: &mut Surface<'_>, text: &str, kind: &str) -> Stream {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let mut builder = surface.stream_builder();
    let rect = wh_to_rect(100., 24.);
    let mut s = builder.surface_with_bbox(rect);
    // Custom artwork precedes the replaceable field value.
    s.set_fill(Some(blue_fill(1.)));
    s.draw_path(&rect_to_path(0., 0., 100., 24.));
    s.set_fill(None);
    s.start_variable_text();
    if !text.is_empty() {
        let x = if kind == "clipped" { 99. } else { 3. };
        s.draw_text(
            Point::from_xy(x, 15.),
            font.clone(),
            10.,
            text,
            kind == "outline",
            TextDirection::Auto,
        );
    }
    if kind == "extra" {
        s.draw_text(
            Point::from_xy(18., 15.),
            font,
            10.,
            "!",
            false,
            TextDirection::Auto,
        );
    }
    s.end_variable_text();
    if kind == "overpaint" {
        s.set_fill(Some(red_fill(1.)));
        s.draw_path(&rect_to_path(0., 0., 100., 24.));
    }
    s.finish();
    builder.finish()
}

#[test]
fn checked_appearances_use_the_final_text_and_reject_unverifiable_drawings() {
    use krilla::form::WidgetLayout;
    let export = |strict, layout, value: &str, drawn: &str, kind: &str| {
        let mut doc = Document::new_with(crate::settings_1());
        doc.set_strict_form_values(strict);
        doc.set_widget_layout(layout);
        let mut page = doc.start_page();
        let mut field = FormField::text("answer".into()).with_value(Some("old".into()));
        let ap = value_stream(&mut page.surface(), drawn, kind);
        let widget = field.new_widget(wh_to_rect(100., 24.), ap);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        field.set_value(Some(value.into()));
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        doc.finish()
    };
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        export(true, layout, "final", "final", "plain").unwrap();
        export(true, layout, "", "", "plain").unwrap();
        export(false, layout, "final", "old", "plain").unwrap();
        for drawn in ["old", ""] {
            assert!(matches!(
                export(true, layout, "final", drawn, "plain"),
                Err(InvalidTextAppearance("appearance differs from field value"))
            ));
        }
        for kind in ["extra", "overpaint", "clipped", "outline"] {
            assert!(
                matches!(
                    export(true, layout, "final", "final", kind),
                    Err(InvalidTextAppearance(
                        "cannot verify manual field appearance"
                    ))
                ),
                "{kind}"
            );
        }
    }
}

#[test]
fn checked_appearances_use_visible_choice_labels_after_sorting() {
    use krilla::form::kind::ChoiceOption;
    for (custom, drawn, ok) in [
        (None, "Zulu", true),
        (None, "Z", false),
        (Some("Other"), "Other", true),
        (Some("Other"), "Zulu", false),
    ] {
        let mut doc = Document::new_with(crate::settings_1());
        doc.set_strict_form_values(true);
        let mut field = FormField::combobox("choice".into())
            .with_edit(true)
            .with_options(vec![
                ChoiceOption::new("Z".into(), Some("Zulu".into())),
                ChoiceOption::new("A".into(), None),
            ])
            .with_value(Some(0))
            .with_sorted(true);
        if let Some(value) = custom {
            field.set_custom_value(Some(value.into()));
        }
        let mut page = doc.start_page();
        let ap = value_stream(&mut page.surface(), drawn, "plain");
        let widget = field.new_widget(wh_to_rect(100., 24.), ap);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        let result = doc.finish();
        if ok {
            result.unwrap();
        } else {
            assert!(matches!(
                result,
                Err(InvalidTextAppearance("appearance differs from field value"))
            ));
        }
    }
}

#[test]
fn checked_appearances_check_each_placement_and_display_override() {
    let export = |second: &str, display: &str, transparent: bool| {
        let mut doc = Document::new_with(crate::settings_1());
        doc.set_strict_form_values(true);
        let style = TextFieldStyle::new(
            Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
            FontSize::Fixed(10.),
        )
        .unwrap();
        let mut field = FormField::text("answer".into())
            .with_value(Some("42".into()))
            .with_text_style(&style);
        field.set_display_value(Some(display.into()));
        let rect = wh_to_rect(100., 24.);
        let mut page = doc.start_page();
        let widget = if transparent {
            let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
            let mut drawing = krilla::form::appearance::TextWidgetStyle::new(font, 10.);
            drawing.fill = blue_fill(0.);
            field.new_widget_auto(rect, drawing)
        } else {
            field.new_widget_styled(rect)
        };
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut page = doc.start_page();
        let ap = value_stream(&mut page.surface(), second, "plain");
        let widget = field.new_widget(rect, ap);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        doc.finish()
    };
    export("42", "42", false).unwrap();
    assert!(matches!(
        export("42", "42", true),
        Err(InvalidTextAppearance("invisible field value"))
    ));
    assert!(matches!(
        export("43", "42", false),
        Err(InvalidTextAppearance("appearance differs from field value"))
    ));
    assert!(matches!(
        export("42", "43", false),
        Err(InvalidTextAppearance(
            "display override differs from field value"
        ))
    ));
}

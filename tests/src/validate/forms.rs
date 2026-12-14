use super::*;
use krilla::form::appearance::TextWidgetStyle;
use krilla::page::PageSettings;
use krilla::text::StandardFont;

fn archival_settings(profile: Archival) -> SerializeSettings {
    SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_archival_validator(profile)
            .finish()
            .unwrap(),
        ..settings_1()
    }
}

fn text_document(
    settings: SerializeSettings,
    parent: TagKind,
    count: usize,
    outside: bool,
) -> Document {
    text_with_font(settings, parent, count, outside, false)
}

fn text_with_font(
    settings: SerializeSettings,
    parent: TagKind,
    count: usize,
    outside: bool,
    embedded: bool,
) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    doc.set_outline(Outline::new());
    let mut field = FormField::text("amount".into())
        .with_alt_name(Some("Amount".into()))
        .with_value(Some("5".into()));
    if embedded {
        use krilla::form::variable_text::{FormFont, VariableAppearance};
        field.set_appearance(VariableAppearance {
            font: FormFont::Embedded(Font::new(NOTO_SANS.clone(), 0).unwrap()),
            font_size: 12.0,
            ..Default::default()
        });
    }
    field.set_display_value(Some("[5]".into()));
    let mut group = TagGroup::new(parent);
    let mut page = doc.start_page_with(
        PageSettings::from_wh(300.0, 200.0)
            .unwrap()
            .with_crop_box(Some(Rect::from_xywh(0.0, 0.0, 200.0, 200.0).unwrap())),
    );
    for i in 0..count {
        let rect = Rect::from_xywh(
            if outside { 220.0 } else { 10.0 },
            10.0 + 40.0 * i as f32,
            70.0,
            24.0,
        )
        .unwrap();
        let style = TextWidgetStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), 12.0);
        let widget =
            Annotation::from(field.new_widget_auto(rect, style)).with_location(Some(loc(1)));
        group.push(page.add_widget_annotation(&mut field, widget));
    }
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let mut tags = TagTree::new();
    tags.push(group);
    doc.set_tag_tree(tags);
    doc
}

#[test]
fn automatic_appearances() {
    use Archival::*;
    for profile in [A1_A, A1_B, A2_A, A2_B, A2_U, A3_A, A3_B, A3_U] {
        let doc = text_document(archival_settings(profile), Tag::Form.into(), 1, false);
        let pdf = doc.finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("automatic_{profile:?}"), &pdf);
        }
    }
    let pdf = text_document(settings_15(), Tag::Form.into(), 1, false)
        .finish()
        .unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("automatic_UA1", &pdf);
    }
}

#[test]
fn pdf_a4_requires_pdf20_editing_font() {
    for profile in [Archival::A4, Archival::A4F, Archival::A4E] {
        let doc = || text_document(archival_settings(profile), Tag::Form.into(), 1, false);
        let expected = KrillaError::StandardFont(StandardFont::Helvetica);
        assert_eq!(doc().finish().unwrap_err(), expected);
        assert_eq!(doc().finish_relaxed().unwrap_err(), expected);
    }
}

// ISO 14289-1, 7.18.4. The location of an incorrectly placed widget
// belongs to the annotation, while a malformed Form belongs to the tag.
#[test]
fn widget_structure() {
    for (name, parent, count, expected) in [
        (
            "wrong_parent",
            TagKind::from(Tag::P),
            1,
            ValidationError::WidgetOutsideForm(Some(loc(1))),
        ),
        (
            "shared_parent",
            Tag::Form.with_location(Some(loc(2))).into(),
            2,
            ValidationError::InvalidFormTag(Some(loc(2))),
        ),
    ] {
        let doc = || text_document(settings_15(), parent.clone(), count, false);
        assert_eq!(validation_errors(doc().finish()), vec![expected.clone()]);
        let (pdf, report) = doc().finish_relaxed().unwrap();
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].0, expected);
        assert_eq!(report[0].1.accessibility(), Some(Accessibility::UA1));
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
}

#[test]
fn form_requires_a_widget_reference() {
    for nested in [false, true] {
        let mut doc = Document::new_with(settings_15());
        doc.set_metadata(metadata_2());
        doc.set_outline(Outline::new());
        doc.start_page().finish();
        let mut group = TagGroup::new(Tag::Form.with_location(Some(loc(2))));
        if nested {
            group.push(TagGroup::new(Tag::P));
        }
        let mut tags = TagTree::new();
        tags.push(group);
        doc.set_tag_tree(tags);
        assert_eq!(
            validation_errors(doc.finish()),
            vec![ValidationError::InvalidFormTag(Some(loc(2)))]
        );
    }
}

#[test]
fn widget_outside_crop_box() {
    let doc = text_document(settings_15(), Tag::P.into(), 1, true);
    let pdf = doc.finish().unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("automatic_outside_UA1", &pdf);
    }
}

#[test]
fn invalid_widget_parent_preserves_archival_conformance() {
    let settings = SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_archival_validator(Archival::A3_B)
            .with_accessibility_validator(Accessibility::UA1)
            .finish()
            .unwrap(),
        ..settings_1()
    };
    let (pdf, report) = text_document(settings, Tag::P.into(), 1, false)
        .finish_relaxed()
        .unwrap();
    assert_eq!(report.len(), 1);
    assert_eq!(
        report[0].0,
        ValidationError::WidgetOutsideForm(Some(loc(1)))
    );
    assert_eq!(report[0].1.archival(), None);
    assert_eq!(report[0].1.accessibility(), Some(Accessibility::UA1));
    let output = String::from_utf8_lossy(&pdf);
    assert!(output.contains("pdfaid:part"));
    assert!(!output.contains("pdfuaid:part"));
}

// ISO 19005-1 6.6, 19005-2/3 6.5 and 19005-4 6.6.
// ResetForm is prohibited in every archival profile. The widget /AA
// dictionary is a separate violation only in the first three parts.
#[test]
fn widget_action_profiles() {
    use Archival::*;
    for profile in [A1_A, A1_B, A2_A, A2_B, A2_U, A3_A, A3_B, A3_U, A4, A4F, A4E] {
        let doc = || {
            let mut d = Document::new_with(archival_settings(profile));
            d.set_metadata(metadata_2());
            reset_form_action_document_impl(&mut d);
            d
        };
        let mut expected = Vec::new();
        if !matches!(profile, A4 | A4F | A4E) {
            expected.push(ValidationError::ContainsAdditionalActions(Some(loc(2))));
        }
        expected.push(ValidationError::ContainsMutatingAction(Some(loc(2))));
        assert_eq!(validation_errors(doc().finish()), expected, "{profile:?}");
        let (_, report) = doc().finish_relaxed().unwrap();
        let actual = report
            .into_iter()
            .map(|(error, validators)| {
                assert_eq!(validators.archival(), Some(profile));
                error
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
}

#[test]
fn widget_as_direct_document_child() {
    use krilla::annotation::Visibility;
    for visibility in [
        Visibility::Visible,
        Visibility::ScreenOnly,
        Visibility::PrintOnly,
    ] {
        assert_eq!(
            validation_errors(direct_widget(visibility).finish()),
            vec![ValidationError::WidgetOutsideForm(None)]
        );
    }
    direct_widget(Visibility::Hidden).finish().unwrap();
}

fn direct_widget(visibility: krilla::annotation::Visibility) -> Document {
    use krilla::annotation::WidgetStyle;
    let mut doc = Document::new_with(settings_15());
    doc.set_metadata(metadata_2());
    doc.set_outline(Outline::new());
    let mut page = doc.start_page();
    let mut field =
        FormField::checkbox("agree".into(), false).with_alt_name(Some("I agree".into()));
    let mut surface = page.surface();
    let on = square_stream(surface.stream_builder(), green_fill(1.0));
    let off = square_stream(surface.stream_builder(), red_fill(1.0));
    surface.finish();
    let widget = field
        .new_widget(Rect::from_xywh(10.0, 10.0, 16.0, 16.0).unwrap(), off, on)
        .with_style(WidgetStyle::new().with_visibility(visibility));
    let id = page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let mut tags = TagTree::new();
    tags.push(id);
    doc.set_tag_tree(tags);
    doc
}

#[test]
fn pdf_ua_widget_action() {
    let mut doc = Document::new_with(settings_15());
    doc.set_metadata(metadata_2());
    doc.set_outline(Outline::new());
    reset_form_action_document_impl(&mut doc);
    let pdf = doc.finish().unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("automatic_button_UA1", &pdf);
    }
}

#[test]
fn combined_fonts() {
    for profile in [Archival::A4, Archival::A4E, Archival::A4F] {
        let pdf = text_with_font(archival_settings(profile), Tag::Form.into(), 1, false, true)
            .finish()
            .unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("combined_{profile:?}"), &pdf);
        }
    }
    let pdf = text_with_font(settings_15(), Tag::Form.into(), 1, false, true)
        .finish()
        .unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("combined_UA1", &pdf);
    }
}

// ISO 19005-1 §6.6 and ISO 19005-2/3 §6.5 prohibit these additional actions.
#[test]
fn script_owners_in_archival_profiles() {
    use krilla::form::WidgetLayout;
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        check_script_owners(layout);
    }
}

fn check_script_owners(layout: krilla::form::WidgetLayout) {
    use krilla::action::JavaScriptAction;
    use krilla::form::WidgetLayout;
    use Archival::*;
    let js = || JavaScriptAction::new("event.rc = true;").unwrap();
    for profile in [A1_A, A1_B, A2_A, A2_B, A2_U, A3_A, A3_B, A3_U] {
        for (on_field, on_widget) in [(true, false), (false, true), (true, true)] {
            let build = || {
                let mut doc = Document::new_with(archival_settings(profile));
                doc.set_metadata(metadata_2());
                doc.set_widget_layout(layout);
                let mut field = FormField::text("value".into())
                    .with_location(Some(loc(1)))
                    .with_alt_name(Some("Value".into()))
                    .with_action_keystroke(on_field.then(js))
                    .with_action_validate(on_field.then(js));
                let mut page = doc.start_page();
                let style = TextWidgetStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), 12.0);
                let widget = field
                    .new_widget_auto(Rect::from_xywh(10.0, 10.0, 90.0, 24.0).unwrap(), style)
                    .with_action_focus(on_widget.then(js));
                let id = page.add_widget_annotation(
                    &mut field,
                    Annotation::from(widget).with_location(Some(loc(2))),
                );
                page.finish();
                let mut tags = TagTree::new();
                let mut group = TagGroup::new(Tag::Form);
                group.push(id);
                tags.push(group);
                doc.set_tag_tree(tags);
                let mut tree = FieldTree::new();
                tree.push(field);
                doc.set_field_tree(tree);
                doc
            };
            let errors = validation_errors(build().finish());
            let count = usize::from(on_field) + usize::from(on_widget);
            assert_eq!(errors.len(), count, "{profile:?} {errors:?}");
            let (pdf, report) = build().finish_relaxed().unwrap();
            assert_eq!(report.len(), count);
            for (index, enabled) in [(1, on_field), (2, on_widget)] {
                let error = ValidationError::ContainsAdditionalActions(Some(loc(index)));
                assert_eq!(errors.contains(&error), enabled);
                assert_eq!(
                    report
                        .iter()
                        .any(|(e, config)| e == &error && config.archival() == Some(profile)),
                    enabled
                );
            }
            let text = String::from_utf8_lossy(&pdf);
            assert!(!text.contains("pdfaid:part"));
            assert_eq!(
                text.matches("/AA ").count(),
                if layout == WidgetLayout::Separate {
                    count
                } else {
                    1
                }
            );
            assert_eq!(
                text.matches("/S /JavaScript").count(),
                count + usize::from(on_field)
            );
        }
    }
}

// ISO 19005-1 §6.6 and ISO 19005-2/3 §6.5 prohibit JavaScript even
// without annotations, fields or additional-action dictionaries.
#[test]
fn document_javascript_profiles() {
    use krilla::action::JavaScriptAction;
    use Archival::*;
    for profile in [A1_A, A1_B, A2_A, A2_B, A2_U, A3_A, A3_B, A3_U] {
        for (named, open) in [(true, false), (false, true), (true, true)] {
            let build = || {
                let mut doc = text_document(archival_settings(profile), Tag::Form.into(), 1, false);
                if named {
                    doc.register_document_javascript(
                        "helpers",
                        JavaScriptAction::new("function one() { return 1; }").unwrap(),
                    )
                    .unwrap();
                }
                if open {
                    doc.set_open_action(Some(
                        JavaScriptAction::new("this.calculateNow();").unwrap(),
                    ));
                }
                doc
            };
            assert_eq!(
                validation_errors(build().finish()),
                vec![ValidationError::ContainsDocumentJavaScript]
            );
            let (pdf, report) = build().finish_relaxed().unwrap();
            assert_eq!(report.len(), 1);
            assert_eq!(report[0].0, ValidationError::ContainsDocumentJavaScript);
            assert_eq!(report[0].1.archival(), Some(profile));
            let text = String::from_utf8_lossy(&pdf);
            assert!(!text.contains("pdfaid:part"));
            assert!(text.contains("/S /JavaScript"));
        }
    }
}

#[test]
fn document_scripts_keep_ua_when_relaxing_archival() {
    use krilla::action::JavaScriptAction;
    let settings = SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_archival_validator(Archival::A3_B)
            .with_accessibility_validator(Accessibility::UA1)
            .finish()
            .unwrap(),
        ..settings_1()
    };
    let mut doc = text_document(settings, Tag::Form.into(), 1, false);
    doc.register_document_javascript(
        "helpers",
        JavaScriptAction::new("function one() { return 1; }").unwrap(),
    )
    .unwrap();
    doc.set_open_action(Some(JavaScriptAction::new("this.calculateNow();").unwrap()));
    let (pdf, report) = doc.finish_relaxed().unwrap();
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].0, ValidationError::ContainsDocumentJavaScript);
    assert_eq!(report[0].1.archival(), Some(Archival::A3_B));
    assert_eq!(report[0].1.accessibility(), None);
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("pdfaid:part"));
    assert!(text.contains("pdfuaid:part"));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("document_scripts_UA1", &pdf);
    }
}

// Both widgets have page-local index zero. Their structure parents and
// diagnostic locations must stay independent even though the field is shared.
fn repeated_widget_document(second_parent: TagKind, scripted: bool) -> Document {
    use krilla::action::JavaScriptAction;
    let mut doc = Document::new_with(SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_archival_validator(Archival::A2_B)
            .with_accessibility_validator(Accessibility::UA1)
            .finish()
            .unwrap(),
        ..settings_1()
    });
    doc.set_metadata(metadata_2());
    doc.set_outline(Outline::new());
    let mut field = FormField::text("currency".into())
        .with_alt_name(Some("Currency".into()))
        .with_value(Some("EUR".into()));
    let mut tags = TagTree::new();
    for (index, parent) in [(1, Tag::Form.into()), (2, second_parent)] {
        let mut page = doc.start_page();
        let style = TextWidgetStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), 12.0);
        let mut widget =
            field.new_widget_auto(Rect::from_xywh(10.0, 10.0, 90.0, 24.0).unwrap(), style);
        if index == 2 && scripted {
            widget.set_action_focus(Some(JavaScriptAction::new("var focused = true;").unwrap()));
        }
        let annotation = Annotation::from(widget).with_location(Some(loc(index)));
        let mut group = TagGroup::new(parent);
        group.push(page.add_widget_annotation(&mut field, annotation));
        tags.push(group);
        page.finish();
    }
    doc.set_tag_tree(tags);
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    doc
}

#[test]
fn repeated_widgets_preserve_unaffected_profile() {
    repeated_widget_document(Tag::Form.into(), false)
        .finish()
        .unwrap();
    for (name, parent, scripted, expected) in [
        (
            "repeated_A2b",
            TagKind::from(Tag::P),
            false,
            ValidationError::WidgetOutsideForm(Some(loc(2))),
        ),
        (
            "repeated_UA1",
            Tag::Form.into(),
            true,
            ValidationError::ContainsAdditionalActions(Some(loc(2))),
        ),
    ] {
        let build = || repeated_widget_document(parent.clone(), scripted);
        assert_eq!(validation_errors(build().finish()), vec![expected.clone()]);
        let (pdf, report) = build().finish_relaxed().unwrap();
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].0, expected);
        let affected = &report[0].1;
        assert_eq!(affected.archival(), scripted.then_some(Archival::A2_B));
        assert_eq!(
            affected.accessibility(),
            (!scripted).then_some(Accessibility::UA1)
        );
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.contains("pdfaid:part"), !scripted);
        assert_eq!(text.contains("pdfuaid:part"), scripted);
        assert_eq!(text.matches("/Subtype /Widget").count(), 2);
        assert_eq!(text.matches("/T (currency)").count(), 1);
        assert_eq!(
            text.matches("/S /JavaScript").count(),
            usize::from(scripted)
        );
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
}

#[test]
fn annotation_references_are_unique_and_required() {
    use krilla::form::WidgetLayout;
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let build = |count| {
            let mut doc = Document::new_with(settings_1());
            doc.set_widget_layout(layout);
            doc.start_page().finish();
            let mut page = doc.start_page();
            let mut field = FormField::checkbox("check".into(), true);
            let widget = field.new_widget_auto(Rect::from_xywh(15., 20., 16., 16.).unwrap());
            let id = page.add_widget_annotation(&mut field, widget.into());
            page.finish();
            let mut fields = FieldTree::new();
            fields.push(field);
            doc.set_field_tree(fields);
            let mut group = TagGroup::new(Tag::Form);
            for _ in 0..count {
                group.push(id);
            }
            let mut tags = TagTree::new();
            tags.push(group);
            doc.set_tag_tree(tags);
            doc
        };
        build(1).finish().unwrap();
        for (count, reason) in [
            (0, "missing annotation reference"),
            (2, "duplicate annotation reference"),
        ] {
            let expected = KrillaError::InvalidAnnotationTag {
                page_index: 1,
                annotation_index: 0,
                reason,
            };
            assert_eq!(build(count).finish().unwrap_err(), expected);
            assert_eq!(build(count).finish_relaxed().unwrap_err(), expected);
        }
    }
}

fn widget_descriptions(
    widgets: &[(f32, krilla::annotation::Visibility, Option<&str>)],
) -> Document {
    use krilla::annotation::WidgetStyle;
    let mut doc = Document::new_with(settings_15());
    doc.set_metadata(metadata_2());
    doc.set_outline(Outline::new());
    let mut field = FormField::checkbox("agree".into(), true).with_location(Some(loc(7)));
    // An ancestor's /Alt must not count as a direct parent's description.
    let mut outer = TagGroup::new(Tag::Div.with_alt_text(Some("Conditions".into())));
    for &(x, visibility, alt) in widgets {
        let mut page = doc.start_page_with(
            PageSettings::from_wh(300., 200.)
                .unwrap()
                .with_crop_box(Some(Rect::from_xywh(0., 0., 200., 200.).unwrap())),
        );
        let widget = field
            .new_widget_auto(Rect::from_xywh(x, 10., 20., 20.).unwrap())
            .with_style(WidgetStyle::new().with_visibility(visibility));
        let mut parent = TagGroup::new(Tag::Form.with_alt_text(alt.map(String::from)));
        parent.push(page.add_widget_annotation(&mut field, widget.into()));
        outer.push(parent);
        page.finish();
    }
    let mut tags = TagTree::new();
    tags.push(outer);
    doc.set_tag_tree(tags);
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    doc
}

#[test]
fn descriptions_on_each_widget_parent() {
    use krilla::annotation::Visibility::*;
    let first = (10., Visible, Some("I agree"));
    let pdf = widget_descriptions(&[first, (10., Visible, Some("I agree"))])
        .finish()
        .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/TU "));
    assert_eq!(text.matches("/Alt (I agree)").count(), 2);
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("alt_widgets_UA1", &pdf);
    }

    for second in [
        (10., Visible, None),
        (10., Visible, Some("")),
        (190., Visible, None),
        (10., PrintOnly, None),
        (10., ScreenOnly, None),
    ] {
        let doc = || widget_descriptions(&[first, second]);
        let expected = ValidationError::MissingFieldAltName(Some(loc(7)));
        assert_eq!(validation_errors(doc().finish()), vec![expected.clone()]);
        let (pdf, report) = doc().finish_relaxed().unwrap();
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].0, expected);
        if crate::STORE.is_some() && second == (10., Visible, None) {
            crate::write_snapshot_to_store("missing_widget_alt", &pdf);
        }
    }
}

#[test]
fn hidden_and_cropped_widgets_need_no_description() {
    use krilla::annotation::Visibility::*;
    let pdf = widget_descriptions(&[(10., Hidden, None), (220., Visible, None)])
        .finish()
        .unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("exempt_widgets_UA1", &pdf);
    }
    let mixed = widget_descriptions(&[
        (10., Hidden, None),
        (220., Visible, None),
        (10., Visible, None),
    ]);
    assert_eq!(
        validation_errors(mixed.finish()),
        vec![ValidationError::MissingFieldAltName(Some(loc(7)))]
    );
}

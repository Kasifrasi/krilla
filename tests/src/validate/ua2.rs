use super::*;
use krilla::action::JavaScriptAction;
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::WidgetLayout;

fn settings(archival: bool) -> SerializeSettings {
    let mut config = ConfigurationBuilder::new().with_accessibility_validator(Accessibility::UA2);
    if archival {
        config = config.with_archival_validator(Archival::A4);
    }
    SerializeSettings {
        configuration: config.finish().unwrap(),
        ..settings_1()
    }
}

#[derive(Default)]
struct Example {
    layout: WidgetLayout,
    archival: bool,
    label: bool,
    contents: Option<&'static str>,
    form_alt: Option<&'static str>,
    widget_event: bool,
    field_event: bool,
    wrong_parent: bool,
    shared_parent: bool,
}

impl Example {
    fn build(&self) -> Document {
        let mut doc = Document::new_with(settings(self.archival));
        doc.set_metadata(metadata_2());
        doc.set_widget_layout(self.layout);
        let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
        let style = TextFieldStyle::new(font.clone(), FontSize::Auto).unwrap();
        let js = || JavaScriptAction::new("event.rc = true;").unwrap();
        let mut field = FormField::text("amount".into())
            .with_text_style(&style)
            .with_value(Some("5".into()))
            .with_action_validate(self.field_event.then(js));
        let mut page = doc.start_page();
        let parent = if self.wrong_parent {
            Tag::P.into()
        } else {
            TagKind::from(
                Tag::Form
                    .with_location(Some(loc(10)))
                    .with_alt_text(self.form_alt.map(String::from)),
            )
        };
        let mut group = TagGroup::new(parent);
        if self.label {
            let mut surface = page.surface();
            let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
            surface.draw_text(
                Point::from_xy(10., 28.),
                font,
                12.,
                "Amount",
                false,
                TextDirection::Auto,
            );
            surface.end_tagged();
            surface.finish();
            let mut label = TagGroup::new(Tag::Lbl);
            label.push(id);
            group.push(label);
        }
        for index in 0..=usize::from(self.shared_parent) {
            let rect = Rect::from_xywh(80., 10. + 36. * index as f32, 90., 24.).unwrap();
            let mut widget = field
                .new_widget_styled(rect)
                .with_action_focus(self.widget_event.then(js));
            if let Some(contents) = self.contents {
                widget = widget.with_contents(contents.into());
            }
            group.push(page.add_widget_annotation(
                &mut field,
                Annotation::from(widget).with_location(Some(loc(index as u64 + 1))),
            ));
        }
        page.finish();
        let mut tags = TagTree::new();
        tags.push(group);
        doc.set_tag_tree(tags);
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        doc
    }

    fn valid(&self, name: &str) {
        let bytes = self.build().finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(pdf.starts_with("%PDF-2.0"));
        assert!(pdf.contains("pdfuaid:part>2<"));
        assert!(pdf.contains("pdfuaid:rev>2024<"));
        assert!(pdf.contains("/DisplayDocTitle true"));
        assert_eq!(pdf.contains("pdfaid:part"), self.archival);
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &bytes);
        }
    }

    fn invalid(&self, name: &str, error: ValidationError) {
        assert_eq!(
            validation_errors(self.build().finish()),
            vec![error.clone()]
        );
        let (bytes, report) = self.build().finish_relaxed().unwrap();
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].0, error);
        assert_eq!(report[0].1.accessibility(), Some(Accessibility::UA2));
        assert_eq!(report[0].1.archival(), None);
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(!pdf.contains("pdfuaid:part"));
        assert!(!pdf.contains("pdfuaid:rev"));
        assert_eq!(pdf.contains("pdfaid:part"), self.archival);
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &bytes);
        }
    }
}

#[test]
fn version_and_language() {
    assert_eq!(settings(false).configuration.version(), PdfVersion::Pdf20);
    assert!(ConfigurationBuilder::new()
        .with_version(PdfVersion::Pdf17)
        .with_accessibility_validator(Accessibility::UA2)
        .finish()
        .is_err());
    assert!(ConfigurationBuilder::new()
        .with_archival_validator(Archival::A3_A)
        .with_accessibility_validator(Accessibility::UA2)
        .finish()
        .is_err());
    let mut doc = Example {
        contents: Some("Amount"),
        ..Default::default()
    }
    .build();
    doc.set_metadata(Metadata::new().title("Amount".into()));
    assert_eq!(
        validation_errors(doc.finish()),
        vec![ValidationError::NoDocumentLanguage]
    );
}

#[test]
fn label_or_contents() {
    Example {
        label: true,
        ..Default::default()
    }
    .valid("label_UA2");
    Example {
        contents: Some("Amount"),
        ..Default::default()
    }
    .valid("contents_UA2");
    Example {
        archival: true,
        ..Default::default()
    }
    .invalid(
        "no_contents_UA2",
        ValidationError::MissingAnnotationAltText(Some(loc(1))),
    );
}

#[test]
fn widget_actions_need_contents_even_when_labeled() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let name = match layout {
            WidgetLayout::MergeSingle => "merged",
            WidgetLayout::Separate => "separate",
        };
        Example {
            layout,
            label: true,
            widget_event: true,
            ..Default::default()
        }
        .invalid(
            &format!("widget_event_{name}_UA2"),
            ValidationError::MissingAnnotationAltText(Some(loc(1))),
        );
        Example {
            layout,
            label: true,
            contents: Some("Amount"),
            field_event: true,
            widget_event: true,
            ..Default::default()
        }
        .valid(&format!("actions_{name}_UA2"));
    }
    // A field action resides in the annotation dictionary only when merged.
    Example {
        label: true,
        field_event: true,
        ..Default::default()
    }
    .invalid(
        "merged_field_event_UA2",
        ValidationError::MissingAnnotationAltText(Some(loc(1))),
    );
    Example {
        label: true,
        field_event: true,
        layout: WidgetLayout::Separate,
        ..Default::default()
    }
    .valid("separate_field_event_UA2");
}

#[test]
fn form_structure_and_combined_validation() {
    Example {
        archival: true,
        contents: Some("Amount"),
        ..Default::default()
    }
    .valid("combined_A4_UA2");
    Example {
        wrong_parent: true,
        contents: Some("Amount"),
        ..Default::default()
    }
    .invalid(
        "wrong_parent_UA2",
        ValidationError::WidgetOutsideForm(Some(loc(1))),
    );
    Example {
        shared_parent: true,
        contents: Some("Amount"),
        ..Default::default()
    }
    .invalid(
        "shared_parent_UA2",
        ValidationError::InvalidFormTag(Some(loc(10))),
    );
}

#[test]
fn repeated_widgets_have_independent_descriptions() {
    // A field tooltip and an earlier widget's label cannot describe another
    // widget. Each placement needs its own accessible context.
    let build = |describe: bool| {
        let mut doc = Document::new_with(settings(false));
        doc.set_metadata(metadata_2());
        let mut field =
            FormField::checkbox("paid".into(), false).with_alt_name(Some("Paid".into()));
        let mut tags = TagTree::new();
        for index in 1..=2 {
            let mut page = doc.start_page();
            let rect = Rect::from_xywh(10., 10., 16., 16.).unwrap();
            let mut widget = field.new_widget_auto(rect);
            if index == 1 || describe {
                widget = widget.with_contents(format!("Payment confirmed, page {index}"));
            }
            let mut group = TagGroup::new(Tag::Form);
            group.push(page.add_widget_annotation(
                &mut field,
                Annotation::from(widget).with_location(Some(loc(index))),
            ));
            tags.push(group);
            page.finish();
        }
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_tag_tree(tags);
        doc.set_field_tree(fields);
        doc
    };
    assert_eq!(
        validation_errors(build(false).finish()),
        vec![ValidationError::MissingAnnotationAltText(Some(loc(2)))]
    );
    let pdf = build(true).finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/T (paid)").count(), 1);
    assert_eq!(text.matches("/Subtype /Widget").count(), 2);
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("repeated_UA2", &pdf);
    }
}

#[test]
fn widget_and_form_descriptions_agree() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let mut example = Example {
            layout,
            form_alt: Some("Amount"),
            contents: Some("Amount"),
            ..Default::default()
        };
        example.build().finish().unwrap();
        example.contents = Some("Order date");
        assert_eq!(
            validation_errors(example.build().finish()),
            vec![ValidationError::InvalidFormTag(Some(loc(10)))]
        );
    }
}

#[test]
fn artifact_widgets_stay_in_the_form_but_out_of_the_structure_tree() {
    use krilla::annotation::{Visibility, WidgetStyle};
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        for (size, visibility, toggle, artifact) in [
            (0., Visibility::Hidden, false, true),
            (25., Visibility::PrintOnly, false, true),
            (25., Visibility::PrintOnly, true, false),
        ] {
            let mut doc = Document::new_with(settings(false));
            doc.set_metadata(metadata_2());
            doc.set_widget_layout(layout);
            let mut page = doc.start_page();
            let mut signature = FormField::signature("sign".into());
            let stream = square_stream(page.surface().stream_builder(), blue_fill(1.));
            let widget = signature
                .new_widget(Rect::from_xywh(10., 10., size, size).unwrap(), stream)
                .with_style(WidgetStyle::new().with_visibility(visibility))
                .with_toggle_no_view(toggle)
                .with_contents("Signature".into());
            let mut group = TagGroup::new(Tag::Form);
            group.push(page.add_widget_annotation(&mut signature, widget.into()));
            page.finish();
            let mut tree = TagTree::new();
            tree.push(group);
            doc.set_tag_tree(tree);
            let mut fields = FieldTree::new();
            fields.push(signature);
            doc.set_field_tree(fields);
            let bytes = doc.finish().unwrap();
            let pdf = String::from_utf8_lossy(&bytes);
            assert!(pdf.contains("/T (sign)") && pdf.contains("/Subtype /Widget"));
            assert_eq!(pdf.contains("/StructParent "), !artifact);
            assert_eq!(pdf.contains("/Type /OBJR"), !artifact);
        }
    }
}

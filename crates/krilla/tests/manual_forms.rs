//! Exercise the manual form API even when built without simple-text.

use krilla::action::JavaScriptAction;
use krilla::error::KrillaError;
use krilla::form::{FieldTree, FormField, WidgetLayout};
use krilla::geom::Rect;
use krilla::{Document, SerializeSettings};

fn manual_widget(doc: &mut Document) -> FormField<krilla::form::kind::Text> {
    let mut field = FormField::text("answer".into())
        .with_action_calculate(Some(JavaScriptAction::new("event.value = 42;").unwrap()));
    let mut page = doc.start_page();
    let rect = Rect::from_xywh(0., 0., 100., 20.).unwrap();
    let mut surface = page.surface();
    let mut builder = surface.stream_builder();
    let mut appearance = builder.surface_with_bbox(rect);
    appearance.start_variable_text();
    appearance.end_variable_text();
    appearance.finish();
    let widget = field.new_widget(rect, builder.finish());
    surface.finish();
    page.add_widget_annotation(&mut field, widget.into());
    field
}

#[test]
fn manual_appearance_and_calculation_order() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let mut doc = Document::new_with(SerializeSettings {
            pretty: true,
            compress_content_streams: false,
            ..Default::default()
        });
        doc.set_widget_layout(layout);
        let mut tree = FieldTree::new();
        tree.push(manual_widget(&mut doc));
        doc.set_field_tree(tree);
        doc.set_calculation_order(vec!["answer".into()]);
        let pdf = doc.finish().unwrap();
        let data = String::from_utf8_lossy(&pdf);
        let fields = data
            .split_once("/Fields [")
            .unwrap()
            .1
            .split_once(']')
            .unwrap()
            .0;
        assert!(fields.ends_with(" 0 R"));
        assert!(data.contains(&format!("/CO [{fields}]")));
        assert!(data.contains("/S /JavaScript"));
        assert!(data.contains("/Tx BMC"));
        assert!(data.contains("/AP <<"));
        assert_eq!(
            data.contains(&format!("/Annots [{fields}]")),
            layout == WidgetLayout::MergeSingle
        );
    }
}

#[test]
fn reject_widget_without_field() {
    let mut doc = Document::new();
    let _omitted = manual_widget(&mut doc);
    assert!(matches!(doc.finish(), Err(KrillaError::InvalidWidget(_))));
}

#[test]
fn reject_field_with_missing_widget() {
    let mut doc = Document::new();
    doc.start_page().finish();
    let mut tree = FieldTree::new();
    tree.push(manual_widget(&mut Document::new()));
    doc.set_calculation_order(vec!["answer".into()]);
    doc.set_field_tree(tree);
    assert!(matches!(doc.finish(), Err(KrillaError::InvalidWidget(_))));
}

#[test]
fn reject_unregistered_widget() {
    let mut doc = Document::new();
    let mut page = doc.start_page();
    let field = FormField::push_button("button".into());
    let rect = Rect::from_xywh(0., 0., 20., 20.).unwrap();
    let appearance = page.surface().stream_builder().finish();
    page.add_annotation(field.new_widget(rect, appearance).into());
    page.finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field.into()],
    });
    assert!(matches!(doc.finish(), Err(KrillaError::InvalidWidget(_))));
}

#[test]
fn manual_widget_validates_final_values_without_shaping() {
    for case in ["value", "default", "password", "reset", "comb", "valid"] {
        let mut doc = Document::new();
        let mut field = manual_widget(&mut doc);
        field.set_max_length(Some(1));
        match case {
            "value" => field.set_value(Some("ab".into())),
            "default" => field.set_default_value(Some("ab".into())),
            "password" | "reset" => {
                if case == "password" {
                    field.set_value(Some("x".into()));
                } else {
                    field.set_default_value(Some("x".into()));
                }
                field.set_password(true);
            }
            "comb" => {
                field.set_comb(true);
                field.set_value(Some("\n".into()));
            }
            "valid" => field.set_value(Some("a\u{308}".into())),
            _ => unreachable!(),
        }
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        doc.set_calculation_order(vec!["answer".into()]);
        let result = doc.finish();
        if matches!(case, "valid" | "value" | "default") {
            result.unwrap();
        } else {
            assert!(
                matches!(result, Err(KrillaError::InvalidTextAppearance(_))),
                "{case}"
            );
        }
    }
}

#[test]
fn reject_mismatched_widget_registration() {
    use krilla::action::ResetFormAction;
    use krilla::annotation::{LinkAnnotation, Target};
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        for case in ["link", "different type", "same name"] {
            let mut doc = Document::new();
            doc.set_widget_layout(layout);
            let mut page = doc.start_page();
            let rect = Rect::from_xywh(0., 0., 100., 20.).unwrap();
            let stream = page.surface().stream_builder().finish();
            let mut field = FormField::text("answer".into());
            let annotation = match case {
                "link" => {
                    LinkAnnotation::new(rect, Target::Action(ResetFormAction::default().into()))
                        .into()
                }
                "different type" => FormField::push_button("answer".into())
                    .new_widget(rect, stream)
                    .into(),
                _ => FormField::text("answer".into())
                    .new_widget(rect, stream)
                    .into(),
            };
            page.add_widget_annotation(&mut field, annotation);
            page.finish();
            doc.set_field_tree(FieldTree {
                fields: vec![field.into()],
            });
            assert!(matches!(doc.finish(), Err(KrillaError::InvalidWidget(_))));
        }
    }
}

#[test]
fn reject_swapped_fields_even_with_matching_object_numbers() {
    let mut left = Document::new();
    let mut right = Document::new();
    let first = manual_widget(&mut left);
    let second = manual_widget(&mut right);
    for (mut doc, field) in [(left, second), (right, first)] {
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        assert!(matches!(doc.finish(), Err(KrillaError::InvalidWidget(_))));
    }
}

#[test]
fn late_button_settings_apply_to_registered_manual_widgets() {
    let mut doc = Document::new_with(SerializeSettings {
        pretty: true,
        compress_content_streams: false,
        ..Default::default()
    });
    let mut check = FormField::checkbox("agree".into(), false);
    let mut radio =
        FormField::radio("response".into(), Some("a".into())).with_allow_toggling_off(false);
    let mut page = doc.start_page();
    let mut surface = page.surface();
    let mut stream = || surface.stream_builder().finish();
    let rect = Rect::from_xywh(0., 0., 20., 20.).unwrap();
    let a = check.new_widget(rect, stream(), stream());
    let rect = Rect::from_xywh(30., 0., 20., 20.).unwrap();
    let b = radio.new_widget(rect, "a".into(), stream(), stream());
    surface.finish();
    page.add_widget_annotation(&mut check, a.into());
    page.add_widget_annotation(&mut radio, b.into());
    page.finish();
    check.set_on_name(Some("On now".into()));
    check.set_checked_index(Some(0));
    radio.set_export_values(Some(vec!["Example".into()]));
    let mut tree = FieldTree::new();
    tree.push(check);
    tree.push(radio);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let data = String::from_utf8_lossy(&pdf);
    for expected in [
        "/V /On#20now",
        "/AS /On#20now",
        "/V /0",
        "/DV /0",
        "/AS /0",
        "/Opt [(Example)]",
    ] {
        assert!(data.contains(expected), "{expected}");
    }
}

#[test]
fn rich_text_with_manual_widget_keeps_plain_fallback() {
    use krilla::form::rich_text::{RichText, RichTextStyle};
    let mut doc = Document::new_with(SerializeSettings {
        pretty: true,
        compress_content_streams: false,
        ..Default::default()
    });
    let mut field = manual_widget(&mut doc);
    field.set_action_calculate(None);
    field.set_rich_value(Some(
        RichText::new()
            .with_default_style(RichTextStyle::default().with_font_size(11.).unwrap())
            .with_span("A & B", RichTextStyle::default()),
    ));
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let data = String::from_utf8_lossy(&pdf);
    assert!(data.contains("/V (A & B)"));
    assert!(data.contains("/RV (<body"));
    assert!(data.contains("<p>A &amp; B</p>"));
    assert!(data.contains("/DS (text-align:left;font-family:'Helvetica';"));
    assert!(data.contains("font-size:11pt;color:#000000;)"));
    assert!(data.contains("/Tx BMC"));
}

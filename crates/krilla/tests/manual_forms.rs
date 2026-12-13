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

use super::*;
use crate::settings_1;
use krilla::action::JavaScriptAction as Js;
use krilla::error::KrillaError;
use krilla::DocumentEvent;

#[test]
fn reset_names_and_arguments() {
    assert!(Js::reset_fields(&[]).is_err());
    assert!(Js::reset_fields(&["one", ""]).is_err());
    assert!(Js::copy_field_value("").is_err());
    assert_eq!(Js::calculate_now(), Js::new("this.calculateNow();"));
    assert_eq!(Js::reset_form(), Js::new("this.resetForm();"));
    assert_eq!(
        Js::alert("A\"B\n€"),
        Js::new(r#"app.alert("A\"B\u000a\u20ac");"#)
    );
    assert_eq!(
        Js::alert_with_title("A\\B", "a\"b"),
        Js::new(r#"app.alert({cMsg: "A\\B", cTitle: "a\"b"});"#)
    );
    let mut doc = Document::new_with(settings_1());
    doc.start_page().finish();
    // Resolve only the last assigned action, even for catalog scripts.
    doc.set_open_action(Some(Js::reset_fields(&["missing"]).unwrap()));
    doc.set_open_action(Some(
        Js::reset_fields(&["line.nested", "line", "line.a", "line"]).unwrap(),
    ));
    let mut fields = FieldTree::new();
    let mut group = FieldGroup::new("line".into());
    let mut nested = FieldGroup::new("nested".into());
    nested.push(FormField::text("value".into()));
    group.push(nested);
    group.push(FormField::text("a".into()));
    group.push(FormField::text("b\"\\€".into()));
    fields.push(group);
    fields.push(FormField::text("line2".into()));
    doc.set_field_tree(fields);
    let bytes = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text
        .contains(r#"this.resetForm(["line.a", "line.b\\"\\\\\\u20ac", "line.nested.value"]);"#));
}

#[test]
fn copy_requires_qualified_terminal_field() {
    for name in ["value", "row", "row.value"] {
        let mut doc = Document::new_with(settings_1());
        doc.start_page().finish();
        let mut group = FieldGroup::new("row".into());
        group.push(FormField::text("value".into()));
        let mut tree = FieldTree::new();
        tree.push(group);
        tree.push(
            FormField::text("result".into())
                .with_action_calculate(Some(Js::copy_field_value(name).unwrap())),
        );
        doc.set_calculation_order(vec!["result".into()]);
        doc.set_field_tree(tree);
        let result = doc.finish();
        match name {
            "row" => assert!(matches!(result, Err(KrillaError::InvalidScriptArgument(_)))),
            "value" => assert_eq!(
                result.err(),
                Some(KrillaError::UnknownActionField(name.into()))
            ),
            _ => assert!(result.is_ok()),
        }
    }
}

#[test]
fn reject_unknown_script_targets_everywhere() {
    for owner in [
        "open", "document", "event", "page", "field", "widget", "activate",
    ] {
        let mut doc = Document::new_with(settings_1());
        let script = Js::reset_fields(&["missing"]).unwrap();
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into());
        let mut widget = field.new_widget_auto(wh_to_rect(100., 24.), super::text_style());
        match owner {
            "page" => page.set_close_action(Some(script.clone())),
            "field" => field.set_action_format(Some(script.clone())),
            "widget" => widget.set_action_focus(Some(script.clone())),
            "activate" => widget.set_action_activate(Some(script.clone().into())),
            _ => {}
        }
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        match owner {
            "open" => doc.set_open_action(Some(script)),
            "document" => doc.register_document_javascript("init", script).unwrap(),
            "event" => doc.set_event_action(DocumentEvent::BeforePrint, Some(script)),
            _ => {}
        }
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        assert_eq!(
            doc.finish().err(),
            Some(KrillaError::UnknownActionField("missing".into())),
            "{owner}"
        );
    }
}

#[test]
fn expanded_group_uses_stream_when_too_long() {
    let mut doc = Document::new_with(settings_1());
    doc.start_page().finish();
    doc.set_event_action(
        DocumentEvent::AfterSave,
        Some(Js::reset_fields(&["rows"]).unwrap()),
    );
    let mut group = FieldGroup::new("rows".into());
    for i in 0..400 {
        group.push(FormField::text(format!("item_{i}_{}", "x".repeat(80))));
    }
    doc.set_field_tree(FieldTree {
        fields: vec![group.into()],
    });
    let bytes = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/JS "));
    assert!(!text.contains("/JS ("));
}

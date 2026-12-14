use super::*;
use crate::{settings_1, NOTO_SANS};
use krilla::action::JavaScriptAction as Js;
use krilla::annotation::{WidgetBorder, WidgetStyle};
use krilla::error::KrillaError;
use krilla::form::appearance::{FontSize, TextFieldStyle, TextWidgetStyle};
use krilla::form::format::Calculation;
use krilla::form::WidgetLayout;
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

fn controls(layout: WidgetLayout, target: &str) -> Document {
    let mut doc = Document::new_with(settings_1());
    doc.set_widget_layout(layout);
    doc.register_document_javascript(
        "decimal",
        Js::new(r#"function decimalLabel(value) { return util.printf("%.2f", Number(value)); }"#)
            .unwrap(),
    )
    .unwrap();
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font.clone(), FontSize::Auto).unwrap();
    let frame =
        WidgetStyle::new().with_border(WidgetBorder::solid(0.7, rgb::Color::new(72, 113, 138)));
    let mut page = doc.start_page_with(PageSettings::from_wh(425., 356.).unwrap());
    let mut surface = page.surface();
    for (y, size, label) in [
        (32., 18., "Reset and recalculate"),
        (
            54.,
            10.,
            "Edit either copy of A. Reset rows leaves the fee unchanged.",
        ),
        (91., 12., "A (two widgets)"),
        (129., 12., "B"),
        (167., 12., "Fee"),
        (205., 12., "Copy of A"),
        (243., 12., "Total"),
    ] {
        surface.draw_text(
            Point::from_xy(24., y),
            font.clone(),
            size,
            label,
            false,
            TextDirection::Auto,
        );
    }
    surface.finish();
    let mut tree = FieldTree::new();
    let mut rows = FieldGroup::new("rows".into());
    for (i, (name, initial, default)) in [
        ("a", "5", "2"),
        ("b", "7", "3"),
        ("fee", "11", "1"),
        ("copy", "5", "2"),
        ("total", "23", "6"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut field = FormField::text(name.into())
            .with_text_style(&style)
            .with_value(Some(initial.into()))
            .with_default_value(Some(default.into()));
        if name == "copy" {
            field.set_action_calculate(Some(Js::copy_field_value("rows.a").unwrap()));
            field.set_read_only(true);
        }
        if name == "total" {
            field.set_action_calculate(Some(
                Js::calculate(Calculation::Sum, &["rows.a", "rows.b", "fee"]).unwrap(),
            ));
            field.set_action_format(Some(
                Js::new("event.value = decimalLabel(event.value);").unwrap(),
            ));
            field.set_display_value(Some("23.00".into()));
            field.set_read_only(true);
        }
        for j in 0..if i == 0 { 2 } else { 1 } {
            let rect =
                Rect::from_xywh(165. + 121. * j as f32, 72. + i as f32 * 38., 112., 26.).unwrap();
            let widget = field.new_widget_styled(rect).with_style(frame);
            page.add_widget_annotation(&mut field, widget.into());
        }
        if i < 2 {
            rows.push(field);
        } else {
            tree.push(field);
        }
    }
    for (i, (name, caption, action)) in [
        ("group", "Reset rows", Js::reset_fields(&[target])),
        ("all", "Reset all", Js::reset_form()),
        ("again", "Recalculate", Js::calculate_now()),
        ("message", "Message", Js::alert("Field check")),
        (
            "title",
            "Named alert",
            Js::alert_with_title("Input check", "Example"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut button = FormField::push_button(name.into()).with_alt_name(Some(caption.into()));
        let rect = Rect::from_xywh(
            24. + 129. * (i % 3) as f32,
            268. + 38. * (i / 3) as f32,
            119.,
            28.,
        )
        .unwrap();
        let widget = button
            .new_widget_auto(
                rect,
                caption.into(),
                TextWidgetStyle::new(font.clone(), 11.),
            )
            .with_style(frame)
            .with_action_activate(Some(action.unwrap().into()));
        page.add_widget_annotation(&mut button, widget.into());
        tree.push(button);
    }
    page.finish();
    tree.push(rows);
    doc.set_field_tree(tree);
    doc.set_calculation_order(vec!["copy".into(), "total".into()]);
    doc
}

#[test]
fn grouped_reset_and_direct_recalculation() {
    for (layout, name) in [
        (WidgetLayout::MergeSingle, "reset_controls"),
        (WidgetLayout::Separate, "reset_controls_separate"),
    ] {
        assert_eq!(
            controls(layout, "a").finish().err(),
            Some(KrillaError::UnknownActionField("a".into()))
        );
        let pdf = controls(layout, "rows").finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains(r#"this.resetForm(["rows.a", "rows.b"]);"#));
        assert!(text.contains("this.resetForm();"));
        assert!(text.contains("this.calculateNow();"));
        assert!(text.contains("this.getField(\"rows.a\")"));
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
}

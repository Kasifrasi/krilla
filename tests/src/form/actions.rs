use super::*;
use crate::{metadata_2, settings_1, settings_26, settings_27, settings_28, NOTO_SANS};
use krilla::action::JavaScriptAction;
use krilla::error::KrillaError;
use krilla::form::{appearance::TextWidgetStyle, kind::Text};
use krilla::SerializeSettings;

fn js(script: &str) -> JavaScriptAction {
    JavaScriptAction::new(script).unwrap()
}

fn calculated(name: &str, script: &str) -> FormField<Text> {
    FormField::text(name.into())
        .with_read_only(true)
        .with_action_calculate(Some(js(script)))
}

fn example(settings: SerializeSettings) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let mut page = doc.start_page();
    let mut fields = FieldTree::new();
    let quantity = FormField::text("quantity".into())
        .with_value(Some("2".into()))
        .with_action_keystroke(Some(js("event.rc = true;")))
        .with_action_validate(Some(js(r"event.rc = /^\d+$/.test(event.value);")));
    let subtotal = calculated(
        "subtotal",
        "event.value = Number(this.getField('quantity').value) * 2;",
    )
    .with_value(Some("4".into()));
    let mut total = calculated(
        "total",
        "event.value = Number(this.getField('subtotal').value) + 1;",
    )
    .with_value(Some("5".into()))
    .with_action_format(Some(js("event.value = '[' + event.value + ']';")));
    total.set_display_value(Some("[5]".into()));
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    // Field order deliberately differs from the calculation order.
    for (i, mut field) in [quantity, total, subtotal].into_iter().enumerate() {
        field.set_appearance(VariableAppearance {
            font: FormFont::Embedded(font.clone()),
            font_size: 12.0,
            ..Default::default()
        });
        let mut widget = field.new_widget_auto(
            Rect::from_xywh(10.0, 10.0 + i as f32 * 40.0, 120.0, 25.0).unwrap(),
            TextWidgetStyle::new(font.clone(), 12.0),
        );
        if i == 0 {
            widget.set_action_focus(Some(js("var focused = true;")));
        }
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    doc.set_calculation_order(vec!["subtotal".into(), "total".into()]);
    doc
}

#[test]
fn pdfbox_reference() {
    for (name, settings) in [
        ("actions", settings_1()),
        ("actions_A4", settings_26()),
        ("actions_A4F", settings_27()),
        ("actions_A4E", settings_28()),
    ] {
        let pdf = example(settings).finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/AA ").count(), 4);
        assert_eq!(text.matches("/S /JavaScript").count(), 6);
        for key in ["K", "V", "F", "Fo"] {
            assert_eq!(text.matches(&format!("/{key} <<")).count(), 1);
        }
        assert_eq!(text.matches("/C <<").count(), 2);
        assert!(text.contains("/V (5)"));
        assert_eq!(text.matches("/CO [").count(), 1);
    }
}

#[test]
fn encoded_script_limit() {
    assert!(JavaScriptAction::new("x".repeat(32767)).is_ok());
    assert_eq!(
        JavaScriptAction::new("x".repeat(32768)),
        Err(KrillaError::ScriptTooLong(32768))
    );
    assert!(JavaScriptAction::new("ä".repeat(16382)).is_ok());
    assert_eq!(
        JavaScriptAction::new("🦀".repeat(8192)),
        Err(KrillaError::ScriptTooLong(32770))
    );
}

fn document() -> Document {
    let mut doc = Document::new_with(settings_1());
    doc.start_page().finish();
    doc
}

#[test]
fn invalid_orders() {
    for names in [
        vec![],
        vec!["total"],
        vec!["total", "total"],
        vec!["total", "costs"],
        vec!["total", "costs.Sum"],
        vec!["total", "quantity"],
        vec!["total", "unknown"],
    ] {
        let mut doc = document();
        let mut fields = FieldTree::new();
        fields.push(calculated("total", "a()"));
        fields.push(FormField::text("quantity".into()));
        let mut group = FieldGroup::new("costs".into());
        group.push(calculated("sum", "b()"));
        fields.push(group);
        doc.set_field_tree(fields);
        doc.set_calculation_order(names.into_iter().map(String::from).collect());
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidCalculationOrder(_))
        ));
    }
    let mut doc = document();
    doc.set_calculation_order(vec!["missing".into()]);
    assert!(matches!(
        doc.finish(),
        Err(KrillaError::InvalidCalculationOrder(_))
    ));
    for name in ["total", "a.b", ""] {
        let mut doc = document();
        let mut fields = FieldTree::new();
        fields.push(FormField::checkbox("total".into(), false));
        fields.push(calculated(name, "a()"));
        doc.set_field_tree(fields);
        doc.set_calculation_order(vec![name.into()]);
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidCalculationOrder(_))
        ));
    }
}

#[test]
fn nested_calculations_and_widget_events() {
    let mut doc = Document::new_with(settings_1());
    let mut fields = FieldTree::new();
    for name in ["first", "second"] {
        let mut group = FieldGroup::new(name.into());
        let mut field = calculated("sum", name);
        if name == "first" {
            for source in ["focus1()", "focus2()"] {
                let mut page = doc.start_page();
                let widget = field
                    .new_widget(
                        wh_to_rect(50.0, 20.0),
                        square_stream(page.surface().stream_builder(), red_fill(1.0)),
                    )
                    .with_action_mouse_press(Some(
                        ResetFormAction::new(ActionFieldFilter::All).into(),
                    ))
                    .with_action_focus(Some(js(source)));
                page.add_widget_annotation(&mut field, widget.into());
                page.finish();
            }
        }
        group.push(field);
        fields.push(group);
    }
    doc.set_field_tree(fields);
    doc.set_calculation_order(vec!["second.sum".into(), "first.sum".into()]);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AA ").count(), 4);
    for marker in ["/Fo <<", "/D <<", "/S /ResetForm"] {
        assert_eq!(text.matches(marker).count(), 2);
    }
    for source in ["focus1()", "focus2()"] {
        assert_eq!(text.matches(source).count(), 1);
    }
    let field_ref = |name| {
        let prefix = text.split_once(&format!("/JS ({name})")).unwrap().0;
        prefix
            .rsplit_once(" 0 obj")
            .unwrap()
            .0
            .split_whitespace()
            .last()
            .unwrap()
    };
    let first = field_ref("first");
    let second = field_ref("second");
    assert_ne!(first, second);
    assert!(text.contains(&format!("/CO [{second} 0 R {first} 0 R]")));
    assert_eq!(text.matches(&format!("/Parent {first} 0 R")).count(), 2);
}

#[test]
fn clearing_actions_removes_dictionaries() {
    let mut doc = document();
    let mut field = calculated("result", "a()").with_action_validate(Some(js("b()")));
    field.set_action_validate(None);
    field.set_action_calculate(None);
    let mut page = doc.start_page();
    let mut widget = field
        .new_widget(
            wh_to_rect(50.0, 20.0),
            square_stream(page.surface().stream_builder(), red_fill(1.0)),
        )
        .with_action_focus(Some(js("focus()")));
    widget.set_action_focus(None);
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/AA ") && !text.contains("/CO "));
}

#[test]
fn mixed_appearances_and_unicode_script() {
    let mut doc = Document::new_with(settings_1());
    let mut field = FormField::text("mixed".into())
        .with_value(Some("old".into()))
        .with_action_format(Some(js(
            "// Größe (🦀)\r\nevent.value = '[' + event.value + ']';",
        )));
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let mut page = doc.start_page();
    for (i, width) in [120.0, 68.0].into_iter().enumerate() {
        let rect = Rect::from_xywh(10.0, 10.0 + 40.0 * i as f32, width, 24.0).unwrap();
        let widget = field.new_widget_auto(rect, TextWidgetStyle::new(font.clone(), 12.0));
        page.add_widget_annotation(&mut field, widget.into());
    }
    let mut surface = page.surface();
    let mut builder = surface.stream_builder();
    let mut manual = builder.surface_with_bbox(wh_to_rect(100.0, 24.0));
    manual.draw_text(
        Point::from_xy(2.0, 16.0),
        font,
        12.0,
        "custom",
        false,
        TextDirection::Auto,
    );
    manual.finish();
    let stream = builder.finish();
    surface.finish();
    let widget = field.new_widget(Rect::from_xywh(10.0, 90.0, 100.0, 24.0).unwrap(), stream);
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    field.set_value(Some("5".into()));
    field.set_display_value(Some("[5]".into()));
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/Subtype /Widget").count(), 3);
    assert_eq!(text.matches("/AA ").count(), 1);
    assert!(text.contains("/V (5)"));
    assert!(!text.contains("/CO "));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("mixed_appearances", &pdf);
    }
}

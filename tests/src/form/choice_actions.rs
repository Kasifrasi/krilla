use super::*;
use crate::{loc, metadata_2, settings_1, settings_26, settings_7, validation_errors, NOTO_SANS};
use krilla::action::JavaScriptAction;
use krilla::configure::ValidationError;
use krilla::error::KrillaError;
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::WidgetLayout;
use krilla::SerializeSettings;

fn js(script: &str) -> Option<JavaScriptAction> {
    Some(JavaScriptAction::new(script).unwrap())
}

// ISO 32000-1, Tables 196 and 218. The field tree is deliberately in a
// different order from the calculation chain. Changing quantity from 2 to 3
// should give 6, 12, 13 and High, respectively, in a scripting reader.
fn mixed(settings: SerializeSettings, layout: WidgetLayout) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    doc.set_widget_layout(layout);
    let mut page = doc.start_page();
    let mut fields = FieldTree::new();
    let style =
        TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), FontSize::Auto).unwrap();
    let rect = |y| Rect::from_xywh(10., y, 120., 28.).unwrap();
    let quantity = FormField::text("quantity".into()).with_value(Some("2".into()));
    let subtotal = FormField::text("subtotal".into())
        .with_value(Some("4".into()))
        .with_read_only(true)
        .with_action_calculate(js(
            "event.value = Number(this.getField('quantity').value) * 2;",
        ));
    let total = FormField::text("total".into())
        .with_value(Some("9".into()))
        .with_read_only(true)
        .with_action_calculate(js(
            "event.value = Number(this.getField('costs.rate').value) + 1;",
        ));
    for (field, y) in [(quantity, 10.), (total, 130.), (subtotal, 50.)] {
        let mut field = field.with_text_style(&style);
        let widget = field.new_widget_styled(rect(y));
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }

    let options = |x: &str, y: &str| {
        vec![
            ChoiceOption::new(x.into(), None),
            ChoiceOption::new(y.into(), None),
        ]
    };
    let mut rate = FormField::combobox("rate".into())
        .with_location(Some(loc(1)))
        .with_options(options("4", "12"))
        .with_edit(true)
        .with_custom_value(Some("8".into()))
        .with_default_value(Some(0))
        .with_text_style(&style)
        .with_action_keystroke(js(
            r"event.rc = event.willCommit || /^\d*$/.test(event.change);",
        ))
        .with_action_validate(js("event.rc = Number(event.value) >= 0;"))
        .with_action_format(js("event.value = String(event.value);"))
        // The export values in /Opt are strings, even for numeric labels.
        .with_action_calculate(js(
            "event.value = String(Number(this.getField('subtotal').value) * 2);",
        ));
    let widget = rate
        .new_widget_styled(rect(90.))
        .with_action_focus(js("var active = true;"));
    page.add_widget_annotation(&mut rate, widget.into());

    let mut option = FormField::listbox("option".into())
        .with_location(Some(loc(2)))
        .with_options(options("Low", "High"))
        .with_value(vec![0])
        .with_text_style(&style)
        .with_action_keystroke(js("event.rc = true;"))
        .with_action_validate(js(
            "event.rc = event.value === 'Low' || event.value === 'High';",
        ))
        .with_action_format(js("event.value = String(event.value);"))
        .with_action_calculate(js(
            "event.value = Number(this.getField('total').value) >= 10 ? 'High' : 'Low';",
        ));
    let widget = option.new_widget_styled(Rect::from_xywh(10., 170., 120., 60.).unwrap());
    page.add_widget_annotation(&mut option, widget.into());
    page.finish();
    let mut group = FieldGroup::new("costs".into());
    group.push(option);
    group.push(rate);
    fields.push(group);
    doc.set_field_tree(fields);
    doc.set_calculation_order(
        ["subtotal", "costs.rate", "total", "costs.option"]
            .map(String::from)
            .into(),
    );
    doc
}

#[test]
fn mixed_choice_actions() {
    for (name, settings, layout) in [
        ("grouped_choices", settings_1(), WidgetLayout::MergeSingle),
        (
            "grouped_choices_separate",
            settings_1(),
            WidgetLayout::Separate,
        ),
        (
            "grouped_choices_A4",
            settings_26(),
            WidgetLayout::MergeSingle,
        ),
    ] {
        let pdf = mixed(settings, layout).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let field = |key| {
            let (before, after) = text.split_once(&format!("/T ({key})")).unwrap();
            let id = before
                .rsplit_once(" 0 obj")
                .unwrap()
                .0
                .split_whitespace()
                .last()
                .unwrap();
            let body = after.split_once("endobj").unwrap().0;
            (id, body)
        };
        let merged = layout == WidgetLayout::MergeSingle;
        let order = ["subtotal", "rate", "total", "option"].map(|key| {
            let (id, body) = field(key);
            assert_eq!(body.matches("/AA ").count(), 1);
            assert!(body.contains("/C <<"));
            assert_eq!(body.contains("/Subtype /Widget"), merged);
            if key == "rate" || key == "option" {
                assert!(body.contains("/FT /Ch"));
                for trigger in ["/K <<", "/V <<", "/F <<"] {
                    assert!(body.contains(trigger), "{key} {trigger}");
                }
            }
            format!("{id} 0 R")
        });
        assert!(text.contains(&format!("/CO [{}]", order.join(" "))));
        assert_eq!(text.matches("/Fo <<").count(), 1);
        assert_eq!(field("rate").1.contains("/Fo <<"), merged);
        assert!(field("rate").1.contains("/V (8)"));
        assert!(field("rate").1.contains("/DV (4)"));
        assert!(field("option").1.contains("/V (Low)"));
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
}

#[test]
fn choice_action_diagnostics() {
    let errors = validation_errors(mixed(settings_7(), WidgetLayout::Separate).finish());
    for id in [1, 2] {
        assert!(errors.contains(&ValidationError::ContainsAdditionalActions(Some(loc(id)))));
    }
}

#[test]
fn choice_order_checks_without_widgets() {
    for names in [
        vec![],
        vec!["list"],
        vec!["combo"],
        vec!["list", "list"],
        vec!["list", "combo", "other"],
    ] {
        let mut doc = Document::new_with(settings_1());
        doc.start_page().finish();
        let mut fields = FieldTree::new();
        fields.push(
            FormField::listbox("list".into()).with_action_calculate(js("event.value = 'a';")),
        );
        fields.push(
            FormField::combobox("combo".into()).with_action_calculate(js("event.value = 'b';")),
        );
        fields
            .push(FormField::combobox("other".into()).with_action_validate(js("event.rc = true;")));
        doc.set_field_tree(fields);
        doc.set_calculation_order(names.into_iter().map(String::from).collect());
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidCalculationOrder(_))
        ));
    }
}

#[test]
fn cleared_choice_actions_are_omitted() {
    let mut doc = Document::new_with(settings_1());
    doc.start_page().finish();
    let mut fields = FieldTree::new();
    let mut list =
        FormField::listbox("list".into()).with_action_calculate(js("event.value = 'a';"));
    list.set_action_calculate(None);
    let mut combo =
        FormField::combobox("combo".into()).with_action_validate(js("event.rc = true;"));
    combo.set_action_validate(None);
    fields.push(list);
    fields.push(combo);
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/AA ") && !text.contains("/CO "));
}

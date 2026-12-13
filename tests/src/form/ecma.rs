use super::*;
use crate::settings_1;
use krilla::action::JavaScriptAction as Js;
use krilla::annotation::{Visibility, WidgetAction};
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::format::DateFormat;
use krilla::form::WidgetLayout;

#[test]
fn rejects_empty_or_ambiguous_arguments() {
    for result in [
        Js::focus_field(""),
        Js::set_field_tooltip("", "title"),
        Js::set_field_required("", true),
        Js::set_field_read_only("", false),
        Js::set_field_visibility("", Visibility::Hidden),
        Js::select_choice_indices("options", &[]),
        Js::select_choice_indices("options", &[2, 1, 2]),
        Js::calculate_amount_sum(&[]),
        Js::calculate_amount_sum(&["input", ""]),
        Js::keystroke_digits(0),
        Js::format_mask("---"),
        Js::keystroke_mask("99Y"),
    ] {
        assert!(matches!(result, Err(KrillaError::InvalidScriptArgument(_))));
    }
}

fn form(layout: WidgetLayout, action: Js) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new_with(settings_1());
    doc.set_widget_layout(layout);
    let mut page = doc.start_page();
    let mut fields = FieldTree::new();
    let mut button = FormField::push_button("apply".into());
    let activation = WidgetAction::from(Js::set_field_tooltip("row.code", "A\n€")?)
        .then(action)
        .then(Js::focus_field("row.code")?);
    let widget = button
        .new_widget_auto(wh_to_rect(100., 24.), "Apply".into(), text_style())
        .with_action_activate(Some(activation));
    page.add_widget_annotation(&mut button, widget.into());
    fields.push(button);
    let mut group = FieldGroup::new("row".into());
    let mut code = FormField::text("code".into())
        .with_value(Some("001234".into()))
        .with_action_keystroke(Some(Js::keystroke_digits(6)?))
        .with_action_format(Some(Js::format_mask("999-999")?));
    let widget = code.new_widget_auto(Rect::from_xywh(0., 35., 100., 24.).unwrap(), text_style());
    page.add_widget_annotation(&mut code, widget.into());
    group.push(code);
    let options = || {
        vec![
            ChoiceOption::new("b".into(), None),
            ChoiceOption::new("a".into(), None),
        ]
    };
    let mut list = FormField::listbox("list".into())
        .with_sorted(true)
        .with_options(options())
        .with_multiple_options(true);
    let widget = list.new_widget_auto(Rect::from_xywh(0., 70., 100., 55.).unwrap(), text_style());
    page.add_widget_annotation(&mut list, widget.into());
    group.push(list);
    group.push(FormField::combobox("combo".into()).with_options(options()));
    group.push(FormField::listbox("single".into()).with_options(options()));
    group.push(
        FormField::text("date".into()).with_action_format(Some(Js::format_date_as(
            DateFormat::Iso,
            DateFormat::DayMonthYear,
        )?)),
    );
    fields.push(group);
    page.finish();
    doc.set_field_tree(fields);
    doc.finish()
}

#[test]
fn typed_selection_checks_the_final_field_tree_and_chain() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let pdf = form(
            layout,
            Js::select_choice_indices("row.list", &[1, 0]).unwrap(),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        for expected in [
            "/Next [",
            "f.currentValueIndices = [0, 1]",
            "f.setFocus",
            "f.userName = ",
            "util.printx",
        ] {
            assert!(text.contains(expected), "{expected}");
        }
        // Multiline scripts are UTF-16BE hex strings in ASCII-compatible output.
        let hex = text.to_ascii_uppercase();
        for expected in ["util.scand", "util.printd", "e.selStart"] {
            let encoded: String = expected
                .encode_utf16()
                .map(|u| format!("{u:04X}"))
                .collect();
            assert!(hex.contains(&encoded), "{expected}");
        }
        let pdf = form(
            layout,
            Js::select_choice_indices("row.combo", &[1]).unwrap(),
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains("f.currentValueIndices = 1;"));
        for action in [
            Js::select_choice_indices("row.code", &[0]),
            Js::select_choice_indices("row.list", &[2]),
            Js::select_choice_indices("row.combo", &[0, 1]),
            Js::select_choice_indices("row.single", &[1, 0]),
            Js::focus_field("row"),
            Js::set_field_tooltip("row", "value"),
            Js::calculate_amount_sum(&["row.code", "row"]),
            Js::calculate_choice_labels("row.date", ", "),
        ] {
            assert!(matches!(
                form(layout, action.unwrap()),
                Err(KrillaError::InvalidScriptArgument(_))
            ));
        }
        assert_eq!(
            form(layout, Js::focus_field("code").unwrap()).unwrap_err(),
            KrillaError::UnknownActionField("code".into())
        );
    }
}

#[test]
fn typed_operands_survive_stream_encoding() {
    let mut doc = Document::new();
    doc.start_page().finish();
    doc.set_open_action(Some(
        Js::set_field_tooltip("missing", &"A".repeat(33000)).unwrap(),
    ));
    assert_eq!(
        doc.finish().unwrap_err(),
        KrillaError::UnknownActionField("missing".into())
    );
}

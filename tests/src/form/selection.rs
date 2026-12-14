use super::*;
use krilla::action::JavaScriptAction as Js;
use krilla::annotation::{WidgetBorder, WidgetStyle};
use krilla::error::KrillaError;
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::WidgetLayout;

#[test]
fn label_calculation_checks_the_final_tree() {
    assert!(matches!(
        Js::calculate_choice_labels("", ", "),
        Err(KrillaError::InvalidScriptArgument(_))
    ));
    let mut doc = Document::new();
    doc.start_page().finish();
    let mut fields = FieldTree::new();
    fields.push(
        FormField::text("answer".into())
            .with_action_calculate(Some(Js::calculate_choice_labels("missing", ", ").unwrap())),
    );
    doc.set_field_tree(fields);
    doc.set_calculation_order(vec!["answer".into()]);
    assert_eq!(
        doc.finish().err(),
        Some(KrillaError::UnknownActionField("missing".into()))
    );
}

fn selection_form(layout: WidgetLayout) -> Vec<u8> {
    let mut doc = Document::new_with(crate::settings_1());
    doc.set_widget_layout(layout);
    let mut page = doc.start_page_with(PageSettings::from_wh(425., 370.).unwrap());
    let mut fields = FieldTree::new();
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font.clone(), FontSize::Fixed(12.)).unwrap();
    let frame = WidgetStyle::new()
        .with_border(WidgetBorder::solid(0.7, rgb::Color::new(79, 120, 139)))
        .with_background(rgb::Color::new(238, 246, 250));
    let rect = |y, h| Rect::from_xywh(171., y, 230., h).unwrap();
    let mut surface = page.surface();
    for (y, size, label) in [
        (32., 18., "Choice values and labels"),
        (
            53.,
            10.,
            "Edit a code or selection. Updated results require JavaScript.",
        ),
        (92., 11., "Code (ASCII capitals)"),
        (133., 11., "Origin"),
        (174., 11., "Destinations"),
        (254., 11., "Origin label"),
        (295., 11., "Destination labels"),
        (336., 11., "Indices (origin | list)"),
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
    let mut code = FormField::text("code".into())
        .with_text_style(&style)
        .with_value(Some("AB12".into()))
        .with_action_keystroke(Some(Js::keystroke_uppercase_ascii().unwrap()));
    let widget = code.new_widget_styled(rect(75., 25.)).with_style(frame);
    page.add_widget_annotation(&mut code, widget.into());
    fields.push(code);

    // Input indices refer to the unsorted order. Reader indices refer to /Opt.
    let options = || {
        vec![
            ChoiceOption::new("de".into(), Some("Germany".into())),
            ChoiceOption::new("es".into(), Some("Spain".into())),
            ChoiceOption::new("fr".into(), Some("France".into())),
        ]
    };
    let mut route = FieldGroup::new("route".into());
    let mut origin = FormField::combobox("origin".into())
        .with_text_style(&style)
        .with_options(options())
        .with_value(Some(0))
        .with_sorted(true)
        .with_edit(true)
        .with_commit_on_change(true)
        .with_action_keystroke(Some(Js::keystroke_uppercase_ascii().unwrap()));
    let widget = origin.new_widget_styled(rect(116., 25.)).with_style(frame);
    page.add_widget_annotation(&mut origin, widget.into());
    route.push(origin);
    let mut stops = FormField::listbox("stops".into())
        .with_text_style(&style)
        .with_options(options())
        .with_sorted(true)
        .with_multiple_options(true)
        .with_commit_on_change(true)
        .with_value(vec![1, 2]);
    let widget = stops.new_widget_styled(rect(157., 62.)).with_style(frame);
    page.add_widget_annotation(&mut stops, widget.into());
    route.push(stops);
    fields.push(route);

    let mut order = vec![];
    for (name, value, y, action) in [
        (
            "start",
            "Germany",
            237.,
            Js::calculate_choice_labels("route.origin", ", "),
        ),
        (
            "end",
            "France, Spain",
            278.,
            Js::calculate_choice_labels("route.stops", ", "),
        ),
        (
            "indices",
            "1 | 0,2",
            319.,
            Js::new(concat!(
                r#"event.value = String(this.getField("route.origin").currentValueIndices)"#,
                r#" + " | " + String(this.getField("route.stops").currentValueIndices);"#,
            )),
        ),
    ] {
        let mut field = FormField::text(name.into())
            .with_text_style(&style)
            .with_read_only(true)
            .with_value(Some(value.into()))
            .with_action_calculate(Some(action.unwrap()));
        let widget = field.new_widget_styled(rect(y, 25.));
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
        order.push(name.into());
    }
    page.finish();
    doc.set_field_tree(fields);
    doc.set_calculation_order(order);
    doc.finish().unwrap()
}

#[test]
fn selection_actions() {
    for (name, layout) in [
        ("selection", WidgetLayout::MergeSingle),
        ("selection_separate", WidgetLayout::Separate),
    ] {
        let pdf = selection_form(layout);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/V (de)"));
        assert!(text.contains("/V [(fr) (es)]"));
        assert!(text.contains("/I [0 2]"));
        assert_eq!(text.matches("!event.changeEx").count(), 2);
        assert_eq!(text.matches("/C <<").count(), 3);
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
}

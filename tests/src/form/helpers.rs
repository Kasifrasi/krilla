use super::*;
use crate::{settings_1, NOTO_SANS};
use krilla::action::JavaScriptAction as Js;
use krilla::annotation::{WidgetBorder, WidgetStyle};
use krilla::error::KrillaError;
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::format::{Calculation, Currency, Separators};

#[test]
fn rejects_invalid_arguments() {
    for (low, high) in [
        (1., 0.),
        (0., f64::INFINITY),
        (f64::NAN, 1.),
        (f64::NEG_INFINITY, 0.),
    ] {
        assert!(matches!(
            Js::validate_range(low, high),
            Err(KrillaError::InvalidScriptArgument(_))
        ));
    }
    assert!(Js::validate_range(0., 0.).is_ok());
    assert!(Js::calculate(Calculation::Average, &[]).is_err());
    assert!(Js::calculate(Calculation::Sum, &["a", ""]).is_err());
    assert!(Js::format_currency(2, Separators::Dot, Currency::Prefix("%s")).is_err());
}

#[test]
fn checks_operands_against_final_tree() {
    for name in ["value", "row.missing", "row.value", "row"] {
        let mut doc = Document::new_with(settings_1());
        doc.start_page().finish();
        let mut fields = FieldTree::new();
        let calc = Js::calculate(Calculation::Sum, &[name]).unwrap();
        fields.push(FormField::text("result".into()).with_action_calculate(Some(calc)));
        let mut row = FieldGroup::new("row".into());
        row.push(FormField::text("value".into()));
        fields.push(row);
        doc.set_field_tree(fields);
        doc.set_calculation_order(vec!["result".into()]);
        if name == "row.value" || name == "row" {
            doc.finish().unwrap();
        } else {
            assert_eq!(
                doc.finish().err(),
                Some(KrillaError::UnknownActionField(name.into()))
            );
        }
    }
}

#[test]
fn numeric_actions() {
    use Calculation::*;
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font.clone(), FontSize::Auto)
        .unwrap()
        .with_color(rgb::Color::new(21, 60, 83));
    let frame = WidgetStyle::new()
        .with_border(WidgetBorder::solid(0.7, rgb::Color::new(79, 120, 139)))
        .with_background(rgb::Color::new(238, 246, 250));
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page_with(PageSettings::from_wh(380., 360.).unwrap());
    let mut surface = page.surface();
    let mut label = |y, size, text| {
        surface.draw_text(
            Point::from_xy(24., y),
            font.clone(),
            size,
            text,
            false,
            TextDirection::Auto,
        )
    };
    label(32., 17., "Five calculations");
    label(
        53.,
        10.,
        "Edit either input from 1 to 100. Use a decimal point and press Tab.",
    );
    for (i, title) in [
        "First input",
        "Second input",
        "Sum in euros",
        "Product",
        "Average",
        "Minimum",
        "Maximum",
    ]
    .iter()
    .enumerate()
    {
        label(91. + 38. * i as f32, 12., title);
    }
    label(
        341.,
        10.,
        "The sum uses a decimal comma. Updates require JavaScript.",
    );
    surface.finish();
    let mut fields = FieldTree::new();
    let mut order = vec![];
    for (i, (name, value, operation)) in [
        ("left", "2", None),
        ("right", "4", None),
        ("sum", "6", Some(Sum)),
        ("product", "8", Some(Product)),
        ("mean", "3", Some(Average)),
        ("minimum", "2", Some(Minimum)),
        ("maximum", "4", Some(Maximum)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut field = FormField::text(name.into())
            .with_text_style(&style)
            .with_value(Some(value.into()))
            .with_alt_name(Some(name.into()));
        if let Some(op) = operation {
            order.push(name.into());
            field.set_read_only(true);
            field.set_action_calculate(Some(Js::calculate(op, &["left", "right"]).unwrap()));
        } else {
            field.set_action_keystroke(Some(Js::keystroke_number(2, Separators::Dot).unwrap()));
            field.set_action_validate(Some(Js::validate_range(1., 100.).unwrap()));
        }
        if name == "sum" {
            field.set_action_format(Some(
                Js::format_currency(2, Separators::DotComma, Currency::Suffix(" €")).unwrap(),
            ));
            field.set_display_value(Some("6,00 €".into()));
        }
        let widget = field
            .new_widget_styled(Rect::from_xywh(210., 74. + i as f32 * 38., 140., 26.).unwrap())
            .with_style(frame);
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    doc.set_calculation_order(order);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    for code in ["SUM", "PRD", "AVG", "MIN", "MAX"] {
        assert!(text.contains(&format!(
            r#"AFSimple_Calculate("{code}", ["left", "right"]);"#
        )));
    }
    assert_eq!(
        text.matches("AFRange_Validate(true, 1, true, 100);")
            .count(),
        2
    );
    assert_eq!(text.matches("AFNumber_Keystroke(").count(), 2);
    assert!(text.contains("AFNumber_Format("));
    assert!(text.contains("/V (6)"));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("numeric_actions", &pdf);
    }
}

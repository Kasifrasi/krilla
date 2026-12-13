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

fn input_formats(
    settings: krilla::SerializeSettings,
    layout: krilla::form::WidgetLayout,
) -> Document {
    use krilla::form::format::{DateFormat, TimeFormat};

    let mut doc = Document::new_with(settings);
    doc.set_metadata(crate::metadata_2());
    doc.set_widget_layout(layout);
    doc.set_strict_form_appearances(true);
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font.clone(), FontSize::Auto)
        .unwrap()
        .with_color(rgb::Color::new(21, 60, 83));
    let frame = WidgetStyle::new()
        .with_border(WidgetBorder::solid(0.7, rgb::Color::new(79, 120, 139)))
        .with_background(rgb::Color::new(238, 246, 250));
    let mut page = doc.start_page_with(PageSettings::from_wh(420., 260.).unwrap());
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
    label(35., 19., "Input and display");
    label(
        56.,
        10.,
        "Edit a field and press Tab. Formatting requires a scripting reader.",
    );
    label(98., 12., "Share (enter 0.125 for 12.5%)");
    label(140., 12., "Date (YYYY-MM-DD)");
    label(182., 12., "Time (24-hour clock)");
    label(
        231.,
        10.,
        "Try a leap day such as 2028-02-29 and a time such as 23:59.",
    );
    surface.finish();

    let mut tree = FieldTree::new();
    for (i, (name, value, display, input, format)) in [
        (
            "amount",
            "0.25",
            "25.00%",
            Js::keystroke_percent(2, Separators::Dot),
            Js::format_percent(2, Separators::Dot),
        ),
        (
            "day",
            "2026-12-13",
            "2026-12-13",
            Js::keystroke_date(DateFormat::Iso),
            Js::format_date(DateFormat::Iso),
        ),
        (
            "clock",
            "09:05",
            "09:05",
            Js::keystroke_time(TimeFormat::Hour24),
            Js::format_time(TimeFormat::Hour24),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut field = FormField::text(name.into())
            .with_text_style(&style)
            .with_alt_name(Some(name.into()))
            .with_value(Some(value.into()))
            .with_default_value(Some(value.into()))
            .with_action_keystroke(Some(input.unwrap()))
            .with_action_format(Some(format.unwrap()));
        field.set_display_value(Some(display.into()));
        let widget = field
            .new_widget_styled(Rect::from_xywh(229., 79. + 42. * i as f32, 164., 28.).unwrap())
            .with_style(frame);
        page.add_widget_annotation(&mut field, widget.into());
        tree.push(field);
    }
    page.finish();
    doc.set_field_tree(tree);
    doc
}

#[test]
fn paired_input_formats() {
    use krilla::form::WidgetLayout::*;
    for (name, settings, layout) in [
        ("input_formats", settings_1(), MergeSingle),
        ("input_formats_separate", settings_1(), Separate),
        ("input_formats_A4", crate::settings_26(), MergeSingle),
    ] {
        let pdf = input_formats(settings, layout).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        for (key, value, helper) in [
            ("amount", "0.25", "AFPercent"),
            ("day", "2026-12-13", "AFDate"),
            ("clock", "09:05", "AFTime"),
        ] {
            let field = text
                .split_once(&format!("/T ({key})"))
                .unwrap()
                .1
                .split_once("endobj")
                .unwrap()
                .0;
            assert_eq!(field.matches("/AA ").count(), 1);
            assert!(field.contains(&format!("/V ({value})")));
            assert!(field.contains(&format!("/DV ({value})")));
            for (trigger, action) in [("K", "Keystroke"), ("F", "Format")] {
                let body = field
                    .split_once(&format!("/{trigger} <<"))
                    .unwrap()
                    .1
                    .split_once(">>")
                    .unwrap()
                    .0;
                assert!(body.contains(&format!("{helper}_{action}")));
            }
        }
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
    let errors = crate::validation_errors(input_formats(crate::settings_7(), Separate).finish());
    assert!(errors.iter().any(|e| matches!(
        e,
        krilla::configure::ValidationError::ContainsAdditionalActions(_)
    )));
}

// Keep validation separate from the reader's lenient keystroke functions.
// The PDF.js check feeds commits directly to these fields without a picker.
#[test]
fn calendar_and_clock_validation() {
    use krilla::form::format::{DateFormat::*, TimeFormat::*};
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page_with(PageSettings::from_wh(380., 340.).unwrap());
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font.clone(), FontSize::Auto).unwrap();
    let mut fields = FieldTree::new();
    let inputs = [
        ("iso", "YYYY-MM-DD", "2024-02-29", Js::validate_date(Iso)),
        (
            "dmy",
            "DD.MM.YYYY",
            "29.02.2024",
            Js::validate_date(DayMonthYear),
        ),
        (
            "mdy",
            "MM/DD/YYYY",
            "02/29/2024",
            Js::validate_date(MonthDayYear),
        ),
        ("hm", "HH:MM", "00:00", Js::validate_time(Hour24)),
        (
            "hms",
            "HH:MM:SS",
            "23:59:59",
            Js::validate_time(Hour24Seconds),
        ),
        ("ampm", "h:MM am/pm", "12:00 pm", Js::validate_time(Hour12)),
        (
            "ampms",
            "h:MM:SS am/pm",
            "1:02:03 am",
            Js::validate_time(Hour12Seconds),
        ),
    ];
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
    label(32., 18., "Calendar and clock checks");
    label(
        53.,
        10.,
        "Edit a value and press Tab. Validation requires JavaScript.",
    );
    for (i, (_, title, _, _)) in inputs.iter().enumerate() {
        label(88. + i as f32 * 37., 11., title);
    }
    surface.finish();
    for (i, (name, title, initial, action)) in inputs.into_iter().enumerate() {
        let mut field = FormField::text(name.into())
            .with_text_style(&style)
            .with_alt_name(Some(title.into()))
            .with_value(Some(initial.into()))
            .with_action_validate(Some(action.unwrap()));
        let widget = field
            .new_widget_styled(Rect::from_xywh(175., 70. + 37. * i as f32, 180., 26.).unwrap())
            .with_style(
                WidgetStyle::new()
                    .with_border(WidgetBorder::solid(0.7, rgb::Color::new(79, 120, 139))),
            );
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/V <<").count(), 7);
    assert_eq!(text.matches("/S /JavaScript").count(), 7);
    assert!(!text.contains("/K <<"));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("calendar_validation", &pdf);
    }
}

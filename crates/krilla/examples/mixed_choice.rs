//! Calculate a text field from a combo box that itself depends on a text field.
//! Run with `cargo run -p krilla --example mixed_choice`.

use std::path::PathBuf;

use krilla::action::JavaScriptAction;
use krilla::annotation::{WidgetBorder, WidgetStyle};
use krilla::color::rgb;
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::kind::ChoiceOption;
use krilla::form::{FieldTree, FormField};
use krilla::geom::{Point, Rect};
use krilla::page::PageSettings;
use krilla::text::{Font, TextDirection};
use krilla::Document;

fn main() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/NotoSans-Regular.ttf");
    let font = Font::new(std::fs::read(path).unwrap().into(), 0).unwrap();
    let style = TextFieldStyle::new(font.clone(), FontSize::Auto)
        .unwrap()
        .with_color(rgb::Color::new(21, 60, 83));

    // Supply initial values for all fields even if a reader disables scripting.
    let mut qty = FormField::text("qty".into())
        .with_alt_name(Some("Quantity".into()))
        .with_text_style(&style)
        .with_value(Some("1".into()));
    let mut amount = FormField::text("amount".into())
        .with_alt_name(Some("Amount before fee".into()))
        .with_text_style(&style)
        .with_read_only(true)
        .with_value(Some("10".into()))
        .with_action_calculate(Some(
            JavaScriptAction::new("event.value = Number(this.getField('qty').value) * 10;")
                .unwrap(),
        ));
    let mut rate = FormField::combobox("rate".into())
        .with_alt_name(Some("Fee tier".into()))
        .with_text_style(&style)
        .with_options(vec![
            ChoiceOption::new("LOW".into(), None),
            ChoiceOption::new("HIGH".into(), None),
        ])
        .with_edit(true)
        .with_value(Some(0))
        .with_action_calculate(Some(
            JavaScriptAction::new(
                "event.value = Number(this.getField('amount').value) >= 20 ? 'HIGH' : 'LOW';",
            )
            .unwrap(),
        ));
    let mut total = FormField::text("total".into())
        .with_alt_name(Some("Total including fee".into()))
        .with_text_style(&style)
        .with_read_only(true)
        .with_value(Some("11".into()))
        .with_action_calculate(Some(JavaScriptAction::new(
            "event.value = Number(this.getField('amount').value) + (this.getField('rate').value === 'HIGH' ? 5 : 1);",
        ).unwrap()));

    let mut document = Document::new();
    let mut page = document.start_page_with(PageSettings::from_wh(380.0, 266.0).unwrap());
    let mut surface = page.surface();
    for (y, size, label) in [
        (32.0, 17.0, "Mixed field calculations"),
        (
            53.0,
            10.0,
            "Change quantity to 3 and press Tab. Expect 30, HIGH and 35.",
        ),
        (91.0, 12.0, "Quantity"),
        (129.0, 12.0, "Amount at 10 per unit"),
        (167.0, 12.0, "Fee tier (HIGH from 20)"),
        (205.0, 12.0, "Total including fee"),
        (
            241.0,
            10.0,
            "LOW adds 1. HIGH adds 5. Automatic updates require JavaScript.",
        ),
    ] {
        surface.draw_text(
            Point::from_xy(24.0, y),
            font.clone(),
            size,
            label,
            false,
            TextDirection::Auto,
        );
    }
    surface.finish();

    let frame = WidgetStyle::new()
        .with_border(WidgetBorder::solid(0.7, rgb::Color::new(79, 120, 139)))
        .with_background(rgb::Color::new(238, 246, 250));
    let rect = |y| Rect::from_xywh(210.0, y, 140.0, 26.0).unwrap();
    let widget = qty.new_widget_styled(rect(74.0)).with_style(frame);
    page.add_widget_annotation(&mut qty, widget.into());
    let widget = amount.new_widget_styled(rect(112.0)).with_style(frame);
    page.add_widget_annotation(&mut amount, widget.into());
    let widget = rate.new_widget_styled(rect(150.0)).with_style(frame);
    page.add_widget_annotation(&mut rate, widget.into());
    let widget = total.new_widget_styled(rect(188.0)).with_style(frame);
    page.add_widget_annotation(&mut total, widget.into());
    page.finish();

    // Deliberately reverse the field tree to exercise the explicit /CO order.
    document.set_field_tree(FieldTree {
        fields: vec![total.into(), rate.into(), amount.into(), qty.into()],
    });
    document.set_calculation_order(vec!["amount".into(), "rate".into(), "total".into()]);
    let pdf = document.finish().unwrap();
    std::fs::write("mixed_choice.pdf", pdf).unwrap();
}

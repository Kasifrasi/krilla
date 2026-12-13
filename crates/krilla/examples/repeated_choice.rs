//! Two pages, thirteen calculations and one editable choice with thirteen widgets.
//! Run with `cargo run -p krilla --example repeated_choice`.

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
    let style = TextFieldStyle::new(font.clone(), FontSize::Auto).unwrap();
    let frame = WidgetStyle::new()
        .with_border(WidgetBorder::solid(0.7, rgb::Color::new(79, 120, 139)))
        .with_background(rgb::Color::new(238, 246, 250));
    let mut currency = FormField::combobox("currency".into())
        .with_text_style(&style)
        .with_alt_name(Some("Shared currency".into()))
        .with_options(vec![
            ChoiceOption::new("EUR".into(), None),
            ChoiceOption::new("MZN".into(), None),
        ])
        .with_edit(true)
        .with_default_value(Some(0))
        .with_value(Some(0));

    let mut doc = Document::new();
    let mut rows = FieldTree::new();
    let mut order = vec![];
    let mut total = FormField::text("sum".into())
        .with_alt_name(Some("Total".into()))
        .with_text_style(&style)
        .with_read_only(true)
        .with_value(Some("780".into()));
    let rect = |x, y| Rect::from_xywh(x, y, 92., 24.).unwrap();
    for part in 0..2 {
        let mut page = doc.start_page_with(PageSettings::from_wh(446., 386.).unwrap());
        let mut surface = page.surface();
        let mut label = |x, y, size, text: &str| {
            surface.draw_text(
                Point::from_xy(x, y),
                font.clone(),
                size,
                text,
                false,
                TextDirection::Auto,
            )
        };
        label(22., 30., 17., "Shared currency across two pages");
        label(
            22.,
            50.,
            10.,
            "Edit a quantity and leave the field to recalculate. Requires JavaScript.",
        );
        for (x, title) in [
            (22., "Unit price"),
            (110., "Quantity"),
            (220., "Amount"),
            (330., "Currency"),
        ] {
            label(x, 78., 11., title);
        }
        let y = |j| 90. + 38. * j as f32;
        for j in 0..6 {
            label(
                22.,
                y(j) + 17.,
                12.,
                &format!("{}", (part * 6 + j + 1) * 10),
            );
        }
        if part == 1 {
            label(110., y(6) + 17., 13., "Total");
        }
        label(
            22.,
            365.,
            10.,
            "Changing the currency updates the label only. No conversion is performed.",
        );
        surface.finish();

        for j in 0..6 {
            let i = part * 6 + j + 1;
            let unit_price = i * 10;
            let mut quantity = FormField::text(format!("q{i}"))
                .with_alt_name(Some(format!("Quantity {i}")))
                .with_text_style(&style)
                .with_value(Some("1".into()));
            let widget = quantity
                .new_widget_styled(rect(110., y(j)))
                .with_style(frame);
            page.add_widget_annotation(&mut quantity, widget.into());
            rows.push(quantity);

            let mut amount = FormField::text(format!("line{i}"))
                .with_alt_name(Some(format!("Amount {i}")))
                .with_text_style(&style)
                .with_read_only(true)
                .with_value(Some(unit_price.to_string()))
                .with_action_calculate(Some(
                    JavaScriptAction::new(format!(
                        "event.value = Number(this.getField('q{i}').value) * {unit_price};"
                    ))
                    .unwrap(),
                ));
            let widget = amount.new_widget_styled(rect(220., y(j))).with_style(frame);
            page.add_widget_annotation(&mut amount, widget.into());
            rows.push(amount);
            order.push(format!("line{i}"));
        }
        if part == 1 {
            let widget = total.new_widget_styled(rect(220., y(6))).with_style(frame);
            page.add_widget_annotation(&mut total, widget.into());
        }
        for j in 0..(6 + part) {
            let widget = currency
                .new_widget_styled(rect(330., y(j)))
                .with_style(frame);
            page.add_widget_annotation(&mut currency, widget.into());
        }
    }
    let expression = order
        .iter()
        .map(|name| format!("Number(this.getField('{name}').value)"))
        .collect::<Vec<_>>()
        .join(" + ");
    total.set_action_calculate(Some(
        JavaScriptAction::new(format!("event.value = {expression};")).unwrap(),
    ));
    // A reader must follow /CO, even when the total is the first field.
    let mut tree = FieldTree::new();
    tree.push(total);
    tree.fields.append(&mut rows.fields);
    tree.push(currency);
    order.push("sum".into());
    doc.set_field_tree(tree);
    doc.set_calculation_order(order);
    std::fs::write("repeated_choice.pdf", doc.finish().unwrap()).unwrap();
}

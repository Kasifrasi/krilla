use super::*;
use krilla::error::{KrillaError::InvalidTextAppearance, KrillaResult};
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::Node;

const MISSING: &str = "\u{10ffff}";

fn export(field: Node, strict: bool) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new();
    doc.start_page().finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field],
    });
    doc.set_strict_form_appearances(strict);
    doc.finish()
}

#[test]
fn check_editing_font_for_values_defaults_and_visible_labels() {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Auto).unwrap();
    let text = || FormField::text("answer".into()).with_text_style(&style);
    let list = || FormField::listbox("list".into()).with_text_style(&style);
    let combo = || {
        FormField::combobox("choice".into())
            .with_text_style(&style)
            .with_edit(true)
    };
    let bad_options = || vec![ChoiceOption::new("x".into(), Some(MISSING.into()))];
    for field in [
        text().with_value(Some(MISSING.into())).into(),
        text().with_default_value(Some(MISSING.into())).into(),
        list().with_options(bad_options()).into(),
        combo().with_options(bad_options()).into(),
        combo().with_custom_value(Some(MISSING.into())).into(),
        combo()
            .with_custom_default_value(Some(MISSING.into()))
            .into(),
    ] {
        assert_eq!(
            export(field, true).err(),
            Some(InvalidTextAppearance(
                "editing font lacks a required character"
            ))
        );
    }
    export(text().with_value(Some(MISSING.into())).into(), false).unwrap();
    export(
        text()
            .with_multiline(true)
            .with_value(Some("Abc\r\nÜ\u{200d}\u{fe0f}".into()))
            .into(),
        true,
    )
    .unwrap();
    // An opaque export value is never drawn in place of its label.
    let options = || vec![ChoiceOption::new(MISSING.into(), Some("Valid".into()))];
    export(
        combo().with_options(options()).with_value(Some(0)).into(),
        true,
    )
    .unwrap();
    export(
        list().with_options(options()).with_value(vec![0]).into(),
        true,
    )
    .unwrap();
}

#[test]
fn check_formatted_appearance_independently_of_editing_value() {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Auto).unwrap();
    for display in ["1.00", MISSING] {
        let mut doc = Document::new();
        let mut field = FormField::text("amount".into())
            .with_value(Some("1".into()))
            .with_text_style(&style);
        let mut page = doc.start_page();
        let widget = field.new_widget_styled(wh_to_rect(100., 24.));
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        field.set_display_value(Some(display.into()));
        doc.set_field_tree(FieldTree {
            fields: vec![field.into()],
        });
        doc.set_strict_form_appearances(true);
        assert_eq!(
            doc.finish().err(),
            (display == MISSING).then_some(InvalidTextAppearance(
                "drawing font produced a missing glyph"
            ))
        );
    }
}

#[test]
fn check_replaceable_text_only_on_variable_fields() {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    for case in [
        "plain",
        "marked",
        "static",
        "background",
        "button",
        "default",
    ] {
        let mut doc = Document::new();
        let mut page = doc.start_page();
        let rect = wh_to_rect(100., 24.);
        let mut surface = page.surface();
        let mut builder = surface.stream_builder();
        let mut ap = builder.surface_with_bbox(rect);
        if case == "marked" {
            ap.start_variable_text();
        }
        if case != "background" {
            ap.draw_text(
                Point::from_xy(2., 16.),
                font.clone(),
                12.,
                "/Tx BMC",
                false,
                TextDirection::Auto,
            );
        }
        if case == "static" {
            ap.start_variable_text();
        }
        if matches!(case, "marked" | "static") {
            ap.end_variable_text();
        }
        ap.finish();
        let stream = builder.finish();
        surface.finish();
        let mut tree = FieldTree::new();
        if case == "button" {
            let mut field = FormField::push_button("button".into());
            let widget = field.new_widget(rect, stream);
            page.add_widget_annotation(&mut field, widget.into());
            tree.push(field);
        } else {
            let mut field = FormField::text("answer".into());
            let widget = field.new_widget(rect, stream);
            page.add_widget_annotation(&mut field, widget.into());
            tree.push(field);
        }
        page.finish();
        doc.set_field_tree(tree);
        if case != "default" {
            doc.set_strict_form_appearances(true);
        }
        assert_eq!(
            doc.finish().err(),
            (case == "plain").then_some(InvalidTextAppearance(
                "text in a variable field appearance needs a /Tx section"
            )),
            "{case}"
        );
    }
}

#[test]
fn editing_font_does_not_need_standalone_mongolian_variation_selectors() {
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let style = TextFieldStyle::new(font, FontSize::Auto).unwrap();
    let field = FormField::text("answer".into())
        .with_text_style(&style)
        .with_default_value(Some("A\u{180b}\u{180c}\u{180d}\u{180e}\u{180f}".into()));
    export(field.into(), true).unwrap();
}

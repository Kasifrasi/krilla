use super::*;
use crate::{settings_1, NOTO_SANS};
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::variable_text::TextAlignment;

fn style(size: FontSize) -> TextFieldStyle {
    TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), size).unwrap()
}

#[test]
fn autosize_leaves_room_for_descenders() {
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("sample".into())
        .with_text_style(&style(FontSize::Auto))
        .with_value(Some("Ag".into()));
    let widget = field.new_widget_styled(wh_to_rect(124., 22.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let matrix = text.lines().find(|line| line.ends_with(" Tm")).unwrap();
    let baseline: f32 = matrix.split_whitespace().nth(5).unwrap().parse().unwrap();
    // Noto Sans cap height 714, descent -293. Fit both between the 2 pt insets.
    let expected = 2. + 18. * 714. / (714. + 293.);
    assert!((baseline - expected).abs() < 0.001, "{matrix}");
}

#[test]
fn autosize_for_editing_and_drawing() {
    let auto = style(FontSize::Auto).with_color(rgb::Color::black());
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut tree = FieldTree::new();
    let mut code = FormField::text("code".into());
    for (x, w) in [(10., 124.), (160., 46.)] {
        let widget = code.new_widget_styled(Rect::from_xywh(x, 10., w, 22.).unwrap());
        page.add_widget_annotation(&mut code, widget.into());
    }
    code.set_value(Some("TEST-101".into()));
    code.set_text_style(&auto);
    tree.push(code);
    let mut notes = FormField::text("notes".into())
        .with_multiline(true)
        .with_text_style(&auto)
        .with_value(Some("Alpha\nBeta".into()));
    let widget = notes.new_widget_styled(Rect::from_xywh(10., 50., 323., 40.).unwrap());
    page.add_widget_annotation(&mut notes, widget.into());
    tree.push(notes);
    let mut fixed = FormField::text("cost".into())
        .with_text_style(&style(FontSize::Fixed(9.5)).with_alignment(TextAlignment::Right))
        .with_value(Some("125.31".into()));
    let widget = fixed.new_widget_styled(Rect::from_xywh(10., 110., 124., 22.).unwrap());
    page.add_widget_annotation(&mut fixed, widget.into());
    tree.push(fixed);
    page.finish();
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/DA (/ff0 0 Tf").count(), 2);
    assert!(text.contains("/Q 2"));
    let sizes: Vec<f32> = text
        .lines()
        .filter(|l| l.ends_with(" Tf"))
        .map(|l| l.split_whitespace().nth(1).unwrap().parse().unwrap())
        .collect();
    // Independently measured with PDFBox 3.0.8, Noto Sans and 2 pt insets.
    assert!(
        sizes.iter().any(|s| (s - 17.8749).abs() < 0.001),
        "{sizes:?}"
    );
    assert!(sizes.contains(&10.0) && sizes.contains(&9.5), "{sizes:?}");
    assert!(
        sizes.iter().any(|s| (*s - 9.9644).abs() < 0.001),
        "{sizes:?}"
    );
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("styled_auto", &pdf);
    }
}

#[test]
fn invalid_styled_fields() {
    for size in [0.0, -1., f32::INFINITY, f32::NAN] {
        assert!(TextFieldStyle::new(text_style().font, FontSize::Fixed(size)).is_err());
    }
    let mut doc = Document::new();
    let mut page = doc.start_page();
    let mut tree = FieldTree::new();
    let mut field = FormField::text("missing".into());
    let widget = field.new_widget_styled(wh_to_rect(100., 24.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    tree.push(field);
    doc.set_field_tree(tree);
    assert!(matches!(
        doc.finish(),
        Err(krilla::error::KrillaError::InvalidTextAppearance(_))
    ));
}

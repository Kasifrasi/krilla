use super::single_line::{draw_forms_auto_text, text_style};
use super::single_line_fonts::resolve;
use super::{Document, FieldTree, FormField, Rect};

#[test]
fn single_line_widgets_keep_independent_appearances() {
    for value in ["", "Anna"] {
        let mut doc = Document::new_with(crate::settings_1());
        let mut fields = FieldTree::new();
        let mut page = doc.start_page();
        for (index, name) in ["first", "last"].into_iter().enumerate() {
            let mut field = FormField::text(name.into()).with_value(Some(value.into()));
            let rect = Rect::from_xywh(10., 10. + 30. * index as f32, 100., 20.).unwrap();
            let widget = field.new_widget_auto(rect, text_style());
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
        }
        page.finish();
        doc.set_field_tree(fields);

        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let appearances: Vec<_> = text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("/N ") && line.ends_with(" 0 R"))
            .collect();
        assert_eq!(appearances.len(), 2);
        assert_ne!(appearances[0], appearances[1]);
    }
}

#[test]
fn single_line_widgets_link_back_to_their_own_pages() {
    let mut doc = Document::new_with(crate::settings_1());
    draw_forms_auto_text(&mut doc);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let pages: Vec<_> = text
        .split("\nendobj")
        .filter(|object| object.contains("/Type /Page\n"))
        .collect();
    assert_eq!(pages.len(), 2);
    for page in pages {
        let widget = resolve(&text, page, "/Annots [");
        assert!(widget.contains("/Subtype /Widget"));
        assert_eq!(
            resolve(&text, widget, "/P "),
            page.split_once(" 0 obj\n").unwrap().1
        );
        assert!(resolve(&text, widget, "/Parent ").contains("/T (total)"));
    }
}

#[test]
fn moving_a_field_to_another_document_rejects_stale_page_indices() {
    let mut field = FormField::text("answer".into());
    let mut first = Document::new();
    let mut page = first.start_page();
    let rect = Rect::from_xywh(10., 10., 100., 20.).unwrap();
    let widget = field.new_widget_auto(rect, text_style());
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut second = Document::new();
    second.start_page().finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    second.set_field_tree(tree);
    for doc in [first, second] {
        assert!(matches!(
            doc.finish(),
            Err(krilla::error::KrillaError::InvalidTextAppearance(_))
        ));
    }
}

//! This path must also work without the simple-text feature.

use krilla::configure::{ConfigurationBuilder, PdfVersion};
use krilla::form::variable_text::{FormFont, VariableAppearance};
use krilla::form::{FieldTree, FormField};
use krilla::geom::Rect;
use krilla::text::Font;
use krilla::{Document, SerializeSettings};

#[test]
fn manual_empty_widget_with_an_embedded_pdf20_editing_font() {
    let font = Font::new(
        include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf")
            .to_vec()
            .into(),
        0,
    )
    .unwrap();
    let mut doc = Document::new_with(SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_version(PdfVersion::Pdf20)
            .finish()
            .unwrap(),
        pretty: true,
        compress_content_streams: false,
        ..Default::default()
    });
    let mut field = FormField::text("answer".into()).with_appearance(VariableAppearance {
        font: FormFont::Embedded(font),
        font_size: 12.,
        ..Default::default()
    });
    let mut page = doc.start_page();
    let rect = Rect::from_xywh(0., 0., 120., 20.).unwrap();
    let mut surface = page.surface();
    let mut builder = surface.stream_builder();
    let mut appearance = builder.surface_with_bbox(rect);
    appearance.start_variable_text();
    appearance.end_variable_text();
    appearance.finish();
    let widget = field.new_widget(rect, builder.finish());
    surface.finish();
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let bytes = doc.finish().unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(pdf.starts_with("%PDF-2.0"));
    assert!(pdf.contains("/DA (/ff0 12 Tf)"));
    assert!(pdf.contains("/Tx BMC\nEMC"));
    assert_eq!(pdf.matches("/FontFile2 ").count(), 1);
    assert!(!pdf.contains("/Helvetica"));
}

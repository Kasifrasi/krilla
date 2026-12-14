//! Draw a product code twice and let the reader edit it in either widget.
//! A separate order number starts with the same value.

use krilla::color::rgb;
use krilla::form::appearance::{FontSize, TextWidgetStyle};
use krilla::form::{FieldTree, FormField};
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::tagging::{Artifact, ArtifactType, ContentTag, SpanTag, Tag, TagGroup, TagTree};
use krilla::text::{Font, TextDirection};
use krilla::Document;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font = Font::new(
        include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf")
            .to_vec()
            .into(),
        0,
    )
    .unwrap();
    let mut doc = Document::new();
    doc.set_metadata(
        Metadata::new()
            .language("en".into())
            .title("Shipping labels".into()),
    );
    let mut page = doc.start_page_with(PageSettings::from_wh(420., 308.).unwrap());
    let mut tags = TagTree::new();

    // The full editing font is shared. Each appearance fits the final value
    // independently and can use a smaller subset for drawing.
    let mut style = TextWidgetStyle::new(font.clone(), FontSize::Auto);
    style.inset = 4.;
    let mut code = FormField::text("code".into())
        .with_alt_name(Some("Product code".into()))
        .with_appearance(style.editing_appearance()?);
    let mut order = FormField::text("order".into())
        .with_alt_name(Some("Order number".into()))
        .with_appearance(style.editing_appearance()?)
        .with_value(Some("TEST-101".into()));

    let mut note_style = TextWidgetStyle::new(font.clone(), 13.);
    note_style.inset = 4.;
    note_style.fill.paint = rgb::Color::new(0, 100, 91).into();
    let mut note = FormField::text("note".into())
        .with_alt_name(Some("Delivery note".into()))
        .with_appearance(note_style.editing_appearance()?);

    let mut surface = page.surface();
    let [first, second, third, fourth] = [
        ("Product code", 42., 220.),
        ("Product code on label (same field)", 110., 78.),
        ("Order number (independent field)", 178., 220.),
        ("Delivery note", 246., 364.),
    ]
    .map(|(label, y, width)| {
        let rect = Rect::from_xywh(28., y, width, 30.).unwrap();
        let mut paragraph = TagGroup::new(Tag::P);
        paragraph.push(surface.start_tagged(ContentTag::Span(SpanTag::empty())));
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(30, 55, 80).into(),
            ..Fill::default()
        }));
        surface.draw_text(
            Point::from_xy(28., y - 9.),
            font.clone(),
            11.,
            label,
            false,
            TextDirection::Auto,
        );
        surface.end_tagged();

        // A visible background also helps readers that do not highlight fields.
        surface.start_tagged(ContentTag::Artifact(Artifact::new(
            ArtifactType::Background,
            Some(rect),
        )));
        let mut path = PathBuilder::new();
        path.push_rect(rect);
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(230, 241, 245).into(),
            ..Fill::default()
        }));
        surface.draw_path(&path.finish().unwrap());
        surface.end_tagged();
        (paragraph, rect)
    });
    surface.finish();

    let mut add =
        |field: &mut FormField<_>, style: &TextWidgetStyle, (label, rect): (TagGroup, Rect)| {
            tags.push(label);

            let widget = field.new_widget_auto(rect, style.clone());
            let mut group = TagGroup::new(Tag::Form);
            group.push(page.add_widget_annotation(field, widget.into()));
            tags.push(group);
        };
    add(&mut code, &style, first);
    add(&mut code, &style, second);
    add(&mut order, &style, third);
    add(&mut note, &note_style, fourth);
    page.finish();

    // Changes made after placing both widgets are reflected at export.
    code.set_value(Some("TEST-101".into()));
    let mut fields = FieldTree::new();
    fields.push(code);
    fields.push(order);
    fields.push(note);
    doc.set_field_tree(fields);
    doc.set_tag_tree(tags);
    std::fs::write("single_line.pdf", doc.finish()?)?;
    Ok(())
}

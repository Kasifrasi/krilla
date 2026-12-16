//! This path must also work without the simple-text feature.

use krilla::configure::{ConfigurationBuilder, PdfVersion};
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::variable_text::{FormFont, VariableAppearance};
use krilla::form::{FieldTree, FormField};
use krilla::geom::Rect;
use krilla::text::Font;
use krilla::{Document, SerializeSettings};
use skrifa::{FontRef, MetadataProvider, Tag};

fn manual_widget(data: &[u8], version: PdfVersion) -> KrillaResult<Vec<u8>> {
    let font = Font::new(data.to_vec().into(), 0).unwrap();
    let mut doc = Document::new_with(SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_version(version)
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
    doc.finish()
}

#[test]
fn manual_empty_widget_with_an_embedded_pdf20_editing_font() {
    let bytes = manual_widget(
        include_bytes!("../../../assets/fonts/NotoSans-Regular.ttf"),
        PdfVersion::Pdf20,
    )
    .unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(pdf.starts_with("%PDF-2.0"));
    assert!(pdf.contains("/DA (/ff0 12 Tf)"));
    assert!(pdf.contains("/Tx BMC\nEMC"));
    assert_eq!(pdf.matches("/FontFile2 ").count(), 1);
    assert!(!pdf.contains("/Helvetica"));
}

#[test]
fn cff_editing_preserves_the_complete_opentype_file() {
    use std::io::Read;

    let original = include_bytes!("../../../assets/fonts/LibertinusSerif-Regular.otf");
    let bytes = manual_widget(original, PdfVersion::Pdf20).unwrap();
    let marker = b"/Subtype /OpenType";
    let offset = bytes
        .windows(marker.len())
        .position(|w| w == marker)
        .unwrap();
    let stream = &bytes[offset..];
    let start = stream.windows(7).position(|w| w == b"stream\n").unwrap() + 7;
    let mut decoded = Vec::new();
    flate2::read::ZlibDecoder::new(&stream[start..])
        .read_to_end(&mut decoded)
        .unwrap();
    assert!(decoded == original.as_slice());
}

#[test]
fn opentype_cff_editing_requires_pdf_16_and_preserves_unused_glyphs() {
    let original = include_bytes!("../../../assets/fonts/LibertinusSerif-Regular.otf");
    let gid = FontRef::from_index(original, 0)
        .unwrap()
        .charmap()
        .map('Ω')
        .unwrap()
        .to_u32();
    for version in [
        PdfVersion::Pdf15,
        PdfVersion::Pdf16,
        PdfVersion::Pdf17,
        PdfVersion::Pdf20,
    ] {
        let check = Font::new(original.to_vec().into(), 0)
            .unwrap()
            .check_editable_embedding(version);
        let result = manual_widget(original, version);
        if version == PdfVersion::Pdf15 {
            assert!(matches!(result, Err(KrillaError::Font(_, _))));
            assert_eq!(check.unwrap_err(), result.unwrap_err());
            continue;
        }
        check.unwrap();
        let bytes = result.unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(pdf.contains("/Encoding /Identity-H"));
        assert!(pdf.contains("/Subtype /CIDFontType0"));
        assert!(!pdf.contains("/CIDToGIDMap"));
        assert!(pdf.contains("/Subtype /OpenType"));
        assert_eq!(pdf.matches("/FontFile3 ").count(), 1);
        assert!(pdf.contains(&format!("<{gid:04X}> <03A9>")));
    }
}

#[test]
fn cid_keyed_cff_uses_the_original_charset() {
    use skrifa::raw::{ps::cff::dict, TableProvider};
    let mut data = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/NotoSansCJKsc-Regular.otf"
    ))
    .unwrap();
    let source = FontRef::from_index(&data, 0).unwrap();
    let cff = source.cff().unwrap();
    let top = cff.top_dicts().get(0).unwrap();
    let offset = dict::entries(top, None)
        .find_map(|entry| match entry.unwrap() {
            dict::Entry::Charset(offset) => Some(offset),
            _ => None,
        })
        .unwrap();
    let record = source
        .table_directory()
        .table_records()
        .iter()
        .find(|r| r.tag() == Tag::new(b"CFF "))
        .unwrap();
    let start = record.offset() as usize + offset;
    // Shift the single format-2 range by one, leaving CID 1 unused.
    assert_eq!(&data[start..start + 5], &[2, 0, 1, 0xff, 0xfd]);
    data[start + 2] = 2;
    let bytes = manual_widget(&data, PdfVersion::Pdf20).unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(pdf.contains("<0002> <0020>"));
    assert!(pdf.contains("/W [0 [1000 0 224"));
}

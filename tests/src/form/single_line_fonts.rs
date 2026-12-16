use super::*;
use crate::{metadata_2, settings_19, settings_25, settings_26, NOTO_SANS};
use krilla::configure::PdfVersion;
use krilla::error::KrillaError;
use krilla::SerializeSettings;
use skrifa::{FontRef, MetadataProvider, Tag};

fn text_form(settings: SerializeSettings, editing: Font) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let mut page = doc.start_page();
    let mut fields = FieldTree::new();
    for (name, value, y) in [("filled", "12", 10.), ("empty", "", 50.)] {
        let mut field = FormField::text(name.into())
            .with_value(Some(value.into()))
            .with_appearance(VariableAppearance {
                font: FormFont::Embedded(editing.clone()),
                ..Default::default()
            });
        let mut surface = page.surface();
        let stream = surface.stream_builder().finish();
        surface.finish();
        let widget = field.new_widget(Rect::from_xywh(10., y, 100., 24.).unwrap(), stream);
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    doc
}

// Follow an indirect reference in a pretty-printed test PDF.
pub(super) fn resolve<'a>(pdf: &'a str, dict: &str, key: &str) -> &'a str {
    let id = dict
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix(key)?
                .trim_end_matches(']')
                .strip_suffix(" 0 R")
        })
        .unwrap_or_else(|| panic!("missing indirect reference for {key}"));
    let (_, object) = pdf.split_once(&format!("\n{id} 0 obj\n")).unwrap();
    object.split_once("\nendobj").unwrap().0
}

fn font_file<'a>(pdf: &'a str, font: &str) -> &'a str {
    let cid = resolve(pdf, font, "/DescendantFonts [");
    let descriptor = resolve(pdf, cid, "/FontDescriptor ");
    resolve(pdf, descriptor, "/FontFile2 ")
}

#[test]
fn empty_and_filled_widgets_share_the_full_editing_font() {
    // The initial value has only digits. An edit must also support other glyphs.
    let gid = FontRef::from_index(NOTO_SANS.as_ref(), 0)
        .unwrap()
        .charmap()
        .map('Ä')
        .unwrap()
        .to_u32();
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    for settings in [settings_19(), settings_25(), settings_26()] {
        let bytes = text_form(settings, font.clone()).finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        assert_eq!(pdf.matches("/DA (/ff0 0 Tf").count(), 2);
        let form = resolve(&pdf, &pdf, "/AcroForm ");
        let resources = resolve(&pdf, form, "/DR ");
        let editing = resolve(&pdf, resources, "/ff0 ");
        let cmap = resolve(&pdf, editing, "/ToUnicode ");
        assert!(cmap.contains(&format!("<{gid:04X}> <00C4>")));
        let file = font_file(&pdf, editing);
        assert!(file.contains(&format!("/Length1 {}\n", NOTO_SANS.as_ref().len())));
        assert_eq!(pdf.matches("/FontFile2 ").count(), 1);
    }
}

// Change a private copy, retaining the original head.checksumAdjustment.
fn alter_table(tag: &[u8; 4], change: impl FnOnce(&mut [u8])) -> Font {
    let source = FontRef::from_index(NOTO_SANS.as_ref(), 0).unwrap();
    let record = source
        .table_directory()
        .table_records()
        .iter()
        .find(|record| record.tag() == Tag::new(tag))
        .unwrap();
    let start = record.offset() as usize;
    let mut data = NOTO_SANS.as_ref().to_vec();
    change(&mut data[start..start + record.length() as usize]);
    Font::new(data.into(), 0).unwrap()
}

fn with_permissions(version: u16, flags: u16) -> Font {
    alter_table(b"OS/2", |table| {
        table[..2].copy_from_slice(&version.to_be_bytes());
        table[8..10].copy_from_slice(&flags.to_be_bytes());
    })
}

#[test]
fn cached_editable_font_cannot_bypass_embedding_permissions() {
    // The two copies have identical checksums and metrics. The second may
    // be used for preview and printing only, even after caching the first.
    let mut doc = Document::new_with(settings_25());
    doc.start_page().finish();
    let mut tree = FieldTree::new();
    for (name, flags) in [("editable", 8), ("preview", 4)] {
        tree.push(
            FormField::text(name.into()).with_appearance(VariableAppearance {
                font: FormFont::Embedded(with_permissions(4, flags)),
                ..Default::default()
            }),
        );
    }
    doc.set_field_tree(tree);
    assert!(matches!(doc.finish(), Err(KrillaError::Font(_, _))));
}

#[test]
fn reject_unsupported_editing_fonts() {
    for font in [
        Font::new(crate::NOTO_SANS_VAR.clone(), 0).unwrap(),
        Font::new(crate::NOTO_COLOR_EMOJI_COLR.clone(), 0).unwrap(),
        with_permissions(4, 0x0002), // Restricted.
        with_permissions(4, 0x0004), // Preview and print only.
        with_permissions(4, 0x0208), // Bitmap embedding only.
        alter_table(b"hhea", |table| table[34..36].fill(0)),
        alter_table(b"loca", |table| {
            table.last_chunk_mut::<4>().unwrap().fill(0xff)
        }),
        alter_table(b"name", |table| {
            let name: Vec<_> = "NotoSans-Regular"
                .encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect();
            while let Some(offset) = table.windows(name.len()).position(|s| s == name) {
                table[offset + 1] = b'/';
            }
        }),
    ] {
        let result = text_form(settings_25(), font.clone()).finish().map(|_| ());
        assert_eq!(font.check_editable_embedding(PdfVersion::Pdf20), result);
        assert!(
            matches!(result, Err(KrillaError::Font(rejected, _)) if rejected == font),
            "{font:?}"
        );
    }
}

#[test]
fn preview_and_print_only_is_rejected_even_in_relaxed_mode() {
    let font = with_permissions(4, 0x0004);
    let error = font
        .check_editable_embedding(PdfVersion::Pdf20)
        .unwrap_err();
    let result = text_form(settings_26(), font).finish_relaxed();
    assert_eq!(result.err(), Some(error));
}

#[test]
fn editing_font_respects_no_subsetting() {
    let font = with_permissions(4, 0x0108);
    font.check_editable_embedding(PdfVersion::Pdf20).unwrap();
    let bytes = text_form(settings_25(), font).finish().unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    let editing = resolve(&pdf, &pdf, "/ff0 ");
    assert!(editing.contains("/BaseFont /NotoSans-Regular"));
    assert!(font_file(&pdf, editing).contains(&format!("/Length1 {}\n", NOTO_SANS.as_ref().len())));
}

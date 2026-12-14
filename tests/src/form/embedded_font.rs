use super::*;
use crate::{
    metadata_2, settings_1, settings_10, settings_19, settings_26, settings_27, settings_28,
    settings_30, settings_7, NOTO_SANS, NOTO_SANS_VAR,
};
use krilla::error::KrillaError;
use krilla::SerializeSettings;

fn text_form(settings: SerializeSettings, editing_font: Font) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let mut page = doc.start_page();
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let mut surface = page.surface();
    let mut builder = surface.stream_builder();
    let mut content = builder.surface_with_bbox(wh_to_rect(200.0, 24.0));
    content.start_variable_text();
    content.draw_text(
        Point::from_xy(2.0, 16.0),
        font,
        12.0,
        "123",
        false,
        TextDirection::Auto,
    );
    content.end_variable_text();
    content.finish();
    let stream = builder.finish();
    surface.finish();

    let mut fields = FieldTree::new();
    for (i, name) in ["first", "second"].into_iter().enumerate() {
        let mut field = FormField::text(name.into())
            .with_value(Some("123".into()))
            .with_appearance(VariableAppearance {
                font: FormFont::Embedded(editing_font.clone()),
                font_size: 12.0,
                ..Default::default()
            });
        let rect = Rect::from_xywh(50.0, 50.0 + i as f32 * 40.0, 200.0, 24.0).unwrap();
        let widget = field.new_widget(rect, stream.clone());
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    doc
}

// Follow references in these pretty, uncompressed dictionaries. A global
// search could accidentally match the subset used for the initial drawing.
fn resolve<'a>(pdf: &'a str, dict: &str, key: &str) -> &'a str {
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

fn editing_dictionary(pdf: &str) -> &str {
    assert_eq!(pdf.matches("/DA (/ff0 12 Tf)").count(), 2);
    let form = resolve(pdf, pdf, "/AcroForm ");
    let resources = resolve(pdf, form, "/DR ");
    resolve(pdf, resources, "/ff0 ")
}

fn check_full_font(pdf: &str) {
    let font = editing_dictionary(pdf);
    let cid = resolve(pdf, font, "/DescendantFonts [");
    let descriptor = resolve(pdf, cid, "/FontDescriptor ");
    let file = resolve(pdf, descriptor, "/FontFile2 ");
    let length = format!("/Length1 {}", NOTO_SANS.as_ref().len());
    assert!(file.lines().any(|line| line.trim() == length));
}

#[test]
fn shared_editing_font() {
    for (name, settings) in [
        ("pdf17", settings_1()),
        ("pdf20", settings_30()),
        ("a1b", settings_19()),
        ("a2b", settings_7()),
        ("a3b", settings_10()),
        ("a4", settings_26()),
        ("a4f", settings_27()),
        ("a4e", settings_28()),
    ] {
        let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
        let pdf = text_form(settings, font).finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("embedded_font_{name}"), &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        // One subset for initial appearances and one full font shared by both fields.
        assert_eq!(text.matches("/FontFile2 ").count(), 2);
        // Editing the first field must not rewrite the second appearance in place.
        let appearances: Vec<_> = text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("/N ") && line.ends_with(" 0 R"))
            .collect();
        assert_eq!(appearances.len(), 2);
        assert_ne!(appearances[0], appearances[1]);
        assert_eq!(text.matches("/BaseFont /NotoSans-Regular").count(), 2);
        assert_eq!(text.matches("/ff0 ").count(), 3);
        check_full_font(&text);
    }
}

fn assert_rejected(font: Font, reason: &str) {
    let error = text_form(settings_30(), font.clone()).finish().unwrap_err();
    assert!(matches!(&error, KrillaError::Font(rejected, _) if rejected == &font));
    assert!(error.to_string().contains(reason), "{error}");
}

fn check_cff_font(pdf: &str, data: &[u8], ch: char) {
    use skrifa::{FontRef, MetadataProvider};

    let font = editing_dictionary(pdf);
    assert!(font.contains("/Encoding /Identity-H"));
    let cid = resolve(pdf, font, "/DescendantFonts [");
    assert!(cid.contains("/Subtype /CIDFontType0"));
    assert!(!cid.contains("/CIDToGIDMap"));
    let descriptor = resolve(pdf, cid, "/FontDescriptor ");
    assert!(!descriptor.contains("/CIDSet"));
    let file = resolve(pdf, descriptor, "/FontFile3 ");
    assert!(file.contains("/Subtype /OpenType"));
    assert!(!file.contains("/Length1 "));
    let gid = FontRef::new(data)
        .unwrap()
        .charmap()
        .map(ch)
        .unwrap()
        .to_u32();
    let cmap = resolve(pdf, font, "/ToUnicode ");
    assert!(cmap.contains(&format!("<{gid:04X}> <{:04X}>", ch as u32)));
}

#[test]
fn static_cff_editing_font() {
    // The full editing program retains the original GIDs, including the
    // currency sign absent from the widgets. Also exercise collection offsets.
    let collection = collection(NOTO_SANS.as_ref(), LIBERTINUS_SERIF.as_ref());
    let font = Font::new(collection, 1).unwrap();
    let pdf = text_form(settings_1(), font).finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    check_cff_font(&text, LIBERTINUS_SERIF.as_ref(), '€');
    assert!(editing_dictionary(&text).contains("/BaseFont /LibertinusSerif-Regular-Identity-H"));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("embedded_cff_pdf17", &pdf);
    }

    // No-subsetting permits sharing this unmodified font between /AP and /DR.
    let font = with_permissions(LIBERTINUS_SERIF.as_ref(), 4, 0x0108);
    let pdf = drawn_font(settings_26(), font).finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/FontFile3 ").count(), 2);
    assert_eq!(text.matches("/Subtype /OpenType").count(), 1);
    assert!(!text.contains("/CIDFontType0C"));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("validate_full_cff_drawing_A4", &pdf);
    }
}

#[test]
fn cid_keyed_cff_editing_font() {
    // This font contains all 65,535 GIDs in the Adobe-Identity collection.
    // Prohibiting subsetting ensures we take the original program unchanged.
    let data = crate::NOTO_SANS_CJK.as_ref();
    let font = with_permissions(data, 4, 0x0108);
    let pdf = text_form(settings_30(), font).finish().unwrap();
    check_cff_font(&String::from_utf8_lossy(&pdf), data, '中');
}

#[test]
fn unsupported_editing_fonts() {
    let cff = Font::new(LIBERTINUS_SERIF.clone(), 0).unwrap();
    let error = text_form(settings_19(), cff).finish().unwrap_err();
    assert!(matches!(error, KrillaError::Font(_, _)));
    assert!(error.to_string().contains("requires PDF 1.6"), "{error}");
    for flags in [2, 4, 0x0208] {
        assert_rejected(
            with_permissions(LIBERTINUS_SERIF.as_ref(), 4, flags),
            "editable outline embedding",
        );
    }
    for data in [NOTO_SANS_VAR.clone(), crate::CANTARELL_VAR.clone()] {
        assert_rejected(
            with_permissions(data.as_ref(), 4, 0x0108),
            "standalone, static TrueType",
        );
        assert_rejected(
            with_permissions(data.as_ref(), 4, 4),
            "editable outline embedding",
        );
    }
    let bitmap = Font::new(crate::NOTO_COLOR_EMOJI_CBDT.clone(), 0).unwrap();
    assert_rejected(bitmap, "missing TrueType outlines");
}

// Patch a private copy only. Neither the source asset nor the permissions
// in the font data passed to Krilla are changed during export.
pub(super) fn with_permissions(data: &[u8], version: u16, flags: u16) -> Font {
    Font::new(permission_data(data, version, flags).into(), 0).unwrap()
}

fn permission_data(data: &[u8], version: u16, flags: u16) -> Vec<u8> {
    use skrifa::{raw::TableProvider, FontRef, Tag};

    let source = FontRef::from_index(data, 0).unwrap();
    let offset = source
        .table_directory()
        .table_records()
        .iter()
        .find(|record| record.tag() == Tag::new(b"OS/2"))
        .unwrap()
        .offset() as usize;
    let range = source.os2().unwrap().fs_type_byte_range();
    let mut bytes = data.to_vec();
    bytes[offset..offset + 2].copy_from_slice(&version.to_be_bytes());
    bytes[offset + range.start..offset + range.end].copy_from_slice(&flags.to_be_bytes());
    bytes
}

#[test]
fn editing_font_respects_embedding_permissions() {
    // Restricted, preview/print only, bitmap-only and invalid modern combinations.
    for flags in [0x0002, 0x0004, 0x0208, 0x000c] {
        assert_rejected(
            with_permissions(NOTO_SANS.as_ref(), 4, flags),
            "does not permit editable outline embedding",
        );
    }

    // Before version 2, the bitmap restriction bit is ignored. Combinations
    // of preview and editing permissions are allowed through version 2.
    for (version, flags) in [(0, 0x0208), (1, 0x0208), (2, 0x000c), (4, 0x0108)] {
        let font = with_permissions(NOTO_SANS.as_ref(), version, flags);
        let pdf = text_form(settings_30(), font).finish().unwrap();
        check_full_font(&String::from_utf8_lossy(&pdf));
    }
}

fn drawn_font(settings: SerializeSettings, font: Font) -> Document {
    use krilla::form::appearance::{FontSize, TextFieldStyle};
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let style = TextFieldStyle::new(font, FontSize::Auto).unwrap();
    let mut field = FormField::text("answer".into())
        .with_text_style(&style)
        .with_value(Some("abc".into()));
    let mut page = doc.start_page();
    let widget = field.new_widget_styled(Rect::from_xywh(10., 10., 140., 24.).unwrap());
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    doc
}

#[test]
fn no_subsetting_applies_to_the_drawing_as_well_as_the_editing_font() {
    use skrifa::{FontRef, MetadataProvider};

    for (version, flags, full) in [(1, 0x0308, false), (2, 0x0108, true), (4, 0x0108, true)] {
        let font = with_permissions(NOTO_SANS.as_ref(), version, flags);
        let pdf = drawn_font(settings_26(), font).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let form = resolve(&text, &text, "/AcroForm ");
        let resources = resolve(&text, form, "/DR ");
        let editing = resolve(&text, resources, "/ff0 ");
        let appearance = resolve(&text, &text, "/N ");
        let resources = resolve(&text, appearance, "/Resources ");
        let drawing = resolve(&text, resources, "/f0 ");
        let font_file = |dict: &str| {
            let cid = resolve(&text, dict, "/DescendantFonts [");
            let desc = resolve(&text, cid, "/FontDescriptor ");
            resolve(&text, desc, "/FontFile2 ")
        };
        let original = font_file(editing);
        assert!(original.contains(&format!("/Length1 {}", NOTO_SANS.as_ref().len())));
        if full {
            // Different ToUnicode maps, exactly one complete TrueType program.
            assert!(std::ptr::eq(original, font_file(drawing)));
            assert!(drawing.contains("/BaseFont /NotoSans-Regular"));
            let source = FontRef::from_index(NOTO_SANS.as_ref(), 0).unwrap();
            let cmap = resolve(&text, drawing, "/ToUnicode ");
            for ch in "abc".chars() {
                let gid = source.charmap().map(ch).unwrap().to_u32();
                assert!(cmap.contains(&format!("<{gid:04X}> <{:04X}>", ch as u32)));
            }
        } else {
            assert_ne!(original, font_file(drawing));
            assert!(drawing.contains("+NotoSans-Regular"));
        }
        if crate::STORE.is_some() && version == 4 {
            crate::write_snapshot_to_store("full_drawing_A4", &pdf);
        }
    }
}

#[test]
fn rejects_unsupported_outline_embedding_before_subsetting() {
    for (data, flags, reason) in [
        (NOTO_SANS.clone(), 0x0208, "embedding bitmaps"),
        (NOTO_SANS_VAR.clone(), 0x0108, "standalone, static TrueType"),
        (LIBERTINUS_SERIF.clone(), 0x0208, "embedding bitmaps"),
    ] {
        let font = with_permissions(data.as_ref(), 4, flags);
        let error = drawn_font(settings_1(), font).finish().unwrap_err();
        assert!(matches!(error, KrillaError::Font(_, _)));
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[test]
fn choice_fields_can_use_distinct_editing_fonts() {
    let mut doc = Document::new_with(settings_30());
    doc.start_page().finish();
    let mut fields = FieldTree::new();
    let appearance = |font| VariableAppearance {
        font: FormFont::Embedded(Font::new(font, 0).unwrap()),
        font_size: 10.0,
        ..Default::default()
    };
    fields.push(
        FormField::combobox("combo".into())
            .with_edit(true)
            .with_appearance(appearance(NOTO_SANS.clone())),
    );
    fields.push(
        FormField::listbox("list".into())
            .with_options(vec![ChoiceOption::new("one".into(), None)])
            .with_appearance(appearance(crate::DEJAVU_SANS_MONO.clone())),
    );
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/FontFile2 ").count(), 2);
    assert!(text.contains("/DA (/ff0 10 Tf)"));
    assert!(text.contains("/DA (/ff1 10 Tf)"));
}

#[test]
fn comb_and_password_archival() {
    for (profile, settings) in [("A2b", settings_7()), ("A4", settings_26())] {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(metadata_2());
        let mut page = doc.start_page();
        let mut fields = FieldTree::new();
        let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
        for (i, mut field) in [
            FormField::text("code".into())
                .with_comb(true)
                .with_max_length(Some(6))
                .with_value(Some("A12".into())),
            FormField::text("password".into()).with_password(true),
        ]
        .into_iter()
        .enumerate()
        {
            field.set_alt_name(Some(["Code", "Password"][i].into()));
            field.set_appearance(VariableAppearance {
                font: FormFont::Embedded(font.clone()),
                ..Default::default()
            });
            let rect = Rect::from_xywh(20.0, 20.0 + i as f32 * 32.0, 160.0, 24.0).unwrap();
            let widget = field.new_widget_auto(
                rect,
                krilla::form::appearance::TextWidgetStyle::new(font.clone(), 12.0),
            );
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
        }
        page.finish();
        doc.set_field_tree(fields);
        let pdf = doc.finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("comb_password_{profile}"), &pdf);
        }
    }
}

#[test]
fn editing_font_needs_mapped_truetype_outlines() {
    // These fonts include glyf and loca, but the encoded characters are
    // drawn entirely via COLR or SVG. A reader using only glyf sees blank text.
    for data in [
        crate::NOTO_COLOR_EMOJI_COLR.clone(),
        crate::NOTO_COLOR_EMOJI_SVG.clone(),
    ] {
        assert_rejected(
            Font::new(data, 0).unwrap(),
            "no Unicode-mapped TrueType outlines",
        );
    }
}

#[test]
fn editing_font_maps_unused_unicode_glyphs() {
    use skrifa::{FontRef, MetadataProvider};

    // The initial appearance only contains digits. Check that the editing
    // font still maps Arabic, Devanagari and a supplementary plane digit.
    for (data, ch, encoded) in [
        (crate::NOTO_SANS_ARABIC.clone(), 'ا', "0627"),
        (crate::NOTO_SANS_DEVANAGARI.clone(), 'ह', "0939"),
        (crate::DEJAVU_SANS_MONO.clone(), '\u{1D7F6}', "D835DFF6"),
    ] {
        let gid = FontRef::from_index(data.as_ref(), 0)
            .unwrap()
            .charmap()
            .map(ch)
            .unwrap()
            .to_u32();
        let font = Font::new(data, 0).unwrap();
        let pdf = text_form(settings_30(), font).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let editing_font = editing_dictionary(&text);
        assert!(editing_font.contains("/Encoding /Identity-H"));
        let cmap = resolve(&text, editing_font, "/ToUnicode ");
        assert!(
            cmap.contains(&format!("<{gid:04X}> <{encoded}>")),
            "missing {ch} for glyph {gid}"
        );
    }
}

#[test]
fn permissions_distinguish_fonts_with_identical_metrics_and_checksum_adjustments() {
    // All copies have the same head.checksumAdjustment. They must not be
    // collapsed in the resource cache, regardless of registration order.
    let editable = with_permissions(NOTO_SANS.as_ref(), 4, 8);
    for (version, other) in [(4, 0x0108), (4, 0x0208), (4, 4)] {
        assert_ne!(
            editable,
            with_permissions(NOTO_SANS.as_ref(), version, other)
        );
    }
    assert_ne!(
        with_permissions(NOTO_SANS.as_ref(), 1, 0x0108),
        with_permissions(NOTO_SANS.as_ref(), 2, 0x0108)
    );
}

// Construct a real two-face collection without adding another font asset.
// Table offsets in each face directory are relative to the collection.
fn collection(first: &[u8], second: &[u8]) -> krilla::Data {
    let mut bytes = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
    bytes.resize(20, 0);
    for (i, face) in [first, second].into_iter().enumerate() {
        let start = bytes.len() as u32;
        bytes[12 + 4 * i..16 + 4 * i].copy_from_slice(&start.to_be_bytes());
        bytes.extend_from_slice(face);
        let count = u16::from_be_bytes([face[4], face[5]]) as usize;
        let (tables, _) = bytes[start as usize + 12..].as_chunks_mut::<16>();
        for table in &mut tables[..count] {
            let offset = u32::from_be_bytes(table[8..12].try_into().unwrap());
            table[8..12].copy_from_slice(&(offset + start).to_be_bytes());
        }
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    bytes.into()
}

#[test]
fn collection_uses_only_selected_truetype_face() {
    let data = collection(crate::NOTO_SANS_ARABIC.as_ref(), NOTO_SANS.as_ref());
    let font = Font::new(data.clone(), 1).unwrap();
    let pdf = drawn_font(settings_26(), font).finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/BaseFont /NotoSansArabic-Regular"));
    assert!(text.contains("/BaseFont /NotoSans-Regular"));
    assert!(!text.contains(&format!("/Length1 {}", data.as_ref().len())));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("collection_A4", &pdf);
    }
}

#[test]
fn collection_respects_selected_face_permissions() {
    let get = |flags| {
        let copy = permission_data(NOTO_SANS.as_ref(), 4, flags);
        let collection = collection(crate::NOTO_SANS_ARABIC.as_ref(), &copy);
        Font::new(collection, 1).unwrap()
    };
    assert_rejected(get(4), "editable outline embedding");
    let pdf = drawn_font(settings_26(), get(0x108)).finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    // Both drawing and editing share the complete, extracted face.
    assert_eq!(text.matches("/Length1 ").count(), 1);
    assert_eq!(text.matches("/FontFile2 ").count(), 2);
    assert_eq!(text.matches("/BaseFont /NotoSans-Regular").count(), 4);
}

#[test]
fn static_instances_keep_unused_unicode_and_distinct_names() {
    use krilla::text::Tag;
    use skrifa::{FontRef, MetadataProvider};
    for (data, name) in [
        (NOTO_SANS_VAR.clone(), "truetype"),
        (crate::CANTARELL_VAR.clone(), "cff2"),
    ] {
        let gid = FontRef::new(data.as_ref())
            .unwrap()
            .charmap()
            .map('€')
            .unwrap()
            .to_u32();
        let mut names = std::collections::HashSet::new();
        for weight in [400, 800] {
            let font =
                Font::new_variable(data.clone(), 0, &[(Tag::new(b"wght"), weight as f32)]).unwrap();
            let pdf = drawn_font(settings_26(), font).finish().unwrap();
            let text = String::from_utf8_lossy(&pdf);
            let form = resolve(&text, &text, "/AcroForm ");
            let resources = resolve(&text, form, "/DR ");
            let editing = resolve(&text, resources, "/ff0 ");
            let cid = resolve(&text, editing, "/DescendantFonts [");
            assert!(cid.contains("/CIDToGIDMap /Identity"));
            assert!(cid.contains("/Subtype /CIDFontType2"));
            let base = cid
                .split_once("/BaseFont /")
                .unwrap()
                .1
                .split_whitespace()
                .next()
                .unwrap();
            assert!(!base.contains('+'));
            assert!(names.insert(base.to_owned()));
            let desc = resolve(&text, cid, "/FontDescriptor ");
            assert!(desc.contains(&format!("/FontName /{base}")));
            assert!(resolve(&text, desc, "/FontFile2 ").contains("/Length1 "));
            assert!(resolve(&text, editing, "/ToUnicode ").contains(&format!("<{gid:04X}> <20AC>")));
            if crate::STORE.is_some() {
                crate::write_snapshot_to_store(&format!("instance_{name}_{weight}_A4"), &pdf);
            }
        }
    }
}

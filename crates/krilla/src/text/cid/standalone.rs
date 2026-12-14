//! Produce a complete standalone OpenType program with stable glyph IDs.

use skrifa::raw::{
    ps::cff::{dict, CffFontRef},
    tables::cff::Cff,
    types::NameId,
    TableProvider, TopLevelTable,
};
use skrifa::{FontRef, MetadataProvider, Tag};
use subsetter::GlyphRemapper;
use write_fonts::{from_obj::ToOwnedTable, tables::name::Name, FontBuilder};

use super::{stable_hash128, subset_program, Font};

pub(super) fn prepare(font: &Font, no_subsetting: bool) -> Result<Font, &'static str> {
    let source = font.font_ref();
    let data = if source.fvar().is_ok() || source.cff2().is_ok() {
        // Instancing replaces outlines and removes tables. Do not use it as
        // a workaround for embedding restrictions, even with an identity map.
        if no_subsetting {
            return Err("full embedding requires a standalone, static TrueType font");
        }
        instance(font)?
    } else if source.data_for_tag(Cff::TAG).is_some() && !identity_cff(source)? {
        // A non-identity CID-keyed font needs a new charset and ROS. Reuse
        // the page subsetter with *every* GID and preserve all other tables.
        if no_subsetting {
            return Err("cannot rekey a CFF font that forbids subsetting");
        }
        let bytes = all_glyphs(font)?;
        let normalized = FontRef::new(&bytes).map_err(|_| "invalid normalized CFF font")?;
        if !identity_cff(&normalized)? {
            return Err("invalid normalized CFF charset");
        }
        let cff = normalized
            .data_for_tag(Cff::TAG)
            .ok_or("missing normalized CFF")?;
        extract_face(source, Some(cff.as_bytes()))?
    } else if source.ttc_index().is_some() {
        extract_face(source, None)?
    } else {
        return Ok(font.clone());
    };
    let program = Font::new(data.into(), 0).ok_or("invalid standalone font program")?;
    if program.num_glyphs() != font.num_glyphs() || program.units_per_em() != font.units_per_em() {
        return Err("standalone font changed the glyph count or units per em");
    }
    Ok(program)
}

// ISO 32000-1, 9.7.4.2: a name-keyed CFF uses the CID directly as a
// glyph index. For a CID-keyed font the charset determines this mapping.
pub(super) fn identity_cff(source: &FontRef<'_>) -> Result<bool, &'static str> {
    let cff = source.cff().map_err(|_| "invalid CFF table")?;
    if cff.names().count() != 1 || cff.top_dicts().count() != 1 {
        return Err("expected one OpenType CFF font");
    }
    let program = CffFontRef::new_cff(cff.offset_data().as_bytes(), 0, None)
        .map_err(|_| "invalid CFF program")?;
    let count = source
        .maxp()
        .map_err(|_| "missing maxp table")?
        .num_glyphs();
    if program.num_glyphs() != u32::from(count) {
        return Err("inconsistent CFF glyph count");
    }
    if !program.is_cid() {
        return Ok(true);
    }

    let top = cff.top_dicts().get(0).ok_or("missing CFF Top DICT")?;
    for entry in dict::entries(top, None) {
        if let dict::Entry::Ros {
            registry,
            ordering,
            supplement,
        } = entry.map_err(|_| "invalid CFF Top DICT")?
        {
            let charset = program.charset().ok_or("missing CID-keyed CFF charset")?;
            return Ok(cff.string(registry) == Some(b"Adobe")
                && cff.string(ordering) == Some(b"Identity")
                && supplement.to_bits() == 0
                && charset.iter().map(|(_, cid)| cid.to_u16()).eq(0..count));
        }
    }
    Err("missing CFF character collection")
}

fn extract_face(source: &FontRef<'_>, cff: Option<&[u8]>) -> Result<Vec<u8>, &'static str> {
    // Collection records use absolute offsets and may refer to shared tables.
    // Repack the selected face, recalculating offsets and head.checkSumAdjustment.
    let mut builder = FontBuilder::new();
    for record in source.table_directory().table_records() {
        let tag = record.tag();
        if tag == Tag::new(b"DSIG") {
            // A signature on the container cannot authenticate a new file.
            continue;
        }
        if builder.contains(tag) {
            return Err("duplicate table in font collection");
        }
        let table = source.data_for_tag(tag).ok_or("missing collection table")?;
        let bytes = if tag == Cff::TAG {
            cff.unwrap_or(table.as_bytes())
        } else {
            table.as_bytes()
        };
        builder.add_raw(tag, bytes);
    }
    Ok(builder.build())
}

fn all_glyphs(font: &Font) -> Result<Vec<u8>, &'static str> {
    let source = font.font_ref();
    let count = source
        .maxp()
        .map_err(|_| "missing maxp table")?
        .num_glyphs();
    if count == 0 {
        return Err("empty font");
    }
    let mut glyphs = GlyphRemapper::new();
    for gid in 1..count {
        glyphs.remap(gid);
    }
    subset_program(font, &glyphs).map_err(|_| "failed to prepare all glyphs")
}

fn instance(font: &Font) -> Result<Vec<u8>, &'static str> {
    let source = font.font_ref();
    if source.glyf().is_err() && source.cff2().is_err() {
        return Err("expected variable TrueType or CFF2 outlines");
    }

    // Subsetter instances TrueType and converts CFF2 to quadratic outlines.
    // Include every GID in order, even glyphs absent from the source cmap.
    let bytes = all_glyphs(font)?;
    let instance = FontRef::new(&bytes).map_err(|_| "invalid static instance")?;
    let mut builder = FontBuilder::new();
    builder.copy_missing_tables(instance);

    // Normal PDF subsets omit these tables. Editing requires the original
    // Unicode map and permissions. Do not reattach variation-dependent tables.
    let cmap = Tag::new(b"cmap");
    builder.add_raw(
        cmap,
        source
            .data_for_tag(cmap)
            .ok_or("missing Unicode map")?
            .as_bytes(),
    );
    let os2 = Tag::new(b"OS/2");
    let mut data = source
        .data_for_tag(os2)
        .ok_or("missing OS/2 table")?
        .as_bytes()
        .to_vec();
    let axes = source.axes();
    let settings = font
        .variation_coordinates()
        .iter()
        .map(|(tag, value)| (Tag::new(tag.get()), value.get()));
    for setting in axes.filter(settings) {
        if setting.selector == Tag::new(b"wght") {
            let weight = setting.value.round().clamp(1.0, 1000.0) as u16;
            let range = source
                .os2()
                .map_err(|_| "invalid OS/2 table")?
                .us_weight_class_byte_range();
            data[range].copy_from_slice(&weight.to_be_bytes());
        }
    }
    builder.add_raw(os2, data);

    // Give distinct instances distinct names in both the program and the
    // PDF descriptor. Keep the original copyright and licensing records.
    let mut names: Name = source
        .name()
        .map_err(|_| "missing name table")?
        .to_owned_table();
    let base = font.postscript_name().ok_or("missing PostScript name")?;
    if !base.is_ascii() || base.is_empty() {
        return Err("invalid instance PostScript name");
    }
    let suffix = stable_hash128(font.variation_coordinates()) as u64;
    let ps = format!("{}-{suffix:016X}", &base[..base.len().min(46)]);
    for record in &mut names.name_record {
        if record.name_id == NameId::POSTSCRIPT_NAME {
            record.string = ps.clone().into();
        }
    }
    builder
        .add_table(&names)
        .map_err(|_| "invalid instance name table")?;
    Ok(builder.build())
}

#[test]
fn rekeying_preserves_the_unicode_map_and_respects_no_subsetting() {
    use crate::util::test_utils::ASSETS_PATH;

    // Derive a small CID-keyed face without a binary fixture. Shift the first
    // CID in the subsetter's single format-2 range so CID != GID.
    let bytes = std::fs::read(ASSETS_PATH.join("fonts/LibertinusSerif-Regular.otf")).unwrap();
    let font = Font::new(bytes.into(), 0).unwrap();
    let all = all_glyphs(&font).unwrap();
    let source = FontRef::new(&all).unwrap();
    let cff = source.cff().unwrap();
    let mut table = cff.offset_data().as_bytes().to_vec();
    let top = cff.top_dicts().get(0).unwrap();
    let offset = dict::entries(top, None)
        .find_map(|entry| match entry.unwrap() {
            dict::Entry::Charset(offset) => Some(offset),
            _ => None,
        })
        .unwrap();
    assert_eq!(&table[offset..offset + 3], &[2, 0, 1]);
    table[offset + 2] = 2;
    let bytes = extract_face(font.font_ref(), Some(&table)).unwrap();
    let shifted = Font::new(bytes.into(), 0).unwrap();
    assert!(!identity_cff(shifted.font_ref()).unwrap());
    assert!(prepare(&shifted, true)
        .unwrap_err()
        .contains("forbids subsetting"));

    let prepared = prepare(&shifted, false).unwrap();
    assert!(identity_cff(prepared.font_ref()).unwrap());
    assert!(prepared
        .font_ref()
        .charmap()
        .mappings()
        .eq(font.font_ref().charmap().mappings()));
}

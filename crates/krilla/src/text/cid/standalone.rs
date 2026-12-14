//! Produce a complete standalone TrueType program with stable glyph IDs.
use super::{stable_hash128, subset_program, Font};
use skrifa::raw::{types::NameId, TableProvider};
use skrifa::{FontRef, MetadataProvider, Tag};
use subsetter::GlyphRemapper;
use write_fonts::{from_obj::ToOwnedTable, tables::name::Name, FontBuilder};

pub(super) fn prepare(font: &Font, no_subsetting: bool) -> Result<Font, &'static str> {
    let source = font.font_ref();
    let data = if source.fvar().is_ok() || source.cff2().is_ok() {
        // Instancing replaces outlines and removes tables. Do not use it as
        // a workaround for embedding restrictions, even with an identity map.
        if no_subsetting {
            return Err("full embedding requires a standalone, static TrueType font");
        }
        instance(font)?
    } else if source.ttc_index().is_some() {
        extract_face(source)?
    } else {
        return Ok(font.clone());
    };
    let program = Font::new(data.into(), 0).ok_or("invalid standalone font program")?;
    if program.num_glyphs() != font.num_glyphs() || program.units_per_em() != font.units_per_em() {
        return Err("standalone font changed the glyph count or units per em");
    }
    Ok(program)
}

fn extract_face(source: &FontRef<'_>) -> Result<Vec<u8>, &'static str> {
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
        builder.add_raw(tag, table.as_bytes());
    }
    Ok(builder.build())
}

fn instance(font: &Font) -> Result<Vec<u8>, &'static str> {
    let source = font.font_ref();
    if source.glyf().is_err() && source.cff2().is_err() {
        return Err("expected variable TrueType or CFF2 outlines");
    }

    // Subsetter instances TrueType and converts CFF2 to quadratic outlines.
    // Include every GID in order, even glyphs absent from the source cmap.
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
    let bytes = subset_program(font, &glyphs).map_err(|_| "failed to instantiate font")?;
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

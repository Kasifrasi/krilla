//! Complete TrueType programs for editing and fonts that prohibit subsetting.

use std::ops::DerefMut;

use pdf_writer::types::UnicodeCmap;
use pdf_writer::{Finish, Name, Ref};
use skrifa::raw::TableProvider;
use skrifa::MetadataProvider;

use super::{write_cmap_entry, CIDFont, CidProgram, Embedding, CMAP_NAME, SYSTEM_INFO};
use crate::chunk_container::ChunkContainer;
use crate::error::{KrillaError, KrillaResult};
use crate::serialize::{Cacheable, SerializeContext};
use crate::stream::FilterStreamBuilder;
use crate::text::{Font, GlyphId};

/// Form editing requires the original cmap and stable glyph IDs for future input.
pub(crate) fn serialize_form_font(
    font: &Font,
    sc: &mut SerializeContext,
    chunk_container: &mut ChunkContainer,
    root_ref: Ref,
) -> KrillaResult<()> {
    serialize_full_font(font, None, sc, chunk_container, root_ref)
}

// The same program can be used for page text, initial /AP and editing /DR.
// Drawn glyphs retain the actual source text, including ligatures, while the
// editing font uses a deterministic reverse cmap for future input.
pub(super) fn serialize_full_font(
    font: &Font,
    drawing: Option<&CIDFont>,
    sc: &mut SerializeContext,
    chunk_container: &mut ChunkContainer,
    root_ref: Ref,
) -> KrillaResult<()> {
    let source = font.font_ref();
    let error = |message: &str| KrillaError::Font(font.clone(), message.to_owned());
    if source.ttc_index().is_some()
        || source.fvar().is_ok()
        || source.cff().is_ok()
        || source.cff2().is_ok()
    {
        return Err(error(
            "full embedding requires a standalone, static TrueType font",
        ));
    }
    let glyf = source
        .glyf()
        .map_err(|_| error("missing TrueType outlines"))?;
    let os2 = source
        .os2()
        .map_err(|_| error("missing OS/2 embedding permissions"))?;
    if drawing.is_none() && !Embedding::new(os2.version(), os2.fs_type()).allows_editing() {
        return Err(error("font does not permit editable outline embedding"));
    }
    let name = font
        .postscript_name()
        // OpenType name ID 6 is used verbatim for BaseFont and FontName.
        .filter(|name| {
            (1..=63).contains(&name.len())
                && name
                    .bytes()
                    .all(|b| b.is_ascii_graphic() && !b"[](){}<>/%".contains(&b))
        })
        .ok_or_else(|| error("missing or invalid PostScript name"))?;
    let charmap = source.charmap();
    if charmap.is_symbol() || !charmap.has_map() {
        return Err(error("full font needs a Unicode character map"));
    }

    // Identity-H maps each CID to its original glyph ID. A glyph can have
    // several aliases; use one deterministic reverse mapping per glyph.
    let count = source
        .maxp()
        .map_err(|_| error("missing maxp table"))?
        .num_glyphs();
    let metrics = source
        .hmtx()
        .map_err(|_| error("missing horizontal metrics"))?;
    let advances = metrics.h_metrics().len();
    if advances == 0 || advances + metrics.left_side_bearings().len() != usize::from(count) {
        return Err(error("invalid horizontal metrics"));
    }
    let loca = source
        .loca(None)
        .map_err(|_| error("missing glyph offsets"))?;
    if loca.len() != usize::from(count)
        || !loca.all_offsets_are_ascending()
        || loca
            .get_raw(loca.len())
            .is_none_or(|end| end as usize > glyf.offset_data().len())
    {
        return Err(error("invalid glyph offsets"));
    }
    let mut unicode = vec![None; usize::from(count)];
    for (cp, gid) in charmap.mappings() {
        let Some(ch) = char::from_u32(cp) else {
            continue;
        };
        if matches!(cp, 0 | 0xfeff | 0xfffe | 0xffff) || gid.to_u32() == 0 {
            continue;
        }
        let slot = unicode
            .get_mut(gid.to_u32() as usize)
            .ok_or_else(|| error("character map refers to an invalid glyph ID"))?;
        slot.get_or_insert(ch);
    }
    // A color font can have glyf and loca tables but store all its ink in
    // SVG or COLR. PDF readers such as PDFBox then accept input and draw
    // nothing. Check mapped glyphs only, excluding .notdef and color layers.
    let has_outline = unicode.iter().enumerate().any(|(gid, ch)| {
        ch.is_some()
            && loca
                .get(skrifa::GlyphId::new(gid as u32), &glyf)
                .and_then(|entry| entry.into_glyph())
                .is_some_and(|glyph| glyph.number_of_contours() != 0)
    });
    if !has_outline {
        return Err(error("full font has no Unicode-mapped TrueType outlines"));
    }
    let mut cmap = UnicodeCmap::new(CMAP_NAME, SYSTEM_INFO);
    let mut widths = Vec::with_capacity(usize::from(count));
    for (gid, ch) in (0..count).zip(unicode) {
        if let Some(drawn) = drawing {
            if gid != 0 && drawn.glyph_remapper.get(gid).is_some() {
                write_cmap_entry(font, drawn.cmap_entries.get(&gid), sc, &mut cmap, gid);
            }
        } else if let Some(ch) = ch {
            cmap.pair(gid, ch);
        }
        widths.push(
            font.advance_width(GlyphId::new(gid.into()))
                .ok_or_else(|| error("missing glyph advance"))?,
        );
    }
    CidProgram {
        font,
        program: font.clone(),
        bbox: font.bbox(),
        base_font: name.to_owned(),
        widths: &widths,
        cmap,
        is_cff: false,
        full: true,
    }
    .serialize(sc, chunk_container, root_ref)
}

pub(super) fn register_program(
    font: &Font,
    sc: &mut SerializeContext,
    chunks: &mut ChunkContainer,
) -> KrillaResult<Ref> {
    let length = i32::try_from(font.font_data().as_ref().len())
        .map_err(|_| KrillaError::Font(font.clone(), "full font too large".into()))?;
    Ok(sc.register_cacheable(chunks, FullProgram(font.clone(), length)))
}

// Full drawing and editing dictionaries may have different ToUnicode maps.
// Share only their immutable, byte-for-byte identical TrueType program.
#[derive(Hash)]
struct FullProgram(Font, i32);

impl Cacheable for FullProgram {
    fn serialize(self, sc: &mut SerializeContext, chunks: &mut ChunkContainer, id: Ref) {
        let data = self.0.font_data();
        let encoded = FilterStreamBuilder::new_from_binary_data(data.as_ref())
            .finish(&sc.serialize_settings());
        let mut chunk = sc.new_chunk();
        let mut stream = chunk.stream(id, encoded.encoded_data());
        encoded.write_filters(stream.deref_mut());
        stream.pair(Name(b"Length1"), self.1);
        stream.finish();
        chunks.streams.fonts.push(chunk);
    }
}

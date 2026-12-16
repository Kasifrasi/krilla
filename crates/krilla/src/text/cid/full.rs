//! Complete font programs for editing variable text fields.

use pdf_writer::types::{SystemInfo, UnicodeCmap};
use pdf_writer::{Ref, Str};
use skrifa::raw::ps::cff::{dict, CffFontRef};
use skrifa::raw::TableProvider;
use skrifa::MetadataProvider;

use super::{CidProgram, CMAP_NAME, SYSTEM_INFO};
use crate::chunk_container::ChunkContainer;
use crate::configure::PdfVersion;
use crate::error::{KrillaError, KrillaResult};
use crate::serialize::SerializeContext;
use crate::text::{Font, GlyphId};

impl Font {
    /// Checks whether krilla can embed this font for editing a form field
    /// with [`FormFont::Embedded`](crate::form::variable_text::FormFont::Embedded).
    ///
    /// Returns [`KrillaError::Font`] if the font's embedding permissions, outline
    /// format, glyph data or the target PDF version prevent editable embedding.
    /// This lets callers select another font before building the field.
    ///
    /// Export repeats these checks even without a validator. Success does not
    /// guarantee that a PDF editor will use the font for new input.
    pub fn check_editable_embedding(&self, version: PdfVersion) -> KrillaResult<()> {
        let (_, mapping) = EditingFont::new(self).check(version, |_, _, _| {})?;
        if matches!(mapping, Mapping::TrueType) {
            full_font_length(self)?;
        }
        Ok(())
    }
}

pub(super) fn full_font_length(font: &Font) -> KrillaResult<i32> {
    i32::try_from(font.font_data().as_ref().len())
        .map_err(|_| KrillaError::Font(font.clone(), "full font too large".into()))
}

// ISO 32000-1 and -2, 9.7.4.2. Name-keyed CFF uses GIDs directly.
// CID-keyed CFF stores the original GID-to-CID mapping in its charset.
enum Mapping {
    TrueType,
    NameKeyed,
    CidKeyed {
        cids: Vec<u16>,
        registry: Vec<u8>,
        ordering: Vec<u8>,
        supplement: i32,
    },
}

impl Mapping {
    fn new(font: &Font) -> Result<Self, &'static str> {
        let source = font.font_ref();
        if source.ttc_index().is_some() || source.fvar().is_ok() || source.cff2().is_ok() {
            return Err(
                "full embedding requires a standalone, static TrueType or OpenType CFF1 font",
            );
        }
        let Ok(cff) = source.cff() else {
            return Ok(Self::TrueType);
        };
        if cff.names().count() != 1 || cff.top_dicts().count() != 1 {
            return Err("expected one OpenType CFF font");
        }
        let program = CffFontRef::new_cff(cff.offset_data().as_bytes(), 0, None)
            .map_err(|_| "invalid CFF program")?;
        if program.num_glyphs() != font.num_glyphs() {
            return Err("inconsistent CFF glyph count");
        }
        if !program.is_cid() {
            return Ok(Self::NameKeyed);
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
                let cids: Vec<_> = charset.iter().map(|(_, cid)| cid.to_u16()).collect();
                if cids.len() != font.num_glyphs() as usize || cids.first() != Some(&0) {
                    return Err("invalid CFF charset");
                }
                let mut seen = vec![false; usize::from(u16::MAX) + 1];
                for &cid in &cids {
                    if std::mem::replace(&mut seen[usize::from(cid)], true) {
                        return Err("duplicate CID in CFF charset");
                    }
                }
                return Ok(Self::CidKeyed {
                    cids,
                    registry: cff.string(registry).ok_or("missing CFF registry")?.to_vec(),
                    ordering: cff.string(ordering).ok_or("missing CFF ordering")?.to_vec(),
                    supplement: supplement.to_i32(),
                });
            }
        }
        Err("missing CFF character collection")
    }

    fn cid(&self, gid: u16) -> u16 {
        match self {
            Self::CidKeyed { cids, .. } => cids[usize::from(gid)],
            _ => gid,
        }
    }

    fn system_info(&self) -> SystemInfo<'_> {
        match self {
            Self::CidKeyed {
                registry,
                ordering,
                supplement,
                ..
            } => SystemInfo {
                registry: Str(registry),
                ordering: Str(ordering),
                supplement: *supplement,
            },
            _ => SYSTEM_INFO,
        }
    }
}

// Keep OS/2 permissions in the form cache key even when two font files
// have identical metrics and a stale checksum.
#[derive(Hash, PartialEq, Eq)]
pub(crate) struct EditingFont {
    font: Font,
    permissions: Option<(u16, u16)>,
}

impl EditingFont {
    pub(crate) fn new(font: &Font) -> Self {
        let permissions = font
            .font_ref()
            .os2()
            .ok()
            .map(|table| (table.version(), table.fs_type()));
        Self {
            font: font.clone(),
            permissions,
        }
    }

    fn check(
        &self,
        pdf_version: PdfVersion,
        mut visit: impl FnMut(u16, Option<char>, f32),
    ) -> KrillaResult<(&str, Mapping)> {
        let font = &self.font;
        let source = font.font_ref();
        let error = |message: &str| KrillaError::Font(font.clone(), message.to_owned());
        // Editable embedding requires permission even without a PDF profile.
        // A validation error would let finish_relaxed emit the font anyway.
        let (version, flags) = self
            .permissions
            .ok_or_else(|| error("missing OS/2 embedding permissions"))?;
        if !allows_editing(version, flags) {
            return Err(error("font does not permit editable outline embedding"));
        }
        let mapping = Mapping::new(font).map_err(error)?;
        let is_cff = !matches!(mapping, Mapping::TrueType);
        if is_cff && pdf_version < PdfVersion::Pdf16 {
            return Err(error(
                "embedding OpenType CFF fonts requires PDF 1.6 or later",
            ));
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

        // A glyph can have several aliases. Use one deterministic reverse mapping per glyph.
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
        if is_cff {
            if unicode.iter().all(Option::is_none) {
                return Err(error("full font has no Unicode-mapped CFF glyphs"));
            }
        } else {
            let glyf = source
                .glyf()
                .map_err(|_| error("missing TrueType outlines"))?;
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
        }
        for (gid, ch) in (0..count).zip(unicode) {
            let width = font
                .advance_width(GlyphId::new(gid.into()))
                .ok_or_else(|| error("missing glyph advance"))?;
            visit(mapping.cid(gid), ch, width);
        }
        Ok((name, mapping))
    }

    pub(crate) fn serialize(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
    ) -> KrillaResult<()> {
        let font = &self.font;
        let mut cmap = UnicodeCmap::new(CMAP_NAME, SYSTEM_INFO);
        let mut widths = vec![0.0; font.num_glyphs() as usize];
        let (name, mapping) =
            self.check(sc.serialize_settings().pdf_version(), |cid, ch, width| {
                if let Some(ch) = ch {
                    cmap.pair(cid, ch);
                }
                let index = usize::from(cid);
                if widths.len() <= index {
                    widths.resize(index + 1, 0.0);
                }
                widths[index] = width;
            })?;
        // Acrobat Pro substituted Myriad Pro when editing Libertinus Serif
        // without a local installation. Replacing the CFF encoding helped
        // Western text only. Preserve the original OpenType program since
        // Identity-H and the CFF charset already determine glyph selection.
        CidProgram {
            font,
            program: font.clone(),
            bbox: font.bbox(),
            base_font: name.to_owned(),
            widths: &widths,
            cmap,
            is_cff: !matches!(mapping, Mapping::TrueType),
            system_info: mapping.system_info(),
            full: true,
        }
        .serialize(sc, chunk_container, root_ref)
    }
}

// OpenType OS/2 fsType, including the version differences documented at
// https://learn.microsoft.com/en-us/typography/opentype/spec/os2#fstype
fn allows_editing(version: u16, flags: u16) -> bool {
    // Versions 0 and 1 ignore the bitmap-only flag. Through version 2
    // multiple usage bits grant the least restrictive permission.
    let usage = flags & 0x000f;
    let bitmap_only = version >= 2 && flags & 0x0200 != 0;
    !bitmap_only && (matches!(usage, 0 | 8) || (version <= 2 && usage & 8 != 0 && usage & 1 == 0))
}

#[cfg(test)]
mod tests {
    use super::allows_editing;

    #[test]
    fn editable_embedding_permissions() {
        for version in 0..=5 {
            for flags in [0, 0x0008, 0x0100, 0x0108] {
                assert!(allows_editing(version, flags));
            }
            for flags in [0x0001, 0x0002, 0x0004, 0x0006, 0x0104] {
                assert!(!allows_editing(version, flags));
            }
            for flags in [0x000a, 0x000c, 0x000e] {
                assert_eq!(allows_editing(version, flags), version <= 2);
            }
            assert_eq!(allows_editing(version, 0x0208), version < 2);
        }
    }
}

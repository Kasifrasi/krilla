mod standalone;

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::writers::WMode;
use pdf_writer::{Finish, Name, Ref, Str};
use rustc_hash::FxHashMap;
use skrifa::instance::Size;
use skrifa::outline::DrawSettings;
use skrifa::prelude::LocationRef;
use skrifa::raw::tables::cff::Cff;
use skrifa::raw::tables::glyf::Glyf;
use skrifa::raw::{TableProvider, TopLevelTable};
use skrifa::MetadataProvider;
use std::hash::Hash;
use std::ops::DerefMut;
use std::sync::Arc;
use subsetter::GlyphRemapper;

use super::{CIDIdentifier, FontIdentifier, PDF_UNITS_PER_EM};
use crate::chunk_container::ChunkContainer;
use crate::configure::{PdfVersion, ValidationError};
use crate::error::{KrillaError, KrillaResult};
use crate::geom::Rect;
use crate::serialize::{Cacheable, SerializeContext};
use crate::stream::FilterStreamBuilder;
use crate::surface::Location;
use crate::text::outline::OutlineBuilder;
use crate::text::Font;
use crate::text::GlyphId;
use crate::util::{stable_hash128, SliceExt};

const SUBSET_TAG_LEN: usize = 6;
pub(crate) const IDENTITY_H: &str = "Identity-H";
pub(crate) const CMAP_NAME: Name = Name(b"Custom");
pub(crate) const SYSTEM_INFO: SystemInfo = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

pub(crate) type Cid = u16;

/// A shared function for CID fonts and Type3 fonts to write the cmap entries.
pub(crate) fn write_cmap_entry<G>(
    font: &Font,
    entry: Option<&(String, Option<Location>)>,
    sc: &mut SerializeContext,
    cmap: &mut UnicodeCmap<G>,
    g: G,
) where
    G: pdf_writer::types::GlyphId + Into<u32> + Copy,
{
    match entry {
        None => sc.register_validation_error(ValidationError::NoCodepointMapping(
            font.clone(),
            GlyphId::new(g.into()),
            None,
        )),
        Some((text, loc)) => {
            let mut invalid_codepoint = text.is_empty();
            let mut invalid_code = None;
            let mut private_unicode = None;

            for c in text.chars() {
                if matches!(c as u32, 0x0 | 0xFEFF | 0xFFFE) {
                    invalid_code = Some(c);
                    invalid_codepoint = true;
                }

                if matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD) {
                    private_unicode = Some(c);
                }
            }

            match invalid_code {
                Some(c) => sc.register_validation_error(ValidationError::InvalidCodepointMapping(
                    font.clone(),
                    GlyphId::new(g.into()),
                    c,
                    *loc,
                )),
                None if invalid_codepoint => sc.register_validation_error(
                    ValidationError::NoCodepointMapping(font.clone(), GlyphId::new(g.into()), *loc),
                ),
                _ => {}
            }

            if let Some(code) = private_unicode {
                sc.register_validation_error(ValidationError::UnicodePrivateArea(
                    font.clone(),
                    GlyphId::new(g.into()),
                    code,
                    *loc,
                ));
            }

            if !text.is_empty() {
                cmap.pair_with_multiple(g, text.chars());
            }
        }
    }
}

/// A CID-keyed font.
#[derive(Debug)]
pub(crate) struct CIDFont {
    /// The _actual_ underlying OTF font of the CID-keyed font.
    font: Font,
    /// A full font retains its original GIDs. Keep tracking usage through
    /// the remapper so drawing and editing can have distinct Unicode maps.
    full: bool,
    /// A mapper that maps GIDs from the original font to CIDs, i.e. the corresponding GID in the font
    /// subset. The subsetter will ensure that for CID-keyed CFF fonts, the CID-to-GID mapping
    /// will be the identity mapping, regardless of what the mapping was in the original font. This
    /// allows us to index both, CFF and glyf-based fonts, transparently using GIDs,
    /// instead of having to distinguish according to the underlying font. See section
    /// 9.7.4.2 for more information on how glyphs are indexed in a CID-keyed font.
    glyph_remapper: GlyphRemapper,
    /// A mapping from CIDs to their string in the original text.
    cmap_entries: FxHashMap<u16, (String, Option<Location>)>,
    /// The widths of the glyphs, _indexed by their CID_.
    widths: Vec<f32>,
    is_empty: bool,
}

impl CIDFont {
    /// Create a new CID-keyed font.
    pub(crate) fn new(font: Font) -> CIDFont {
        // Always include the .notdef glyph. Will also always be included by the subsetter in
        // the glyph remapper.
        let widths = vec![font.advance_width(GlyphId::new(0)).unwrap_or(0.0)];

        Self {
            full: font
                .font_ref()
                .os2()
                .is_ok_and(|os2| Embedding::new(os2.version(), os2.fs_type()).no_subsetting()),
            glyph_remapper: GlyphRemapper::new(),
            cmap_entries: FxHashMap::default(),
            widths,
            font,
            is_empty: true,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.is_empty
    }

    pub(crate) fn font(&self) -> Font {
        self.font.clone()
    }

    // Note that this refers to the units per em in PDF (which is always 1000), and not the
    // units per em of the underlying font.
    pub(crate) fn units_per_em(&self) -> f32 {
        PDF_UNITS_PER_EM
    }

    #[inline]
    pub(crate) fn get_cid(&self, glyph_id: GlyphId) -> Option<u16> {
        let gid = u16::try_from(glyph_id.to_u32()).ok()?;
        let remapped = self.glyph_remapper.get(gid)?;
        Some(if self.full { gid } else { remapped })
    }

    /// Add a new glyph (if it has not already been added) and return its CID.
    #[inline]
    pub(crate) fn add_glyph(&mut self, glyph_id: GlyphId) -> Cid {
        self.is_empty = false;

        let gid = u16::try_from(glyph_id.to_u32()).unwrap();
        let new_id = self.glyph_remapper.remap(gid);
        if self.full {
            return gid;
        }

        // This means that the glyph ID has been newly assigned, and thus we need to add its width.
        if new_id as usize >= self.widths.len() {
            self.widths
                .push(self.font.advance_width(glyph_id).unwrap_or(0.0));
        }

        new_id
    }

    #[inline]
    pub(crate) fn get_codepoints(&self, cid: Cid) -> Option<&str> {
        self.cmap_entries.get(&cid).map(|s| s.0.as_str())
    }

    #[inline]
    pub(crate) fn set_codepoints(&mut self, cid: Cid, text: String, location: Option<Location>) {
        self.cmap_entries.insert(cid, (text, location));
    }

    #[inline]
    pub(crate) fn identifier(&self) -> FontIdentifier {
        FontIdentifier::Cid(CIDIdentifier(self.font.clone()))
    }

    pub(crate) fn serialize(
        &self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
    ) -> KrillaResult<()> {
        let is_glyf = self.font.font_ref().glyf().is_ok();
        let is_cff = self.font.font_ref().cff().is_ok();
        let is_cff2 = self.font.font_ref().cff2().is_ok();

        if !is_glyf && !is_cff && !is_cff2 {
            return Err(KrillaError::Font(
                self.font.clone(),
                "font is missing an outline table".to_string(),
            ));
        }

        if let Ok(os2) = self.font.font_ref().os2() {
            let rights = Embedding::new(os2.version(), os2.fs_type());
            if rights.bitmap_only() {
                return Err(KrillaError::Font(
                    self.font.clone(),
                    "font only permits embedding bitmaps, not outlines".into(),
                ));
            }
            // Keep the existing restricted-license diagnostic for page fonts.
            if rights.usage() == 2 {
                sc.register_validation_error(ValidationError::RestrictedLicense(self.font.clone()));
            }
        }

        if self.full {
            return serialize_full_font(&self.font, Some(self), sc, chunk_container, root_ref);
        }

        let (program, bbox) = subset_font(self.font.clone(), &self.glyph_remapper)?;
        let mut cmap = UnicodeCmap::new(CMAP_NAME, SYSTEM_INFO);
        // .notdef need not be mapped.
        for g in 1..self.glyph_remapper.num_gids() {
            write_cmap_entry(&self.font, self.cmap_entries.get(&g), sc, &mut cmap, g);
        }
        CidProgram {
            font: &self.font,
            program,
            bbox,
            base_font: base_font_name(&self.font, &self.glyph_remapper),
            widths: &self.widths,
            cmap,
            is_cff,
            full: false,
        }
        .serialize(sc, chunk_container, root_ref)
    }
}

/// Form editing requires the original cmap and stable glyph IDs for future input.
pub(crate) fn serialize_form_font(
    font: &Font,
    sc: &mut SerializeContext,
    chunk_container: &mut ChunkContainer,
    root_ref: Ref,
) -> KrillaResult<()> {
    serialize_full_font(font, None, sc, chunk_container, root_ref)
}

// Only TrueType supports unmodified full embedding on every target PDF
// version. CFF1 can also be embedded unmodified starting with PDF 1.6.
fn truetype_outlines<'a>(source: &skrifa::FontRef<'a>) -> Result<Glyf<'a>, &'static str> {
    if source.fvar().is_ok() || source.cff().is_ok() || source.cff2().is_ok() {
        return Err("full embedding requires a standalone, static TrueType font");
    }
    source.glyf().map_err(|_| "missing TrueType outlines")
}

// The same program can be used for page text, initial /AP and editing /DR.
// Drawn glyphs retain the actual source text, including ligatures, while the
// editing font uses a deterministic reverse cmap for future input.
fn serialize_full_font(
    font: &Font,
    drawing: Option<&CIDFont>,
    sc: &mut SerializeContext,
    chunk_container: &mut ChunkContainer,
    root_ref: Ref,
) -> KrillaResult<()> {
    let source = font.font_ref();
    let error = |message: &str| KrillaError::Font(font.clone(), message.to_owned());
    let os2 = source
        .os2()
        .map_err(|_| error("missing OS/2 embedding permissions"))?;
    let rights = Embedding::new(os2.version(), os2.fs_type());
    if drawing.is_none() && !rights.allows_editing() {
        return Err(error("font does not permit editable outline embedding"));
    }
    // A standalone OpenType CFF program with its cmap is a FontFile3
    // stream of subtype OpenType, introduced in PDF 1.6 (ISO 32000-1, Table 126).
    if source.cff().is_ok() && sc.serialize_settings().pdf_version() < PdfVersion::Pdf16 {
        return Err(error(
            "full OpenType CFF embedding requires PDF 1.6 or later",
        ));
    }
    let program = standalone::prepare(font, rights.no_subsetting()).map_err(error)?;
    let font = &program;
    let source = font.font_ref();
    let is_cff = source.cff().is_ok();
    let max_name_len = if is_cff {
        127 - 1 - IDENTITY_H.len()
    } else {
        127
    };
    let name = font
        .postscript_name()
        .filter(|n| !n.is_empty() && n.len() <= max_name_len)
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
    let mut unicode = vec![None; usize::from(count)];
    for (cp, gid) in charmap.mappings() {
        let Some(ch) = char::from_u32(cp) else {
            continue;
        };
        if matches!(cp, 0 | 0xfeff | 0xfffe | 0xffff) || gid.to_u32() == 0 {
            continue;
        }
        if let Some(slot) = unicode.get_mut(gid.to_u32() as usize) {
            slot.get_or_insert(ch);
        }
    }
    // A color font can have glyf and loca tables but store all its ink in
    // SVG or COLR. PDF readers such as PDFBox then accept input and draw
    // nothing. Check mapped glyphs only, excluding .notdef and color layers.
    if is_cff {
        if source.glyf().is_ok() {
            return Err(error("ambiguous OpenType outlines"));
        }
        let has_outline = unicode.iter().enumerate().any(|(gid, ch)| {
            ch.is_some()
                && super::outline::glyph_path(font.clone(), GlyphId::new(gid as u32)).is_some()
        });
        if !has_outline {
            return Err(error("full font has no Unicode-mapped CFF outlines"));
        }
    } else {
        let glyf = truetype_outlines(source).map_err(error)?;
        let loca = source
            .loca(None)
            .map_err(|_| error("missing glyph offsets"))?;
        if loca.len() != usize::from(count) || !loca.all_offsets_are_ascending() {
            return Err(error("invalid glyph offsets"));
        }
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
        is_cff,
        full: true,
    }
    .serialize(sc, chunk_container, root_ref)
}

// OpenType OS/2 fsType, including the version differences documented at
// https://learn.microsoft.com/en-us/typography/opentype/spec/os2#fstype
struct Embedding {
    version: u16,
    flags: u16,
}

impl Embedding {
    fn new(version: u16, flags: u16) -> Self {
        // Versions 0 and 1 assign only the four usage bits.
        let flags = if version < 2 { flags & 0x000f } else { flags };
        Self { version, flags }
    }

    fn usage(&self) -> u16 {
        self.flags & 0x000f
    }

    fn no_subsetting(&self) -> bool {
        self.flags & 0x0100 != 0
    }

    fn bitmap_only(&self) -> bool {
        self.flags & 0x0200 != 0
    }

    fn allows_editing(&self) -> bool {
        // Through v2 a combination could grant the least restrictive
        // permission. Later versions require mutually exclusive usage bits.
        let usage = self.usage();
        !self.bitmap_only()
            && (matches!(usage, 0 | 8) || (self.version <= 2 && usage & 8 != 0 && usage & 1 == 0))
    }
}

// Do not automatically select a font whose outline embedding is restricted.
// If subsetting is prohibited, prefer a later fallback over a format that
// the full font serializer cannot embed.
#[cfg(feature = "simple-text")]
pub(crate) fn can_draw_fallback(font: &Font, version: PdfVersion) -> bool {
    let source = font.font_ref();
    source.os2().map_or(true, |os2| {
        let rights = Embedding::new(os2.version(), os2.fs_type());
        !rights.bitmap_only()
            && (rights.usage() == 4 || rights.allows_editing())
            && (!rights.no_subsetting()
                || truetype_outlines(source).is_ok()
                || (version >= PdfVersion::Pdf16
                    && source.fvar().is_err()
                    && source.cff2().is_err()
                    && source.glyf().is_err()
                    && standalone::identity_cff(source).unwrap_or(false)))
    })
}

// Full drawing and editing dictionaries may have different ToUnicode maps.
// Share only their immutable, byte-for-byte identical font program.
#[derive(Hash)]
struct FullProgram(Font, Option<i32>);

impl Cacheable for FullProgram {
    fn serialize(self, sc: &mut SerializeContext, chunks: &mut ChunkContainer, id: Ref) {
        let data = self.0.font_data();
        let encoded = FilterStreamBuilder::new_from_binary_data(data.as_ref())
            .finish(&sc.serialize_settings());
        let mut chunk = sc.new_chunk();
        let mut stream = chunk.stream(id, encoded.encoded_data());
        encoded.write_filters(stream.deref_mut());
        if let Some(length) = self.1 {
            stream.pair(Name(b"Length1"), length);
        } else {
            stream.pair(Name(b"Subtype"), Name(b"OpenType"));
        }
        stream.finish();
        chunks.streams.fonts.push(chunk);
    }
}

/// Shared Type 0 font writer for subsets and complete font programs.
struct CidProgram<'a> {
    font: &'a Font,
    program: Font,
    bbox: Rect,
    base_font: String,
    widths: &'a [f32],
    cmap: UnicodeCmap<u16>,
    is_cff: bool,
    full: bool,
}

impl CidProgram<'_> {
    fn serialize(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
    ) -> KrillaResult<()> {
        let mut stream_chunk = sc.new_chunk();

        let cid_ref = sc.new_ref();
        let descriptor_ref = sc.new_ref();
        let cmap_ref = sc.new_ref();
        let cid_set_ref = sc.new_ref();
        let data_ref = if self.full {
            let length = i32::try_from(self.program.font_data().as_ref().len())
                .map_err(|_| KrillaError::Font(self.font.clone(), "full font too large".into()))?;
            sc.register_cacheable(
                chunk_container,
                FullProgram(self.program.clone(), (!self.is_cff).then_some(length)),
            )
        } else {
            sc.new_ref()
        };
        let chunk = &mut chunk_container.non_stream.fonts;

        let is_cff = self.is_cff;
        let global_bbox = self.bbox;
        let num_glyphs = self.program.num_glyphs();
        let base_font = self.base_font;
        let base_font_type0 = if is_cff {
            format!("{base_font}-{IDENTITY_H}")
        } else {
            base_font.clone()
        };

        chunk
            .type0_font(root_ref)
            .base_font(Name(base_font_type0.as_bytes()))
            .encoding_predefined(Name(IDENTITY_H.as_bytes()))
            .descendant_font(cid_ref)
            .to_unicode(cmap_ref);

        let mut cid = chunk.cid_font(cid_ref);
        cid.subtype(if is_cff {
            CidFontType::Type0
        } else {
            CidFontType::Type2
        });
        cid.base_font(Name(base_font.as_bytes()));
        cid.system_info(SYSTEM_INFO);
        cid.font_descriptor(descriptor_ref);
        cid.default_width(0.0);

        if !is_cff {
            cid.cid_to_gid_map_predefined(Name(b"Identity"));
        }

        // IN CID fonts, a upem value of 1000 is assumed for all fonts, so we need to convert.
        let to_pdf_units = |v: f32| v / self.font.units_per_em() * PDF_UNITS_PER_EM;

        let mut first = 0;
        let mut width_writer = cid.widths();
        if self.full {
            // Keep each width array below the PDF 1.x array limit.
            for group in self.widths.chunks(4096) {
                width_writer.consecutive(first as u16, group.iter().copied().map(to_pdf_units));
                first += group.len();
            }
        } else {
            for (w, group) in self.widths.group_by_key(|&w| w) {
                let end = first + group.len();
                if w != 0.0 {
                    let last = end - 1;
                    width_writer.same(first as u16, last as u16, to_pdf_units(w));
                }
                first = end;
            }
        }
        width_writer.finish();
        cid.finish();

        // PDF/A-1 requires a CIDSet for subsets. PDF 2.0 deprecates it.
        let write_cid_set =
            !self.full && !sc.serialize_settings().pdf_version().deprecates_cid_set();
        if write_cid_set {
            let cid_stream_data = {
                // It's always guaranteed by the subsetter that CIDs start from 0 and are
                // consecutive, so this encoding is very straight-forward.
                let mut bytes = vec![];
                bytes.extend([0xFFu8].repeat((num_glyphs / 8) as usize));
                let padding = num_glyphs % 8;
                if padding != 0 {
                    bytes.push(!(0xFF >> padding))
                }

                bytes
            };

            let cid_stream = FilterStreamBuilder::new_from_binary_data(&cid_stream_data)
                .finish(&sc.serialize_settings());
            let mut cid_set = stream_chunk.stream(cid_set_ref, cid_stream.encoded_data());
            cid_stream.write_filters(cid_set.deref_mut());
            cid_set.finish();
            cid_stream.finish();
        }

        let mut flags = FontFlags::empty();
        flags.set(
            FontFlags::SERIF,
            self.font
                .postscript_name()
                .is_some_and(|n| n.contains("Serif")),
        );
        flags.set(FontFlags::FIXED_PITCH, self.font.is_monospaced());
        flags.set(FontFlags::ITALIC, self.font.italic_angle() != 0.0);
        flags.insert(FontFlags::SYMBOLIC);
        if !self.full {
            flags.insert(FontFlags::SMALL_CAP);
        }

        let bbox = {
            Rect::from_ltrb(
                to_pdf_units(global_bbox.left()),
                to_pdf_units(global_bbox.top()),
                to_pdf_units(global_bbox.right()),
                to_pdf_units(global_bbox.bottom()),
            )
            .unwrap()
        }
        .to_pdf_rect();

        let italic_angle = self.font.italic_angle();
        let ascender = to_pdf_units(self.font.ascent());
        let descender = to_pdf_units(self.font.descent());
        let cap_height = self.font.cap_height().map(to_pdf_units).unwrap_or(ascender);
        let stem_v = 10.0 + 0.244 * (self.font.weight() - 50.0);

        let mut font_descriptor = chunk.font_descriptor(descriptor_ref);
        font_descriptor
            .name(Name(base_font.as_bytes()))
            .flags(flags)
            .bbox(bbox)
            .italic_angle(italic_angle)
            .ascent(ascender)
            .descent(descender)
            .cap_height(cap_height)
            .stem_v(stem_v);

        if write_cid_set {
            font_descriptor.cid_set(cid_set_ref);
        }

        if is_cff {
            font_descriptor.font_file3(data_ref);
        } else {
            font_descriptor.font_file2(data_ref);
        }

        font_descriptor.finish();

        let cmap_stream = self.cmap.finish();
        let cmap_stream =
            FilterStreamBuilder::new_from_content_stream(&cmap_stream, &sc.serialize_settings())
                .finish(&sc.serialize_settings());
        let mut cmap = stream_chunk.cmap(cmap_ref, cmap_stream.encoded_data());
        cmap_stream.write_filters(cmap.deref_mut().deref_mut());
        cmap.writing_mode(WMode::Horizontal);
        cmap.finish();

        if !self.full {
            let data = self.program.font_data();
            // A CFF subset stores just its CFF program.
            let bytes = match self.program.font_ref().data_for_tag(Cff::TAG) {
                Some(cff) => cff.as_bytes(),
                None => data.as_ref(),
            };
            let font_stream =
                FilterStreamBuilder::new_from_binary_data(bytes).finish(&sc.serialize_settings());
            let mut stream = stream_chunk.stream(data_ref, font_stream.encoded_data());
            font_stream.write_filters(stream.deref_mut());
            if is_cff {
                stream.pair(Name(b"Subtype"), Name(b"CIDFontType0C"));
            }
            stream.finish();
        }
        chunk_container.streams.fonts.push(stream_chunk);

        Ok(())
    }
}

/// Create a tag for a font subset.
pub(crate) fn subset_tag<T: Hash>(data: &T) -> String {
    const BASE: u128 = 26;
    let mut hash = stable_hash128(data);
    let mut letter = [b'A'; SUBSET_TAG_LEN];
    for l in letter.iter_mut() {
        *l = b'A' + (hash % BASE) as u8;
        hash /= BASE;
    }
    std::str::from_utf8(&letter).unwrap().to_string()
}

pub(crate) fn base_font_name<T: Hash>(font: &Font, data: &T) -> String {
    const REST_LEN: usize = SUBSET_TAG_LEN + 1 + 1 + IDENTITY_H.len();

    let postscript_name = font.postscript_name().unwrap_or("unknown");
    let max_len = 127 - REST_LEN;
    let trimmed = &postscript_name[..postscript_name.len().min(max_len)];
    let subset_tag = subset_tag(&data);

    format!("{subset_tag}+{trimmed}")
}

fn subset_program(
    font: &Font,
    glyph_remapper: &GlyphRemapper,
) -> Result<Vec<u8>, subsetter::Error> {
    let variation_coordinates = font
        .variation_coordinates()
        .iter()
        .map(|v| (subsetter::Tag::new(v.0.get()), v.1.get()))
        .collect::<Vec<_>>();
    subsetter::subset_with_variations(
        font.font_data().as_ref(),
        font.index(),
        &variation_coordinates,
        glyph_remapper,
    )
}

#[cfg_attr(feature = "comemo", comemo::memoize)]
fn subset_font(font: Font, glyph_remapper: &GlyphRemapper) -> KrillaResult<(Font, Rect)> {
    let mut bbox: Option<Rect> = None;
    let font = subset_program(&font, glyph_remapper)
        .map_err(|e| KrillaError::Font(font.clone(), format!("failed to subset font: {e}")))
        .and_then(|data| {
            Font::new(Arc::new(data).into(), 0).ok_or(KrillaError::Font(
                font.clone(),
                "failed to subset font".to_string(),
            ))
        })?;

    let global_bbox = font.bbox();

    for g in 0..font.num_glyphs() {
        if let Some(path_bbox) = compute_bbox(&font, skrifa::GlyphId::new(g)) {
            bbox = bbox
                .map(|mut r| {
                    r.expand(&path_bbox);
                    r
                })
                .or(Some(path_bbox));
        }
    }

    Ok((font, bbox.unwrap_or(global_bbox)))
}

#[cfg_attr(feature = "comemo", comemo::memoize)]
fn compute_bbox(font: &Font, glyph: skrifa::GlyphId) -> Option<Rect> {
    let outline_glyphs = font.outline_glyphs();

    if let Some(outline_glyph) = outline_glyphs.get(glyph) {
        let mut glyph_builder = OutlineBuilder::new();
        let _ = outline_glyph.draw(
            DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
            &mut glyph_builder,
        );
        glyph_builder.finish().map(|p| Rect::from_tsp(p.bounds()))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::Embedding;

    #[test]
    fn editable_embedding_permissions() {
        for version in 0..=5 {
            for flags in [0, 0x0008, 0x0100, 0x0108] {
                assert!(Embedding::new(version, flags).allows_editing());
            }
            for flags in [0x0001, 0x0002, 0x0004, 0x0006, 0x0104] {
                assert!(!Embedding::new(version, flags).allows_editing());
            }
            for flags in [0x000a, 0x000c, 0x000e] {
                assert_eq!(
                    Embedding::new(version, flags).allows_editing(),
                    version <= 2
                );
            }
            assert_eq!(
                Embedding::new(version, 0x0108).no_subsetting(),
                version >= 2
            );
            assert_eq!(
                Embedding::new(version, 0x0208).allows_editing(),
                version < 2
            );
        }
    }
}

//! Large variable-text values (ISO 32000-1 §§7.9.3, 12.7.4.3).

use pdf_writer::{writers::Field, Chunk, Name, Ref, Str, TextStr};

use crate::configure::PdfVersion;
use crate::error::{KrillaError, KrillaResult};
use crate::serialize::SerializeContext;
use crate::stream::FilterStreamBuilder;

const MAX_INLINE_BYTES: usize = 32767;

// Match pdf_writer::TextStr, including the two-byte BOM for UTF-16BE.
pub(super) fn inline(text: &str) -> bool {
    if text.bytes().all(|b| matches!(b, 32..=126)) {
        text.len() <= MAX_INLINE_BYTES
    } else {
        text.encode_utf16()
            .nth((MAX_INLINE_BYTES - 2) / 2)
            .is_none()
    }
}

pub(super) fn check(version: PdfVersion, text: &str) -> KrillaResult<()> {
    if version < PdfVersion::Pdf15 && !inline(text) {
        return Err(KrillaError::InvalidTextAppearance(
            "text values above 32767 encoded bytes require PDF 1.5 or later",
        ));
    }
    Ok(())
}

fn utf16be(value: &str) -> Vec<u8> {
    std::iter::once(0xfeff)
        .chain(value.encode_utf16())
        .flat_map(u16::to_be_bytes)
        .collect()
}

pub(super) fn prepare(value: &str, sc: &mut SerializeContext, streams: &mut Chunk) -> Option<Ref> {
    if inline(value) {
        return None;
    }
    let id = sc.new_ref();
    let data = utf16be(value);
    let data = FilterStreamBuilder::binary_text(&data, &sc.serialize_settings());
    data.write_filters(streams.stream(id, data.encoded_data()));
    Some(id)
}

pub(super) fn write(field: &mut Field<'_>, key: Name<'_>, value: &str, stream: Option<Ref>) {
    if let Some(id) = stream {
        field.pair(key, id);
    } else if value.len() > MAX_INLINE_BYTES {
        // TextStr records UTF-8 length for validation. A shorter UTF-16BE
        // encoding can still fit inline, so register its actual byte count.
        field.pair(key, Str(&utf16be(value)));
    } else {
        field.pair(key, TextStr(value));
    }
}

#[derive(Default)]
pub(crate) struct Prepared {
    pub(super) value: Option<Ref>,
    pub(super) reset: Option<Ref>,
    pub(super) rich: Option<Ref>,
}

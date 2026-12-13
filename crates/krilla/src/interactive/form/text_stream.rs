//! Large variable-text values (ISO 32000-1 §§7.9.3, 12.7.4.3).
use super::*;
use crate::stream::FilterStreamBuilder;
use pdf_writer::{writers::Field, Chunk, Name};

// Match pdf_writer::TextStr, including the two-byte BOM for UTF-16BE.
fn inline(text: &str) -> bool {
    if text.bytes().all(|b| matches!(b, 32..=126)) {
        text.len() <= 32767
    } else {
        text.encode_utf16().nth(16382).is_none()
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

pub(super) fn prepare(value: &str, sc: &mut SerializeContext, streams: &mut Chunk) -> Option<Ref> {
    if inline(value) {
        return None;
    }
    let id = sc.new_ref();
    let data: Vec<_> = std::iter::once(0xfeff)
        .chain(value.encode_utf16())
        .flat_map(u16::to_be_bytes)
        .collect();
    let data = FilterStreamBuilder::binary_text(&data, &sc.serialize_settings());
    data.write_filters(streams.stream(id, data.encoded_data()));
    Some(id)
}

pub(super) fn write(field: &mut Field<'_>, key: Name<'_>, value: &str, stream: Option<Ref>) {
    if let Some(id) = stream {
        field.pair(key, id);
    } else {
        field.pair(key, TextStr(value));
    }
}

#[derive(Default)]
pub(crate) struct Prepared {
    pub(super) value: Option<Ref>,
    pub(super) reset: Option<Ref>,
    pub(super) rich: Option<(String, Option<Ref>)>,
}

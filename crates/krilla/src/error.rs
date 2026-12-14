//! Error handling.
//!
//! There are a lot of things that can go wrong when writing a PDF, like for example when
//! invalid fonts are provided. This module provides the basic error types krilla uses.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use crate::configure::ValidationReport;
#[cfg(feature = "raster-images")]
use crate::graphics::image::Image;
use crate::interchange::metadata::xmp::XmpError;
#[cfg(feature = "pdf")]
use crate::pdf::{PdfDocument, PdfError};
use crate::surface::Location;
use crate::tagging::TagId;
use crate::text::{Font, StandardFont};

/// A wrapper type for krilla errors.
pub type KrillaResult<T> = Result<T, KrillaError>;

/// An error in krilla.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum KrillaError {
    /// A JavaScript stream exceeds the supported byte length.
    ScriptTooLong(usize),
    /// Invalid widget presentation settings or field association.
    InvalidWidget(&'static str),
    /// The selected PDF version cannot declare this reader capability.
    UnsupportedRequirement(crate::DocumentRequirement),
    /// Invalid reader capability options or unresolved handler reference.
    InvalidRequirement(&'static str),
    /// An import-data action has an unusable FDF file specification.
    InvalidImportData(&'static str),
    /// A choice field or radio group has an invalid selection, default or flag.
    InvalidChoice(String),
    /// A field or group has an empty, dotted or duplicate partial name.
    InvalidFieldName(String),
    /// A non-terminal field has no children and therefore no field type.
    EmptyFieldGroup(String),
    /// A field group default targets an unknown group or an incompatible field.
    InvalidFieldDefaults(String),
    /// A typed JavaScript helper received an invalid argument.
    InvalidScriptArgument(&'static str),
    /// A submit-form URL or option is invalid for this document.
    InvalidSubmitForm(&'static str),
    /// A form action refers to an unknown field or group.
    UnknownActionField(String),
    /// The calculation order is invalid or incomplete.
    InvalidCalculationOrder(String),
    /// Invalid text field settings or an unusable text appearance.
    InvalidTextAppearance(&'static str),
    /// An error while attempting to embed a font.
    Font(Font, String),
    /// A list of validation errors. Can only occur if you configure a validator in
    /// the [`SerializeSettings`] and export with [`Document::finish`].
    ///
    /// [`SerializeSettings`]: crate::SerializeSettings
    /// [`Document::finish`]: crate::Document::finish
    Validation(ValidationReport),
    /// A hard limit of the selected PDF version was exceeded.
    Limit(LimitError),
    /// The same destination name has been associated with two different destinations,
    /// which is prohibited.
    DuplicateNamedDestination(Arc<String>),
    /// An annotation does not have exactly one parent in the tag tree.
    InvalidAnnotationTag {
        /// Zero-based index of the page.
        page_index: usize,
        /// Zero-based index of the annotation on this page.
        annotation_index: usize,
        /// Why the tag association failed.
        reason: &'static str,
    },
    /// A duplicate [`Tag::id`] was provided.
    ///
    /// [`Tag::id`]: crate::interchange::tagging::Tag::id
    DuplicateTagId(TagId, Option<Location>),
    /// A [`TagId`] was not found in the [`TagTree`].
    ///
    /// [`TagTree`]: crate::interchange::tagging::TagTree
    UnknownTagId(TagId, Option<Location>),
    /// An invalid set of custom XMP properties was provided in the
    /// [`Metadata`].
    ///
    /// [`Metadata`]: crate::metadata::Metadata
    Xmp(XmpError),
    /// An image couldn't be processed properly.
    ///
    /// The third argument contains the error message.
    #[cfg(feature = "raster-images")]
    Image(Image, Option<Location>, String),
    /// An embedded PDF document couldn't be processed properly.
    #[cfg(feature = "pdf")]
    Pdf(PdfDocument, PdfError, Option<Location>),
    /// A sixteen bit image was used, even though it isn't
    /// supported by the used PDF version (only available in PDF 1.5+).
    #[cfg(feature = "raster-images")]
    SixteenBitImage(Image, Option<Location>),
    /// A standard font was used in PDF 2.0, which krilla doesn't support yet.
    StandardFont(StandardFont),
}

impl Display for KrillaError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            KrillaError::ScriptTooLong(len) => {
                write!(
                    f,
                    "script stream exceeds the supported length ({len} bytes)"
                )
            }
            KrillaError::InvalidScriptArgument(reason) => {
                write!(f, "invalid script argument: {reason}")
            }
            KrillaError::InvalidSubmitForm(reason) => {
                write!(f, "invalid submit-form action: {reason}")
            }
            KrillaError::UnsupportedRequirement(requirement) => write!(
                f,
                "document requirement {requirement:?} is unavailable in this PDF version"
            ),
            KrillaError::InvalidRequirement(reason) => {
                write!(f, "invalid document requirement: {reason}")
            }
            KrillaError::InvalidImportData(reason) => {
                write!(f, "invalid import-data action: {reason}")
            }
            KrillaError::InvalidWidget(reason) => write!(f, "invalid widget: {reason}"),
            KrillaError::InvalidChoice(reason) => {
                write!(f, "invalid form choice: {reason}")
            }
            KrillaError::InvalidFieldDefaults(path) => {
                write!(
                    f,
                    "unknown group or incompatible field defaults at {path:?}"
                )
            }
            KrillaError::EmptyFieldGroup(path) => write!(f, "empty field group {path:?}"),
            KrillaError::InvalidFieldName(path) => {
                write!(f, "invalid or ambiguous field name {path:?}")
            }
            KrillaError::UnknownActionField(path) => {
                write!(f, "unknown form action target {path:?}")
            }
            KrillaError::InvalidCalculationOrder(reason) => {
                write!(f, "invalid form calculation order: {reason}")
            }
            KrillaError::InvalidTextAppearance(reason) => {
                write!(f, "invalid text appearance: {reason}")
            }
            KrillaError::Font(font, message) => match font.postscript_name() {
                Some(name) => write!(f, "failed to embed font {name}: {message}"),
                None => write!(f, "failed to embed font: {message}"),
            },
            KrillaError::Validation(errors) => {
                let count = errors.len();
                write!(
                    f,
                    "validation failed with {count} {}",
                    if count == 1 { "error" } else { "errors" }
                )
            }
            KrillaError::Limit(error) => write!(f, "PDF version limit exceeded: {error}"),
            KrillaError::DuplicateNamedDestination(name) => {
                write!(f, "duplicate named destination: {name}")
            }
            KrillaError::InvalidAnnotationTag {
                page_index,
                annotation_index,
                reason,
            } => {
                write!(
                    f,
                    "invalid tag for annotation {} on page {}: {reason}",
                    annotation_index + 1,
                    page_index + 1
                )
            }
            KrillaError::DuplicateTagId(id, location) => {
                write!(f, "duplicate tag id {id:?}")?;
                write_location(f, *location)
            }
            KrillaError::UnknownTagId(id, location) => {
                write!(f, "unknown tag id {id:?}")?;
                write_location(f, *location)
            }
            KrillaError::Xmp(error) => {
                write!(f, "invalid custom XMP metadata: {error}")
            }
            #[cfg(feature = "raster-images")]
            KrillaError::Image(_, location, message) => {
                write!(f, "failed to process image")?;
                write_location(f, *location)?;
                write!(f, ": {message}")
            }
            #[cfg(feature = "pdf")]
            KrillaError::Pdf(_, error, location) => {
                write!(f, "failed to process embedded PDF")?;
                write_location(f, *location)?;
                write!(f, ": {error}")
            }
            #[cfg(feature = "raster-images")]
            KrillaError::SixteenBitImage(_, location) => {
                write!(
                    f,
                    "sixteen bit images require PDF 1.5 or newer, but the selected PDF version does not support them"
                )?;
                write_location(f, *location)
            }
            KrillaError::StandardFont(font) => write!(
                f,
                "krilla doesn't support the standard font {} in PDF 2.0",
                font.base_font()
            ),
        }
    }
}

impl Error for KrillaError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            KrillaError::Limit(error) => Some(error),
            KrillaError::Xmp(error) => Some(error),
            #[cfg(feature = "pdf")]
            KrillaError::Pdf(_, error, _) => Some(error),
            _ => None,
        }
    }
}

/// A limit imposed by the selected PDF version.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum LimitError {
    /// A float exceeded the maximum allowed size for the PDF version.
    TooLargeFloat,
    /// An array exceeded the maximum allowed length for the PDF version.
    TooLongArray,
    /// A dictionary exceeded the maximum allowed number of entries for the PDF version.
    TooLongDictionary,
}

impl Display for LimitError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            LimitError::TooLargeFloat => write!(f, "a float exceeded the maximum allowed size"),
            LimitError::TooLongArray => write!(f, "an array exceeded the maximum allowed length"),
            LimitError::TooLongDictionary => {
                write!(
                    f,
                    "a dictionary exceeded the maximum allowed number of entries"
                )
            }
        }
    }
}

impl Error for LimitError {}

fn write_location(f: &mut Formatter<'_>, location: Option<Location>) -> fmt::Result {
    if let Some(location) = location {
        write!(f, " at location {location}")
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::{KrillaError, LimitError};

    #[test]
    fn krilla_error_implements_error() {
        let error = KrillaError::Limit(LimitError::TooLongArray);

        assert_eq!(
            error.to_string(),
            "PDF version limit exceeded: an array exceeded the maximum allowed length"
        );
        assert!(error.source().is_some());
    }
}

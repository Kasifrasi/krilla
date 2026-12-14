//! Developer extensions as PDF 2.0 requirement versions.

use std::collections::HashSet;

use pdf_writer::{Dict, Name, Str, TextStr};

use super::{Document, DocumentRequirement};
use crate::action::encode_url;
use crate::configure::PdfVersion;
use crate::error::{KrillaError::InvalidRequirement, KrillaResult};

/// A developer extension required for a reader capability.
///
/// See ISO 32000-2, Tables 48, 49 and 273. Supply the registered prefix
/// and exact values from the extension specification. Krilla checks their
/// representation without consulting the registry or fetching documentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequirementExtension {
    /// Registered four-byte developer prefix, such as `ISO_`.
    pub prefix: String,
    /// The PDF version extended by this specification (1.7 or 2.0).
    pub base_version: PdfVersion,
    /// Integer assigned by the developer.
    pub level: i32,
    /// Absolute documentation URL, required by the correction to Table 49.
    pub url: String,
    /// Optional revision text, required by some extension specifications.
    pub revision: Option<String>,
}

impl Document {
    /// Declare a capability and replace its minimum version with an extensions
    /// dictionary (`/V`, PDF 2.0). An empty list clears the minimum version.
    ///
    /// All versions must share one registered developer prefix.
    /// The penalty and handlers set by [`Self::set_requirement_options`] are
    /// retained. This specifies required reader support only. It does not
    /// declare catalog extensions or change the output PDF version.
    pub fn set_requirement_extensions(
        &mut self,
        requirement: DocumentRequirement,
        extensions: Vec<RequirementExtension>,
    ) {
        let (options, previous) = self
            .chunk_container
            .requirements
            .entry(requirement)
            .or_default();
        options.version = None;
        *previous = extensions;
    }
}

impl RequirementExtension {
    pub(crate) fn write_all(extensions: &[Self], mut dict: Dict<'_>) -> KrillaResult<()> {
        // A requirement version is more restrictive than the catalog's
        // extensions dictionary. Its only key is the vendor prefix (12.11.4).
        let Some(first) = extensions.first() else {
            return Err(InvalidRequirement("missing extension version"));
        };
        let prefix = first.prefix.as_str();
        if prefix.len() != 4 || !prefix.bytes().all(|b| b.is_ascii_graphic()) || prefix == "Type" {
            return Err(InvalidRequirement("invalid developer extension prefix"));
        }
        let mut seen = HashSet::new();
        for ext in extensions {
            if ext.prefix != prefix {
                return Err(InvalidRequirement(
                    "mixed developer prefixes in a requirement",
                ));
            }
            if !seen.insert((ext.base_version, ext.level, &ext.revision)) {
                return Err(InvalidRequirement("duplicate developer extension version"));
            }
        }
        let value = dict.insert(Name(prefix.as_bytes()));
        if extensions.len() == 1 {
            first.write(value.dict())?;
        } else {
            let mut array = value.array();
            for entry in extensions {
                entry.write(array.push().dict())?;
            }
        }
        Ok(())
    }

    fn write(&self, mut dict: Dict<'_>) -> KrillaResult<()> {
        let version = match self.base_version {
            PdfVersion::Pdf17 => Name(b"1.7"),
            PdfVersion::Pdf20 => Name(b"2.0"),
            _ => {
                return Err(InvalidRequirement(
                    "extension base version must be PDF 1.7 or 2.0",
                ))
            }
        };
        let url = encode_url(&self.url).map_err(InvalidRequirement)?;
        dict.pair(Name(b"Type"), Name(b"DeveloperExtensions"))
            .pair(Name(b"BaseVersion"), version)
            .pair(Name(b"ExtensionLevel"), self.level)
            .pair(Name(b"URL"), Str(url.as_bytes()));
        if let Some(revision) = &self.revision {
            dict.pair(Name(b"ExtensionRevision"), TextStr(revision));
        }
        Ok(())
    }
}

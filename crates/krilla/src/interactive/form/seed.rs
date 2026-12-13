//! Constraints for a future signer (ISO 32000-1, §12.7.4.5).
use super::*;
use pdf_writer::{Name, Str};

/// A SHA-2 digest offered to the signing application.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignatureDigest {
    /// SHA-256.
    Sha256,
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
}

/// Detached signature encodings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignatureEncoding {
    /// adbe.pkcs7.detached.
    Pkcs7,
    /// ETSI.CAdES.detached (PDF 2.0 without extensions).
    Cades,
}

/// Signing preferences for an unsigned field. These are instructions for a
/// signing application. Krilla does not create or validate any signatures.
/// A required condition must be met by the signer. Each list replaces the
/// previous list of the same kind. Export checks the final configuration.
#[derive(Clone, Debug, Default)]
pub struct SignatureSeed {
    reasons: Option<(Vec<String>, bool)>,
    digests: Option<(Vec<SignatureDigest>, bool)>,
    encodings: Option<(Vec<SignatureEncoding>, bool)>,
    key_usage: Option<(Vec<String>, bool)>,
}

impl SignatureSeed {
    /// Start a seed dictionary. Add at least one preference.
    pub fn new() -> Self {
        Self::default()
    }

    /// Offer signing reasons. A single period disallows a reason
    /// when the constraint is required.
    pub fn with_reasons(mut self, reasons: Vec<String>, required: bool) -> Self {
        self.reasons = Some((reasons, required));
        self
    }

    /// Specify the set of acceptable digest algorithms. Order has no significance.
    pub fn with_digests(mut self, digests: Vec<SignatureDigest>, required: bool) -> Self {
        self.digests = Some((digests, required));
        self
    }

    /// Offer detached signature formats in order of preference.
    pub fn with_encodings(mut self, encodings: Vec<SignatureEncoding>, required: bool) -> Self {
        self.encodings = Some((encodings, required));
        self
    }

    /// Accept signing certificates matching one of the key-usage patterns.
    /// Each pattern uses one to nine characters in X.509 keyUsage order.
    /// Use 1 for set, 0 for clear and X for either. For example, "1" requires
    /// digitalSignature, while "X1" requires contentCommitment.
    pub fn with_key_usage(mut self, patterns: Vec<String>, required: bool) -> Self {
        self.key_usage = Some((patterns, required));
        self
    }

    pub(super) fn validate(&self, version: PdfVersion) -> KrillaResult<()> {
        use KrillaError::InvalidWidget;
        if version < PdfVersion::Pdf17 {
            return Err(InvalidWidget("signature seed constraints require PDF 1.7"));
        }
        if self.reasons.is_none()
            && self.digests.is_none()
            && self.encodings.is_none()
            && self.key_usage.is_none()
        {
            return Err(InvalidWidget("empty signature seed"));
        }
        if let Some((reasons, _)) = &self.reasons {
            if reasons.is_empty()
                || (reasons.iter().any(String::is_empty)
                    || reasons.len() > 1 && reasons.iter().any(|r| r == "."))
            {
                return Err(InvalidWidget("invalid signature reasons"));
            }
        }
        if let Some((digests, _)) = &self.digests {
            if digests.is_empty() {
                return Err(InvalidWidget("empty digest list"));
            }
        }
        if let Some((encodings, _)) = &self.encodings {
            if encodings.is_empty() {
                return Err(InvalidWidget("empty signature encoding list"));
            }
            if version < PdfVersion::Pdf20 && encodings.contains(&SignatureEncoding::Cades) {
                return Err(InvalidWidget("CAdES seed requires PDF 2.0"));
            }
        }
        if let Some((patterns, _)) = &self.key_usage {
            if patterns.is_empty()
                || patterns.iter().any(|s| {
                    !(1..=9).contains(&s.len())
                        || !s.bytes().all(|c| matches!(c, b'0' | b'1' | b'X'))
                })
            {
                return Err(InvalidWidget("invalid certificate key usage"));
            }
        }
        Ok(())
    }

    pub(super) fn write(&self, id: Ref, chunks: &mut ChunkContainer) {
        let mut seed = chunks.non_stream.fields.indirect(id).dict();
        seed.pair(Name(b"Type"), Name(b"SV"));
        let mut flags = 0;
        if let Some((encodings, required)) = &self.encodings {
            flags |= i32::from(*required) << 1;
            seed.insert(Name(b"SubFilter"))
                .array()
                .items(encodings.iter().map(|s| match s {
                    SignatureEncoding::Pkcs7 => Name(b"adbe.pkcs7.detached"),
                    SignatureEncoding::Cades => Name(b"ETSI.CAdES.detached"),
                }));
        }
        if let Some((reasons, required)) = &self.reasons {
            flags |= i32::from(*required) << 3;
            seed.insert(Name(b"Reasons"))
                .array()
                .items(reasons.iter().map(|s| TextStr(s)));
        }
        if let Some((digests, required)) = &self.digests {
            flags |= i32::from(*required) << 6;
            seed.insert(Name(b"DigestMethod"))
                .array()
                .items(digests.iter().map(|d| match d {
                    SignatureDigest::Sha256 => Name(b"SHA256"),
                    SignatureDigest::Sha384 => Name(b"SHA384"),
                    SignatureDigest::Sha512 => Name(b"SHA512"),
                }));
        }
        if let Some((patterns, required)) = &self.key_usage {
            let mut cert = seed.insert(Name(b"Cert")).dict();
            cert.pair(Name(b"Type"), Name(b"SVCert"));
            cert.pair(Name(b"Ff"), i32::from(*required) << 5);
            cert.insert(Name(b"KeyUsage"))
                .array()
                .items(patterns.iter().map(|s| Str(s.as_bytes())));
        }
        seed.pair(Name(b"Ff"), flags);
    }
}

impl FormField<kind::Signature> {
    /// Set preferences for a future signer, independently of field locking.
    /// Requires PDF 1.7 or later. Pass None to remove the dictionary.
    pub fn set_seed(&mut self, seed: Option<SignatureSeed>) {
        self.kind.seed = seed.map(Box::new);
    }

    /// Set preferences for a future signer. See [Self::set_seed].
    pub fn with_seed(mut self, seed: Option<SignatureSeed>) -> Self {
        self.set_seed(seed);
        self
    }
}

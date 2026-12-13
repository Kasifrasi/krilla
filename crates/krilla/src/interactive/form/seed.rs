//! Constraints for a future signer (ISO 32000-1, §12.7.4.5 and 32000-2, §12.7.5.5).
use super::*;
use pdf_writer::{Name, Str};

/// A digest offered to the signing application.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignatureDigest {
    /// Legacy SHA-1 (PDF 1.7 only). Prefer SHA-2 for new signatures.
    Sha1,
    /// SHA-256.
    Sha256,
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
    /// RIPEMD-160.
    Ripemd160,
}

/// Hash algorithm for a PDF 2.0 signature policy. Independent of the
/// [signature digest](SignatureDigest) chosen by the future signer.
#[cfg(feature = "signature-policy")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyHash {
    /// SHA-256.
    Sha256,
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
}

/// Signature subfilters offered to the signing application.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignatureEncoding {
    /// adbe.pkcs7.detached.
    Pkcs7,
    /// Legacy adbe.pkcs7.sha1 (through PDF 1.7).
    Pkcs7Sha1,
    /// Legacy adbe.x509.rsa_sha1 (through PDF 1.7).
    X509RsaSha1,
    /// ETSI.CAdES.detached (PDF 2.0 without extensions).
    Cades,
    /// ETSI.RFC3161 document timestamp (PDF 2.0). Incompatible with an
    /// explicit [SignatureType]. For a timestamp on a regular signature,
    /// use [SignatureSeed::with_timestamp] instead.
    Rfc3161,
}

impl SignatureEncoding {
    fn pdf_name(self) -> &'static str {
        match self {
            Self::Pkcs7 => "adbe.pkcs7.detached",
            Self::Pkcs7Sha1 => "adbe.pkcs7.sha1",
            Self::X509RsaSha1 => "adbe.x509.rsa_sha1",
            Self::Cades => "ETSI.CAdES.detached",
            Self::Rfc3161 => "ETSI.RFC3161",
        }
    }
}

/// Representation of `/SignaturePolicyHashAlgorithm` agreed with the signer.
/// PDF 2.0 Table 238 references Table 260, in which several hash algorithms
/// share a subfilter. Neither convention changes the bytes being hashed.
#[cfg(feature = "signature-policy")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyHashName {
    /// Write the digest name directly, such as `/SHA256`.
    Digest,
    /// Write a Table 260 subfilter name, as expected by the Arlington model.
    /// The policy or the signer must separately identify the hash algorithm.
    /// PDF 2.0 disallows the two deprecated SHA-1 encodings here.
    SubFilter(SignatureEncoding),
}

/// Minimum seed dictionary capability of a signing application.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SeedVersion {
    /// Understand PDF 1.5 seed entries.
    Pdf15 = 1,
    /// Understand entries through PDF 1.7.
    Pdf17 = 2,
    /// Understand entries through PDF 2.0.
    Pdf20 = 3,
}

/// Type of signature to request from a future signer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SignatureType {
    /// An approval signature.
    Approval,
    /// A certification signature with the specified DocMDP permissions.
    Certification(kind::SignaturePermissions),
}

/// Document locking preference in the signing dialog (PDF 2.0).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentLock {
    /// Lock the document after signing.
    Lock,
    /// Leave the document unlocked.
    Unlock,
    /// Let the signing application decide.
    Auto,
}

/// Signing preferences for an unsigned field. These are instructions for a
/// signing application. Krilla does not create or validate any signatures.
/// A required condition must be met by the signer. Each list replaces the
/// previous list of the same kind. Export checks the final configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignatureSeed {
    handler: Option<(String, bool)>,
    parser: Option<(SeedVersion, bool)>,
    signature_type: Option<SignatureType>,
    timestamp: Option<(String, bool)>,
    attestations: Option<(Vec<String>, bool)>,
    revocation_info: Option<(bool, bool)>,
    lock_document: Option<(DocumentLock, bool)>,
    appearance_filter: Option<(String, bool)>,
    reasons: Option<(Vec<String>, bool)>,
    digests: Option<(Vec<SignatureDigest>, bool)>,
    encodings: Option<(Vec<SignatureEncoding>, bool)>,
    cert: CertificateSeed,
}

impl SignatureSeed {
    /// Start a seed dictionary. Add at least one preference.
    pub fn new() -> Self {
        Self::default()
    }

    /// Specify a signature handler by its PDF name, excluding the leading slash.
    /// The caller must supply a handler name that follows ISO 32000 Annex E.
    /// Krilla does not check the registration of developer prefixes.
    pub fn with_handler(mut self, handler: String, required: bool) -> Self {
        self.handler = Some((handler, required));
        self
    }

    /// Specify the minimum seed dictionary capability of the signing application.
    pub fn with_parser_version(mut self, version: SeedVersion, required: bool) -> Self {
        self.parser = Some((version, required));
        self
    }

    /// Request an approval or certification signature (PDF 1.6 or later).
    pub fn with_signature_type(mut self, signature_type: SignatureType) -> Self {
        self.signature_type = Some(signature_type);
        self
    }

    /// Specify an ASCII URL for an RFC 3161 timestamp service (PDF 1.6 or later).
    /// The signing application contacts the server when signing.
    pub fn with_timestamp(mut self, url: String, required: bool) -> Self {
        self.timestamp = Some((url, required));
        self
    }

    /// Offer legal content attestations to the signer (PDF 1.6 or later).
    pub fn with_legal_attestations(mut self, texts: Vec<String>, required: bool) -> Self {
        self.attestations = Some((texts, required));
        self
    }

    /// Request revocation checks and inclusion of the results in the signature
    /// value (PDF 1.7 or later). Only PKCS#7 supports this option here.
    pub fn with_revocation_info(mut self, include: bool, required: bool) -> Self {
        self.revocation_info = Some((include, required));
        self
    }

    /// Specify a document locking preference, independent of field locks (PDF 2.0).
    pub fn with_document_lock(mut self, lock: DocumentLock, required: bool) -> Self {
        self.lock_document = Some((lock, required));
        self
    }

    /// Name the appearance to use when signing (PDF 2.0).
    pub fn with_appearance_filter(mut self, name: String, required: bool) -> Self {
        self.appearance_filter = Some((name, required));
        self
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

    /// Offer signature formats in order of preference.
    pub fn with_encodings(mut self, encodings: Vec<SignatureEncoding>, required: bool) -> Self {
        self.encodings = Some((encodings, required));
        self
    }

    /// Offer acceptable DER-encoded X.509 signer certificates. The caller
    /// provides the complete certificate bytes. Krilla does not parse them.
    pub fn with_subject_certificates(mut self, certificates: Vec<Vec<u8>>, required: bool) -> Self {
        self.cert.subject = Some((certificates, required));
        self
    }

    /// Offer DER-encoded X.509 certificates of acceptable issuers.
    /// The caller is responsible for certificate validity.
    pub fn with_issuer_certificates(mut self, certificates: Vec<Vec<u8>>, required: bool) -> Self {
        self.cert.issuer = Some((certificates, required));
        self
    }

    /// Specify dotted-decimal certificate policy identifiers. This requires
    /// [issuer certificates](Self::with_issuer_certificates).
    pub fn with_certificate_policies(mut self, oids: Vec<String>, required: bool) -> Self {
        self.cert.policies = Some((oids, required));
        self
    }

    /// Specify a signature policy by its dotted-decimal OID (PDF 2.0).
    /// This is independent of the issuer's certificate policies. Pass an
    /// empty list to omit the commitment types, a single empty string to
    /// allow all types defined by the policy, or a list of ASCII identifiers.
    /// Replaces the entire policy, clearing any previous policy hash.
    pub fn with_signature_policy(mut self, oid: String, commitment_types: Vec<String>) -> Self {
        self.cert.signature_policy = Some(SignaturePolicy {
            oid,
            commitment_types,
            hash: None,
        });
        self
    }

    /// Compute the hash of a PDF 2.0 signature policy and replace the
    /// [policy and its commitments](Self::with_signature_policy).
    ///
    /// Supply exactly the octets defined by the policy specification for
    /// CAdES `sigPolicyHash` (ETSI EN 319 122-1, §5.2.9). Apply any required
    /// canonicalization first. The bytes are hashed verbatim and are neither
    /// retained nor embedded. This does not sign the PDF.
    ///
    /// Choose the hash function and its [PDF representation](PolicyHashName)
    /// independently. This choice does not modify the signer's seed preferences.
    /// For other algorithm names or a digest computed by an external
    /// provider, use [Self::with_hashed_signature_policy].
    #[cfg(feature = "signature-policy")]
    pub fn with_signature_policy_bytes(
        self,
        oid: String,
        commitment_types: Vec<String>,
        algorithm: PolicyHash,
        representation: PolicyHashName,
        policy: &[u8],
    ) -> KrillaResult<Self> {
        use sha2::{Digest, Sha256, Sha384, Sha512};

        if policy.is_empty() {
            return Err(KrillaError::InvalidWidget("empty signature policy data"));
        }
        let (name, digest) = match algorithm {
            PolicyHash::Sha256 => ("SHA256", Sha256::digest(policy).to_vec()),
            PolicyHash::Sha384 => ("SHA384", Sha384::digest(policy).to_vec()),
            PolicyHash::Sha512 => ("SHA512", Sha512::digest(policy).to_vec()),
        };
        let name = match representation {
            PolicyHashName::Digest => name,
            PolicyHashName::SubFilter(
                SignatureEncoding::Pkcs7Sha1 | SignatureEncoding::X509RsaSha1,
            ) => {
                return Err(KrillaError::InvalidWidget(
                    "deprecated signature policy subfilter",
                ));
            }
            PolicyHashName::SubFilter(encoding) => encoding.pdf_name(),
        };
        Ok(self.with_hashed_signature_policy(oid, commitment_types, name.into(), digest))
    }

    /// Replace the [signature policy](Self::with_signature_policy) and include
    /// its precomputed digest (PDF 2.0, ISO 32000-2 Table 238).
    ///
    /// Supply the algorithm's PDF name without a leading slash as agreed with
    /// the signing application, and the raw digest bytes. The table refers to
    /// signature subfilters for the spelling of algorithm names. Krilla writes
    /// the supplied name without inferring one from the signing preferences.
    /// Krilla checks byte lengths for the PDF digest names it recognizes.
    /// The optional `signature-policy` feature also provides
    /// `with_signature_policy_bytes` to compute SHA-2 digests in Krilla.
    pub fn with_hashed_signature_policy(
        mut self,
        oid: String,
        commitment_types: Vec<String>,
        algorithm: String,
        digest: Vec<u8>,
    ) -> Self {
        self.cert.signature_policy = Some(SignaturePolicy {
            oid,
            commitment_types,
            hash: Some((algorithm, digest)),
        });
        self
    }

    /// Specify subject distinguished names (PDF 1.7 or later). Each attribute
    /// of every dictionary must match when the constraint is required.
    /// Use attribute names such as `CN` or dotted-decimal OIDs such as `2.5.4.3`.
    /// The caller is responsible for choosing recognized attribute identifiers.
    pub fn with_subject_names(
        mut self,
        names: Vec<BTreeMap<String, String>>,
        required: bool,
    ) -> Self {
        self.cert.names = Some((names, required));
        self
    }

    /// Supply an ASCII credential enrollment URL. The default browser handler
    /// ignores the required bit. Only a custom handler (PDF 1.7+) can require it.
    /// The caller must supply custom names in accordance with ISO 32000 Annex E.
    /// Krilla does not check the registration of developer prefixes.
    pub fn with_certificate_url(
        mut self,
        url: String,
        handler: Option<String>,
        required: bool,
    ) -> Self {
        self.cert.url = Some(((url, handler), required));
        self
    }

    /// Accept signing certificates matching one of the key-usage patterns.
    /// Each pattern uses one to nine characters in X.509 keyUsage order.
    /// Use 1 for set, 0 for clear and X for either. For example, "1" requires
    /// digitalSignature, while "X1" requires contentCommitment.
    pub fn with_key_usage(mut self, patterns: Vec<String>, required: bool) -> Self {
        self.cert.key_usage = Some((patterns, required));
        self
    }

    // ISO 32000-2 Table 237. TimeStamp and Cert carry independent flags.
    fn flags(&self) -> i32 {
        required(&self.handler)
            | required(&self.encodings) << 1
            | required(&self.parser) << 2
            | required(&self.reasons) << 3
            | required(&self.attestations) << 4
            | required(&self.revocation_info) << 5
            | required(&self.digests) << 6
            | required(&self.lock_document) << 7
            | required(&self.appearance_filter) << 8
    }

    pub(super) fn validate(&self, version: PdfVersion) -> KrillaResult<()> {
        use KrillaError::InvalidWidget;
        if self == &Self::default() {
            return Err(InvalidWidget("empty signature seed"));
        }
        if version < PdfVersion::Pdf15 {
            return Err(InvalidWidget("signature seeds require PDF 1.5"));
        }
        if version < PdfVersion::Pdf16
            && (self.signature_type.is_some()
                || self.timestamp.is_some()
                || self.attestations.is_some())
        {
            return Err(InvalidWidget("signature seed preference requires PDF 1.6"));
        }
        if version < PdfVersion::Pdf17
            && (self.flags() != 0
                || self.digests.is_some()
                || self.revocation_info.is_some()
                || matches!(self.parser, Some((SeedVersion::Pdf17, _))))
        {
            return Err(InvalidWidget("signature seed constraint requires PDF 1.7"));
        }
        if version < PdfVersion::Pdf20
            && (self.lock_document.is_some()
                || self.appearance_filter.is_some()
                || matches!(self.parser, Some((SeedVersion::Pdf20, _))))
        {
            return Err(InvalidWidget("signature seed preference requires PDF 2.0"));
        }
        if let Some((handler, _)) = &self.handler {
            if !valid_name(handler) {
                return Err(InvalidWidget("invalid signature handler name"));
            }
        }
        if let Some((url, _)) = &self.timestamp {
            if crate::action::encode_url(url).as_ref() != Ok(url) {
                return Err(InvalidWidget("invalid timestamp URL"));
            }
        }
        if let Some((texts, _)) = &self.attestations {
            if texts.is_empty() || texts.iter().any(String::is_empty) {
                return Err(InvalidWidget("invalid legal attestations"));
            }
        }
        if let Some((name, _)) = &self.appearance_filter {
            if name.is_empty() {
                return Err(InvalidWidget("empty signature appearance filter"));
            }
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
            if version >= PdfVersion::Pdf20 && digests.contains(&SignatureDigest::Sha1) {
                return Err(InvalidWidget("SHA-1 digest deprecated in PDF 2.0"));
            }
        }
        if let Some((encodings, _)) = &self.encodings {
            use SignatureEncoding::*;
            if encodings.is_empty() {
                return Err(InvalidWidget("empty signature encoding list"));
            }
            for encoding in encodings {
                match encoding {
                    Cades | Rfc3161 if version < PdfVersion::Pdf20 => {
                        return Err(InvalidWidget("ETSI signature encoding requires PDF 2.0"));
                    }
                    Pkcs7Sha1 | X509RsaSha1 if version >= PdfVersion::Pdf20 => {
                        return Err(InvalidWidget(
                            "SHA-1 signature encoding deprecated in PDF 2.0",
                        ));
                    }
                    Rfc3161 if self.signature_type.is_some() => {
                        return Err(InvalidWidget("document timestamps cannot specify MDP"));
                    }
                    _ => {}
                }
                if matches!(self.revocation_info, Some((true, _)))
                    && !matches!(encoding, Pkcs7 | Pkcs7Sha1)
                {
                    return Err(InvalidWidget("AddRevInfo requires PKCS#7"));
                }
            }
        }
        self.cert.validate(version)
    }

    pub(super) fn write(&self, id: Ref, chunks: &mut ChunkContainer) {
        let mut seed = chunks.non_stream.fields.indirect(id).dict();
        seed.pair(Name(b"Type"), Name(b"SV"));
        if let Some((handler, _)) = &self.handler {
            seed.pair(Name(b"Filter"), Name(handler.as_bytes()));
        }
        if let Some((parser, _)) = self.parser {
            seed.pair(Name(b"V"), parser as i32);
        }
        if let Some(signature_type) = self.signature_type {
            use kind::SignaturePermissions::*;
            let value = match signature_type {
                SignatureType::Approval => 0,
                SignatureType::Certification(NoChanges) => 1,
                SignatureType::Certification(FillAndSign) => 2,
                SignatureType::Certification(Annotations) => 3,
            };
            seed.insert(Name(b"MDP")).dict().pair(Name(b"P"), value);
        }
        if let Some((url, required)) = &self.timestamp {
            let mut timestamp = seed.insert(Name(b"TimeStamp")).dict();
            timestamp.pair(Name(b"URL"), Str(url.as_bytes()));
            timestamp.pair(Name(b"Ff"), i32::from(*required));
        }
        if let Some((texts, _)) = &self.attestations {
            seed.insert(Name(b"LegalAttestation"))
                .array()
                .items(texts.iter().map(|s| TextStr(s)));
        }
        if let Some((include, _)) = self.revocation_info {
            seed.pair(Name(b"AddRevInfo"), include);
        }
        if let Some((lock, _)) = self.lock_document {
            let value = match lock {
                DocumentLock::Lock => Name(b"true"),
                DocumentLock::Unlock => Name(b"false"),
                DocumentLock::Auto => Name(b"auto"),
            };
            seed.pair(Name(b"LockDocument"), value);
        }
        if let Some((name, _)) = &self.appearance_filter {
            seed.pair(Name(b"AppearanceFilter"), TextStr(name));
        }
        if let Some((encodings, _)) = &self.encodings {
            seed.insert(Name(b"SubFilter"))
                .array()
                .items(encodings.iter().map(|s| Name(s.pdf_name().as_bytes())));
        }
        if let Some((reasons, _)) = &self.reasons {
            seed.insert(Name(b"Reasons"))
                .array()
                .items(reasons.iter().map(|s| TextStr(s)));
        }
        if let Some((digests, _)) = &self.digests {
            seed.insert(Name(b"DigestMethod"))
                .array()
                .items(digests.iter().map(|d| match d {
                    SignatureDigest::Sha1 => Name(b"SHA1"),
                    SignatureDigest::Sha256 => Name(b"SHA256"),
                    SignatureDigest::Sha384 => Name(b"SHA384"),
                    SignatureDigest::Sha512 => Name(b"SHA512"),
                    SignatureDigest::Ripemd160 => Name(b"RIPEMD160"),
                }));
        }
        if self.cert != CertificateSeed::default() {
            self.cert.write(&mut seed.insert(Name(b"Cert")).dict());
        }
        // Omitting the default also keeps advisory seeds usable before PDF 1.7.
        let flags = self.flags();
        if flags != 0 {
            seed.pair(Name(b"Ff"), flags);
        }
    }
}

fn required<T>(entry: &Option<(T, bool)>) -> i32 {
    i32::from(matches!(entry, Some((_, true))))
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('/') && !name.contains('\0')
}

fn valid_oid(oid: &str) -> bool {
    let mut parts = oid.split('.');
    let (Some(root @ ("0" | "1" | "2")), Some(second)) = (parts.next(), parts.next()) else {
        return false;
    };
    (root == "2" || second.parse::<u8>().is_ok_and(|n| n <= 39))
        && std::iter::once(second).chain(parts).all(|part| {
            !part.is_empty()
                && (part == "0" || !part.starts_with('0'))
                && part.bytes().all(|c| c.is_ascii_digit())
        })
}

fn valid_subject_attribute(key: &str) -> bool {
    if key.starts_with(|c: char| c.is_ascii_alphabetic()) {
        key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.')
    } else {
        valid_oid(key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SignaturePolicy {
    oid: String,
    commitment_types: Vec<String>,
    hash: Option<(String, Vec<u8>)>,
}

// ISO 32000-1 Table 235. The nested certificate dictionary has its own Ff.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CertificateSeed {
    subject: Option<(Vec<Vec<u8>>, bool)>,
    issuer: Option<(Vec<Vec<u8>>, bool)>,
    policies: Option<(Vec<String>, bool)>,
    signature_policy: Option<SignaturePolicy>,
    names: Option<(Vec<BTreeMap<String, String>>, bool)>,
    key_usage: Option<(Vec<String>, bool)>,
    url: Option<((String, Option<String>), bool)>,
}

impl CertificateSeed {
    fn validate(&self, version: PdfVersion) -> KrillaResult<()> {
        use KrillaError::InvalidWidget;
        if version < PdfVersion::Pdf17
            && (self.key_usage.is_some()
                || self.names.is_some()
                || matches!(self.url, Some(((_, Some(_)), _))))
        {
            return Err(InvalidWidget("certificate preference requires PDF 1.7"));
        }
        for (certificates, _) in [&self.subject, &self.issuer].into_iter().flatten() {
            if certificates.is_empty() || certificates.iter().any(Vec::is_empty) {
                return Err(InvalidWidget("empty certificate or certificate list"));
            }
        }
        if let Some((oids, _)) = &self.policies {
            if self.issuer.is_none() || oids.is_empty() || oids.iter().any(|oid| !valid_oid(oid)) {
                return Err(InvalidWidget(
                    "certificate policies require issuer certificates and valid OIDs",
                ));
            }
        }
        if let Some(policy) = &self.signature_policy {
            if version < PdfVersion::Pdf20 {
                return Err(InvalidWidget("signature policy requires PDF 2.0"));
            }
            if !valid_oid(&policy.oid) {
                return Err(InvalidWidget("invalid signature policy OID"));
            }
            if let Some((algorithm, digest)) = &policy.hash {
                if !valid_name(algorithm) || algorithm.trim().is_empty() {
                    return Err(InvalidWidget("invalid signature policy hash algorithm"));
                }
                // Table 238 permits a precomputed policy digest. Preserve
                // application-defined names without guessing their size.
                let valid_length = match algorithm.as_str() {
                    "SHA1" | "RIPEMD160" => digest.len() == 20,
                    "SHA256" => digest.len() == 32,
                    "SHA384" => digest.len() == 48,
                    "SHA512" => digest.len() == 64,
                    _ => !digest.is_empty(),
                };
                if !valid_length {
                    return Err(InvalidWidget("invalid signature policy hash length"));
                }
            }
            let commitments = &policy.commitment_types;
            if commitments.iter().any(|id| {
                (id.is_empty() && commitments.len() > 1)
                    || !id.is_ascii()
                    || id.bytes().any(|c| c.is_ascii_control())
            }) {
                return Err(InvalidWidget("invalid signature policy commitment type"));
            }
        }
        if let Some((names, _)) = &self.names {
            if names.is_empty()
                || names.iter().any(|name| {
                    name.is_empty() || name.keys().any(|key| !valid_subject_attribute(key))
                })
            {
                return Err(InvalidWidget("invalid certificate subject name"));
            }
        }
        if let Some(((url, handler), mandatory)) = &self.url {
            if crate::action::encode_url(url).as_ref() != Ok(url) {
                return Err(InvalidWidget("invalid certificate URL"));
            }
            if handler.as_deref().is_some_and(|h| !valid_name(h))
                || *mandatory && matches!(handler.as_deref(), None | Some("Browser"))
            {
                return Err(InvalidWidget(
                    "invalid or required browser certificate URL handler",
                ));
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

    fn write(&self, cert: &mut pdf_writer::Dict<'_>) {
        cert.pair(Name(b"Type"), Name(b"SVCert"));
        let flags = required(&self.subject)
            | required(&self.issuer) << 1
            | required(&self.policies) << 2
            | required(&self.names) << 3
            | required(&self.key_usage) << 5
            | required(&self.url) << 6;
        cert.pair(Name(b"Ff"), flags);
        for (key, entry) in [
            (Name(b"Subject"), &self.subject),
            (Name(b"Issuer"), &self.issuer),
        ] {
            if let Some((certificates, _)) = entry {
                cert.insert(key)
                    .array()
                    .items(certificates.iter().map(|der| Str(der)));
            }
        }
        if let Some((oids, _)) = &self.policies {
            cert.insert(Name(b"OID"))
                .array()
                .items(oids.iter().map(|oid| Str(oid.as_bytes())));
        }
        // ISO 32000-2 Table 238 assigns no Ff bits to signature policy entries.
        if let Some(policy) = &self.signature_policy {
            cert.pair(Name(b"SignaturePolicyOID"), Str(policy.oid.as_bytes()));
            if let Some((algorithm, digest)) = &policy.hash {
                cert.pair(
                    Name(b"SignaturePolicyHashAlgorithm"),
                    Name(algorithm.as_bytes()),
                );
                cert.pair(Name(b"SignaturePolicyHashValue"), Str(digest));
            }
            if !policy.commitment_types.is_empty() {
                // pdf-writer 1aa52ae's commitment helper reuses the hash
                // algorithm key. Keep the two entries distinct.
                cert.insert(Name(b"SignaturePolicyCommitmentType"))
                    .array()
                    .items(policy.commitment_types.iter().map(|id| Str(id.as_bytes())));
            }
        }
        if let Some((names, _)) = &self.names {
            let mut array = cert.insert(Name(b"SubjectDN")).array();
            for name in names {
                let mut dn = array.push().dict();
                for (key, value) in name {
                    dn.pair(Name(key.as_bytes()), TextStr(value));
                }
            }
        }
        if let Some((patterns, _)) = &self.key_usage {
            cert.insert(Name(b"KeyUsage"))
                .array()
                .items(patterns.iter().map(|s| Str(s.as_bytes())));
        }
        if let Some(((url, handler), _)) = &self.url {
            cert.pair(Name(b"URL"), Str(url.as_bytes()));
            if let Some(handler) = handler {
                cert.pair(Name(b"URLType"), Name(handler.as_bytes()));
            }
        }
    }
}

impl FormField<kind::Signature> {
    /// Set preferences for a future signer, independently of field locking.
    /// Requires PDF 1.5 or later. Required seed flags need PDF 1.7.
    /// Pass None to remove the dictionary.
    pub fn set_seed(&mut self, seed: Option<SignatureSeed>) {
        self.kind.seed = seed.map(Box::new);
    }

    /// Set preferences for a future signer. See [Self::set_seed].
    pub fn with_seed(mut self, seed: Option<SignatureSeed>) -> Self {
        self.set_seed(seed);
        self
    }
}

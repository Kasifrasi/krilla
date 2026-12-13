use super::*;
use krilla::configure::{ConfigurationBuilder, PdfVersion};
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::kind::{Signature, SignatureLockFieldFilter as Filter, SignaturePermissions};
use krilla::form::WidgetLayout;
use krilla::SerializeSettings;

fn signature() -> FormField<Signature> {
    FormField::signature("approval".into())
}

fn example(
    settings: SerializeSettings,
    layout: WidgetLayout,
    mut signature: FormField<Signature>,
) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(crate::metadata_2());
    doc.set_widget_layout(layout);
    let mut page = doc.start_page();
    let stream = square_stream(page.surface().stream_builder(), blue_fill(1.0));
    let widget = signature.new_widget(wh_to_rect(10.0, 10.0), stream);
    page.add_widget_annotation(&mut signature, widget.into());
    page.finish();

    let mut fields = FieldTree::new();
    let mut approvals = FieldGroup::new("approvals".into());
    approvals.push(signature);
    fields.push(approvals);
    // Declare the targets after the signature. Groups and leaves are names
    // in the same fully qualified namespace as form action targets.
    let mut data = FieldGroup::new("data".into());
    data.push(FormField::checkbox("paid".into(), false));
    fields.push(data);
    doc.set_field_tree(fields);
    doc.finish()
}

fn unsigned(pdf: &[u8]) -> std::borrow::Cow<'_, str> {
    let text = String::from_utf8_lossy(pdf);
    assert_eq!(text.matches("/SigFlags ").count(), 1);
    assert!(text.contains("/SigFlags 1\n"));
    let field = text
        .split("/T (approval)")
        .nth(1)
        .unwrap()
        .split("endobj")
        .next()
        .unwrap();
    assert!(field.contains("/FT /Sig"));
    assert!(!field.contains("/V "));
    assert!(!text.contains("/ByteRange"));
    assert!(!text.contains("/Type /Sig\n"));
    text
}

#[test]
fn detects_nested_unsigned_fields_with_and_without_locks() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let pdf = example(crate::settings_1(), layout, signature().without_lock()).unwrap();
        assert!(!unsigned(&pdf).contains("/Lock "));
        assert!(!unsigned(&pdf).contains("/SigFieldLock"));
        for (filter, action, fields) in [
            (Filter::All, "All", None),
            (
                Filter::Include(vec!["data.paid".into()]),
                "Include",
                Some("[(data.paid)]"),
            ),
            (
                Filter::Exclude(vec!["data".into()]),
                "Exclude",
                Some("[(data)]"),
            ),
            (Filter::Include(vec![]), "Include", Some("[]")),
            (Filter::Exclude(vec![]), "Exclude", Some("[]")),
        ] {
            let field = signature().without_lock().with_lock_field_filter(filter);
            let pdf = example(crate::settings_1(), layout, field).unwrap();
            let text = unsigned(&pdf);
            assert!(text.contains("/Lock "));
            let lock = text
                .split("/Type /SigFieldLock")
                .nth(1)
                .unwrap()
                .split("endobj")
                .next()
                .unwrap();
            assert!(lock.contains(&format!("/Action /{action}")));
            assert_eq!(lock.contains("/Fields "), fields.is_some());
            if let Some(fields) = fields {
                assert!(lock.contains(&format!("/Fields {fields}")));
            }
            assert!(!lock.contains("/P "));
        }
    }
}

#[test]
fn rejects_missing_or_partial_lock_targets() {
    for target in ["paid", "data.Paid", "", "missing"] {
        for filter in [Filter::Include, Filter::Exclude] {
            let field = signature().with_lock_field_filter(filter(vec![target.into()]));
            assert_eq!(
                example(crate::settings_1(), WidgetLayout::MergeSingle, field).err(),
                Some(KrillaError::UnknownActionField(target.into()))
            );
        }
    }
}

#[test]
fn locks_are_versioned_and_never_silently_discarded() {
    let layout = WidgetLayout::Separate;
    let pdf = example(crate::settings_17(), layout, signature()).unwrap();
    assert!(!unsigned(&pdf).contains("/Lock "));
    let field = signature().with_lock_field_filter(Filter::All);
    assert!(matches!(
        example(crate::settings_17(), layout, field),
        Err(KrillaError::InvalidWidget(_))
    ));
    let mut settings = crate::settings_1();
    settings.configuration = ConfigurationBuilder::new()
        .with_version(PdfVersion::Pdf15)
        .finish()
        .unwrap();
    let pdf = example(settings, layout, signature()).unwrap();
    assert!(unsigned(&pdf).contains("/Action /All"));
    let permission = Some(SignaturePermissions::FillAndSign);
    for (settings, field) in [
        (crate::settings_1(), signature()),
        (crate::settings_25(), signature().without_lock()),
    ] {
        assert!(matches!(
            example(settings, layout, field.with_lock_permissions(permission)),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
    let field = signature().with_lock_permissions(permission).without_lock();
    let pdf = example(crate::settings_25(), layout, field).unwrap();
    assert!(!unsigned(&pdf).contains("/Lock "));
}

#[test]
fn document_permissions_are_in_the_indirect_lock_only() {
    for (permissions, value) in [
        (SignaturePermissions::NoChanges, 1),
        (SignaturePermissions::FillAndSign, 2),
        (SignaturePermissions::Annotations, 3),
    ] {
        let field = signature()
            .with_lock_field_filter(Filter::Include(vec!["data.paid".into()]))
            .with_lock_permissions(Some(permissions));
        let pdf = example(crate::settings_26(), WidgetLayout::MergeSingle, field).unwrap();
        let text = unsigned(&pdf);
        let lock = text
            .split("/Type /SigFieldLock")
            .nth(1)
            .unwrap()
            .split("endobj")
            .next()
            .unwrap();
        assert!(lock.contains("/Action /Include"));
        assert!(lock.contains("/Fields [(data.paid)]"));
        assert!(lock.contains(&format!("/P {value}\n")));
        if value == 2 && crate::STORE.is_some() {
            crate::write_snapshot_to_store("unsigned_signature_A4", &pdf);
        }
    }
}

#[test]
fn signature_hint_depends_on_fields_even_without_widgets() {
    for count in 0..=2 {
        let mut doc = Document::new_with(crate::settings_1());
        doc.start_page().finish();
        let mut fields = FieldTree::new();
        fields.push(FormField::checkbox("paid".into(), false));
        for n in 0..count {
            fields.push(FormField::signature(format!("sign_{n}")));
        }
        doc.set_field_tree(fields);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/SigFlags ").count(), usize::from(count > 0));
        assert_eq!(text.matches("/FT /Sig").count(), count);
    }
}

use krilla::form::seed::{
    DocumentLock, SeedVersion, SignatureDigest as Digest, SignatureEncoding as Encoding,
    SignatureSeed, SignatureType,
};

#[test]
fn seed_constraints_do_not_require_a_lock_or_a_signature() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let seed = SignatureSeed::new()
            .with_digests(vec![Digest::Sha256, Digest::Sha384, Digest::Sha512], true)
            .with_encodings(vec![Encoding::Pkcs7], false)
            .with_reasons(vec![".".into()], true)
            .with_key_usage(vec!["1".into(), "X1".into()], true);
        let field = signature().without_lock().with_seed(Some(seed));
        let pdf = example(crate::settings_1(), layout, field).unwrap();
        let data = unsigned(&pdf);
        assert!(data.contains("/SV ") && !data.contains("/Lock "));
        let seed = data
            .split("/Type /SV\n")
            .nth(1)
            .unwrap()
            .split("endobj")
            .next()
            .unwrap();
        for entry in [
            "/Type /SVCert",
            "/KeyUsage [(1) (X1)]",
            "/Ff 32",
            "/Ff 72",
            "/Reasons [(.)]",
            "/SubFilter [/adbe.pkcs7.detached]",
            "/DigestMethod [/SHA256 /SHA384 /SHA512]",
        ] {
            assert!(seed.contains(entry), "{entry} in {seed}");
        }
    }
}

#[test]
fn signing_preferences_follow_pdf_versions() {
    let build = |version, seed| {
        let settings = SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_version(version)
                .finish()
                .unwrap(),
            ..crate::settings_1()
        };
        example(
            settings,
            WidgetLayout::Separate,
            signature().without_lock().with_seed(Some(seed)),
        )
    };
    let advisory = SignatureSeed::new()
        .with_handler("XXHandler".into(), false)
        .with_parser_version(SeedVersion::Pdf15, false)
        .with_encodings(vec![Encoding::Pkcs7], false);
    let pdf = build(PdfVersion::Pdf15, advisory.clone()).unwrap();
    let data = unsigned(&pdf);
    let seed = data
        .split_once("/Type /SV\n")
        .unwrap()
        .1
        .split_once("endobj")
        .unwrap()
        .0;
    assert!(seed.contains("/Filter /XXHandler") && seed.contains("/V 1\n"));
    assert!(!seed.contains("/Ff "));
    let timestamp = advisory
        .with_timestamp("https://example.org/tsa".into(), true)
        .with_signature_type(SignatureType::Certification(
            SignaturePermissions::FillAndSign,
        ))
        .with_legal_attestations(vec!["Confirmed".into()], false);
    assert!(matches!(
        build(PdfVersion::Pdf15, timestamp.clone()),
        Err(KrillaError::InvalidWidget(_))
    ));
    let pdf = build(PdfVersion::Pdf16, timestamp.clone()).unwrap();
    let data = unsigned(&pdf);
    assert!(data.contains("/MDP <<") && data.contains("/P 2\n"));
    assert!(data.contains("/TimeStamp <<") && data.contains("/URL (https://example.org/tsa)"));
    assert!(data.contains("/Ff 1\n") && data.contains("/LegalAttestation [(Confirmed)]"));
    let required = timestamp
        .with_handler("XXHandler".into(), true)
        .with_parser_version(SeedVersion::Pdf17, true)
        .with_legal_attestations(vec!["Confirmed".into()], true)
        .with_revocation_info(true, true);
    assert!(matches!(
        build(PdfVersion::Pdf16, required.clone()),
        Err(KrillaError::InvalidWidget(_))
    ));
    let pdf = build(PdfVersion::Pdf17, required.clone()).unwrap();
    let data = unsigned(&pdf);
    assert!(data.contains("/AddRevInfo true") && data.contains("/Ff 53\n"));
    let lock = required
        .with_parser_version(SeedVersion::Pdf20, true)
        .with_document_lock(DocumentLock::Lock, true)
        .with_appearance_filter("Initials".into(), true);
    assert!(matches!(
        build(PdfVersion::Pdf17, lock.clone()),
        Err(KrillaError::InvalidWidget(_))
    ));
    let pdf = build(PdfVersion::Pdf20, lock).unwrap();
    let data = unsigned(&pdf);
    assert!(data.contains("/V 3\n") && data.contains("/Ff 437\n"));
    assert!(data.contains("/LockDocument /true") && data.contains("/AppearanceFilter (Initials)"));
    assert!(!data.contains("/Lock "));
}

#[test]
fn certificate_preferences_are_independent_of_signing_preferences() {
    // Opaque test bytes exercise binary output without embedding real credentials.
    let seed = SignatureSeed::new()
        .with_subject_certificates(vec![vec![0x30, 3, 4, 1, 0x82]], true)
        .with_issuer_certificates(vec![vec![0x30, 3, 4, 1, 0x83]], false)
        .with_certificate_policies(vec!["1.2.3.4".into()], true)
        .with_subject_names(
            vec![[
                ("CN".into(), "Example".into()),
                ("2.5.4.10".into(), "Example Org".into()),
            ]
            .into()],
            true,
        )
        .with_certificate_url(
            "https://example.org/enroll".into(),
            Some("XXEnroll".into()),
            true,
        )
        .with_reasons(vec!["Reviewed".into()], true);
    let field = signature().without_lock().with_seed(Some(seed));
    let pdf = example(crate::settings_1(), WidgetLayout::Separate, field).unwrap();
    let data = unsigned(&pdf);
    let cert = data.split_once("/Type /SVCert").unwrap().1;
    for entry in [
        "/Ff 77\n",
        "/Subject [<3003040182>]",
        "/Issuer [<3003040183>]",
        "/OID [(1.2.3.4)]",
        "/SubjectDN [",
        "/CN (Example)",
        "/2.5.4.10 (Example Org)",
        "/URL (https://example.org/enroll)",
        "/URLType /XXEnroll",
    ] {
        assert!(cert.contains(entry), "{entry} missing in {cert}");
    }
    assert!(data.contains("/Ff 8\n"));
}

#[test]
fn subfilters_and_digests_follow_pdf_versions() {
    let encode = |settings, seed| {
        example(
            settings,
            WidgetLayout::Separate,
            signature().without_lock().with_seed(Some(seed)),
        )
    };
    let legacy = SignatureSeed::new()
        .with_encodings(
            vec![Encoding::Pkcs7, Encoding::Pkcs7Sha1, Encoding::X509RsaSha1],
            true,
        )
        .with_digests(vec![Digest::Sha1, Digest::Ripemd160], true);
    let pdf = encode(crate::settings_1(), legacy.clone()).unwrap();
    let data = unsigned(&pdf);
    assert!(data.contains("/SubFilter [/adbe.pkcs7.detached /adbe.pkcs7.sha1 /adbe.x509.rsa_sha1]"));
    assert!(data.contains("/DigestMethod [/SHA1 /RIPEMD160]"));
    assert!(data.contains("/Ff 66\n"));
    let revocation = legacy.with_revocation_info(true, true);
    assert!(matches!(
        encode(crate::settings_1(), revocation.clone()),
        Err(KrillaError::InvalidWidget(_))
    ));
    let pkcs7 = revocation.with_encodings(vec![Encoding::Pkcs7Sha1], true);
    let pdf = encode(crate::settings_1(), pkcs7).unwrap();
    assert!(unsigned(&pdf).contains("/AddRevInfo true"));

    let timestamp = SignatureSeed::new().with_encodings(vec![Encoding::Rfc3161], true);
    assert!(matches!(
        encode(crate::settings_1(), timestamp.clone()),
        Err(KrillaError::InvalidWidget(_))
    ));
    let pdf = encode(crate::settings_25(), timestamp.clone()).unwrap();
    let data = unsigned(&pdf);
    assert!(data.contains("/SubFilter [/ETSI.RFC3161]"));
    assert!(!data.contains("/TimeStamp ") && !data.contains("/Type /DocTimeStamp"));
    for seed in [
        timestamp
            .clone()
            .with_signature_type(SignatureType::Approval),
        timestamp.with_revocation_info(true, false),
        SignatureSeed::new().with_encodings(vec![Encoding::Pkcs7Sha1], false),
        SignatureSeed::new().with_encodings(vec![Encoding::X509RsaSha1], false),
        SignatureSeed::new().with_digests(vec![Digest::Sha256, Digest::Sha1], false),
    ] {
        assert!(matches!(
            encode(crate::settings_25(), seed),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
}

#[test]
fn signature_policy_is_independent_of_certificate_policies() {
    for (commitments, expected) in [
        (vec![], None),
        (vec![String::new()], Some("[()]")),
        (
            vec!["1.2.3.1".into(), "1.2.3.2".into()],
            Some("[(1.2.3.1) (1.2.3.2)]"),
        ),
    ] {
        let seed = SignatureSeed::new().with_signature_policy("1.2.3".into(), commitments);
        let field = signature().without_lock().with_seed(Some(seed));
        let pdf = example(crate::settings_25(), WidgetLayout::Separate, field).unwrap();
        let data = unsigned(&pdf);
        let cert = data
            .split_once("/Type /SVCert")
            .unwrap()
            .1
            .split_once(">>")
            .unwrap()
            .0;
        assert!(cert.contains("/Ff 0\n") && cert.contains("/SignaturePolicyOID (1.2.3)"));
        assert!(!cert.contains("/OID ") && !cert.contains("/Issuer "));
        let entry = cert.split_once("/SignaturePolicyCommitmentType ");
        assert_eq!(
            entry.map(|(_, tail)| tail.lines().next().unwrap()),
            expected
        );
    }
}

#[test]
fn signature_policy_hash_is_binary_and_bound_to_its_policy() {
    let encode = |settings, seed| {
        example(
            settings,
            WidgetLayout::Separate,
            signature().without_lock().with_seed(Some(seed)),
        )
    };
    // The policy digest is independent of the digest used to sign the PDF.
    let policy = |algorithm: &str, digest| {
        SignatureSeed::new()
            .with_digests(vec![Digest::Sha384], true)
            .with_hashed_signature_policy(
                "1.2.3".into(),
                vec!["1.2.3.4".into()],
                algorithm.into(),
                digest,
            )
    };
    let seed = policy("Example#1", vec![0, 0x28, 0xff, 0x29, 0x80]);
    assert!(matches!(
        encode(crate::settings_1(), seed.clone()),
        Err(KrillaError::InvalidWidget(_))
    ));
    let pdf = encode(crate::settings_25(), seed.clone()).unwrap();
    let data = unsigned(&pdf);
    assert!(data.contains("/DigestMethod [/SHA384]"));
    let cert = data
        .split_once("/Type /SVCert")
        .unwrap()
        .1
        .split_once(">>")
        .unwrap()
        .0;
    assert_eq!(cert.matches("/SignaturePolicyHashAlgorithm ").count(), 1);
    for entry in [
        "/Ff 0\n",
        "/SignaturePolicyOID (1.2.3)",
        "/SignaturePolicyHashAlgorithm /Example#231\n",
        "/SignaturePolicyHashValue <0028FF2980>",
        "/SignaturePolicyCommitmentType [(1.2.3.4)]",
    ] {
        assert!(cert.contains(entry), "{entry} missing in {cert}");
    }
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("signature_policy", &pdf);
    }

    let replaced = seed.with_signature_policy("1.2.4".into(), vec![]);
    let pdf = encode(crate::settings_25(), replaced).unwrap();
    let data = unsigned(&pdf);
    assert!(data.contains("/SignaturePolicyOID (1.2.4)"));
    assert!(
        !data.contains("/SignaturePolicyHash") && !data.contains("/SignaturePolicyCommitmentType")
    );
    for (name, length) in [("SHA256", 32), ("SHA384", 48), ("SHA512", 64)] {
        assert!(encode(crate::settings_25(), policy(name, vec![0; length])).is_ok());
        assert!(matches!(
            encode(crate::settings_25(), policy(name, vec![0; length - 1])),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
    for seed in [
        policy("", vec![1]),
        policy(" ", vec![1]),
        policy("/Example", vec![1]),
        policy("x\0y", vec![1]),
        policy("Example", vec![]),
    ] {
        assert!(matches!(
            encode(crate::settings_25(), seed),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
}

#[test]
fn invalid_and_unavailable_seed_constraints_are_rejected() {
    let bad = |settings, seed| {
        let field = signature().with_seed(Some(seed));
        assert!(matches!(
            example(settings, WidgetLayout::Separate, field),
            Err(KrillaError::InvalidWidget(_))
        ));
    };
    bad(
        crate::settings_17(),
        SignatureSeed::new().with_digests(vec![Digest::Sha256], true),
    );
    bad(
        crate::settings_1(),
        SignatureSeed::new().with_encodings(vec![Encoding::Cades], true),
    );
    bad(
        crate::settings_1(),
        SignatureSeed::new().with_signature_policy("1.2.3".into(), vec![]),
    );
    for key in ["1.40", "3.1", "2..5", "2.05.4", "1.2x", "."] {
        bad(
            crate::settings_25(),
            SignatureSeed::new()
                .with_subject_names(vec![[(key.into(), "Example".into())].into()], true),
        );
    }
    for seed in [
        SignatureSeed::new(),
        SignatureSeed::new().with_handler("bad\0name".into(), true),
        SignatureSeed::new().with_timestamp("https://invalid host/tsa".into(), true),
        SignatureSeed::new().with_timestamp("https://example.org/ä".into(), false),
        SignatureSeed::new().with_legal_attestations(vec![], false),
        SignatureSeed::new().with_appearance_filter(String::new(), false),
        SignatureSeed::new()
            .with_encodings(vec![Encoding::Cades], true)
            .with_revocation_info(true, true),
        SignatureSeed::new().with_subject_certificates(vec![vec![]], true),
        SignatureSeed::new().with_certificate_policies(vec!["1.2.3".into()], true),
        SignatureSeed::new().with_signature_policy("1.40".into(), vec![]),
        SignatureSeed::new().with_signature_policy("1.2.3".into(), vec!["ä".into()]),
        SignatureSeed::new().with_signature_policy("1.2.3".into(), vec!["".into(), "1.2".into()]),
        SignatureSeed::new()
            .with_issuer_certificates(vec![vec![1]], true)
            .with_certificate_policies(vec!["1.40.2".into()], true),
        SignatureSeed::new()
            .with_subject_names(vec![[("bad name".into(), "Example".into())].into()], false),
        SignatureSeed::new().with_certificate_url("https://example.org/enroll".into(), None, true),
        SignatureSeed::new().with_digests(vec![], true),
        SignatureSeed::new().with_encodings(vec![], false),
        SignatureSeed::new().with_reasons(vec![".".into(), "yes".into()], true),
        SignatureSeed::new().with_reasons(vec![String::new()], true),
        SignatureSeed::new().with_key_usage(vec!["10X2".into()], true),
        SignatureSeed::new().with_key_usage(vec!["1111111111".into()], false),
    ] {
        bad(crate::settings_25(), seed);
    }
}

#[test]
fn visible_empty_signature_with_seed_and_lock() {
    use krilla::form::appearance::TextWidgetStyle;
    let mut doc = Document::new_with(crate::settings_26());
    doc.set_metadata(crate::metadata_2());
    let mut page = doc.start_page();
    let mut field = signature()
        .with_alt_name(Some("Approval".into()))
        .with_seed(Some(
            SignatureSeed::new()
                .with_encodings(vec![Encoding::Cades], true)
                .with_digests(vec![Digest::Sha256], true)
                .with_reasons(vec!["Approved".into(), "Reviewed".into()], false)
                .with_key_usage(vec!["1".into()], true),
        ));
    let widget = field.new_widget_auto(
        Rect::from_xywh(50., 50., 200., 36.).unwrap(),
        "Sign here".into(),
        TextWidgetStyle::new(Font::new(crate::NOTO_SANS.clone(), 0).unwrap(), 0.),
    );
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let data = unsigned(&pdf);
    for entry in [
        "/AP ",
        "/SubFilter [/ETSI.CAdES.detached]",
        "/Ff 66",
        "/SV ",
        "/Lock ",
    ] {
        assert!(data.contains(entry), "{entry}");
    }
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("seed_A4", &pdf);
    }
}

#[test]
fn pdf20_limits_each_signature_to_one_widget() {
    let build = |settings, layout, count| {
        let mut doc = Document::new_with(settings);
        doc.set_widget_layout(layout);
        let mut field = signature();
        for i in 0..2 {
            let mut page = doc.start_page();
            if i < count {
                let stream = square_stream(page.surface().stream_builder(), blue_fill(1.));
                let widget = field.new_widget(wh_to_rect(10., 10.), stream);
                page.add_widget_annotation(&mut field, widget.into());
            }
        }
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        doc.finish()
    };
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        for count in 0..=1 {
            let pdf = build(crate::settings_25(), layout, count).unwrap();
            assert_eq!(unsigned(&pdf).matches("/Subtype /Widget").count(), count);
        }
        assert!(matches!(
            build(crate::settings_25(), layout, 2),
            Err(KrillaError::InvalidWidget(_))
        ));
        let pdf = build(crate::settings_1(), layout, 2).unwrap();
        assert_eq!(unsigned(&pdf).matches("/Subtype /Widget").count(), 2);
    }
}

#[test]
fn hidden_signature_requires_a_zero_sized_rectangle() {
    use krilla::annotation::{Visibility, WidgetBorder, WidgetStyle};
    let hidden = |width, height, border| {
        let mut doc = Document::new_with(crate::settings_1());
        let mut field = signature();
        let mut page = doc.start_page();
        let stream = square_stream(page.surface().stream_builder(), blue_fill(1.0));
        let mut style = WidgetStyle::new().with_visibility(Visibility::Hidden);
        if let Some(width) = border {
            style = style.with_border(WidgetBorder::solid(
                width,
                krilla::color::rgb::Color::new(0, 0, 0),
            ));
        }
        let widget = field
            .new_widget(wh_to_rect(width, height), stream)
            .with_style(style);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        doc.finish()
    };
    for (w, h) in [(12., 8.), (0., 8.), (12., 0.)] {
        assert!(matches!(
            hidden(w, h, None),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
    assert!(hidden(0., 0., Some(1.)).is_err());
    assert!(hidden(0., 0., Some(0.)).is_ok());
    let pdf = hidden(0., 0., None).unwrap();
    assert!(unsigned(&pdf).contains("/F 2\n"));
}

#[test]
fn signature_policy_bytes_are_hashed_before_serialization() {
    use krilla::form::seed::{PolicyHash, PolicyHashName, SignatureEncoding};
    let seed = |algorithm, representation, bytes: &[u8]| {
        SignatureSeed::new().with_signature_policy_bytes(
            "1.2.3".into(),
            vec!["1.2.3.4".into()],
            algorithm,
            representation,
            bytes,
        )
    };
    assert!(matches!(
        seed(PolicyHash::Sha256, PolicyHashName::Digest, b""),
        Err(KrillaError::InvalidWidget(_))
    ));
    assert!(seed(
        PolicyHash::Sha256,
        PolicyHashName::SubFilter(SignatureEncoding::Pkcs7Sha1),
        b"abc"
    )
    .is_err());
    // SHA-2 short-message known answers. The policy data itself is not a PDF entry.
    let answers = [
        (PolicyHash::Sha256, "SHA256", "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"),
        (PolicyHash::Sha384, "SHA384", "CB00753F45A35E8BB5A03D699AC65007272C32AB0EDED1631A8B605A43FF5BED8086072BA1E7CC2358BAECA134C825A7"),
        (PolicyHash::Sha512, "SHA512", "DDAF35A193617ABACC417349AE20413112E6FA4E89A97EA20A9EEEE64B55D39A2192992A274FC1A836BA3C23A3FEEBBD454D4423643CE80E2A9AC94FA54CA49F"),
    ];
    for (algorithm, name, digest) in answers {
        for (representation, expected) in [
            (PolicyHashName::Digest, name),
            (
                PolicyHashName::SubFilter(SignatureEncoding::Cades),
                "ETSI.CAdES.detached",
            ),
        ] {
            let seed = seed(algorithm, representation, b"abc").unwrap();
            let field = signature().without_lock().with_seed(Some(seed));
            let pdf = example(crate::settings_25(), WidgetLayout::Separate, field).unwrap();
            let data = unsigned(&pdf);
            assert!(data.contains(&format!("/SignaturePolicyHashAlgorithm /{expected}\n")));
            assert!(data.contains(&format!("/SignaturePolicyHashValue <{digest}>")));
            assert!(data.contains("/SignaturePolicyCommitmentType [(1.2.3.4)]"));
            assert!(!data.contains("/SubFilter "));
        }
    }
}

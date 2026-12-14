//! Profile checks that do not depend on interactive forms.
use super::*;
use crate::tagging::SurfaceTaggingExt;

pub(super) fn settings(archival: bool) -> SerializeSettings {
    let mut config = ConfigurationBuilder::new().with_accessibility_validator(Accessibility::UA2);
    if archival {
        config = config.with_archival_validator(Archival::A4);
    }
    SerializeSettings {
        configuration: config.finish().unwrap(),
        ..settings_1()
    }
}

fn paragraph(archival: bool, metadata: Metadata) -> Document {
    let mut doc = Document::new_with(settings(archival));
    doc.set_metadata(metadata);
    let mut page = doc.start_page();
    let mut surface = page.surface();
    let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
    surface.fill_text_(25.0, "A tagged paragraph.");
    surface.end_tagged();
    surface.finish();
    page.finish();

    let mut paragraph = TagGroup::new(Tag::P);
    paragraph.push(id);
    let mut tags = TagTree::new();
    tags.push(paragraph);
    doc.set_tag_tree(tags);
    doc
}

#[test]
fn version_constraints() {
    assert_eq!(settings(false).configuration.version(), PdfVersion::Pdf20);
    assert!(ConfigurationBuilder::new()
        .with_version(PdfVersion::Pdf17)
        .with_accessibility_validator(Accessibility::UA2)
        .finish()
        .is_err());
    assert!(ConfigurationBuilder::new()
        .with_archival_validator(Archival::A3_A)
        .with_accessibility_validator(Accessibility::UA2)
        .finish()
        .is_err());
}

#[test]
fn tagged_document_identifies_each_requested_profile() {
    for (archival, name) in [
        (false, "validate_ua2_profile"),
        (true, "validate_ua2_archival"),
    ] {
        let bytes = paragraph(archival, metadata_2()).finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        assert!(pdf.starts_with("%PDF-2.0"));
        assert!(pdf.contains("pdfuaid:part>2<"));
        assert!(pdf.contains("pdfuaid:rev>2024<"));
        assert!(pdf.contains("/DisplayDocTitle true"));
        assert!(pdf.contains("/StructTreeRoot"));
        assert_eq!(pdf.contains("pdfaid:part"), archival);
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &bytes);
        }
    }
}

#[test]
fn missing_language_drops_only_the_accessibility_claim() {
    let document = || {
        paragraph(
            true,
            Metadata::new()
                .title("Example".into())
                .creation_date(DateTime::new(2001)),
        )
    };
    assert_eq!(
        validation_errors(document().finish()),
        vec![ValidationError::NoDocumentLanguage]
    );
    let (bytes, errors) = document().finish_relaxed().unwrap();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].0, ValidationError::NoDocumentLanguage);
    assert_eq!(errors[0].1.accessibility(), Some(Accessibility::UA2));
    assert_eq!(errors[0].1.archival(), None);
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(!pdf.contains("pdfuaid:part"));
    assert!(!pdf.contains("pdfuaid:rev"));
    assert!(pdf.contains("pdfaid:part"));
}

#[test]
fn missing_title_and_missing_tagging_are_reported() {
    let doc = paragraph(false, Metadata::new().language("en".into()));
    assert!(validation_errors(doc.finish()).contains(&ValidationError::NoDocumentTitle));
    let mut doc = Document::new_with(settings(false));
    doc.set_metadata(metadata_2());
    doc.start_page().finish();
    assert!(validation_errors(doc.finish()).contains(&ValidationError::MissingTagging));
}

use super::*;
use crate::settings_1;
use krilla::configure::{ConfigurationBuilder, PdfVersion};
use krilla::error::KrillaError;
use krilla::form::FieldGroupDefaults;
use krilla::SerializeSettings;

fn version(version: PdfVersion) -> SerializeSettings {
    SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_version(version)
            .finish()
            .unwrap(),
        ..settings_1()
    }
}

#[test]
fn inherited_long_values_are_checked_and_written_once() {
    let grouped = |version_arg| {
        let mut doc = Document::new_with(version(version_arg));
        doc.start_page().finish();
        let mut group = FieldGroup::new("order".into());
        group.push(FormField::text("one".into()));
        group.push(FormField::text("two".into()));
        let mut fields = FieldTree::new();
        fields.push(group);
        doc.set_field_tree(fields);
        doc.set_field_group_defaults(
            "order".into(),
            FieldGroupDefaults::new().with_text_value("a".repeat(32768)),
        );
        doc.finish()
    };
    assert!(matches!(
        grouped(PdfVersion::Pdf14),
        Err(KrillaError::InvalidTextAppearance(_))
    ));
    let pdf = grouped(PdfVersion::Pdf15).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(
        text.lines()
            .map(str::trim)
            .filter(|l| l.starts_with("/V ") && l.ends_with(" 0 R"))
            .count(),
        1
    );
}

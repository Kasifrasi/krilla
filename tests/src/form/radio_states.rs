use super::*;
use crate::settings_1;
use krilla::configure::{ConfigurationBuilder, PdfVersion};
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::{kind::Radio, WidgetLayout};
use krilla::SerializeSettings;

fn radio(value: &str) -> FormField<Radio> {
    FormField::radio("response".into(), Some(value.into()))
}

// One button per page to exercise field-wide state checks. None uses the
// automatic state, Some overrides the state with custom artwork.
fn finish(
    mut field: FormField<Radio>,
    buttons: &[(&str, Option<bool>)],
    version: PdfVersion,
) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new_with(SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_version(version)
            .finish()
            .unwrap(),
        ..settings_1()
    });
    let rect = Rect::from_xywh(25., 25., 24., 24.).unwrap();
    if buttons.is_empty() {
        doc.start_page().finish();
    }
    for &(name, selected) in buttons {
        let mut page = doc.start_page();
        let widget = match selected {
            None => field.new_widget_auto(rect, name.into()),
            Some(on) => {
                let mut surface = page.surface();
                let off_stream = square_stream(surface.stream_builder(), red_fill(1.));
                let on_stream = square_stream(surface.stream_builder(), blue_fill(1.));
                surface.finish();
                field.new_widget_with_selected(rect, on, name.into(), off_stream, on_stream)
            }
        };
        page.add_widget_annotation(&mut field, widget.into());
    }
    let mut group = FieldGroup::new("survey".into());
    group.push(field);
    let mut fields = FieldTree::new();
    fields.push(group);
    doc.set_field_tree(fields);
    doc.finish()
}

fn invalid(field: FormField<Radio>, buttons: &[(&str, Option<bool>)]) {
    assert!(matches!(
        finish(field, buttons, PdfVersion::Pdf17),
        Err(KrillaError::InvalidChoice(reason)) if reason.contains("response")
    ));
}

#[test]
fn no_toggle_requires_a_current_selection() {
    let empty = || FormField::radio("response".into(), None);
    let options = &[("a", None), ("b", None)];
    for version in [PdfVersion::Pdf17, PdfVersion::Pdf20] {
        finish(empty(), &[], version).unwrap();
        for field in [empty(), radio("a")] {
            assert!(matches!(
                finish(field.with_allow_toggling_off(false), &[], version),
                Err(KrillaError::InvalidChoice(_))
            ));
        }
    }
    invalid(
        empty()
            .with_allow_toggling_off(false)
            .with_default_value(Some("b".into())),
        options,
    );
    let pdf = finish(empty(), options, PdfVersion::Pdf14).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AS /Off").count(), 2);
    assert!(text.contains("/V /Off"));
    let pdf = finish(
        radio("a")
            .with_allow_toggling_off(false)
            .with_default_value(Some("b".into())),
        options,
        PdfVersion::Pdf14,
    )
    .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/V /a"));
    assert!(text.contains("/DV /b"));
}

#[test]
fn reset_preserves_required_selection_unless_toggling_off_is_reenabled() {
    let options = &[("a", None), ("b", None)];
    let required = || radio("a").with_allow_toggling_off(false);
    invalid(required().with_default_value(Some("Off".into())), options);
    for (field, expected) in [
        (required(), "/DV /a"),
        (required().with_default_value(Some("b".into())), "/DV /b"),
        (required().with_allow_toggling_off(true), "/DV /Off"),
    ] {
        let pdf = finish(field, options, PdfVersion::Pdf14).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains(expected));
        assert!(text.contains("/V /a"));
    }
}

#[test]
fn reserved_and_unknown_states_are_errors_in_both_layouts() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let field = || radio("a").with_widget_layout(layout);
        invalid(field(), &[("Off", None)]);
        invalid(field(), &[("Off", Some(false))]);
        invalid(field(), &[("other", None)]);
        invalid(
            field().with_default_value(Some("missing".into())),
            &[("a", None)],
        );
        invalid(field(), &[("a", Some(false))]);
        invalid(field(), &[("b", Some(true))]);
        invalid(field(), &[("a", None), ("b", Some(true))]);
        let pdf = finish(field(), &[("a", None)], PdfVersion::Pdf17).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/AS /a"));
        assert!(text.contains("/V /a"));
    }
}

#[test]
fn repeated_names_are_exclusive_by_default() {
    invalid(radio("a"), &[("a", None), ("a", None)]);
    invalid(radio("a"), &[("a", Some(true)), ("a", Some(true))]);
    let pdf = finish(
        radio("a"),
        &[("a", Some(false)), ("a", Some(true))],
        PdfVersion::Pdf14,
    )
    .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AS /a").count(), 1);
    assert_eq!(text.matches("/AS /Off").count(), 1);
    assert_eq!(text.matches("/AP <<").count(), 2);
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("radio_exclusive", &pdf);
    }
}

#[test]
fn unison_is_versioned_and_matches_every_copy() {
    let field = || radio("a").with_radios_in_unison(true);
    let options = &[("a", None), ("b", None), ("a", None), ("b", None)];
    assert!(matches!(finish(field(), options, PdfVersion::Pdf14),
        Err(KrillaError::InvalidChoice(reason)) if reason.contains("PDF 1.5")));
    invalid(field(), &[("a", None), ("a", Some(false))]);
    let pdf = finish(
        field().with_allow_toggling_off(false),
        options,
        PdfVersion::Pdf15,
    )
    .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AS /a").count(), 2);
    assert_eq!(text.matches("/AS /Off").count(), 2);
    assert_eq!(text.matches("/AP <<").count(), 4);
    assert!(text.contains("/DV /a"));
    assert!(text.contains("/Ff 33603584")); // Radio, NoToggleToOff and RadiosInUnison.
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("radio_unison", &pdf);
    }
}

#[test]
fn radio_names_must_be_valid_pdf_names() {
    let bad = "a\0b";
    invalid(radio("a"), &[("a", None), (bad, Some(false))]);
    invalid(radio(bad), &[]);
    invalid(radio("a").with_default_value(Some(bad.into())), &[]);

    // With /Opt the user-supplied identifier never becomes a PDF name.
    let indexed = radio(bad).with_export_values(Some(vec!["first".into()]));
    let pdf = finish(indexed, &[(bad, None)], PdfVersion::Pdf17).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/V /0"));
}

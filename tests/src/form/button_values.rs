use super::*;
use crate::{metadata_2, settings_1, settings_26, settings_7};
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::kind::{Checkbox, Radio};
use krilla::form::WidgetLayout;
use krilla::SerializeSettings;

fn buttons(
    settings: SerializeSettings,
    mut check: FormField<Checkbox>,
    mut radio: FormField<Radio>,
    names: &[&str],
) -> KrillaResult<Vec<u8>> {
    let conditional = settings.configuration.validators().archival().is_none();
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let left = Rect::from_xywh(25., 25., 24., 24.).unwrap();
    let right = Rect::from_xywh(75., 25., 24., 24.).unwrap();
    for (i, &name) in names.iter().enumerate() {
        let mut page = doc.start_page();
        let (a, b) = if i == 0 {
            (
                check.new_widget_auto(left),
                radio.new_widget_auto(right, name.into()),
            )
        } else {
            let mut surface = page.surface();
            let mut art = || square_stream(surface.stream_builder(), blue_fill(1.));
            let mut a = check.new_widget(left, art(), art());
            if conditional {
                a.set_on_rollover_appearance(Some(art()));
                a.set_off_down_appearance(Some(art()));
            }
            let mut b = radio.new_widget(right, name.into(), art(), art());
            if conditional {
                b.set_off_rollover_appearance(Some(art()));
                b.set_on_down_appearance(Some(art()));
            }
            surface.finish();
            (a, b)
        };
        page.add_widget_annotation(&mut check, a.into());
        page.add_widget_annotation(&mut radio, b.into());
    }
    let mut fields = FieldTree::new();
    let mut group = FieldGroup::new("group".into());
    group.push(check);
    group.push(radio);
    fields.push(group);
    doc.set_field_tree(fields);
    doc.finish()
}

fn checkbox() -> FormField<Checkbox> {
    FormField::checkbox("agree".into(), true)
}

fn radio() -> FormField<Radio> {
    FormField::radio("response".into(), None)
}

#[test]
fn shared_on_name_appears_in_all_streams_and_values() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let check = || {
            checkbox()
                .with_widget_layout(layout)
                .with_on_name(Some("Accepted".into()))
                .with_default_checked(Some(true))
        };
        let pdf = buttons(settings_1(), check(), radio(), &["a", "b"]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/V /Accepted"));
        assert!(text.contains("/DV /Accepted"));
        assert_eq!(text.matches("/AS /Accepted").count(), 2);
        // Current and reset values, two /AS, two /N, one /R and one /D.
        assert_eq!(text.matches("/Accepted").count(), 8);
        // One custom state per /R and /D must leave the other usable.
        for key in ["/R <<", "/D <<"] {
            let states: Vec<_> = text
                .split(key)
                .skip(1)
                .map(|s| s.split_once(">>").unwrap().0)
                .collect();
            assert_eq!(states.len(), 2);
            assert!(states.iter().all(|s| s.contains("/Off ")));
            assert!(states.iter().any(|s| s.contains("/Accepted ")));
            assert!(states.iter().any(|s| s.contains("/b ")));
        }
        assert!(!text.contains("/Yes"));
        assert!(!text.contains("/Opt "));
        let pdf = buttons(
            settings_1(),
            check().with_checked_index(None),
            radio(),
            &["a"],
        )
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/DV /Accepted"));
        assert_eq!(text.matches("/AS /Off").count(), 2);
        assert_eq!(text.matches("/V /Off").count(), 2);
    }
}

#[test]
fn repeated_exports_use_kid_order_for_current_and_reset_values() {
    for (settings, name) in [
        (settings_1(), "button_exports"),
        (settings_7(), "button_exports_A2b"),
        (settings_26(), "button_exports_A4"),
    ] {
        let check = checkbox()
            .with_export_values(Some(vec!["same".into(); 2]))
            .with_checked_index(Some(1))
            .with_default_checked(Some(true));
        let radio = FormField::radio("response".into(), Some("0".into()))
            .with_default_value(Some("1".into()))
            .with_export_values(Some(vec!["同".into(); 2]));
        let pdf = buttons(settings, check, radio, &["1", "0"]).unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/V /1").count(), 2);
        assert_eq!(text.matches("/DV /0").count(), 2);
        assert_eq!(text.matches("/AS /1").count(), 2);
        assert_eq!(text.matches("/AS /Off").count(), 2);
        assert_eq!(text.matches("/Opt ").count(), 2);
        assert_eq!(text.matches("(same)").count(), 2);
        assert_eq!(text.to_ascii_uppercase().matches("FEFF540C").count(), 2);
    }
}

#[test]
fn single_export_still_has_kids() {
    let exports = || Some(vec!["one".into()]);
    let pdf = buttons(
        settings_1(),
        checkbox().with_export_values(exports()),
        radio().with_export_values(exports()),
        &["a"],
    )
    .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/Opt [(one)]").count(), 2);
    assert_eq!(text.matches("/Parent ").count(), 5); // page, two fields, two widgets
    assert_eq!(text.matches("/AS /0").count(), 1);
    assert_eq!(text.matches("/V /0").count(), 1);
}

#[test]
fn reject_ambiguous_or_unrepresentable_states() {
    let invalid = |check, radio, names: &[&str], field: &str| {
        assert!(matches!(buttons(settings_1(), check, radio, names),
            Err(KrillaError::InvalidChoice(reason)) if reason.contains(field)));
    };
    let indexed = || checkbox().with_export_values(Some(vec!["value".into()]));
    for name in ["", "Off", "a\0b", "同"] {
        invalid(
            checkbox().with_on_name(Some(name.into())),
            radio(),
            &["a"],
            "agree",
        );
    }
    for field in [
        indexed().with_on_name(Some("Custom".into())),
        indexed().with_checked_index(Some(1)),
        indexed().with_default_checked_index(Some(1)),
        checkbox().with_checked_index(Some(1)),
        checkbox().with_export_values(Some(vec![])),
    ] {
        invalid(field, radio(), &["a"], "agree");
    }
    invalid(indexed(), radio(), &["a", "b"], "agree");
    invalid(indexed(), radio(), &[], "agree");
    let indexed_radio = || radio().with_export_values(Some(vec!["same".into(); 2]));
    invalid(checkbox(), indexed_radio(), &["a"], "response");
    invalid(checkbox(), indexed_radio(), &["a", "a"], "response");
    invalid(checkbox(), indexed_radio(), &["a", "Off"], "response");
    invalid(
        checkbox(),
        indexed_radio().with_default_value(Some("0".into())),
        &["a", "b"],
        "response",
    );
}

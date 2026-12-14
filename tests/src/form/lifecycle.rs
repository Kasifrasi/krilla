use crate::{metadata_2, settings_1, validation_errors};
use krilla::action::JavaScriptAction;
use krilla::configure::{Archival, ConfigurationBuilder, PdfVersion, ValidationError};
use krilla::{Document, DocumentEvent, SerializeSettings};
use DocumentEvent::*;

fn js(script: &str) -> Option<JavaScriptAction> {
    Some(JavaScriptAction::new(script).unwrap())
}

#[test]
fn action_owners() {
    // ISO 32000-1, Tables 195 and 197. All events are available at
    // Krilla's minimum PDF version, independently of form fields.
    for version in [PdfVersion::MIN, PdfVersion::Pdf17, PdfVersion::MAX] {
        let mut doc = Document::new_with(SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_version(version)
                .finish()
                .unwrap(),
            ..settings_1()
        });
        doc.set_open_action(js("/* document open */"));
        let events = [
            (BeforeClose, "WC"),
            (BeforeSave, "WS"),
            (AfterSave, "DS"),
            (BeforePrint, "WP"),
            (AfterPrint, "DP"),
        ];
        for (event, key) in events {
            doc.set_event_action(event, js(&format!("/* {key} */")));
        }
        let mut first = doc.start_page();
        first.set_open_action(js("/* enter */"));
        first.set_close_action(js("/* leave */"));
        first.finish();
        doc.start_page().finish();

        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/AA ").count(), 2);
        assert_eq!(text.matches("/S /JavaScript").count(), 8);
        let catalog = text
            .split("endobj")
            .find(|s| s.contains("/Type /Catalog"))
            .unwrap();
        assert!(catalog.contains("/OpenAction "));
        let id = catalog
            .split_once("/AA ")
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap();
        let aa = text
            .split_once(&format!("\n{id} 0 obj"))
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0;
        for (_, key) in events {
            let action = aa
                .split_once(&format!("/{key} <<"))
                .unwrap()
                .1
                .split_once(">>")
                .unwrap()
                .0;
            assert!(action.contains(&format!("/JS (/* {key} */)")));
        }
        let page = text
            .split("endobj")
            .find(|s| s.contains("/JS (/* enter */)"))
            .unwrap();
        assert!(page.contains("/Type /Page\n"));
        assert!(page.contains("/O <<"));
        assert!(page.contains("/C <<"));
        assert!(page.contains("/JS (/* leave */)"));
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("lifecycle_{version:?}"), &pdf);
        }
    }
}

#[test]
fn replace_and_clear() {
    let mut doc = Document::new_with(settings_1());
    doc.set_event_action(BeforePrint, js("obsolete"));
    doc.set_event_action(BeforePrint, None);
    let mut page = doc.start_page();
    page.set_open_action(js("obsolete"));
    page.set_open_action(None);
    page.set_close_action(js("obsolete"));
    page.set_close_action(None);
    page.finish();
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/AA "));
    assert!(!text.contains("obsolete"));

    let build = |events: [DocumentEvent; 2]| {
        let mut doc = Document::new_with(settings_1());
        doc.start_page().finish();
        for event in events {
            doc.set_event_action(event, js("obsolete"));
            doc.set_event_action(event, js("/* updated */"));
        }
        doc.finish().unwrap()
    };
    let pdf = build([AfterPrint, BeforeSave]);
    assert_eq!(pdf, build([BeforeSave, AfterPrint]));
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("updated").count(), 2);
    assert!(!text.contains("obsolete"));
}

#[test]
fn lifecycle_streams() {
    let mut doc = Document::new_with(settings_1());
    let long = js(&format!("/*{}*/", "é".repeat(17000)));
    doc.set_event_action(AfterSave, long.clone());
    let mut page = doc.start_page();
    page.set_close_action(long);
    page.finish();
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let refs = text
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("/JS ") && line.ends_with(" 0 R"))
        .collect::<Vec<_>>();
    assert_eq!(refs.len(), 2);
    assert_ne!(refs[0], refs[1]);
    for reference in refs {
        let id = reference.split_whitespace().nth(1).unwrap();
        let object = text
            .split_once(&format!("\n{id} 0 obj"))
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0;
        assert!(object.contains("stream\n"));
    }
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("lifecycle_streams", &pdf);
    }
}

#[test]
fn archival_diagnostics() {
    use Archival::*;
    for profile in [A1_B, A2_B, A3_B, A4, A4E, A4F] {
        let build = || {
            let mut doc = Document::new_with(SerializeSettings {
                configuration: ConfigurationBuilder::new()
                    .with_archival_validator(profile)
                    .finish()
                    .unwrap(),
                ..settings_1()
            });
            doc.set_metadata(metadata_2());
            doc.set_event_action(BeforeClose, js("/* bye */"));
            doc.start_page().finish();
            doc.start_page().set_close_action(js("/* leave */"));
            doc.start_page().set_open_action(js("/* enter */"));
            doc
        };
        let errors = validation_errors(build().finish());
        assert_eq!(errors.len(), 3);
        assert!(errors.contains(&ValidationError::ContainsPageActions(1)));
        assert!(errors.contains(&ValidationError::ContainsPageActions(2)));
        assert!(errors.contains(&ValidationError::ContainsDocumentActions));
        let (pdf, report) = build().finish_relaxed().unwrap();
        assert_eq!(report.len(), 3);
        assert!(report.iter().all(|(_, v)| v.archival() == Some(profile)));
        let text = String::from_utf8_lossy(&pdf);
        assert!(!text.contains("pdfaid:part"));
        assert_eq!(text.matches("/AA ").count(), 3);
    }
}

#[test]
fn changing_only_the_document_trigger_changes_the_instance_id() {
    let instance_id = |event| {
        let mut doc = Document::new_with(settings_1());
        doc.set_event_action(event, js("/* same script */"));
        doc.start_page().finish();
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let ids = text
            .rsplit_once("/ID [")
            .unwrap()
            .1
            .split_once(']')
            .unwrap()
            .0;
        ids.split_whitespace().nth(1).unwrap().to_owned()
    };
    assert_ne!(instance_id(BeforePrint), instance_id(AfterPrint));
}

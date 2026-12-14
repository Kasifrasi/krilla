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
    use krilla::{action::ImportDataAction, page::PageEvent, DocumentRequirement};
    use Archival::*;
    for profile in [A1_B, A2_B, A3_B, A4, A4E, A4F] {
        let declare = profile != A1_B;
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
            doc.start_page().set_event_action(
                PageEvent::Open,
                Some(ImportDataAction::new("values.fdf").unwrap().into()),
            );
            doc.register_interactive_page_template(
                "Extra",
                krilla::geom::Size::from_wh(200., 100.).unwrap(),
                |p| {
                    p.set_open_action(js("/* template */"));
                },
            )
            .unwrap();
            doc.set_requirement(DocumentRequirement::EnableJavaScripts, declare);
            doc
        };
        let errors = validation_errors(build().finish());
        assert_eq!(errors.len(), 5 + usize::from(declare));
        assert!(errors.contains(&ValidationError::ContainsTemplateActions));
        assert_eq!(
            errors.contains(&ValidationError::ContainsDocumentRequirements),
            declare
        );
        assert!(errors.contains(&ValidationError::ContainsMutatingAction(None)));
        assert!(errors.contains(&ValidationError::ContainsPageActions(1)));
        assert!(errors.contains(&ValidationError::ContainsPageActions(2)));
        assert!(errors.contains(&ValidationError::ContainsDocumentActions));
        let (pdf, report) = build().finish_relaxed().unwrap();
        assert_eq!(report.len(), errors.len());
        assert!(report.iter().all(|(_, v)| v.archival() == Some(profile)));
        let text = String::from_utf8_lossy(&pdf);
        assert!(!text.contains("pdfaid:part"));
        assert_eq!(text.matches("/AA ").count(), 4);
    }
}

#[test]
fn page_actions_can_import_fdf_and_chain_a_reset() {
    use krilla::action::{Action, ActionFieldFilter, ImportDataAction, ResetFormAction};
    use krilla::error::KrillaError;
    use krilla::page::PageEvent;
    assert!(ImportDataAction::new("").is_err());
    assert!(ImportDataAction::new("bad\0name").is_err());
    let build = |version, path: &str| {
        let mut doc = Document::new_with(SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_version(version)
                .finish()
                .unwrap(),
            ..settings_1()
        });
        let mut page = doc.start_page();
        let reset = ResetFormAction::new(ActionFieldFilter::All);
        page.set_open_action(js("old"));
        page.set_event_action(
            PageEvent::Open,
            Some(Action::from(ImportDataAction::new(path).unwrap()).then(reset)),
        );
        page.set_event_action(PageEvent::Close, js("removed").map(Action::from));
        page.set_close_action(None);
        page.finish();
        doc.finish()
    };
    for version in [PdfVersion::MIN, PdfVersion::Pdf17, PdfVersion::Pdf20] {
        let pdf = build(version, "forms/test.fdf").unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let page = text
            .split("endobj")
            .find(|obj| obj.contains("/Type /Page\n"))
            .unwrap();
        assert!(!page.contains("/JavaScript"));
        assert_eq!(
            page.matches("/UF (forms/test.fdf)").count(),
            usize::from(version >= PdfVersion::Pdf17)
        );
        let mut rest = page;
        for key in [
            "/AA <<",
            "/O <<",
            "/S /ImportData",
            "/F <<",
            "/F (forms/test.fdf)",
            "/Next <<",
            "/S /ResetForm",
        ] {
            rest = rest
                .split_once(key)
                .unwrap_or_else(|| panic!("missing {key} in {page}"))
                .1;
        }
    }
    assert!(matches!(
        build(PdfVersion::MIN, "währung.fdf"),
        Err(KrillaError::InvalidImportData(_))
    ));
    assert!(build(PdfVersion::Pdf17, "währung.fdf").is_ok());
}

#[test]
fn reader_requirements_are_explicit_and_versioned() {
    use krilla::{error::KrillaError, DocumentRequirement::*};
    let build = |version| {
        let mut doc = Document::new_with(SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_version(version)
                .finish()
                .unwrap(),
            ..settings_1()
        });
        doc.start_page().finish();
        doc.set_requirement(EnableJavaScripts, true);
        doc.set_requirement(AcroFormInteract, true);
        doc.set_requirement(EnableJavaScripts, true);
        doc
    };
    assert!(matches!(
        build(PdfVersion::MIN).finish(),
        Err(KrillaError::UnsupportedRequirement(EnableJavaScripts))
    ));
    assert!(matches!(
        build(PdfVersion::Pdf17).finish(),
        Err(KrillaError::UnsupportedRequirement(AcroFormInteract))
    ));
    for version in [PdfVersion::Pdf17, PdfVersion::Pdf20] {
        let mut doc = build(version);
        if version == PdfVersion::Pdf17 {
            doc.set_requirement(AcroFormInteract, false);
        }
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Requirements "));
        assert_eq!(text.matches("/S /EnableJavaScripts").count(), 1);
        assert_eq!(
            text.matches("/S /AcroFormInteract").count(),
            usize::from(version == PdfVersion::Pdf20)
        );
        assert!(!text.contains("/JS "));
    }
}

#[test]
fn requirement_options_and_handlers() {
    use krilla::{
        error::KrillaError, DocumentRequirement::*, RequirementHandler::*, RequirementOptions,
    };

    let build = |version, options| {
        let mut doc = Document::new_with(SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_version(version)
                .finish()
                .unwrap(),
            ..settings_1()
        });
        doc.start_page().finish();
        doc.set_requirement_options(EnableJavaScripts, options);
        doc.set_requirement(EnableJavaScripts, true);
        doc
    };
    let options = RequirementOptions {
        version: Some(PdfVersion::Pdf17),
        penalty: Some(0),
        handlers: vec![NoOp],
    };
    assert!(matches!(
        build(PdfVersion::Pdf17, options.clone()).finish(),
        Err(KrillaError::InvalidRequirement(_))
    ));
    assert!(matches!(
        build(
            PdfVersion::Pdf20,
            RequirementOptions {
                penalty: Some(101),
                ..Default::default()
            }
        )
        .finish(),
        Err(KrillaError::InvalidRequirement(_))
    ));
    let with_handler = || {
        let mut doc = build(PdfVersion::Pdf20, options.clone());
        doc.set_requirement_options(
            AcroFormInteract,
            RequirementOptions {
                version: Some(PdfVersion::Pdf20),
                penalty: Some(100),
                handlers: vec![JavaScript("check.forms".into()), NoOp],
            },
        );
        doc
    };
    assert!(matches!(
        with_handler().finish(),
        Err(KrillaError::InvalidRequirement(_))
    ));
    let mut doc = with_handler();
    doc.register_document_javascript("check.forms", js("/* fallback */").unwrap())
        .unwrap();
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/Type /ReqHandler").count(), 3);
    assert_eq!(text.matches("/Script ").count(), 1);
    let mut rest = text.as_ref();
    for key in [
        "/S /EnableJavaScripts",
        "/V /1.7",
        "/Penalty 0",
        "/RH [",
        "/S /NoOp",
        "/S /AcroFormInteract",
        "/V /2.0",
        "/Penalty 100",
        "/RH [",
        "/S /JS",
        "/Script (check.forms)",
        "/S /NoOp",
    ] {
        rest = rest
            .split_once(key)
            .unwrap_or_else(|| panic!("missing {key} in {text}"))
            .1;
    }
}

#[test]
fn requirement_extension_versions() {
    use krilla::{
        error::KrillaError, DocumentRequirement::*, RequirementExtension, RequirementOptions,
    };

    let build = |settings| {
        let mut doc = Document::new_with(settings);
        doc.start_page().finish();
        doc
    };
    let ext = RequirementExtension {
        prefix: "ISO_".into(),
        base_version: PdfVersion::Pdf20,
        level: 32001,
        url: "https://www.iso.org/standard/45874.html".into(),
        revision: Some(":2022".into()),
    };
    let second = RequirementExtension {
        level: 32002,
        url: "https://www.iso.org/standard/45875.html".into(),
        ..ext.clone()
    };
    let example = RequirementExtension {
        prefix: "ADBE".into(),
        base_version: PdfVersion::Pdf17,
        level: 3,
        url: "https://example.org/Level 3".into(),
        revision: None,
    };
    let mut doc = build(crate::settings_25());
    let options = RequirementOptions {
        version: Some(PdfVersion::Pdf17),
        penalty: Some(50),
        ..Default::default()
    };
    doc.set_requirement_options(AcroFormInteract, options.clone());
    doc.set_requirement_extensions(AcroFormInteract, vec![ext.clone(), second]);
    doc.set_requirement_extensions(EnableJavaScripts, vec![example.clone()]);
    doc.set_requirement(EnableJavaScripts, true);
    let pdf = doc.finish().unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("requirement_extensions", &pdf);
    }
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/V <<").count(), 2);
    assert!(!text.contains("/Type /Extensions"));
    assert_eq!(text.matches("/Type /DeveloperExtensions").count(), 3);
    assert!(!text.contains("/V /") && !text.contains("/Extensions <<"));
    let mut rest = text.as_ref();
    for token in [
        "/S /EnableJavaScripts",
        "/ADBE <<",
        "/BaseVersion /1.7",
        "/URL (https://example.org/Level%203)",
        "/S /AcroFormInteract",
        "/ISO_ [",
        "/BaseVersion /2.0",
        "/ExtensionLevel 32001",
        "/ExtensionRevision (:2022)",
        "/ExtensionLevel 32002",
        "/Penalty 50",
    ] {
        rest = rest
            .split_once(token)
            .unwrap_or_else(|| panic!("missing {token}"))
            .1;
    }

    let mut reserved = ext.clone();
    reserved.prefix = "Type".into();
    let mut outdated = ext.clone();
    outdated.base_version = PdfVersion::Pdf16;
    let mut missing_url = ext.clone();
    missing_url.url.clear();
    for (settings, list) in [
        (settings_1(), vec![ext.clone()]),
        (crate::settings_25(), vec![ext.clone(), ext.clone()]),
        (crate::settings_25(), vec![ext.clone(), example]),
        (crate::settings_25(), vec![reserved]),
        (crate::settings_25(), vec![outdated]),
        (crate::settings_25(), vec![missing_url]),
    ] {
        let mut doc = build(settings);
        doc.set_requirement_extensions(EnableJavaScripts, list);
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidRequirement(_))
        ));
    }
    let mut doc = build(crate::settings_25());
    doc.set_requirement_extensions(EnableJavaScripts, vec![ext.clone()]);
    doc.set_requirement_extensions(AcroFormInteract, vec![ext]);
    doc.set_requirement_extensions(EnableJavaScripts, vec![]);
    doc.set_requirement_options(AcroFormInteract, options);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/Extensions") && text.matches("/V /1.7").count() == 1);
}

#[test]
fn script_name_and_trigger_affect_the_instance_id() {
    let ids = |name: Option<&str>| {
        let mut doc = Document::new_with(settings_1());
        doc.set_metadata(metadata_2().document_id("series".into()));
        doc.start_page().finish();
        let action = js("void 0;");
        if let Some(name) = name {
            doc.register_document_javascript(name, action.unwrap())
                .unwrap();
        } else {
            doc.set_open_action(action);
        }
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let id = text
            .rsplit_once("/ID [")
            .unwrap()
            .1
            .split_once(']')
            .unwrap()
            .0;
        let mut parts = id.split_whitespace();
        (
            parts.next().unwrap().to_owned(),
            parts.next().unwrap().to_owned(),
        )
    };
    let original = ids(Some("first"));
    assert_eq!(original, ids(Some("first")));
    for changed in [ids(Some("second")), ids(None)] {
        assert_eq!(original.0, changed.0);
        assert_ne!(original.1, changed.1);
    }
}

use super::*;
use crate::{loc, metadata_2, settings_1, settings_26, settings_7, validation_errors};
use krilla::action::{Action, HideAction, JavaScriptAction, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target, WidgetAction, WidgetActions};
use krilla::configure::{ConfigurationBuilder, PdfVersion, ValidationError};
use krilla::error::KrillaError;
use krilla::form::WidgetLayout;
use krilla::SerializeSettings;

const LAYOUTS: [WidgetLayout; 2] = [WidgetLayout::MergeSingle, WidgetLayout::Separate];

fn script(source: &str) -> JavaScriptAction {
    JavaScriptAction::new(source).unwrap()
}

// The spare widget makes form.value a shared field on two pages. Form actions
// reference the name before the tree is registered.
fn example(settings: SerializeSettings, layout: WidgetLayout, events: WidgetActions) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    doc.set_widget_layout(layout);
    let mut button = FormField::push_button("apply".into());
    let mut value = FormField::checkbox("value".into(), false);
    for i in 0..2 {
        let mut page = doc.start_page();
        if i == 0 {
            let appearance = square_stream(page.surface().stream_builder(), red_fill(1.));
            let widget = button
                .new_widget(wh_to_rect(20., 20.), appearance)
                .with_actions(events.clone());
            page.add_widget_annotation(
                &mut button,
                Annotation::from(widget).with_location(Some(loc(1))),
            );
        }
        let widget = value.new_widget_auto(Rect::from_xywh(25., 0., 20., 20.).unwrap());
        page.add_widget_annotation(&mut value, widget.into());
    }
    let mut form = FieldGroup::new("form".into());
    form.push(button);
    form.push(value);
    let mut fields = FieldTree::new();
    fields.push(form);
    doc.set_field_tree(fields);
    doc
}

fn press(action: Action) -> WidgetActions {
    WidgetActions {
        mouse_press: Some(action.into()),
        ..Default::default()
    }
}

#[test]
fn field_visibility_and_sequence_order() {
    for layout in LAYOUTS {
        let show = HideAction::new("form.value".into(), false);
        let hide = HideAction::new("form.apply".into(), true).with_field("form.value".into());
        let next = Action::from(script("void 2;")).then(hide);
        let action = Action::from(show).then(next).then(script("void 4;"));
        let pdf = example(settings_1(), layout, press(action))
            .finish()
            .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/Next ").count(), 1);
        assert_eq!(text.matches("/S /Hide").count(), 2);
        let mut rest = text.as_ref();
        for token in [
            "/S /Hide",
            "/T (form.value)",
            "/H false",
            "/Next [",
            "/JS (void 2;)",
            "/S /Hide",
            "/T [(form.apply) (form.value)]",
            "/H true",
            "/JS (void 4;)",
        ] {
            rest = rest
                .split_once(token)
                .unwrap_or_else(|| panic!("missing {token}"))
                .1;
        }
        if crate::STORE.is_some() && layout == WidgetLayout::Separate {
            crate::write_snapshot_to_store("hide_sequence", &pdf);
        }
    }
}

#[test]
fn hide_targets_the_named_placement_on_a_later_page() {
    for layout in LAYOUTS {
        let mut settings = settings_1();
        settings.enable_tagging = false;
        let mut doc = Document::new_with(settings);
        doc.set_widget_layout(layout);
        let mut shared = FormField::checkbox("shared".into(), false);
        let mut single = FormField::checkbox("single".into(), false);
        let rect = wh_to_rect(20., 20.);
        let hide = HideAction::widget(1, "copy".into(), true);
        let show = HideAction::new("shared".into(), false).with_widget(1, "only".into());
        let link = LinkAnnotation::new(rect, Target::Action(Action::from(hide).then(show)));
        let mut page = doc.start_page();
        page.add_annotation(link.into());
        let copy = || Rect::from_xywh(25., 0., 20., 20.).unwrap();
        let widget = shared
            .new_widget_auto(copy())
            .with_annotation_name("copy".into());
        page.add_widget_annotation(&mut shared, widget.into());
        page.finish();
        let mut page = doc.start_page();
        let widget = shared
            .new_widget_auto(copy())
            .with_annotation_name("copy".into());
        page.add_widget_annotation(&mut shared, widget.into());
        let widget = single
            .new_widget_auto(rect)
            .with_annotation_name("only".into());
        page.add_widget_annotation(&mut single, widget.into());
        page.finish();
        let mut fields = FieldTree::new();
        fields.push(shared);
        fields.push(single);
        doc.set_field_tree(fields);
        let pdf = doc.finish().unwrap();
        if crate::STORE.is_some() {
            let name = match layout {
                WidgetLayout::Separate => "hide_widget_separate",
                WidgetLayout::MergeSingle => "hide_widget_merged",
            };
            crate::write_snapshot_to_store(name, &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        let second = text
            .split("/Annots [")
            .nth(2)
            .unwrap()
            .split_once(']')
            .unwrap()
            .0;
        let (copy, only) = second.split_once(" 0 R ").unwrap();
        assert!(text.contains(&format!("/T {copy} 0 R")));
        assert!(text.contains(&format!("/T [(shared) {only}]")));
    }
}

#[test]
fn unknown_hide_targets_fail_inside_sequences() {
    let hide = HideAction::new("form.value".into(), true).with_widget(0, "missing".into());
    assert!(matches!(
        example(settings_1(), WidgetLayout::Separate, press(hide.into())).finish(),
        Err(KrillaError::InvalidWidget(
            "unknown widget name on target page"
        ))
    ));
    for name in ["value", "form.missing", "form.Value", ""] {
        let hide = HideAction::new("form.value".into(), true).with_field(name.into());
        let action = Action::from(script("void 0; /*first*/")).then(hide);
        assert_eq!(
            example(settings_1(), WidgetLayout::Separate, press(action))
                .finish()
                .err(),
            Some(KrillaError::UnknownActionField(name.into()))
        );
    }
    let script =
        JavaScriptAction::calculate(krilla::form::format::Calculation::Sum, &["unknown"]).unwrap();
    let action = Action::from(HideAction::new("form.value".into(), true)).then(script);
    assert_eq!(
        example(settings_1(), WidgetLayout::MergeSingle, press(action))
            .finish()
            .err(),
        Some(KrillaError::UnknownActionField("unknown".into()))
    );
}

#[test]
fn chained_visibility_is_prohibited_even_in_pdf_a4() {
    for layout in LAYOUTS {
        for settings in [settings_7(), settings_26()] {
            let action = Action::from(script("void 0; /*button*/"))
                .then(HideAction::new("form.value".into(), false));
            let errors = validation_errors(example(settings, layout, press(action)).finish());
            assert!(errors.contains(&ValidationError::ContainsMutatingAction(Some(loc(1)))));
        }
    }
}

fn page_events() -> WidgetActions {
    WidgetActions {
        page_open: Some(
            WidgetAction::from(script("void 0; /*opened*/")).then(script("void 0; /*after*/")),
        ),
        page_close: Some(script("void 0; /*closed*/").into()),
        page_visible: Some(script("void 0; /*visible*/").into()),
        page_invisible: Some(script("void 0; /*hidden*/").into()),
        ..Default::default()
    }
}

#[test]
fn widget_page_events_are_local_and_versioned() {
    let settings = |version| SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_version(version)
            .finish()
            .unwrap(),
        ..settings_1()
    };
    for layout in LAYOUTS {
        let result = example(settings(PdfVersion::Pdf14), layout, page_events()).finish();
        assert!(
            matches!(result, Err(KrillaError::InvalidWidget(reason)) if reason.contains("1.5"))
        );
        let pdf = example(settings(PdfVersion::Pdf15), layout, page_events())
            .finish()
            .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/AA <<").count(), 1);
        assert_eq!(text.matches("/Next <<").count(), 1);
        assert_eq!(text.matches("/S /JavaScript").count(), 5);
        let owner = text
            .split_once("/AA <<")
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0;
        for (key, script) in [
            ("PO", "void 0; /*opened*/"),
            ("PC", "void 0; /*closed*/"),
            ("PV", "void 0; /*visible*/"),
            ("PI", "void 0; /*hidden*/"),
        ] {
            let entry = format!("/{key} <<");
            assert_eq!(owner.matches(&entry).count(), 1);
            let action = owner
                .split_once(&entry)
                .unwrap()
                .1
                .split_once(">>")
                .unwrap()
                .0;
            assert!(action.contains(&format!("/JS ({script})")));
        }
        let errors = validation_errors(example(settings_7(), layout, page_events()).finish());
        assert!(errors.contains(&ValidationError::ContainsAdditionalActions(Some(loc(1)))));
        let pdf = example(settings_26(), layout, page_events())
            .finish()
            .unwrap();
        if crate::STORE.is_some() {
            let name = match layout {
                WidgetLayout::MergeSingle => "widget_pages_A4",
                WidgetLayout::Separate => "widget_pages_separate_A4",
            };
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
}

#[test]
fn uri_actions_escape_utf8_and_preserve_relative_references() {
    for version in [PdfVersion::Pdf14, PdfVersion::Pdf17, PdfVersion::Pdf20] {
        let settings = SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_version(version)
                .finish()
                .unwrap(),
            ..settings_1()
        };
        let action = Action::from(LinkAction::new("https://[::1]/café".into()))
            .then(LinkAction::new("../a b/%2F?q=日本&n=1#résumé".into()))
            .then(LinkAction::new("#section".into()));
        let pdf = example(settings, WidgetLayout::Separate, press(action))
            .finish()
            .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/URI (https://[::1]/caf%C3%A9)"));
        let next = text.split_once("/Next [").unwrap().1;
        assert!(next.contains("/URI (../a%20b/%2F?q=%E6%97%A5%E6%9C%AC&n=1#r%C3%A9sum%C3%A9)"));
        assert!(next.contains("/URI (#section)"));
    }
}

#[test]
fn link_chain_checks_scripts_and_keeps_stream_references() {
    let make = |settings| {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(metadata_2());
        let action = Action::from(LinkAction::new("https://example.invalid".into()))
            .then(script(&format!("/*{}*/ next()", "x".repeat(33000))));
        let link = LinkAnnotation::new(wh_to_rect(50., 20.), Target::Action(action));
        doc.start_page()
            .add_annotation(Annotation::from(link).with_location(Some(loc(4))));
        doc.finish()
    };
    let pdf = make(settings_1()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let next = text.split_once("/Next <<").unwrap().1;
    let id = next
        .split_once("/JS ")
        .unwrap()
        .1
        .split_whitespace()
        .next()
        .unwrap();
    assert!(text.contains(&format!("\n{id} 0 obj")));
    assert!(validation_errors(make(settings_7()))
        .contains(&ValidationError::ContainsLinkJavaScript(Some(loc(4)))));
}

#[test]
fn reset_in_sequence_expands_group() {
    for layout in LAYOUTS {
        let action = Action::from(script("void 0;"))
            .then(JavaScriptAction::reset_fields(&["form"]).unwrap());
        let pdf = example(settings_1(), layout, press(action))
            .finish()
            .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text
            .split_once("/Next <<")
            .unwrap()
            .1
            .contains(r#"this.resetForm(["form.apply", "form.value"]);"#));
    }
}

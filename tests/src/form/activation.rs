use super::*;
use crate::{loc, metadata_2, settings_1, validation_errors};
use krilla::action::{Action, JavaScriptAction, LinkAction};
use krilla::annotation::{Annotation, WidgetAction, WidgetActions};
use krilla::configure::{Archival, ConfigurationBuilder, ValidationError};
use krilla::error::KrillaError;
use krilla::form::WidgetLayout;
use krilla::SerializeSettings;

const LAYOUTS: [WidgetLayout; 2] = [WidgetLayout::MergeSingle, WidgetLayout::Separate];

fn script(js: &str) -> WidgetAction {
    JavaScriptAction::new(js).unwrap().into()
}

fn button(
    settings: SerializeSettings,
    layout: WidgetLayout,
    activation: Option<WidgetAction>,
    events: WidgetActions,
) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    doc.set_widget_layout(layout);
    let mut field = FormField::push_button("button".into());
    let mut page = doc.start_page();
    let mut surface = page.surface();
    let appearance = square_stream(surface.stream_builder(), red_fill(1.0));
    surface.finish();
    let mut widget = field
        .new_widget(wh_to_rect(10.0, 10.0), appearance)
        .with_action_activate(Some(script("discarded()")))
        .with_actions(events);
    widget.set_action_activate(activation);
    page.add_widget_annotation(
        &mut field,
        Annotation::from(widget).with_location(Some(loc(2))),
    );
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    doc
}

#[test]
fn activation_belongs_to_widget() {
    for layout in LAYOUTS {
        let pdf = button(
            settings_1(),
            layout,
            Some(Action::ResetForm(ResetFormAction::default()).into()),
            WidgetActions::default(),
        )
        .finish()
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/A <<").count(), 1);
        assert!(!text.contains("/AA <<"));
        assert!(!text.contains("discarded"));
        let widget = text
            .split_once("/Subtype /Widget")
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0;
        assert!(widget.contains("/A <<"));
        assert!(widget.contains("/S /ResetForm"));
        if matches!(layout, WidgetLayout::Separate) {
            assert!(widget.contains("/Parent "));
            assert!(!widget.contains("/FT "));
        }
    }
}

#[test]
fn activation_script_and_additional_events_coexist() {
    for layout in LAYOUTS {
        let pdf = button(
            settings_1(),
            layout,
            Some(script(&format!("/*{}*/ activate()", "x".repeat(33000)))),
            WidgetActions {
                focus: Some(script("focus()")),
                ..Default::default()
            },
        )
        .finish()
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/AA <<").count(), 1);
        assert_eq!(text.matches("/S /JavaScript").count(), 2);
        assert!(text.contains("/Fo <<"));
        assert!(text.contains("/JS (focus())"));
        let reference = text
            .split_once("/A <<")
            .unwrap()
            .1
            .split_once("/JS ")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap();
        let id = reference.strip_suffix(" 0 R").unwrap();
        assert!(text.contains(&format!("\n{id} 0 obj")));
    }
}

#[test]
fn mouse_release_is_never_silently_shadowed() {
    for layout in LAYOUTS {
        let events = WidgetActions {
            mouse_release: Some(script("release()")),
            ..Default::default()
        };
        let result = button(
            settings_1(),
            layout,
            Some(script("activate()")),
            events.clone(),
        )
        .finish();
        assert!(
            matches!(result, Err(KrillaError::InvalidWidget(reason)) if reason.contains("mouse release"))
        );
        let pdf = button(settings_1(), layout, None, events).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(!text.contains("/A <<"));
        assert!(text.contains("/U <<"));
        assert!(text.contains("/JS (release())"));
    }
}

#[test]
fn widget_activation_is_prohibited_even_in_pdf_a4() {
    use Archival::*;
    for profile in [A1_B, A2_B, A3_B, A4, A4F, A4E] {
        let settings = SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_archival_validator(profile)
                .finish()
                .unwrap(),
            ..settings_1()
        };
        for layout in LAYOUTS {
            let doc = |action| {
                button(
                    settings.clone(),
                    layout,
                    Some(action),
                    WidgetActions::default(),
                )
            };
            let link = Action::Link(LinkAction::new("https://example.org/".into()));
            let expected = ValidationError::ContainsWidgetActivation(Some(loc(2)));
            assert_eq!(
                validation_errors(doc(link.into()).finish()),
                vec![expected.clone()]
            );
            let (_, report) = doc(script("activate()")).finish_relaxed().unwrap();
            assert_eq!(report.len(), 1);
            assert_eq!(report[0].0, expected);
            assert_eq!(report[0].1.archival(), Some(profile));
        }
    }
}

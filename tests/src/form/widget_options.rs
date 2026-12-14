use super::*;
use crate::{
    metadata_2, settings_1, settings_17, settings_19, settings_25, settings_26, settings_7,
};
use krilla::annotation::{
    NamedAppearanceStream, Visibility, WidgetAnnotation, WidgetHighlight, WidgetRotation,
    WidgetStyle,
};
use krilla::configure::{ConfigurationBuilder, PdfVersion, ValidationError};
use krilla::error::KrillaError;
use krilla::form::WidgetLayout;
use krilla::SerializeSettings;

const LAYOUTS: [WidgetLayout; 2] = [WidgetLayout::MergeSingle, WidgetLayout::Separate];
type Button = WidgetAnnotation<NamedAppearanceStream>;

fn button(
    settings: SerializeSettings,
    layout: WidgetLayout,
    configure: impl FnOnce(Button) -> Button,
) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    doc.set_widget_layout(layout);
    let mut page = doc.start_page();
    let mut field = FormField::push_button("submit".into()).with_alt_name(Some("Send form".into()));
    assert_eq!(field.alt_name(), Some("Send form"));
    let widget = field.new_widget_auto(wh_to_rect(100., 32.), "Send".into(), text_style());
    page.add_widget_annotation(&mut field, configure(widget).into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    doc
}

#[test]
fn explicit_highlights_override_the_default_without_removing_down_streams() {
    for layout in LAYOUTS {
        for (highlight, name) in [
            (WidgetHighlight::Auto, "P"),
            (WidgetHighlight::None, "N"),
            (WidgetHighlight::Invert, "I"),
            (WidgetHighlight::Outline, "O"),
            (WidgetHighlight::Push, "P"),
            (WidgetHighlight::Toggle, "T"),
        ] {
            for down in [false, true] {
                let mut doc = Document::new_with(settings_1());
                doc.set_widget_layout(layout);
                let mut page = doc.start_page();
                let mut surface = page.surface();
                let normal = square_stream(surface.stream_builder(), blue_fill(1.));
                let pressed = down.then(|| square_stream(surface.stream_builder(), red_fill(1.)));
                surface.finish();
                let rect = wh_to_rect(10., 10.);
                let mut tree = FieldTree::new();
                let mut push = FormField::push_button("button".into());
                let widget = push
                    .new_widget(rect, normal.clone())
                    .with_highlight(highlight)
                    .with_down_appearance(pressed.clone());
                page.add_widget_annotation(&mut push, widget.into());
                tree.push(push);
                let mut check = FormField::checkbox("check".into(), true);
                let widget = check
                    .new_widget(
                        Rect::from_xywh(20., 0., 10., 10.).unwrap(),
                        normal.clone(),
                        normal.clone(),
                    )
                    .with_highlight(highlight)
                    .with_off_down_appearance(pressed.clone())
                    .with_on_down_appearance(pressed.clone());
                page.add_widget_annotation(&mut check, widget.into());
                tree.push(check);
                let mut signature = FormField::signature("signature".into());
                let widget = signature
                    .new_widget(Rect::from_xywh(40., 0., 10., 10.).unwrap(), normal)
                    .with_highlight(highlight)
                    .with_down_appearance(pressed);
                page.add_widget_annotation(&mut signature, widget.into());
                tree.push(signature);
                page.finish();
                doc.set_field_tree(tree);
                let pdf = doc.finish().unwrap();
                let text = String::from_utf8_lossy(&pdf);
                let count = if highlight == WidgetHighlight::Auto && !down {
                    0
                } else {
                    3
                };
                assert_eq!(text.matches("/H /").count(), count);
                assert_eq!(text.matches(&format!("/H /{name}\n")).count(), count);
                assert_eq!(text.matches("/D ").count(), if down { 3 } else { 0 });
            }
        }
    }
}

#[test]
fn button_captions_share_appearance_characteristics_and_follow_the_final_text() {
    for layout in LAYOUTS {
        let pdf = button(settings_1(), layout, |w| {
            w.with_normal_caption("".into())
                .with_rollover_caption("Preview".into())
                .with_alternate_caption("Sending".into())
                .with_style(WidgetStyle::new().with_background(rgb::Color::black()))
        })
        .finish()
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/MK <<").count(), 1);
        let mk = text
            .split_once("/MK <<")
            .unwrap()
            .1
            .split_once(">>")
            .unwrap()
            .0;
        for entry in ["/CA ()", "/RC (Preview)", "/AC (Sending)", "/BG [0 0 0]"] {
            assert!(mk.contains(entry), "{mk}");
        }
        assert!(
            !text.contains(" Tm"),
            "empty caption still drew the original text"
        );
        assert!(!text.contains("/D <<") && !text.contains("/R <<"));
    }
}

#[test]
fn each_widget_can_describe_itself_without_changing_the_field_tooltip() {
    let mut doc = Document::new_with(settings_25());
    let mut page = doc.start_page();
    let mut field =
        FormField::checkbox("consent".into(), false).with_alt_name(Some("Consent".into()));
    for (x, lang, contents) in [(0., "en", "Yes"), (30., "de", "Ja")] {
        let widget = field
            .new_widget_auto(Rect::from_xywh(x, 0., 20., 20.).unwrap())
            .with_contents(contents.into())
            .with_lang(lang.into());
        page.add_widget_annotation(&mut field, widget.into());
    }
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/TU (Consent)").count(), 1);
    for (lang, contents) in [("en", "Yes"), ("de", "Ja")] {
        let widget = text
            .split("endobj")
            .find(|obj| obj.contains(&format!("/Contents ({contents})")))
            .unwrap();
        assert!(widget.contains("/Subtype /Widget") && widget.contains(&format!("/Lang ({lang})")));
        assert!(!widget.contains("/TU "));
    }
}

#[test]
fn additional_flags_compose_with_style_and_enforce_pdf_version() {
    for layout in LAYOUTS {
        let configure = |w: Button| {
            w.with_toggle_no_view(true)
                .with_no_rotate(true)
                .with_no_zoom(true)
                .with_style(
                    WidgetStyle::new()
                        .with_rotation(WidgetRotation::Deg90)
                        .with_visibility(Visibility::PrintOnly)
                        .with_locked(true),
                )
        };
        let settings = SerializeSettings {
            configuration: ConfigurationBuilder::new()
                .with_version(PdfVersion::Pdf15)
                .finish()
                .unwrap(),
            ..settings_1()
        };
        let pdf = button(settings, layout, configure).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        // Print + NoZoom + NoRotate + NoView + Locked + ToggleNoView.
        assert!(text.contains("/F 444\n") && text.contains("/R 90\n"));
        assert!(matches!(button(settings_17(), layout, configure).finish(),
            Err(KrillaError::InvalidWidget(reason)) if reason.contains("1.5")));
        assert!(
            matches!(button(settings_1(), layout, |w| w.with_lang("de".into())).finish(),
            Err(KrillaError::InvalidWidget(reason)) if reason.contains("2.0"))
        );
    }
}

#[test]
fn archival_widgets_allow_fixed_orientation_but_never_toggle_visibility() {
    for (profile, settings) in [
        ("1b", settings_19()),
        ("2b", settings_7()),
        ("4", settings_26()),
    ] {
        for layout in LAYOUTS {
            let pdf = button(settings.clone(), layout, |w| {
                let widget = w
                    .with_contents("Send the form".into())
                    .with_highlight(WidgetHighlight::Outline)
                    .with_no_zoom(true)
                    .with_no_rotate(true);
                if profile == "4" {
                    widget.with_lang("en-US".into())
                } else {
                    widget
                }
            })
            .finish()
            .unwrap();
            let text = String::from_utf8_lossy(&pdf);
            for entry in [
                "/F 28\n",
                "/CA (Send)",
                "/Contents (Send the form)",
                "/TU (Send form)",
                "/H /O",
            ] {
                assert!(text.contains(entry), "{profile} {entry}");
            }
            assert_eq!(text.contains("/Lang (en-US)"), profile == "4");
            if crate::STORE.is_some() {
                let layout = if layout == WidgetLayout::Separate {
                    "separate"
                } else {
                    "merged"
                };
                crate::write_snapshot_to_store(
                    &format!("validate_widget_{layout}_A{profile}"),
                    &pdf,
                );
            }
            let result = button(settings.clone(), layout, |w| w.with_toggle_no_view(true)).finish();
            if profile == "1b" {
                assert!(matches!(result, Err(KrillaError::InvalidWidget(_))));
            } else {
                assert!(
                    matches!(result,Err(KrillaError::Validation(ref errors)) if errors.iter().any(|(e,_)|matches!(e,ValidationError::WidgetNotVisibleAndPrintable(_))))
                );
            }
        }
    }
}

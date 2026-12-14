use super::*;
use crate::{
    metadata_2, settings_1, settings_17, settings_19, settings_25, settings_26, settings_7,
};
use krilla::annotation::{
    NamedAppearanceStream, Visibility, WidgetAnnotation, WidgetHighlight, WidgetRotation,
    WidgetStyle,
};
use krilla::blend::BlendMode;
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
    let language = |lang: &str| {
        button(settings_25(), WidgetLayout::MergeSingle, |w| {
            w.with_lang(lang.into())
        })
        .finish()
    };
    for valid in ["", "de-CH", "zh-Hant-TW", "x-private", "i-default"] {
        language(valid).unwrap();
    }
    for invalid in ["de_DE", "de--DE", "123", "de-", "x", "en-123456789"] {
        assert!(matches!(
            language(invalid),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
}

#[test]
fn button_metadata_and_names_are_scoped_to_the_page() {
    for layout in LAYOUTS {
        for same_page in [true, false] {
            let mut doc = Document::new_with(settings_1());
            doc.set_widget_layout(layout);
            let mut page = doc.start_page();
            let mut check = FormField::checkbox("check".into(), true);
            let widget = check
                .new_widget_auto(wh_to_rect(20., 20.))
                .with_annotation_name("mark".into())
                .with_modification_date(crate::metadata::datetime())
                .with_normal_caption("X".into());
            page.add_widget_annotation(&mut check, widget.into());
            if !same_page {
                page.finish();
                page = doc.start_page();
            }
            let mut radio = FormField::radio("radio".into(), Some("item".into()));
            let widget = radio
                .new_widget_auto(Rect::from_xywh(30., 0., 20., 20.).unwrap(), "item".into())
                .with_annotation_name("mark".into())
                .with_normal_caption("O".into());
            page.add_widget_annotation(&mut radio, widget.into());
            page.finish();
            let mut tree = FieldTree::new();
            tree.push(check);
            tree.push(radio);
            doc.set_field_tree(tree);
            let result = doc.finish();
            if same_page {
                assert!(matches!(result, Err(KrillaError::InvalidWidget(reason))
                    if reason.contains("duplicate annotation name")));
                continue;
            }
            let pdf = result.unwrap();
            let text = String::from_utf8_lossy(&pdf);
            assert_eq!(text.matches("/NM (mark)").count(), 2);
            assert_eq!(text.matches("/M (D:20241108222318+01'12)").count(), 1);
            for (caption, state) in [("X", "Yes"), ("O", "item")] {
                let widget = text
                    .split("endobj")
                    .find(|obj| obj.contains(&format!("/CA ({caption})")))
                    .unwrap();
                assert!(widget.contains("/MK <<") && widget.contains("/NM (mark)"));
                assert!(widget.contains(&format!("/AS /{state}")));
            }
        }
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
        let pdf = button(settings.clone(), layout, configure)
            .finish()
            .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        // Print + NoZoom + NoRotate + NoView + Locked + ToggleNoView.
        assert!(text.contains("/F 444\n") && text.contains("/R 90\n"));
        let locked = |w| configure(w).with_locked_contents(true);
        assert!(matches!(button(settings, layout, locked).finish(),
            Err(KrillaError::InvalidWidget(reason)) if reason.contains("1.7")));
        let pdf = button(settings_1(), layout, locked).finish().unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains("/F 956\n"));
        assert!(matches!(button(settings_17(), layout, configure).finish(),
            Err(KrillaError::InvalidWidget(reason)) if reason.contains("1.5")));
        assert!(
            matches!(button(settings_1(), layout, |w| w.with_lang("de".into())).finish(),
            Err(KrillaError::InvalidWidget(reason)) if reason.contains("2.0"))
        );
    }
}

#[test]
fn widget_associations_reuse_registered_file_specs() {
    let associate = |w: Button| w.with_associated_files(vec!["emojis.txt".into()]);
    for layout in LAYOUTS {
        let mut doc = button(settings_25(), layout, associate);
        let mut file = crate::embed::file_1();
        file.mime_type = None;
        file.modification_date = None;
        doc.embed_file(file).unwrap();
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let stream = text
            .split("endobj")
            .find(|s| s.contains("/Type /EmbeddedFile"))
            .unwrap();
        assert!(stream.contains("/Subtype /application#2Foctet-stream"));
        assert!(!stream.contains("/Params"));
    }
    for (profile, settings, layout) in [
        ("3b", crate::settings_10(), WidgetLayout::MergeSingle),
        ("4f", crate::settings_27(), WidgetLayout::Separate),
    ] {
        let mut doc = button(settings, layout, associate);
        doc.embed_file(crate::embed::file_1()).unwrap();
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let (file, _) = text.split_once("/Type /Filespec").unwrap();
        let id = file
            .rsplit_once(" 0 obj")
            .unwrap()
            .0
            .lines()
            .last()
            .unwrap();
        let widget = text
            .split("endobj")
            .find(|s| s.contains("/Subtype /Widget"))
            .unwrap();
        assert!(widget.contains(&format!("/AF [{id} 0 R]")));
        assert_eq!(text.matches("/Type /Filespec").count(), 1);
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("validate_widget_files_A{profile}"), &pdf);
        }
    }
    assert!(
        matches!(button(settings_1(), WidgetLayout::Separate, associate).finish(),
        Err(KrillaError::InvalidWidget(reason)) if reason.contains("PDF/A-3"))
    );
    assert!(
        matches!(button(settings_25(), WidgetLayout::MergeSingle, associate).finish(),
        Err(KrillaError::InvalidWidget(reason)) if reason.contains("not embedded"))
    );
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
                    widget
                        .with_lang("en-US".into())
                        .with_blend_mode(BlendMode::Multiply)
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
            assert_eq!(text.contains("/BM /Multiply"), profile == "4");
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
    let legacy = button(settings_1(), WidgetLayout::Separate, |w| {
        w.with_blend_mode(BlendMode::Multiply)
    });
    assert!(
        matches!(legacy.finish(), Err(KrillaError::InvalidWidget(reason)) if reason.contains("2.0"))
    );
}

fn icons(settings: SerializeSettings, layout: WidgetLayout, conditional: bool) -> Document {
    use krilla::annotation::{ButtonIcons, ButtonTextPosition, IconScale, IconScaleType};
    let mut doc = Document::new_with(settings);
    doc.set_widget_layout(layout);
    doc.set_metadata(metadata_2());
    let mut page = doc.start_page();
    let mut field =
        FormField::push_button("color".into()).with_alt_name(Some("Color sample".into()));
    let normal = square_stream(page.surface().stream_builder(), blue_fill(1.));
    let rect = Rect::from_xywh(50., 50., 32., 32.).unwrap();
    let widget = if conditional {
        let over = square_stream(page.surface().stream_builder(), red_fill(1.));
        let down = square_stream(page.surface().stream_builder(), green_fill(1.));
        let icons = ButtonIcons::new(normal.clone())
            .with_rollover(over.clone())
            .with_down(down.clone())
            .with_text_position(ButtonTextPosition::IconOnly)
            .with_scaling(IconScale::Bigger, IconScaleType::Anamorphic)
            .with_alignment(NormalizedF32::ZERO, NormalizedF32::ONE)
            .with_fit_bounds(true);
        field
            .new_widget(rect, normal)
            .with_rollover_appearance(Some(over))
            .with_down_appearance(Some(down))
            .with_button_icons(icons)
            .with_normal_caption("Blue".into())
    } else {
        field.new_widget_icon(rect, normal)
    };
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    doc
}

#[test]
fn push_button_icons_reuse_the_appearance_objects() {
    for layout in LAYOUTS {
        for conditional in [true, false] {
            let pdf = icons(
                if conditional {
                    settings_1()
                } else {
                    settings_26()
                },
                layout,
                conditional,
            )
            .finish()
            .unwrap();
            let text = String::from_utf8_lossy(&pdf);
            assert_eq!(text.matches("/MK <<").count(), 1);
            assert!(text.contains("/TP 1") && text.contains("/IF <<"));
            let count = if conditional { 3 } else { 1 };
            let mut ids = std::collections::BTreeSet::new();
            for (key, mode) in [("/I ", "N"), ("/RI ", "R"), ("/IX ", "D")]
                .into_iter()
                .take(count)
            {
                let id = text
                    .split(key)
                    .nth(1)
                    .unwrap()
                    .split_whitespace()
                    .next()
                    .unwrap();
                assert!(ids.insert(id));
                if conditional {
                    assert!(text.contains(&format!("/{mode} {id} 0 R")));
                    assert!(!text.contains("/AS /Yes"));
                } else {
                    assert!(text.contains(&format!("/Yes {id} 0 R")));
                    assert!(text.contains("/AS /Yes"));
                }
                assert!(text
                    .split(&format!("\n{id} 0 obj"))
                    .nth(1)
                    .unwrap()
                    .split("endobj")
                    .next()
                    .unwrap()
                    .contains("/Subtype /Form"));
            }
            if conditional {
                assert!(!text.contains("/A [0 1]"));
                for key in ["/CA (Blue)", "/SW /B", "/S /A", "/FB true"] {
                    assert!(text.contains(key), "{key}");
                }
            } else {
                assert!(text.contains("/A [0.5 0.5]"));
                for key in ["/RI ", "/IX ", "/FB "] {
                    assert!(!text.contains(key));
                }
            }
            if crate::STORE.is_some() && layout == WidgetLayout::MergeSingle {
                crate::write_snapshot_to_store(
                    if conditional {
                        "button_icons"
                    } else {
                        "button_icon_A4"
                    },
                    &pdf,
                );
            }
        }
    }
}

#[test]
fn icon_fit_bounds_and_automatic_captions_are_checked() {
    for layout in LAYOUTS {
        assert!(matches!(
            icons(settings_17(), layout, true).finish(),
            Err(KrillaError::InvalidWidget(_))
        ));
        let mut doc = Document::new();
        let mut page = doc.start_page();
        let stream = square_stream(page.surface().stream_builder(), blue_fill(1.));
        page.finish();
        let doc = button(settings_1(), layout, |widget| {
            widget.with_button_icons(krilla::annotation::ButtonIcons::new(stream))
        });
        assert!(matches!(doc.finish(), Err(KrillaError::InvalidWidget(_))));
    }
}

#[test]
fn widget_layers_share_groups_and_resolve_membership() {
    use krilla::annotation::{LayerPolicy, WidgetLayer};

    let common = WidgetLayer::new("Common");
    let extra = WidgetLayer::new("Extra").with_initial_visibility(false);
    let layered = |settings, layout, second: WidgetLayer| {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(metadata_2());
        doc.set_widget_layout(layout);
        let mut tree = FieldTree::new();
        for index in 0..2 {
            let mut page = doc.start_page();
            let name = format!("button{index}");
            let mut field = FormField::push_button(name.clone()).with_alt_name(Some(name));
            let w = field.new_widget_auto(wh_to_rect(100., 32.), "Send".into(), text_style());
            let w = if index == 0 {
                w.with_layer(common.clone())
            } else {
                w.with_layers(vec![second.clone(), extra.clone()], LayerPolicy::AnyOff)
            };
            page.add_widget_annotation(&mut field, w.into());
            tree.push(field);
        }
        doc.set_field_tree(tree);
        doc.finish()
    };

    for (profile, settings, layout) in [
        ("2b", settings_7(), WidgetLayout::MergeSingle),
        ("4", settings_26(), WidgetLayout::Separate),
    ] {
        let pdf = layered(settings, layout, common.clone()).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let group = |name| {
            let (before, _) = text
                .split_once(&format!("/Type /OCG\n  /Name ({name})"))
                .unwrap();
            let id = before
                .rsplit_once(" 0 obj")
                .unwrap()
                .0
                .lines()
                .last()
                .unwrap();
            format!("{id} 0 R")
        };
        let a = group("Common");
        let b = group("Extra");
        assert_eq!(text.matches("/Type /OCG\n").count(), 2);
        assert_eq!(text.matches(&format!("/OCGs [{a} {b}]")).count(), 2);
        for entry in [
            format!("/Order [{a} {b}]"),
            format!("/OFF [{b}]"),
            format!("/OC {a}"),
            "/Type /OCMD".into(),
            "/P /AnyOff".into(),
        ] {
            assert!(text.contains(&entry), "{entry}");
        }
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("validate_widget_layers_A{profile}"), &pdf);
        }
    }

    assert!(matches!(
        layered(settings_17(), WidgetLayout::Separate, common.clone()),
        Err(KrillaError::InvalidWidget(_))
    ));
    assert!(matches!(
        layered(
            settings_1(),
            WidgetLayout::MergeSingle,
            common.clone().with_initial_visibility(false)
        ),
        Err(KrillaError::InvalidWidget(_))
    ));
    for layers in [
        vec![],
        vec![WidgetLayer::new(" ")],
        vec![extra.clone(), extra.clone()],
    ] {
        assert!(matches!(
            button(settings_1(), WidgetLayout::Separate, |w| w
                .with_layers(layers, LayerPolicy::AllOn))
            .finish(),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
}

// The icon-fit dictionary is shared by widgets and FDF (Tables 247 and 250).
#[test]
fn icon_fit_in_both_editions() {
    use krilla::annotation::{ButtonIcons, IconScale, IconScaleType};
    for settings in [settings_1(), settings_25()] {
        let mut doc = Document::new_with(settings);
        let mut page = doc.start_page();
        let mut tree = FieldTree::new();
        for (scale, name) in [
            (IconScale::Always, "A"),
            (IconScale::Bigger, "B"),
            (IconScale::Smaller, "S"),
            (IconScale::Never, "N"),
        ] {
            let mut field = FormField::push_button(name.into());
            let normal = square_stream(page.surface().stream_builder(), blue_fill(1.));
            let scaled = name != "A";
            let mut icons = ButtonIcons::new(normal.clone());
            if scaled {
                icons = icons
                    .with_scaling(scale, IconScaleType::Anamorphic)
                    .with_alignment(NormalizedF32::ZERO, NormalizedF32::ONE)
                    .with_fit_bounds(true);
            }
            let widget = field
                .new_widget(wh_to_rect(32., 32.), normal)
                .with_button_icons(icons);
            page.add_widget_annotation(&mut field, widget.into());
            tree.push(field);
        }
        page.finish();
        doc.set_field_tree(tree);
        let bytes = doc.finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        for name in ["A", "B", "S", "N"] {
            let obj = pdf
                .split("endobj")
                .find(|s| s.contains(&format!("/SW /{name}")))
                .unwrap();
            let fit = obj
                .split_once("/IF <<")
                .unwrap()
                .1
                .split_once(">>")
                .unwrap()
                .0;
            if name == "A" {
                assert!(fit.contains("/S /P") && fit.contains("/A [0.5 0.5]"));
                assert!(!fit.contains("/FB "));
            } else {
                assert!(fit.contains("/S /A") && fit.contains("/FB true"));
                assert!(!fit.contains("/A ["));
            }
        }
    }
}

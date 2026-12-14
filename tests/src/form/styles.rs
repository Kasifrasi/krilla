use super::*;
use crate::{settings_1, NOTO_SANS};
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::variable_text::TextAlignment;

fn style(size: FontSize) -> TextFieldStyle {
    TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), size).unwrap()
}

#[test]
fn autosize_for_editing_and_drawing() {
    let auto = style(FontSize::Auto).with_color(rgb::Color::black());
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut tree = FieldTree::new();
    let mut code = FormField::text("code".into());
    for (x, w) in [(10., 124.), (160., 46.)] {
        let widget = code.new_widget_styled(Rect::from_xywh(x, 10., w, 22.).unwrap());
        page.add_widget_annotation(&mut code, widget.into());
    }
    code.set_value(Some("TEST-101".into()));
    code.set_text_style(&auto);
    tree.push(code);
    let mut notes = FormField::text("notes".into())
        .with_multiline(true)
        .with_text_style(&auto)
        .with_value(Some("Alpha\nBeta".into()));
    let widget = notes.new_widget_styled(Rect::from_xywh(10., 50., 323., 40.).unwrap());
    page.add_widget_annotation(&mut notes, widget.into());
    tree.push(notes);
    let mut fixed = FormField::text("cost".into())
        .with_text_style(&style(FontSize::Fixed(9.5)).with_alignment(TextAlignment::Right))
        .with_value(Some("125.31".into()));
    let widget = fixed.new_widget_styled(Rect::from_xywh(10., 110., 124., 22.).unwrap());
    page.add_widget_annotation(&mut fixed, widget.into());
    tree.push(fixed);
    page.finish();
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/DA (/ff0 0 Tf").count(), 2);
    assert!(text.contains("/Q 2"));
    let sizes: Vec<f32> = text
        .lines()
        .filter(|l| l.ends_with(" Tf"))
        .map(|l| l.split_whitespace().nth(1).unwrap().parse().unwrap())
        .collect();
    // Independently measured with PDFBox 3.0.8, Noto Sans and 2 pt insets.
    assert!(
        sizes.iter().any(|s| (s - 17.8749).abs() < 0.001),
        "{sizes:?}"
    );
    assert!(sizes.contains(&10.0) && sizes.contains(&9.5), "{sizes:?}");
    assert!(
        sizes.iter().any(|s| (*s - 9.9644).abs() < 0.001),
        "{sizes:?}"
    );
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("styled_auto", &pdf);
    }
}

// Inspect the actual drawing operators separately from the reader's /DA.
fn auto_text_size(
    mut field: FormField<krilla::form::kind::Text>,
    width: f32,
    height: f32,
    visible_runs: usize,
) -> f32 {
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    field.set_text_style(&style(FontSize::Auto));
    let widget = field.new_widget_styled(wh_to_rect(width, height));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/DA (/ff0 0 Tf"));
    let (_, stream) = text.split_once("/Tx BMC").unwrap();
    let (stream, _) = stream.split_once("endstream").unwrap();
    assert_eq!(stream.matches(" Tm").count(), visible_runs, "{stream}");
    let mut sizes = stream
        .lines()
        .filter(|line| line.ends_with(" Tf"))
        .map(|line| {
            line.split_whitespace()
                .nth(1)
                .unwrap()
                .parse::<f32>()
                .unwrap()
        });
    let size = sizes.next().expect("missing font size in appearance");
    assert!(size.is_finite() && size > 0.0, "{stream}");
    assert!(sizes.all(|other| other == size), "{stream}");
    size
}

#[test]
fn autosize_empty_widget_uses_height_without_placeholder_text() {
    let empty = || FormField::text("empty".into());
    // Both widgets have just one point left horizontally after the insets.
    // An empty value has no advance, so only the available height matters.
    let short = auto_text_size(empty(), 5., 14., 0);
    let tall = auto_text_size(empty().with_value(Some(String::new())), 5., 24., 0);
    assert!((tall - 2. * short).abs() < 0.001);
}

#[test]
fn autosize_comb_uses_the_widest_grapheme_and_all_reserved_cells() {
    let comb = |value: &str, cells| {
        FormField::text("code".into())
            .with_comb(true)
            .with_max_length(Some(cells))
            .with_value(Some(value.into()))
    };
    // Width limits these sizes. Empty cells also reserve space.
    let wide = auto_text_size(comb("W", 4), 44., 40., 1);
    let mixed = auto_text_size(comb("iW", 4), 44., 40., 2);
    let narrow = auto_text_size(comb("iW", 8), 44., 40., 2);
    assert_eq!(wide, mixed);
    assert!((wide - 2. * narrow).abs() < 0.001);
}

#[test]
fn autosize_comb_keeps_outer_cells_inside_the_inset() {
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("code".into())
        .with_comb(true)
        .with_max_length(Some(8))
        .with_scrollable(false)
        .with_value(Some("W".repeat(8)));
    let mut drawing = text_style();
    drawing.font_size = 0.;
    drawing.inset = 12.;
    let widget = field.new_widget_auto(wh_to_rect(80., 40.), drawing);
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    doc.set_field_tree(FieldTree {
        fields: vec![field.into()],
    });
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let origins: Vec<f32> = text
        .lines()
        .filter(|line| line.ends_with(" Tm"))
        .map(|line| line.split_whitespace().nth(4).unwrap().parse().unwrap())
        .collect();
    // The W advance fills exactly one cell in the 56 pt content box.
    assert_eq!(origins.len(), 8);
    for (i, x) in origins.iter().enumerate() {
        assert!((x - (12. + 7. * i as f32)).abs() < 0.001, "{origins:?}");
    }
}

#[test]
fn autosize_multiline_counts_empty_rows_and_normalizes_crlf() {
    let notes = |value: &str| {
        FormField::text("notes".into())
            .with_multiline(true)
            .with_value(Some(value.into()))
    };
    let two = auto_text_size(notes("A\nB"), 100., 40., 2);
    assert_eq!(auto_text_size(notes("A\r\nB"), 100., 40., 2), two);
    let three = auto_text_size(notes("A\n\nB"), 100., 40., 2);
    assert!(three < two);
    assert_eq!(auto_text_size(notes("A\nB"), 100., 100., 2), 12.);
    // At the minimum size the widget clips overflow instead of shrinking further.
    assert_eq!(auto_text_size(notes("A\nB"), 100., 6., 1), 4.);
}

#[test]
fn invalid_styled_fields() {
    for size in [0.0, -1., f32::INFINITY, f32::NAN] {
        assert!(TextFieldStyle::new(text_style().font, FontSize::Fixed(size)).is_err());
    }
    let mut doc = Document::new();
    let mut page = doc.start_page();
    let mut tree = FieldTree::new();
    let mut field = FormField::text("missing".into());
    let widget = field.new_widget_styled(wh_to_rect(100., 24.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    tree.push(field);
    doc.set_field_tree(tree);
    assert!(matches!(
        doc.finish(),
        Err(krilla::error::KrillaError::InvalidTextAppearance(_))
    ));
}

use krilla::annotation::{BorderStyle, Visibility, WidgetBorder, WidgetRotation, WidgetStyle};
use krilla::error::KrillaError;

fn framed() -> WidgetStyle {
    WidgetStyle::new()
        .with_background(rgb::Color::new(220, 240, 255))
        .with_border(WidgetBorder::solid(1.5, rgb::Color::new(16, 87, 122)))
}

#[test]
fn shared_field_independent_widget_frames() {
    use WidgetRotation::*;
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page_with(PageSettings::from_wh(310., 205.).unwrap());
    let mut field = FormField::text("currency".into())
        .with_text_style(&style(FontSize::Auto).with_alignment(TextAlignment::Center))
        .with_value(Some("EUR".into()));
    for (i, (rotation, x, y, w, h)) in [
        (None, 15., 15., 150., 36.),
        (Deg90, 185., 15., 36., 150.),
        (Deg180, 15., 68., 150., 36.),
        (Deg270, 245., 15., 36., 150.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut frame = framed().with_rotation(rotation).with_locked(i == 0);
        if i == 1 {
            frame.border.as_mut().unwrap().style = BorderStyle::Dashed;
        }
        if i == 2 {
            frame.border.as_mut().unwrap().style = BorderStyle::Underline;
        }
        let widget = field
            .new_widget_styled(Rect::from_xywh(x, y, w, h).unwrap())
            .with_style(frame);
        page.add_widget_annotation(&mut field, widget.into());
    }
    let mut tree = FieldTree::new();
    tree.push(field);
    let mut button = FormField::combobox("choice".into())
        .with_text_style(&style(FontSize::Auto))
        .with_options(vec![ChoiceOption::new(
            "de".into(),
            Some("Deutschland".into()),
        )])
        .with_value(Some(0));
    let widget = button
        .new_widget_styled(Rect::from_xywh(15., 124., 150., 34.).unwrap())
        .with_style(framed());
    page.add_widget_annotation(&mut button, widget.into());
    tree.push(button);
    page.finish();
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    for marker in ["/MK <<", "/BS <<", "/BC [", "/BG ["] {
        assert_eq!(text.matches(marker).count(), 5, "{marker}");
    }
    for marker in [
        "/R 90", "/R 180", "/R 270", "/S /D\n", "/S /U\n", "/D [3 3]", "/F 132",
    ] {
        assert!(text.contains(marker), "{marker}");
    }
    assert_eq!(text.matches("/V (EUR)").count(), 1);
    let shared = text
        .split_once("/T (currency)")
        .unwrap()
        .1
        .split_once("endobj")
        .unwrap()
        .0;
    assert!(shared.contains("/Kids [") && !shared.contains("/Subtype /Widget"));
    assert_eq!(
        shared
            .split_once("/Kids [")
            .unwrap()
            .1
            .split_once(']')
            .unwrap()
            .0
            .matches(" 0 R")
            .count(),
        4
    );
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("styled_widgets", &pdf);
    }
}

fn visibility_doc(settings: krilla::SerializeSettings, style: WidgetStyle) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(crate::metadata_2());
    let mut page = doc.start_page();
    let mut field = FormField::text("sample".into())
        .with_alt_name(Some("Sample".into()))
        .with_text_style(&self::style(FontSize::Fixed(10.)))
        .with_value(Some("abc".into()));
    let widget = field
        .new_widget_styled(Rect::from_xywh(10., 10., 140., 28.).unwrap())
        .with_style(style);
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    doc
}

#[test]
fn widget_visibility_and_archival_restrictions() {
    use krilla::configure::ValidationError;
    for (visibility, flags) in [
        (Visibility::Visible, 4),
        (Visibility::Hidden, 2),
        (Visibility::PrintOnly, 36),
        (Visibility::ScreenOnly, 0),
    ] {
        let style = framed().with_visibility(visibility);
        let pdf = visibility_doc(settings_1(), style).finish().unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains(&format!("/F {flags}\n")));
        for (profile, settings) in [
            ("A1b", crate::settings_19()),
            ("A2b", crate::settings_7()),
            ("A4", crate::settings_26()),
        ] {
            let result = visibility_doc(settings, style).finish();
            if visibility == Visibility::Visible {
                let pdf = result.unwrap();
                if crate::STORE.is_some() {
                    crate::write_snapshot_to_store(&format!("widget_style_{profile}"), &pdf);
                }
            } else {
                assert!(
                    matches!(result,Err(KrillaError::Validation(ref errors)) if errors.iter().any(|(e,_)|matches!(e,ValidationError::WidgetNotVisibleAndPrintable(_))))
                );
            }
        }
    }
}

#[test]
fn invalid_frame_dimensions() {
    for width in [-1., 14., f32::INFINITY, f32::NAN] {
        let style = framed().with_border(WidgetBorder::solid(width, rgb::Color::black()));
        assert!(matches!(
            visibility_doc(settings_1(), style).finish(),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
}

#[test]
fn border_relief_and_dash_patterns_match_widget_metadata() {
    let border = |kind| WidgetBorder::solid(2., rgb::Color::black()).with_style(kind);
    for (kind, key, light_top) in [
        (BorderStyle::Beveled, "/S /B", true),
        (BorderStyle::Inset, "/S /I", false),
    ] {
        let style = WidgetStyle::new().with_border(border(kind));
        let pdf = visibility_doc(settings_1(), style).finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains(key));
        // Recessed edges put the highlight on the lower right instead.
        assert_eq!(text.contains("1 1 1 rg\n2 26 m\n2 2 l"), light_top);
        assert_eq!(text.contains("1 1 1 rg\n2 26 m\n138 26 l"), !light_top);
        assert!(text.contains("/Tx BMC\nq\n4 24 m\n136 24 l"));
    }

    let draw = |kind, pattern: Vec<f32>| {
        let mut doc = Document::new_with(settings_1());
        let mut page = doc.start_page();
        let mut field = FormField::checkbox("check".into(), true);
        let widget = field
            .new_widget_auto(wh_to_rect(20., 20.))
            .with_style(WidgetStyle::new().with_border(border(kind)))
            .with_border_dashes(pattern);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        doc.finish()
    };
    let pdf = draw(BorderStyle::Dashed, vec![2.5, 1., 3.]).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/D [2.5 1 3]"));
    assert_eq!(text.matches("[2.5 1 3] 0 d").count(), 2);
    for (kind, pattern) in [
        (BorderStyle::Solid, vec![1.]),
        (BorderStyle::Dashed, vec![0., 0.]),
        (BorderStyle::Dashed, vec![-1., 2.]),
        (BorderStyle::Dashed, vec![f32::NAN]),
    ] {
        assert!(matches!(
            draw(kind, pattern),
            Err(KrillaError::InvalidWidget(_))
        ));
    }
}

#[test]
fn widget_color_arrays_match_auto_appearances() {
    use krilla::color::{cmyk, luma};
    let draw = |settings, transparent| {
        let mut doc = Document::new_with(settings);
        let mut page = doc.start_page();
        let mut field = FormField::checkbox("check".into(), true);
        let widget = field
            .new_widget_auto(wh_to_rect(20., 20.))
            .with_style(framed());
        let widget = if transparent {
            widget.with_background_color(None).with_border_color(None)
        } else {
            widget
                .with_background_color(Some(luma::Color::white().into()))
                .with_border_color(Some(cmyk::Color::new(0, 255, 0, 0).into()))
        };
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        doc.finish()
    };
    let pdf = draw(settings_1(), false).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/BG [1]") && text.contains("/BC [0 1 0 0]"));
    assert_eq!(text.matches("0 1 0 0 K").count(), 2);
    assert_eq!(text.matches("\n1 g\n").count(), 2);

    let pdf = draw(settings_1(), true).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/BG []") && text.contains("/BC []"));
    assert!(!text.contains("1.5 w"));

    assert!(matches!(draw(crate::settings_19(), false),
        Err(KrillaError::Validation(ref errors)) if errors.iter().any(|(e,_)|
            matches!(e, krilla::configure::ValidationError::MissingCMYKProfile))));
}

#[test]
fn explicit_and_implicit_borderless_widgets() {
    use krilla::form::WidgetLayout;
    let zero = WidgetBorder::solid(0., rgb::Color::black()).with_style(BorderStyle::Dashed);
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let pdf = |style| {
            let mut doc = visibility_doc(settings_1(), style);
            doc.set_widget_layout(layout);
            doc.finish().unwrap()
        };
        let default = pdf(WidgetStyle::new());
        let explicit = pdf(WidgetStyle::new().with_border(zero));
        assert_eq!(explicit, default);
        let text = String::from_utf8_lossy(&default);
        let widget = text
            .split_once("/Subtype /Widget")
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0;
        assert!(widget.contains("/BS <<"));
        assert!(widget.contains("/W 0\n"));
        assert!(!widget.contains("/BC ["));
        assert!(!text.contains("\n0 w\n"));
        if crate::STORE.is_some() && layout == WidgetLayout::MergeSingle {
            crate::write_snapshot_to_store("borderless", &default);
        }
    }
}

#[test]
fn invalid_editing_styles_without_widgets() {
    use krilla::form::Node;
    use krilla::paint::{LinearGradient, SpreadMethod};
    let gradient = LinearGradient {
        x1: 0.,
        y1: 0.,
        x2: 100.,
        y2: 0.,
        transform: Default::default(),
        spread_method: SpreadMethod::Pad,
        stops: crate::stops_with_2_solid_1(),
        anti_alias: false,
    };
    let invalid =
        [-1., f32::INFINITY, f32::NEG_INFINITY, f32::NAN].map(|font_size| VariableAppearance {
            font_size,
            ..Default::default()
        });
    let non_solid = VariableAppearance {
        paint: Some(gradient.into()),
        ..Default::default()
    };
    for style in invalid.into_iter().chain([non_solid]) {
        for field in [
            Node::from(FormField::text("text".into()).with_appearance(style.clone())),
            FormField::listbox("list".into())
                .with_appearance(style.clone())
                .into(),
            FormField::combobox("combo".into())
                .with_appearance(style.clone())
                .into(),
        ] {
            let mut doc = Document::new();
            doc.start_page().finish();
            let mut group = FieldGroup::new("nested".into());
            group.push(field);
            let mut tree = FieldTree::new();
            tree.push(group);
            doc.set_field_tree(tree);
            assert!(matches!(
                doc.finish(),
                Err(KrillaError::InvalidTextAppearance(_))
            ));
        }
    }
}

#[test]
fn choice_styles_preserve_selected_exports() {
    let options = vec![
        ChoiceOption::new("us".into(), Some("United States".into())),
        ChoiceOption::new("de".into(), Some("Germany".into())),
        ChoiceOption::new("ca".into(), Some("Canada".into())),
    ];
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut tree = FieldTree::new();
    let text_style = style(FontSize::Fixed(12.));
    let mut list = FormField::listbox("countries".into())
        .with_sorted(true)
        .with_top_index(1)
        .with_multiple_options(true)
        .with_value(vec![0, 2])
        .with_default_value(vec![1])
        .with_options(options.clone())
        .with_text_style(&text_style);
    let widget = list
        .new_widget_styled(Rect::from_xywh(10., 10., 140., 56.).unwrap())
        .with_style(framed());
    page.add_widget_annotation(&mut list, widget.into());
    tree.push(list);
    for (i, name) in ["selected", "custom"].into_iter().enumerate() {
        let mut combo = FormField::combobox(name.into())
            .with_options(options.clone())
            .with_text_style(&text_style)
            .with_sorted(true)
            .with_edit(true)
            .with_commit_on_change(true)
            .with_default_value(Some(0))
            .with_custom_value(Some("Other".into()));
        if i == 0 {
            combo.set_value(Some(1));
        }
        let widget = combo
            .new_widget_styled(Rect::from_xywh(10., 80. + i as f32 * 36., 140., 26.).unwrap())
            .with_style(framed());
        page.add_widget_annotation(&mut combo, widget.into());
        tree.push(combo);
    }
    page.finish();
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    for marker in [
        "/TI 1",
        "/I [0 2]",
        "/V [(ca) (us)]",
        "/DV (de)",
        "/V (de)",
        "/V (Other)",
        "/DV (us)",
    ] {
        assert!(text.contains(marker), "{marker}");
    }
    assert_eq!(text.matches(" Tm").count(), 4);
    assert_eq!(text.matches("/Ff 68026368").count(), 2);
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("styled_choices", &pdf);
    }
}

#[test]
fn choice_label_order_remaps_indices_and_preserves_ties() {
    // The rank table stands in for a collator. The labels for EG and EG2
    // deliberately compare equal to test the order of tied options.
    let labels = ["Zypern", "Ägypten", "Ägypten", "Belgien"];
    let options = |exports: [&str; 4]| {
        exports
            .into_iter()
            .zip(labels)
            .map(|(value, label)| ChoiceOption::new(value.into(), Some(label.into())))
            .collect::<Vec<_>>()
    };
    let by_label = |a: &str, b: &str| {
        let rank = |label: &str| {
            ["Ägypten", "Belgien", "Zypern"]
                .iter()
                .position(|&s| s == label)
                .unwrap()
        };
        rank(a).cmp(&rank(b))
    };
    let mut doc = Document::new_with(settings_1());
    doc.start_page().finish();
    let mut tree = FieldTree::new();
    tree.push(
        FormField::listbox("list".into())
            .with_sort_by(by_label)
            .with_options(options(["CY", "EG", "EG2", "BE"]))
            .with_multiple_options(true)
            .with_value(vec![0, 1])
            .with_default_value(vec![2, 3]),
    );
    let mut combo = FormField::combobox("combo".into())
        .with_options(options(["other", "EG", "EG2", "other"]))
        .with_value(Some(0))
        .with_default_value(Some(1));
    combo.set_sort_by(by_label);
    tree.push(combo);
    for (name, sort) in [("plain", true), ("original", false)] {
        tree.push(
            FormField::combobox(name.into())
                .with_sort_by(|_, _| panic!("cleared comparator"))
                .with_sorted(sort)
                .with_options(vec![
                    ChoiceOption::new("Z".into(), None),
                    ChoiceOption::new("A".into(), None),
                ]),
        );
    }
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    for marker in [
        "/Ff 2621440",
        "/I [0 3]",
        "/V [(EG) (CY)]",
        "/DV [(EG2) (BE)]",
        "/Ff 655360",
        "/I [3]",
        "/V (other)",
        "/DV (EG)",
        "/Opt [(A) (Z)]",
        "/Opt [(Z) (A)]",
    ] {
        assert!(text.contains(marker), "{marker}");
    }
}

#[test]
fn choice_custom_reset_is_independent_of_current_selection() {
    for (indexed, current, reset) in [(true, "CAD", "USD"), (false, "USD", "CAD")] {
        let mut doc = Document::new_with(settings_1());
        let mut page = doc.start_page();
        let mut tree = FieldTree::new();
        let mut combo = FormField::combobox("currency".into())
            .with_edit(true)
            .with_sorted(true)
            .with_options(vec![
                ChoiceOption::new("USD".into(), None),
                ChoiceOption::new("EUR".into(), None),
            ])
            .with_text_style(&style(FontSize::Auto))
            .with_value(Some(0))
            .with_default_value(Some(0))
            .with_custom_default_value(Some("CAD".into()));
        if indexed {
            combo.set_custom_value(Some("CAD".into()));
            combo.set_default_value(Some(0));
        }
        let widget = combo.new_widget_styled(Rect::from_xywh(10., 10., 140., 26.).unwrap());
        page.add_widget_annotation(&mut combo, widget.into());
        tree.push(combo);
        page.finish();
        doc.set_field_tree(tree);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains(&format!("/V ({current})")));
        assert!(text.contains(&format!("/DV ({reset})")));
        assert!(text.contains("/Opt [(EUR) (USD)]"));
    }
}

#[test]
fn reject_invalid_choice_settings() {
    for case in ["top", "custom", "custom reset", "commit"] {
        let mut doc = Document::new_with(crate::settings_17());
        doc.start_page().finish();
        let mut tree = FieldTree::new();
        match case {
            "top" => tree.push(FormField::listbox("list".into()).with_top_index(2)),
            "custom reset" => tree.push(
                FormField::combobox("combo".into()).with_custom_default_value(Some("text".into())),
            ),
            "custom" => tree
                .push(FormField::combobox("combo".into()).with_custom_value(Some("text".into()))),
            _ => tree.push(FormField::combobox("combo".into()).with_commit_on_change(true)),
        }
        doc.set_field_tree(tree);
        assert!(matches!(doc.finish(), Err(KrillaError::InvalidChoice(_))));
    }
}

#[test]
fn format_events_preserve_raw_values() {
    use krilla::action::JavaScriptAction;
    use krilla::form::format::{DateFormat, Separators};
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut tree = FieldTree::new();
    let settings = style(FontSize::Fixed(11.));
    for (i, (name, raw, display, script)) in [
        (
            "price",
            "1234.50",
            "1.234,50",
            JavaScriptAction::format_number(2, Separators::DotComma),
        ),
        (
            "rate",
            "0.25",
            "25.0%",
            JavaScriptAction::format_percent(1, Separators::Dot),
        ),
        (
            "date",
            "12.12.2026",
            "12.12.2026",
            JavaScriptAction::format_date(DateFormat::DayMonthYear),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut field = FormField::text(name.into())
            .with_text_style(&settings)
            .with_value(Some(raw.into()))
            .with_action_format(Some(script.unwrap()));
        field.set_display_value(Some(display.into()));
        let widget = field
            .new_widget_styled(Rect::from_xywh(15., 15. + 36. * i as f32, 140., 26.).unwrap())
            .with_style(framed());
        page.add_widget_annotation(&mut field, widget.into());
        tree.push(field);
    }
    page.finish();
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    for marker in [
        "/V (1234.50)",
        "/V (0.25)",
        r#"AFNumber_Format(2, 2, 0, 0, "", false);"#,
        "AFPercent_Format(1, 1);",
        r#"AFDate_FormatEx("dd.mm.yyyy");"#,
    ] {
        assert!(text.contains(marker), "{marker}");
    }
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("styled_formats", &pdf);
    }
}

#[test]
fn vector_marks_keep_button_values_and_need_no_font() {
    use krilla::form::appearance::ToggleSymbol::*;
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut tree = FieldTree::new();
    let mut group = FormField::radio("response".into(), Some("2".into()));
    for (i, symbol) in [Check, Circle, Square, Cross, Diamond]
        .into_iter()
        .enumerate()
    {
        let x = 10. + 40. * i as f32;
        let mut field = FormField::checkbox(format!("test{i}"), true);
        let widget =
            field.new_widget_with_symbol(Rect::from_xywh(x, 10., 27., 27.).unwrap(), symbol);
        page.add_widget_annotation(&mut field, widget.into());
        tree.push(field);
        let widget = group.new_widget_with_symbol(
            Rect::from_xywh(x, 50., 27., 27.).unwrap(),
            i.to_string(),
            symbol,
        );
        page.add_widget_annotation(&mut group, widget.into());
    }
    page.finish();
    tree.push(group);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AS /Yes").count(), 5);
    assert_eq!(text.matches("/AS /Off").count(), 4);
    assert!(text.contains("/AS /2") && !text.contains("/FontFile"));
    assert_eq!(text.matches("/N <<").count(), 10);
}

#[test]
fn styled_calculation_uses_one_reference_and_an_explicit_editing_size() {
    use krilla::action::JavaScriptAction;
    let mut doc = Document::new_with(settings_1());
    let mut tree = FieldTree::new();
    let mut page = doc.start_page();
    let mut amount = FormField::text("amount".into())
        .with_text_style(&style(FontSize::Fixed(10.)).with_alignment(TextAlignment::Right))
        .with_action_calculate(Some(JavaScriptAction::new("event.value = 42;").unwrap()));
    let widget = amount
        .new_widget_styled(wh_to_rect(130., 23.))
        .with_style(framed());
    page.add_widget_annotation(&mut amount, widget.into());
    tree.push(amount);
    page.finish();
    doc.set_field_tree(tree);
    doc.set_calculation_order(vec!["amount".into()]);

    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let id = text
        .split_once("/Fields [")
        .unwrap()
        .1
        .split_once(']')
        .unwrap()
        .0;
    assert_eq!(id.split_whitespace().count(), 3);
    assert!(text.contains(&format!("/Annots [{id}]")));
    assert!(text.contains(&format!("/CO [{id}]")));
    let object = text
        .split_once(&format!("\n{} obj\n", id.trim_end_matches(" R")))
        .unwrap()
        .1
        .split_once("endobj")
        .unwrap()
        .0;
    for key in [
        "/T (amount)",
        "/FT /Tx",
        "/Subtype /Widget",
        "/P ",
        "/AP ",
        "/AA ",
        "/C <<",
    ] {
        assert!(object.contains(key), "{key} missing in {object}");
    }
    assert!(!object.contains("/Kids") && !object.contains("/Parent"));
    // A real font selection and color, but no text-showing operator or fake value.
    let block = text
        .split_once("/Tx BMC")
        .unwrap()
        .1
        .split_once("BT\n")
        .unwrap()
        .1
        .split_once("\nET")
        .unwrap()
        .0;
    assert_eq!(block, "/f0 10 Tf\n0 0 0 rg");
    assert!(!object.contains("/V "));
}

#[test]
fn styled_widget_events_share_one_action_dictionary_when_merged() {
    use krilla::action::JavaScriptAction;
    let mut doc = Document::new_with(settings_1());
    let mut tree = FieldTree::new();
    let mut page = doc.start_page();
    let mut field = FormField::text("code".into())
        .with_text_style(&style(FontSize::Fixed(11.)).with_color(rgb::Color::new(255, 0, 0)))
        .with_value(Some("A".into()))
        .with_action_validate(Some(JavaScriptAction::new("event.rc = true;").unwrap()));
    let widget = field
        .new_widget_styled(wh_to_rect(100., 24.))
        .with_action_focus(Some(JavaScriptAction::new("focus()").unwrap()));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let field = text
        .split_once("/T (code)")
        .unwrap()
        .1
        .split_once("endobj")
        .unwrap()
        .0;
    assert!(field.contains("/Subtype /Widget") && !field.contains("/Kids ["));
    assert!(field.contains("/V <<") && field.contains("/Fo <<"));
    assert_eq!(text.matches("/AA <<").count(), 1);
    assert!(text.contains("11 Tf\n1 0 0 rg\n"));
}

#[test]
fn widget_layout_overrides_apply_after_placement_in_nested_fields() {
    use krilla::action::JavaScriptAction;
    use krilla::form::WidgetLayout::{MergeSingle, Separate};
    for (layout, other) in [(Separate, MergeSingle), (MergeSingle, Separate)] {
        let mut doc = Document::new_with(settings_1());
        let mut tree = FieldTree::new();
        let mut group = FieldGroup::new("group".into());
        let mut page = doc.start_page();
        for (index, name) in ["inherited", "local"].into_iter().enumerate() {
            let mut field = FormField::text(name.into())
                .with_action_calculate(Some(JavaScriptAction::new("event.value = 2;").unwrap()));
            let widget = field
                .new_widget_auto(
                    Rect::from_xywh(0., index as f32 * 25., 60., 22.).unwrap(),
                    text_style(),
                )
                .with_action_focus(Some(JavaScriptAction::new("focus()").unwrap()));
            page.add_widget_annotation(&mut field, widget.into());
            if index == 1 {
                field.set_widget_layout(other);
            }
            group.push(field);
        }
        page.finish();
        tree.push(group);
        doc.set_field_tree(tree);
        doc.set_widget_layout(layout);
        doc.set_calculation_order(vec!["group.inherited".into(), "group.local".into()]);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let refs = |key: &str| {
            text.split_once(key)
                .unwrap()
                .1
                .split_once(']')
                .unwrap()
                .0
                .split_terminator(" 0 R")
                .map(str::trim)
                .collect::<Vec<_>>()
        };
        let annotations = refs("/Annots [");
        let fields = refs("/CO [");
        let parent = refs("/Fields [")[0];
        assert_eq!((annotations.len(), fields.len()), (2, 2));
        for (i, mode) in [layout, other].into_iter().enumerate() {
            let merged = mode == MergeSingle;
            assert_eq!(annotations[i] == fields[i], merged);
            let object = |id: &str| {
                text.split_once(&format!("\n{id} 0 obj\n"))
                    .unwrap()
                    .1
                    .split_once("endobj")
                    .unwrap()
                    .0
            };
            let field = object(fields[i]);
            assert!(field.contains(&format!("/Parent {parent} 0 R")));
            assert!(field.contains("/C <<"));
            assert_eq!(field.contains("/Fo <<"), merged);
            assert_eq!(field.contains("/Kids ["), !merged);
            let widget = object(annotations[i]);
            assert!(widget.contains("/Subtype /Widget") && widget.contains("/Fo <<"));
            assert_eq!(widget.matches("/AA <<").count(), 1);
            if !merged {
                assert!(field.contains(&format!("/Kids [{} 0 R]", annotations[i])));
                assert!(widget.contains(&format!("/Parent {} 0 R", fields[i])));
            }
        }
    }
}

#[test]
fn merge_single_keeps_widgets_on_different_pages_separate() {
    use krilla::form::WidgetLayout;
    let mut doc = Document::new_with(settings_1());
    let mut tree = FieldTree::new();
    let mut field =
        FormField::checkbox("shared".into(), true).with_widget_layout(WidgetLayout::MergeSingle);
    for _ in 0..2 {
        let mut page = doc.start_page();
        let widget = field.new_widget_auto(wh_to_rect(20., 20.));
        page.add_widget_annotation(&mut field, widget.into());
    }
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let id = text
        .split_once("/Fields [")
        .unwrap()
        .1
        .split_once(']')
        .unwrap()
        .0;
    assert_eq!(text.matches(&format!("/Parent {id}\n")).count(), 2);
    assert_eq!(text.matches("/AS /Yes").count(), 2);
    assert_eq!(text.matches("/Annots [").count(), 2);
}

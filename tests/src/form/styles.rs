use super::*;
use crate::{settings_1, NOTO_SANS};
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::variable_text::TextAlignment;

fn style(size: FontSize) -> TextFieldStyle {
    TextFieldStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), size).unwrap()
}

#[test]
fn autosize_leaves_room_for_descenders() {
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("sample".into())
        .with_text_style(&style(FontSize::Auto))
        .with_value(Some("Ag".into()));
    let widget = field.new_widget_styled(wh_to_rect(124., 22.));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let matrix = text.lines().find(|line| line.ends_with(" Tm")).unwrap();
    let baseline: f32 = matrix.split_whitespace().nth(5).unwrap().parse().unwrap();
    // Noto Sans cap height 714, descent -293. Fit both between the 2 pt insets.
    let expected = 2. + 18. * 714. / (714. + 293.);
    assert!((baseline - expected).abs() < 0.001, "{matrix}");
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
    for width in [0., -1., 14., f32::INFINITY, f32::NAN] {
        let style = framed().with_border(WidgetBorder::solid(width, rgb::Color::black()));
        assert!(matches!(
            visibility_doc(settings_1(), style).finish(),
            Err(KrillaError::InvalidWidget(_))
        ));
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
fn sorted_combo_replaces_an_ambiguous_selection_with_free_text() {
    for custom in [false, true] {
        let mut doc = Document::new_with(settings_1());
        doc.start_page().finish();
        let mut tree = FieldTree::new();
        let mut combo = FormField::combobox("currency".into())
            .with_options(vec![
                ChoiceOption::new("EUR".into(), Some("Euro".into())),
                ChoiceOption::new("EUR".into(), Some("EUR".into())),
            ])
            .with_sorted(true)
            .with_edit(true)
            .with_value(Some(0));
        if custom {
            combo.set_custom_value(Some("Other".into()));
        }
        tree.push(combo);
        doc.set_field_tree(tree);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        if custom {
            assert!(text.contains("/V (Other)") && !text.contains("/I ["));
        } else {
            assert!(text.contains("/V (EUR)") && text.contains("/I [1]"));
        }
    }
}

#[test]
fn reject_invalid_choice_settings() {
    for case in ["top", "custom", "commit"] {
        let mut doc = Document::new_with(crate::settings_17());
        doc.start_page().finish();
        let mut tree = FieldTree::new();
        match case {
            "top" => tree.push(FormField::listbox("list".into()).with_top_index(2)),
            "custom" => tree
                .push(FormField::combobox("combo".into()).with_custom_value(Some("text".into()))),
            _ => tree.push(FormField::combobox("combo".into()).with_commit_on_change(true)),
        }
        doc.set_field_tree(tree);
        assert!(matches!(doc.finish(), Err(KrillaError::InvalidChoice(_))));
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
    // Each button type shares its off artwork, but has five distinct on states.
    let artwork: std::collections::HashSet<_> = text
        .split("\nstream\n")
        .filter_map(|s| s.split_once("\nendstream").map(|(body, _)| body))
        .filter(|body| body.contains("f*"))
        .collect();
    assert_eq!(artwork.len(), 12);
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("vector_marks", &pdf);
    }
}

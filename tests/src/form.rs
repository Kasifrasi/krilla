use krilla::action::{
    ActionFieldFilter, HttpMethod, ResetFormAction, SubmissionFormat, SubmitFormAction,
};
use krilla::color::{cmyk, luma, rgb};
use krilla::form::kind::{ChoiceOption, PushButton};
use krilla::form::variable_text::{FormFont, VariableAppearance};
use krilla::form::{FieldGroup, FieldTree, FormField};
use krilla::geom::{Point, Rect};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Paint};
use krilla::stream::Stream;
use krilla::surface::Surface;
use krilla::text::{Font, StandardFont, TextDirection};
use krilla::Document;
use krilla_macros::snapshot;

use crate::{
    blue_fill, green_fill, rect_to_path, red_fill, square_stream, wh_to_rect, LIBERTINUS_SERIF,
};

#[snapshot(document)]
fn forms_push_button(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let mut surface = page.surface();
    let button_appearance = square_stream(surface.stream_builder(), red_fill(1.0));
    let button_hover_appearance = square_stream(surface.stream_builder(), green_fill(1.0));
    surface.finish();

    let mut button = FormField::push_button("btn1".to_string());
    let mut button_widget = button.new_widget(
        Rect::from_xywh(50.0, 0.0, 10.0, 10.0).unwrap(),
        button_appearance,
    );
    button_widget.set_rollover_appearance(Some(button_hover_appearance));
    button_widget.set_action_mouse_press(Some(ResetFormAction::new(ActionFieldFilter::All).into()));
    page.add_widget_annotation(&mut button, button_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![button.into()],
    });
}

#[snapshot(document)]
fn forms_checkbox(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let mut surface = page.surface();

    let on_appearance = square_stream(surface.stream_builder(), green_fill(1.0));
    let off_appearance = square_stream(surface.stream_builder(), red_fill(1.0));
    surface.finish();

    let mut checkbox = FormField::checkbox("checkbox1".to_string(), true);
    checkbox.set_alt_name(Some("A checkbox".to_string()));
    checkbox.set_mapping_name(Some("chx1".to_string()));
    checkbox.set_default_checked(Some(false));

    let checkbox_widget = checkbox.new_widget(
        Rect::from_xywh(50.0, 0.0, 10.0, 10.0).unwrap(),
        off_appearance,
        on_appearance,
    );

    page.add_widget_annotation(&mut checkbox, checkbox_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![checkbox.into()],
    });
}

#[snapshot(document)]
fn forms_radio_group(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let mut surface = page.surface();

    let on_appearance = square_stream(surface.stream_builder(), green_fill(1.0));
    let off_appearance = square_stream(surface.stream_builder(), red_fill(1.0));
    surface.finish();

    let mut radio_group = FormField::radio("radio1".to_string(), Some("option1".to_string()));
    radio_group.set_required(true);
    radio_group.set_export(false);
    radio_group.set_radios_in_unison(true);
    radio_group.set_allow_toggling_off(false);

    let option_1_widget = radio_group.new_widget(
        Rect::from_xywh(50.0, 0.0, 10.0, 10.0).unwrap(),
        "option1".to_string(),
        off_appearance.clone(),
        on_appearance.clone(),
    );

    let option_2_widget = radio_group.new_widget(
        Rect::from_xywh(60.0, 0.0, 10.0, 10.0).unwrap(),
        "option2".to_string(),
        off_appearance.clone(),
        on_appearance.clone(),
    );

    let option_2_dup_widget = radio_group.new_widget(
        Rect::from_xywh(70.0, 0.0, 10.0, 10.0).unwrap(),
        "option2".to_string(),
        off_appearance,
        on_appearance,
    );

    page.add_widget_annotation(&mut radio_group, option_1_widget.into());
    page.add_widget_annotation(&mut radio_group, option_2_widget.into());
    page.add_widget_annotation(&mut radio_group, option_2_dup_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![radio_group.into()],
    });
}

#[snapshot(document)]
fn forms_text_field(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let font_data = LIBERTINUS_SERIF.clone();
    let font = Font::new(font_data, 0).unwrap();
    let mut surface = page.surface();

    let paint: Paint = cmyk::Color::new(100, 150, 50, 15).into();
    let appearance = {
        let mut stream_builder = surface.stream_builder();
        let mut stream_surface = stream_builder.surface_with_bbox(wh_to_rect(40.0, 20.0));

        stream_surface.start_variable_text();

        stream_surface.set_fill(Some(Fill {
            paint: paint.clone(),
            ..Default::default()
        }));
        stream_surface.draw_text(
            Point::from_xy(25.0, 15.0),
            font,
            10.0,
            "Hi.",
            false,
            TextDirection::Auto,
        );

        stream_surface.end_variable_text();
        stream_surface.finish();

        stream_builder.finish()
    };

    surface.finish();

    let mut text_field = FormField::text("text_field".to_string());
    text_field.set_alt_name(Some("A text field".to_string()));
    text_field.set_mapping_name(Some("txt1".to_string()));
    text_field.set_value(Some("Hi.".to_string()));
    text_field.set_mutliline(true);
    text_field.set_max_length(Some(10));
    text_field.set_spellcheck(false);
    text_field.set_text_alignment(krilla::form::variable_text::TextAlignment::Right);
    text_field.set_appearance(variable_appearance(paint));

    let text_widget =
        text_field.new_widget(Rect::from_xywh(50.0, 0.0, 40.0, 20.0).unwrap(), appearance);

    page.add_widget_annotation(&mut text_field, text_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![text_field.into()],
    });
}

#[snapshot(document)]
fn forms_combobox(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let font_data = LIBERTINUS_SERIF.clone();
    let font = Font::new(font_data, 0).unwrap();
    let mut surface = page.surface();

    let paint: Paint = luma::Color::new(100).into();
    let appearance = {
        let mut stream_builder = surface.stream_builder();
        let mut stream_surface = stream_builder.surface_with_bbox(wh_to_rect(40.0, 20.0));
        stream_surface.start_variable_text();

        stream_surface.set_fill(Some(Fill {
            paint: paint.clone(),
            ..Default::default()
        }));
        stream_surface.draw_text(
            Point::from_xy(5.0, 15.0),
            font,
            10.0,
            "Foo",
            false,
            TextDirection::Auto,
        );

        stream_surface.end_variable_text();
        stream_surface.finish();

        stream_builder.finish()
    };

    surface.finish();

    let mut combobox_field = FormField::combobox("combobox_field".to_string());
    combobox_field.set_alt_name(Some("A combobox field".to_string()));
    combobox_field.set_mapping_name(Some("combo1".to_string()));
    combobox_field.set_value(Some(0));
    combobox_field.set_appearance(variable_appearance(paint));
    combobox_field.set_edit(true);
    combobox_field.set_spellcheck(false);
    combobox_field.set_options(vec![
        ChoiceOption::new("foo".to_string(), Some("Foo".to_string())),
        ChoiceOption::new("bar".to_string(), None),
    ]);

    let combobox_widget =
        combobox_field.new_widget(Rect::from_xywh(50.0, 0.0, 40.0, 20.0).unwrap(), appearance);

    page.add_widget_annotation(&mut combobox_field, combobox_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![combobox_field.into()],
    });
}

#[snapshot(document)]
fn forms_listbox(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let font_data = LIBERTINUS_SERIF.clone();
    let font = Font::new(font_data, 0).unwrap();
    let mut surface = page.surface();

    let paint: Paint = rgb::Color::new(255, 0, 0).into();
    let appearance = {
        let mut stream_builder = surface.stream_builder();
        let mut stream_surface = stream_builder.surface_with_bbox(wh_to_rect(40.0, 40.0));
        stream_surface.start_variable_text();

        stream_surface.set_fill(Some(Fill {
            paint: paint.clone(),
            ..Default::default()
        }));
        stream_surface.draw_text(
            Point::from_xy(5.0, 10.0),
            font.clone(),
            10.0,
            "Foo",
            false,
            TextDirection::Auto,
        );
        stream_surface.draw_text(
            Point::from_xy(5.0, 20.0),
            font.clone(),
            10.0,
            "bar",
            false,
            TextDirection::Auto,
        );
        stream_surface.set_fill(Some(Fill::default()));
        stream_surface.draw_text(
            Point::from_xy(5.0, 30.0),
            font,
            10.0,
            "quux",
            false,
            TextDirection::Auto,
        );

        stream_surface.end_variable_text();
        stream_surface.finish();

        stream_builder.finish()
    };

    surface.finish();

    let mut listbox_field = FormField::listbox("listbox_field".to_string());
    listbox_field.set_alt_name(Some("A listbox field".to_string()));
    listbox_field.set_mapping_name(Some("list1".to_string()));
    listbox_field.set_value(vec![1, 0]); // unsorted to check if output is sorted
    listbox_field.set_appearance(variable_appearance(paint));
    listbox_field.set_multiple_options(true);
    listbox_field.set_options(vec![
        ChoiceOption::new("foo".to_string(), Some("Foo".to_string())),
        ChoiceOption::new("bar".to_string(), None),
        ChoiceOption::new("quux".to_string(), None),
    ]);

    let listbox_widget =
        listbox_field.new_widget(Rect::from_xywh(50.0, 0.0, 40.0, 40.0).unwrap(), appearance);

    page.add_widget_annotation(&mut listbox_field, listbox_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![listbox_field.into()],
    });
}

#[snapshot(document)]
fn forms_signature(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let mut surface = page.surface();
    let appearance = square_stream(surface.stream_builder(), red_fill(1.0));
    surface.finish();

    let mut signature_field = FormField::signature("signature_field".to_string());
    signature_field.set_alt_name(Some("A signature field".to_string()));
    signature_field.set_mapping_name(Some("signature1".to_string()));

    let signature_widget =
        signature_field.new_widget(Rect::from_xywh(50.0, 0.0, 10.0, 10.0).unwrap(), appearance);

    page.add_widget_annotation(&mut signature_field, signature_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![signature_field.into()],
    });
}

#[snapshot(document)]
fn forms_button_actions(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let mut surface = page.surface();
    let on_appearance = square_stream(surface.stream_builder(), green_fill(1.0));
    let off_appearance = square_stream(surface.stream_builder(), red_fill(1.0));
    let button_appearance = square_stream(surface.stream_builder(), blue_fill(1.0));
    surface.finish();

    let mut checkbox_1 = FormField::checkbox("checkbox1".to_string(), false);
    checkbox_1.set_default_checked(Some(true));
    let checkbox_1_widget = checkbox_1.new_widget(
        Rect::from_xywh(20.0, 0.0, 10.0, 10.0).unwrap(),
        off_appearance.clone(),
        on_appearance.clone(),
    );

    let mut checkbox_2 = FormField::checkbox("checkbox2".to_string(), false);
    checkbox_2.set_default_checked(Some(false));
    let checkbox_2_widget = checkbox_2.new_widget(
        Rect::from_xywh(30.0, 0.0, 10.0, 10.0).unwrap(),
        off_appearance,
        on_appearance,
    );

    let mut reset_button_1 = FormField::push_button("reset1".to_string());
    let mut reset_button_1_widget = reset_button_1.new_widget(
        Rect::from_xywh(50.0, 0.0, 10.0, 10.0).unwrap(),
        button_appearance.clone(),
    );
    reset_button_1_widget.set_action_mouse_press(Some(
        ResetFormAction::new(ActionFieldFilter::Include(vec![
            "checkboxes.checkbox1".to_string()
        ]))
        .into(),
    ));

    let mut reset_button_2 = FormField::push_button("reset2".to_string());
    let mut reset_button_2_widget = reset_button_2.new_widget(
        Rect::from_xywh(60.0, 0.0, 10.0, 10.0).unwrap(),
        button_appearance.clone(),
    );
    reset_button_2_widget.set_action_mouse_press(Some(
        ResetFormAction::new(ActionFieldFilter::Exclude(vec![
            "checkboxes.checkbox1".to_string()
        ]))
        .into(),
    ));

    let mut submit_button_1 = FormField::push_button("submit1".to_string());
    let mut submit_button_1_widget = submit_button_1.new_widget(
        Rect::from_xywh(50.0, 20.0, 10.0, 10.0).unwrap(),
        button_appearance.clone(),
    );
    submit_button_1_widget.set_action_mouse_press(Some(
        SubmitFormAction::new("https://example.com".to_string()).into(),
    ));

    let mut submit_button_2 = FormField::push_button("submit2".to_string());
    let mut submit_button_2_widget = submit_button_2.new_widget(
        Rect::from_xywh(60.0, 20.0, 10.0, 10.0).unwrap(),
        button_appearance.clone(),
    );
    submit_button_2_widget.set_action_mouse_press(Some(
        SubmitFormAction::new("https://example.net".to_string())
            .with_fields(ActionFieldFilter::Include(vec![
                "checkboxes.checkbox1".to_string()
            ]))
            .with_format(SubmissionFormat::UrlEncoded(HttpMethod::Post))
            .into(),
    ));

    let mut submit_button_3 = FormField::push_button("submit2".to_string());
    let mut submit_button_3_widget = submit_button_3.new_widget(
        Rect::from_xywh(70.0, 20.0, 10.0, 10.0).unwrap(),
        button_appearance.clone(),
    );
    submit_button_3_widget.set_action_mouse_press(Some(
        SubmitFormAction::new("https://example.net".to_string())
            .with_fields(ActionFieldFilter::Exclude(vec![
                "checkboxes.checkbox1".to_string()
            ]))
            .with_format(SubmissionFormat::Xfdf)
            .into(),
    ));

    page.add_widget_annotation(&mut checkbox_1, checkbox_1_widget.into());
    page.add_widget_annotation(&mut checkbox_2, checkbox_2_widget.into());
    page.add_widget_annotation(&mut reset_button_1, reset_button_1_widget.into());
    page.add_widget_annotation(&mut reset_button_2, reset_button_2_widget.into());
    page.add_widget_annotation(&mut submit_button_1, submit_button_1_widget.into());
    page.add_widget_annotation(&mut submit_button_2, submit_button_2_widget.into());
    page.add_widget_annotation(&mut submit_button_3, submit_button_3_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![
            FieldGroup {
                name: "checkboxes".to_string(),
                fields: vec![checkbox_1.into(), checkbox_2.into()],
            }
            .into(),
            reset_button_1.into(),
            reset_button_2.into(),
            submit_button_1.into(),
            submit_button_2.into(),
            submit_button_3.into(),
        ],
    });
}

#[snapshot(document, settings_2)]
fn forms_prefer_device_color(d: &mut Document) {
    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 200.0).unwrap());

    let font_data = LIBERTINUS_SERIF.clone();
    let font = Font::new(font_data, 0).unwrap();
    let mut surface = page.surface();

    let paint: Paint = rgb::Color::new(100, 150, 50).into();
    let appearance = {
        let mut stream_builder = surface.stream_builder();
        let mut stream_surface = stream_builder.surface_with_bbox(wh_to_rect(40.0, 20.0));

        stream_surface.start_variable_text();

        stream_surface.set_fill(Some(Fill {
            paint: paint.clone(),
            ..Default::default()
        }));
        stream_surface.draw_text(
            Point::from_xy(25.0, 15.0),
            font.clone(),
            10.0,
            "Hi.",
            false,
            TextDirection::Auto,
        );

        stream_surface.end_variable_text();
        stream_surface.finish();

        stream_builder.finish()
    };

    surface.set_fill(Some(Fill {
        paint: paint.clone(),
        ..Default::default()
    }));
    surface.draw_text(
        Point::from_xy(25.0, 50.0),
        font,
        10.0,
        "Text outside field.",
        false,
        TextDirection::Auto,
    );

    surface.finish();

    let mut text_field = FormField::text("text_field".to_string());
    text_field.set_value(Some("Hi.".to_string()));
    text_field.set_appearance(variable_appearance(paint));

    let text_widget =
        text_field.new_widget(Rect::from_xywh(50.0, 0.0, 40.0, 20.0).unwrap(), appearance);

    page.add_widget_annotation(&mut text_field, text_widget.into());

    page.finish();

    d.set_field_tree(FieldTree {
        fields: vec![text_field.into()],
    });
}

fn variable_appearance(paint: Paint) -> VariableAppearance {
    VariableAppearance {
        font: FormFont::Standard(StandardFont::TimesRoman),
        font_size: 10.0,
        paint: Some(paint),
        opacity: NormalizedF32::new(0.5).unwrap(),
    }
}

#[test]
fn single_line_editing_color_and_empty_caret() {
    for empty in [false, true] {
        let mut doc = Document::new_with(crate::settings_1());
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into());
        let mut style = text_style();
        style.fill.paint = rgb::Color::new(0, 255, 0).into();
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), style);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        if empty {
            field.set_appearance(VariableAppearance {
                paint: Some(rgb::Color::new(255, 0, 0).into()),
                font_size: 10.0,
                ..Default::default()
            });
        } else {
            field.set_value(Some("Test".into()));
        }
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let body = text
            .split_once("/Tx BMC")
            .unwrap()
            .1
            .split_once("EMC")
            .unwrap()
            .0;
        if empty {
            assert!(text.contains(r"/DA (/ff0 10 Tf\n1 0 0 rg)"));
            assert!(body.contains("BT\n/f0 10 Tf\n1 0 0 rg\nET"));
        } else {
            assert!(text.contains(r"/DA (/ff0 0 Tf\n0 1 0 rg)"));
            assert!(body.contains("BT\n0 Tr\n/f0 14 Tf\n0 1 0 rg\n"));
        }
    }
}

#[test]
fn single_line_respects_color_space_and_font_restrictions() {
    let render = |settings| {
        let mut doc = Document::new_with(settings);
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into()).with_value(Some("Test".into()));
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), text_style());
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        doc.finish()
    };
    let pdf = render(crate::settings_18()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let stream = text
        .split_once("/Tx BMC")
        .unwrap()
        .1
        .split_once("EMC")
        .unwrap()
        .0;
    // Variable text prefers device colors even when no_device_cs is requested.
    assert!(stream.contains(" Tf\n0 0 0 rg\n"));
    assert!(matches!(
        render(crate::settings_25()),
        Err(krilla::error::KrillaError::StandardFont(
            StandardFont::Helvetica
        ))
    ));
}

#[test]
fn single_line_profiles_validate_the_final_display() {
    use krilla::configure::ValidationError;
    use krilla::form::appearance::{FontSize, TextWidgetStyle};
    use krilla::outline::Outline;
    use krilla::tagging::{Tag, TagGroup, TagTree};

    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    let render = |settings, display: &str| {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(crate::metadata_2());
        doc.set_outline(Outline::new());
        let mut field = FormField::text("value".into())
            .with_alt_name(Some("Value".into()))
            .with_value(Some("1".into()));
        let mut page = doc.start_page();
        let style = TextWidgetStyle::new(font.clone(), FontSize::Auto);
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), style);
        let mut group = TagGroup::new(Tag::Form);
        group.push(page.add_widget_annotation(&mut field, widget.into()));
        page.finish();
        field.set_display_value(Some(display.into()));
        let mut fields = FieldTree::new();
        fields.push(field);
        doc.set_field_tree(fields);
        let mut tags = TagTree::new();
        tags.push(group);
        doc.set_tag_tree(tags);
        doc.finish()
    };

    for display in ["", "TEST-101"] {
        render(crate::settings_15(), display).unwrap();
        render(crate::settings_19(), display).unwrap();
    }
    assert_eq!(
        crate::validation_errors(render(crate::settings_7(), "你")),
        vec![ValidationError::ContainsNotDefGlyph(
            font,
            None,
            "你".into()
        )]
    );
}

#[test]
fn single_line_auto_fits_the_final_display_per_widget() {
    use krilla::form::appearance::{FontSize, TextWidgetStyle};

    let mut doc = Document::new_with(crate::settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("code".into()).with_value(Some("1".into()));
    let font = Font::new(crate::NOTO_SANS.clone(), 0).unwrap();
    for (x, width, style) in [
        (
            10.,
            124.,
            TextWidgetStyle::new(font.clone(), FontSize::Auto),
        ),
        (160., 46., TextWidgetStyle::new(font, 0.0)),
    ] {
        let rect = Rect::from_xywh(x, 10., width, 22.).unwrap();
        let widget = field.new_widget_auto(rect, style);
        page.add_widget_annotation(&mut field, widget.into());
    }
    page.finish();
    field.set_display_value(Some("TEST-101".into()));
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/V (1)") && text.contains("/DA (/ff0 0 Tf"));
    let mut sizes: Vec<f32> = text
        .lines()
        .filter(|line| line.ends_with(" Tf"))
        .map(|line| line.split_whitespace().nth(1).unwrap().parse().unwrap())
        .collect();
    sizes.sort_by(f32::total_cmp);
    // The narrow widget is width-limited. The wide one has 18 pt for
    // Noto Sans capitals (714 units) and descenders (293 units).
    assert_eq!(sizes.len(), 2);
    assert!((sizes[0] - 9.9644).abs() < 0.001, "{sizes:?}");
    assert!((sizes[1] - 18.0 / 1.007).abs() < 0.001, "{sizes:?}");
}

#[test]
fn single_line_display_rejects_hard_breaks() {
    for separator in [
        '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
    ] {
        let mut doc = Document::new();
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into()).with_value(Some("12".into()));
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), text_style());
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        field.set_display_value(Some(format!("1{separator}2")));
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        assert!(matches!(
            doc.finish(),
            Err(krilla::error::KrillaError::InvalidTextAppearance(
                "unexpected line break"
            ))
        ));
    }
}

fn text_style() -> krilla::form::appearance::TextWidgetStyle {
    let font = Font::new(LIBERTINUS_SERIF.clone(), 0).unwrap();
    krilla::form::appearance::TextWidgetStyle::new(font, 14.0)
}

#[snapshot(document)]
fn forms_auto_text(d: &mut Document) {
    draw_forms_auto_text(d);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn forms_auto_text(d: &mut Document) {
    draw_forms_auto_text(d);
}

fn draw_forms_auto_text(d: &mut Document) {
    use krilla::form::variable_text::TextAlignment;

    let mut total = FormField::text("total".into()).with_read_only(true);
    for width in [120.0, 68.0] {
        let mut page = d.start_page_with(PageSettings::from_wh(200.0, 100.0).unwrap());
        let rect = Rect::from_xywh(10.0, 10.0, width, 24.0).unwrap();
        let widget = total.new_widget_auto(rect, text_style());
        page.add_widget_annotation(&mut total, widget.into());
    }
    total.set_value(Some("5".into()));
    total.set_display_value(Some("[5]".into()));
    total.set_text_alignment(TextAlignment::Right);
    let mut group = FieldGroup::new("costs".into());
    group.push(total);
    let mut tree = FieldTree::new();
    tree.push(group);
    d.set_field_tree(tree);
}

#[snapshot(document)]
fn forms_auto_text_layout(d: &mut Document) {
    draw_forms_auto_text_layout(d);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn forms_auto_text_layout(d: &mut Document) {
    draw_forms_auto_text_layout(d);
}

fn draw_forms_auto_text_layout(d: &mut Document) {
    use krilla::form::variable_text::TextAlignment;

    let mut page = d.start_page_with(PageSettings::from_wh(200.0, 160.0).unwrap());
    let mut tree = FieldTree::new();
    for (i, (text, alignment)) in [
        ("", TextAlignment::Left),
        ("Äpfel", TextAlignment::Center),
        ("This text overflows the widget", TextAlignment::Left),
    ]
    .into_iter()
    .enumerate()
    {
        let mut field = FormField::text(format!("field{i}")).with_text_alignment(alignment);
        let rect = Rect::from_xywh(10.0, 10.0 + 40.0 * i as f32, 80.0, 24.0).unwrap();
        let widget = field.new_widget_auto(rect, text_style());
        page.add_widget_annotation(&mut field, widget.into());
        field.set_display_value(Some("stale".into()));
        field.set_value(Some(text.into()));
        tree.push(field);
    }
    page.finish();
    d.set_field_tree(tree);
}

#[test]
fn forms_auto_text_errors() {
    use krilla::error::KrillaError;
    use krilla::form::appearance::FontSize;
    for case in [
        "password",
        "multiline",
        "comb",
        "newline",
        "inset",
        "negative",
        "fixed_zero",
        "owner",
        "editing_size",
        "size",
        "missing",
    ] {
        let mut d = Document::new();
        let mut page = d.start_page();
        let mut field = FormField::text("text".into()).with_value(Some("value".into()));
        let mut style = text_style();
        match case {
            "inset" => style.inset = 10.0,
            "size" => style.font_size = FontSize::Fixed(f32::NAN),
            "negative" => style.font_size = FontSize::Fixed(-1.0),
            "fixed_zero" => style.font_size = FontSize::Fixed(0.0),
            _ => {}
        }
        let widget = field.new_widget_auto(wh_to_rect(100.0, 20.0), style);
        if case == "owner" {
            field = FormField::text("text".into());
        }
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        match case {
            "editing_size" => field.set_appearance(VariableAppearance {
                font_size: f32::INFINITY,
                ..Default::default()
            }),
            "password" => field.set_password(true),
            "multiline" => field.set_mutliline(true),
            "comb" => field.set_comb(true),
            "newline" => field.set_value(Some("a\nb".into())),
            _ => {}
        }
        if case != "missing" {
            let mut tree = FieldTree::new();
            tree.push(field);
            d.set_field_tree(tree);
        }
        assert!(
            matches!(d.finish(), Err(KrillaError::InvalidTextAppearance(_))),
            "{case}"
        );
    }
}

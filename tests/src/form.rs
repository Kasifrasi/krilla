mod actions;
mod activation;
mod choice_actions;
mod embedded_font;
mod fields;
mod lifecycle;
mod preflight;
mod radio_states;
mod styles;
mod targets;
mod values;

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

// Keep the original object snapshots as coverage of the separate layout.
#[snapshot(document)]
fn forms_push_button(d: &mut Document) {
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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

    let mut submit_button_3 = FormField::push_button("submit3".to_string());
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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

#[test]
fn widgets_link_back_to_their_own_pages() {
    let mut doc = Document::new_with(crate::settings_1());
    draw_forms_auto_text(&mut doc);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);

    // Both widgets belong to the same field. Follow each page's /Annots
    // reference, then check /P on that specific widget.
    let pages: Vec<_> = text
        .split("\nendobj")
        .filter(|object| object.contains("/Type /Page\n"))
        .collect();
    assert_eq!(pages.len(), 2);
    for page in pages {
        let id = page.trim().split_once(" 0 obj").unwrap().0;
        let (_, annots) = page.split_once("/Annots [").unwrap();
        let widget_id = annots.split_once(" 0 R]").unwrap().0;
        let (_, widget) = text.split_once(&format!("\n{widget_id} 0 obj\n")).unwrap();
        let widget = widget.split_once("\nendobj").unwrap().0;
        assert!(widget.contains("/Subtype /Widget"));
        assert!(widget.contains(&format!("/P {id} 0 R\n")));
    }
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
    d.set_widget_layout(krilla::form::WidgetLayout::Separate);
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
        "comb",
        "newline",
        "inset",
        "negative",
        "fixed_zero",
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
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        match case {
            "password" => field.set_password(true),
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

#[snapshot(document)]
fn forms_auto_multiline(doc: &mut Document) {
    draw_forms_auto_multiline(doc);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn forms_auto_multiline(doc: &mut Document) {
    draw_forms_auto_multiline(doc);
}

fn draw_forms_auto_multiline(doc: &mut Document) {
    let mut field = FormField::text("notes".into());
    let mut page = doc.start_page_with(PageSettings::from_wh(240., 270.).unwrap());
    for (i, w) in [200.0, 66.0].into_iter().enumerate() {
        let rect = Rect::from_xywh(10.0, 10.0 + 130.0 * i as f32, w, 120.0).unwrap();
        let widget = field.new_widget_auto(rect, text_style());
        page.add_widget_annotation(&mut field, widget.into());
    }
    page.finish();
    field.set_multiline(true);
    field.set_value(Some("Alpha Beta Gamma\r\n\nDelta\rEcho".into()));
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
}

#[test]
fn multiline_normalizes_breaks_without_losing_blank_lines() {
    fn positions(value: &str) -> Vec<String> {
        let mut doc = Document::new_with(crate::settings_1());
        let mut page = doc.start_page();
        let mut field = FormField::text("notes".into())
            .with_mutliline(true)
            .with_value(Some(value.into()));
        let widget = field.new_widget_auto(wh_to_rect(100.0, 100.0), text_style());
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        let pdf = doc.finish().unwrap();
        String::from_utf8_lossy(&pdf)
            .lines()
            .filter(|line| line.ends_with(" Tm"))
            .map(str::to_owned)
            .collect()
    }

    let expected = positions("A\n\nB");
    assert_eq!(expected.len(), 2);
    assert_ne!(expected, positions("A\nB"));
    assert_eq!(expected, positions("A\r\n\r\nB"));
    assert_eq!(expected, positions("A\u{2028}\u{2029}B"));
}

#[test]
fn multiline_keeps_blank_lines() {
    let mut doc = Document::new_with(crate::settings_1());
    draw_forms_auto_multiline(&mut doc);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/Tx BMC").count(), 2);
    assert_eq!(text.matches(" Tm").count(), 8);
}

#[test]
fn multiline_splits_long_words_and_clips_overflow() {
    let mut doc = Document::new_with(crate::settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("notes".into())
        .with_multiline(true)
        .with_value(Some("WWWWWWWW\u{2028}hidden".into()));
    let widget = field.new_widget_auto(wh_to_rect(20.0, 35.0), text_style());
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches(" Tm").count(), 2);
    assert!(text.contains("/BBox [0 0 20 35]"));
}

#[snapshot(document)]
fn auto_toggles(doc: &mut Document) {
    draw_auto_toggles(doc);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn auto_toggles(doc: &mut Document) {
    draw_auto_toggles(doc);
}

fn draw_auto_toggles(doc: &mut Document) {
    let mut fields = FieldTree::new();
    let mut page = doc.start_page_with(PageSettings::from_wh(100.0, 80.0).unwrap());
    let mut group = FormField::radio("response".into(), Some("second".into()));
    for (i, name) in ["first", "second"].into_iter().enumerate() {
        let x = 10.0 + 42.0 * i as f32;
        let mut field = FormField::checkbox(name.into(), i == 1);
        let widget = field
            .new_widget_auto(Rect::from_xywh(x, 10.0, 36.0, 24.0).unwrap())
            .with_style(
                krilla::annotation::WidgetStyle::new()
                    .with_background(rgb::Color::new(220, 240, 255)),
            );
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
        let widget =
            group.new_widget_auto(Rect::from_xywh(x, 45.0, 36.0, 24.0).unwrap(), name.into());
        page.add_widget_annotation(&mut group, widget.into());
    }
    fields.push(group);
    page.finish();
    doc.set_field_tree(fields);
}

#[test]
fn automatic_toggle_states() {
    let mut doc = Document::new_with(crate::settings_1());
    draw_auto_toggles(&mut doc);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AS /Off").count(), 2);
    assert!(text.contains("/AS /Yes") && text.contains("/AS /second"));
    assert_eq!(text.matches("/N <<").count(), 4);
    assert!(!text.contains("/FontFile"));
}

#[test]
fn automatic_button_rejects_multiline_caption() {
    let mut doc = Document::new();
    let mut page = doc.start_page();
    let mut button = FormField::push_button("reset".into());
    let widget = button.new_widget_auto(
        wh_to_rect(100.0, 40.0),
        "Reset\u{2028}form".into(),
        text_style(),
    );
    page.add_widget_annotation(&mut button, widget.into());
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(button);
    doc.set_field_tree(fields);
    assert!(matches!(
        doc.finish(),
        Err(krilla::error::KrillaError::InvalidTextAppearance(
            "unexpected line break"
        ))
    ));
}

#[snapshot(document)]
fn auto_choices(doc: &mut Document) {
    draw_auto_choices(doc);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn auto_choices(doc: &mut Document) {
    draw_auto_choices(doc);
}

fn draw_auto_choices(doc: &mut Document) {
    let mut fields = FieldTree::new();
    let mut page = doc.start_page_with(PageSettings::from_wh(180.0, 116.0).unwrap());
    let options = vec![
        ChoiceOption::new("de".into(), Some("Germany".into())),
        ChoiceOption::new("us".into(), Some("United States".into())),
        ChoiceOption::new("Canada".into(), None),
    ];
    let mut combo = FormField::combobox("country".into()).with_options(options.clone());
    let mut list = FormField::listbox("countries".into())
        .with_options(options)
        .with_multiple_options(true);
    let widget = combo.new_widget_auto(
        Rect::from_xywh(10.0, 10.0, 160.0, 24.0).unwrap(),
        text_style(),
    );
    page.add_widget_annotation(&mut combo, widget.into());
    let widget = list.new_widget_auto(
        Rect::from_xywh(10.0, 45.0, 160.0, 60.0).unwrap(),
        text_style(),
    );
    page.add_widget_annotation(&mut list, widget.into());
    combo.set_value(Some(1));
    list.set_value(vec![2, 0]);
    fields.push(combo);
    fields.push(list);
    page.finish();
    doc.set_field_tree(fields);
}

#[test]
fn automatic_choice_labels() {
    let mut doc = Document::new_with(crate::settings_1());
    draw_auto_choices(&mut doc);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/V (us)") && text.contains("/I [0 2]"));
    assert_eq!(text.matches(" Tm").count(), 4);
}

#[test]
fn invalid_automatic_choice() {
    let mut doc = Document::new();
    let mut page = doc.start_page();
    let mut field = FormField::combobox("empty".into()).with_value(Some(0));
    let widget = field.new_widget_auto(wh_to_rect(100.0, 24.0), text_style());
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    assert!(matches!(
        doc.finish(),
        Err(krilla::error::KrillaError::InvalidChoice(_))
    ));
}

#[test]
fn invalid_nested_choices_without_widgets() {
    use krilla::error::KrillaError;
    let options = || {
        vec![
            ChoiceOption::new("one".into(), None),
            ChoiceOption::new("two".into(), None),
        ]
    };
    for default in [true, false] {
        for (multiple, indices) in [(false, vec![0, 1]), (true, vec![1, 0, 1]), (true, vec![2])] {
            let mut field = FormField::listbox("items".into()).with_multiple_options(multiple);
            if default {
                field.set_default_value(indices);
            } else {
                field.set_value(indices);
            }
            field.set_options(options());
            let mut doc = Document::new();
            doc.start_page().finish();
            let mut group = FieldGroup::new("group".into());
            group.push(field);
            let mut tree = FieldTree::new();
            tree.push(group);
            doc.set_field_tree(tree);
            assert!(matches!(doc.finish(), Err(KrillaError::InvalidChoice(_))));
        }
    }
}

#[test]
fn invalid_manual_combo_after_option_change() {
    use krilla::error::KrillaError;
    for default in [true, false] {
        let mut doc = Document::new();
        let mut page = doc.start_page();
        let mut field = FormField::combobox("currency".into())
            .with_options(vec![ChoiceOption::new("EUR".into(), None)]);
        if default {
            field.set_default_value(Some(0));
        } else {
            field.set_value(Some(0));
        }
        let stream = square_stream(page.surface().stream_builder(), red_fill(1.0));
        let widget = field.new_widget(wh_to_rect(100.0, 24.0), stream);
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        field.set_options(vec![]);
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        assert!(matches!(doc.finish(), Err(KrillaError::InvalidChoice(_))));
    }
}

#[test]
fn combo_keeps_the_selected_label_for_duplicate_exports() {
    let mut doc = Document::new_with(crate::settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::combobox("choice".into())
        .with_options(vec![
            ChoiceOption::new("x".into(), Some("A".into())),
            ChoiceOption::new("x".into(), Some("B".into())),
        ])
        .with_value(Some(1));
    let widget = field.new_widget_auto(wh_to_rect(100., 24.), text_style());
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/I [1]"));
    assert!(text.contains("/V (x)"));
    assert!(text.contains("/Opt [[(x) (A)] [(x) (B)]]"));
    // The appearance font maps only the selected label.
    assert!(text.contains("> <0042>"));
    assert!(!text.contains("> <0041>"));
}

#[test]
fn combo_indices_disambiguate_repeated_export_values() {
    for (second, label, ambiguous) in [
        ("USD", None, false),
        ("EUR", None, false),
        ("EUR", Some("EUR"), false),
        ("EUR", Some("Euro"), true),
    ] {
        let mut doc = Document::new_with(crate::settings_1());
        doc.start_page().finish();
        let mut tree = FieldTree::new();
        tree.push(
            FormField::combobox("currency".into())
                .with_options(vec![
                    ChoiceOption::new("EUR".into(), None),
                    ChoiceOption::new(second.into(), label.map(String::from)),
                    ChoiceOption::new("GBP".into(), None),
                ])
                .with_value(Some(2)),
        );
        doc.set_field_tree(tree);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/V (GBP)"));
        assert_eq!(text.contains("/I [2]"), ambiguous);
    }
}

#[snapshot(document)]
fn auto_push(doc: &mut Document) {
    draw_auto_push(doc);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn auto_push(doc: &mut Document) {
    draw_auto_push(doc);
}

fn draw_auto_push(doc: &mut Document) {
    let mut page = doc.start_page_with(PageSettings::from_wh(130.0, 50.0).unwrap());
    let mut field = FormField::push_button("reset".into());
    let widget = field
        .new_widget_auto(
            Rect::from_xywh(10.0, 10.0, 110.0, 30.0).unwrap(),
            "Reset".into(),
            text_style(),
        )
        .with_action_mouse_press(Some(ResetFormAction::new(ActionFieldFilter::All).into()));
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
}

#[test]
fn automatic_push_button() {
    let mut doc = Document::new_with(crate::settings_1());
    draw_auto_push(&mut doc);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/N <<") && text.contains("/S /ResetForm"));
    assert_eq!(text.matches(" Tm").count(), 1);
    assert!(!text.contains("/Tx BMC"));
}

#[test]
fn text_scrolling_is_independent_of_multiline() {
    for (enabled, flags) in [(true, 1 << 12), (false, (1 << 12) | (1 << 23))] {
        let mut doc = Document::new_with(crate::settings_1());
        doc.start_page().finish();
        let mut fields = FieldTree::new();
        let mut field = FormField::text("notes".into())
            .with_multiline(true)
            .with_scrollable(false);
        field.set_scrollable(enabled);
        fields.push(field);
        doc.set_field_tree(fields);
        let pdf = doc.finish().unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains(&format!("/Ff {flags}\n")));
    }
}

#[snapshot(document)]
fn auto_comb_password(doc: &mut Document) {
    draw_auto_comb_password(doc);
}

#[cfg(feature = "visreg")]
#[krilla_macros::visreg(document, pdfium, mupdf)]
fn auto_comb_password(doc: &mut Document) {
    draw_auto_comb_password(doc);
}

fn draw_auto_comb_password(doc: &mut Document) {
    use krilla::form::variable_text::TextAlignment::*;
    let mut page = doc.start_page_with(PageSettings::from_wh(200.0, 180.0).unwrap());
    let mut tree = FieldTree::new();
    for (i, alignment) in [Left, Center, Right].into_iter().enumerate() {
        let mut field = FormField::text(format!("code{i}")).with_text_alignment(alignment);
        let rect = Rect::from_xywh(10.0, 10.0 + 32.0 * i as f32, 180.0, 24.0).unwrap();
        let widget = field.new_widget_auto(rect, text_style());
        page.add_widget_annotation(&mut field, widget.into());
        field.set_comb(true);
        field.set_max_length(Some(6));
        // A decomposed accent must occupy one cell. Shape f and i separately.
        field.set_value(Some("A\u{308}fi".into()));
        tree.push(field);
    }
    let mut field = FormField::text("password".into()).with_password(true);
    let rect = Rect::from_xywh(10.0, 106.0, 180.0, 24.0).unwrap();
    let widget = field.new_widget_auto(rect, text_style());
    page.add_widget_annotation(&mut field, widget.into());
    tree.push(field);
    page.finish();
    doc.set_field_tree(tree);
}

#[test]
fn comb_and_password_appearances() {
    let mut doc = Document::new_with(crate::settings_1());
    draw_auto_comb_password(&mut doc);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/MaxLen 6").count(), 3);
    assert!(text.contains("/Ff 8192\n"));
    assert_eq!(text.matches("/V ").count(), 3);
    assert!(!text.contains("/DV "));
    let offsets: Vec<f32> = text
        .lines()
        .filter(|l| l.ends_with(" Tm"))
        .map(|l| l.split_whitespace().nth(4).unwrap().parse().unwrap())
        .collect();
    assert_eq!(offsets.len(), 9);
    for i in 0..3 {
        assert!((offsets[i + 3] - offsets[i] - 30.0).abs() < 0.001);
        assert!((offsets[i + 6] - offsets[i] - 90.0).abs() < 0.001);
    }
}

#[test]
fn invalid_comb_and_password_values() {
    use krilla::error::KrillaError;
    for case in [
        "missing",
        "collapsed",
        "zero",
        "negative",
        "multiline",
        "password",
        "long",
        "default",
        "display",
        "break",
        "secret",
        "reset",
        "override",
        "pdf14",
    ] {
        let mut doc = if case == "pdf14" {
            Document::new_with(crate::settings_17())
        } else {
            Document::new()
        };
        let mut field = FormField::text("code".into())
            .with_comb(true)
            .with_max_length(Some(2));
        let mut page = doc.start_page();
        let widget = field.new_widget_auto(wh_to_rect(100.0, 24.0), text_style());
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        match case {
            "missing" => field.set_max_length(None),
            "collapsed" => {
                // The last two cell edges round to the same f32 coordinate.
                field.set_max_length(Some(i32::MAX));
                field.set_text_alignment(krilla::form::variable_text::TextAlignment::Right);
                field.set_value(Some("x".into()));
            }
            "zero" => field.set_max_length(Some(0)),
            "negative" => field.set_max_length(Some(-1)),
            "multiline" => field.set_multiline(true),
            "password" => field.set_password(true),
            "long" => field.set_value(Some("123".into())),
            "default" => field.set_default_value(Some("123".into())),
            "display" => field.set_display_value(Some("123".into())),
            "break" => field.set_value(Some("1\n".into())),
            "pdf14" => {}
            "secret" | "reset" | "override" => {
                field.set_comb(false);
                field.set_password(true);
                if case == "secret" {
                    field.set_value(Some("ab".into()))
                } else if case == "reset" {
                    field.set_default_value(Some("ab".into()))
                }
                field.set_display_value(Some(if case == "override" { "**" } else { "" }.into()));
            }
            _ => unreachable!(),
        }
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        assert!(
            matches!(doc.finish(), Err(KrillaError::InvalidTextAppearance(_))),
            "{case}"
        );
    }
}

#[test]
fn text_limits_without_automatic_appearances() {
    use krilla::error::KrillaError;
    for manual in [false, true] {
        for case in [
            "negative",
            "missing",
            "multiline",
            "password",
            "pdf14",
            "zero",
            "valid",
        ] {
            let mut doc = if case == "pdf14" {
                Document::new_with(crate::settings_17())
            } else {
                Document::new()
            };
            let mut field = FormField::text("code".into());
            let mut page = doc.start_page();
            if manual {
                let rect = wh_to_rect(100.0, 24.0);
                let mut surface = page.surface();
                let mut builder = surface.stream_builder();
                let mut content = builder.surface_with_bbox(rect);
                content.start_variable_text();
                content.end_variable_text();
                content.finish();
                let widget = field.new_widget(rect, builder.finish());
                surface.finish();
                page.add_widget_annotation(&mut field, widget.into());
            }
            page.finish();
            field.set_comb(!matches!(case, "negative" | "zero"));
            field.set_multiline(case == "multiline");
            field.set_password(case == "password");
            field.set_max_length(match case {
                "negative" => Some(-1),
                "missing" => None,
                "zero" => Some(0),
                _ => Some(4),
            });
            let mut group = FieldGroup::new("group".into());
            group.push(field);
            let mut tree = FieldTree::new();
            tree.push(group);
            doc.set_field_tree(tree);
            let result = doc.finish();
            if matches!(case, "zero" | "valid") {
                result.unwrap();
            } else {
                assert!(
                    matches!(result, Err(KrillaError::InvalidTextAppearance(_))),
                    "{case}, manual={manual}"
                );
            }
        }
    }
}

use super::*;
use krilla::action::JavaScriptAction;
use krilla::error::KrillaError;
use krilla::form::Node;

fn finish(mut fields: Vec<Node>, ordered: bool) -> krilla::error::KrillaResult<Vec<u8>> {
    let mut doc = Document::new_with(crate::settings_1());
    doc.start_page().finish();
    if ordered {
        let action = JavaScriptAction::new("event.value = 1;").unwrap();
        fields.push(
            FormField::text("result".into())
                .with_action_calculate(Some(action))
                .into(),
        );
        doc.set_calculation_order(vec!["result".into()]);
    }
    doc.set_field_tree(FieldTree { fields });
    doc.finish()
}

fn invalid(fields: Vec<Node>, ordered: bool, path: &str) {
    // Preserve the existing diagnostic for documents with a calculation order.
    let expected = if ordered {
        KrillaError::InvalidCalculationOrder(format!("invalid or ambiguous field name {path:?}"))
    } else {
        KrillaError::InvalidFieldName(path.into())
    };
    assert_eq!(finish(fields, ordered).err(), Some(expected));
}

#[test]
fn rejects_duplicate_field_names() {
    for ordered in [false, true] {
        let mut group = FieldGroup::new("order".into());
        group.push(FormField::text("value".into()));
        group.push(FormField::checkbox("value".into(), false));
        invalid(vec![group.into()], ordered, "order.value");
    }
}

#[test]
fn rejects_ambiguous_group_paths() {
    let group = || {
        let mut group = FieldGroup::new("order".into());
        group.push(FormField::text("value".into()));
        Node::from(group)
    };
    let leaf = || Node::from(FormField::text("order".into()));
    for ordered in [false, true] {
        for fields in [
            vec![group(), leaf()],
            vec![leaf(), group()],
            vec![group(), group()],
        ] {
            invalid(fields, ordered, "order");
        }
    }
}

#[test]
fn rejects_invalid_partial_names_at_finish() {
    for ordered in [false, true] {
        for name in ["", "a.b"] {
            let mut group = FieldGroup::new(name.into());
            group.push(FormField::text("valid".into()));
            for node in [
                Node::from(group),
                FormField::text(name.into()).into(),
                FormField::checkbox(name.into(), false).into(),
                FormField::radio(name.into(), None).into(),
                FormField::push_button(name.into()).into(),
                FormField::combobox(name.into()).into(),
                FormField::listbox(name.into()).into(),
                FormField::signature(name.into()).into(),
            ] {
                invalid(vec![node], ordered, name);
            }
        }
    }
}

#[test]
fn permits_matching_partial_names_under_different_parents() {
    for ordered in [false, true] {
        let mut fields = Vec::new();
        for name in ["order", "receipt"] {
            let mut group = FieldGroup::new(name.into());
            group.push(FormField::text("value".into()));
            fields.push(group.into());
        }
        finish(fields, ordered).unwrap();
    }
}

#[test]
fn rejects_empty_groups_but_allows_widgetless_leaves() {
    for ordered in [false, true] {
        let mut group = FieldGroup::new("order".into());
        group.push(FieldGroup::new("items".into()));
        assert_eq!(
            finish(vec![group.into()], ordered).err(),
            Some(KrillaError::EmptyFieldGroup("order.items".into()))
        );
        finish(vec![FormField::text("answer".into()).into()], ordered).unwrap();
    }
}

#[test]
fn choice_indices_disambiguate_export_values_and_multiple_selection() {
    use krilla::configure::{ConfigurationBuilder, PdfVersion};
    use krilla::form::appearance::{FontSize, TextFieldStyle};

    let style = TextFieldStyle::new(
        Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
        FontSize::Auto,
    )
    .unwrap();
    for version in [PdfVersion::Pdf14, PdfVersion::Pdf17, PdfVersion::Pdf20] {
        let serialize = |field: Node| {
            let mut doc = Document::new_with(krilla::SerializeSettings {
                configuration: ConfigurationBuilder::new()
                    .with_version(version)
                    .finish()
                    .unwrap(),
                ..crate::settings_1()
            });
            doc.start_page().finish();
            doc.set_field_tree(FieldTree {
                fields: vec![field],
            });
            String::from_utf8_lossy(&doc.finish().unwrap()).into_owned()
        };
        for ambiguous in [false, true] {
            let options = || {
                vec![
                    ChoiceOption::new(
                        if ambiguous { "de" } else { "at" }.into(),
                        Some("First".into()),
                    ),
                    ChoiceOption::new("de".into(), Some("Germany".into())),
                ]
            };
            let list = || {
                FormField::listbox("list".into())
                    .with_text_style(&style)
                    .with_options(options())
            };
            let combo = || {
                FormField::combobox("combo".into())
                    .with_text_style(&style)
                    .with_options(options())
            };
            for field in [
                list().with_value(vec![1]).into(),
                combo().with_value(Some(1)).into(),
            ] {
                let pdf = serialize(field);
                assert!(pdf.contains("/V (de)"));
                assert_eq!(pdf.contains("/I [1]"), ambiguous);
                assert_eq!(pdf.contains("/I ["), ambiguous);
            }
            for field in [list().into(), combo().into()] {
                assert_eq!(serialize(field).contains("/I []"), ambiguous);
            }
            let multi = list().with_multiple_options(true).with_value(vec![1, 0]);
            assert!(serialize(multi.into()).contains("/I [0 1]"));
        }
    }
}

#[test]
fn named_pages_and_hidden_templates() {
    let mut doc = Document::new_with(crate::settings_1());
    let size = krilla::geom::Size::from_wh(120., 80.).unwrap();
    doc.start_page().finish();
    doc.register_named_page("Z", 0).unwrap();
    doc.register_page_template("Blank", size, |surface| {
        surface.set_fill(Some(red_fill(1.)));
        surface.draw_path(&rect_to_path(5., 5., 20., 20.));
    })
    .unwrap();
    assert!(doc.register_named_page("A", 1).is_none());
    doc.start_page().finish();
    doc.register_named_page("A", 1).unwrap();
    assert!(doc.register_named_page("Z", 1).is_none());
    assert!(doc.register_named_page("Blank", 0).is_none());
    assert!(doc
        .register_page_template("A", size, |_| panic!())
        .is_none());

    let bytes = doc.finish().unwrap();
    let pdf = String::from_utf8_lossy(&bytes)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let object = |id: &str| {
        pdf.split_once(&format!(" {id} 0 obj "))
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0
    };
    let kids = pdf
        .split_once("/Kids [")
        .unwrap()
        .1
        .split_once(']')
        .unwrap()
        .0;
    let kids = kids.split_whitespace().collect::<Vec<_>>();
    assert_eq!(kids.len(), 6);
    assert!(pdf.contains("/Count 2 "));
    assert!(pdf.contains(&format!(
        "/Pages << /Names [(A) {} 0 R (Z) {} 0 R]",
        kids[3], kids[0]
    )));
    let id = pdf
        .split_once("/Templates << /Names [(Blank) ")
        .unwrap()
        .1
        .split_once(" 0 R]")
        .unwrap()
        .0;
    assert_ne!(id, kids[0]);
    assert_ne!(id, kids[3]);
    let template = object(id);
    assert!(template.contains("/Type /Template "));
    assert!(template.contains("/MediaBox [0 0 120 80]"));
    assert!(template.contains("/Resources "));
    assert!(!template.contains("/Parent ") && !template.contains("/B "));
    let contents = template.split_once("/Contents ").unwrap().1;
    let stream = object(contents.split_once(" 0 R").unwrap().0);
    assert!(stream.contains("1 0 0 -1 0 80 cm") && stream.contains("5 5 m"));
}

#[test]
fn template_widgets_share_the_field_tree_without_consuming_page_indices() {
    template_widgets(crate::settings_1, "template");
}

#[test]
fn pdf20_template_widgets() {
    template_widgets(crate::settings_25, "template_pdf20");
}

fn template_widgets(settings: fn() -> krilla::SerializeSettings, prefix: &str) {
    use krilla::{action::HideAction, form::WidgetLayout, page::PageEvent};

    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let mut doc = Document::new_with(settings());
        doc.set_widget_layout(layout);
        let mut shared = FormField::text("shared".into()).with_value(Some("EUR".into()));
        let mut local = FormField::text("local".into());
        // Use the same embedded editing font in both editions. The standard
        // Helvetica fallback is unavailable for PDF 2.0 in Krilla.
        let appearance = VariableAppearance {
            font: FormFont::Embedded(Font::new(crate::NOTO_SANS.clone(), 0).unwrap()),
            ..Default::default()
        };
        shared.set_appearance(appearance.clone());
        local.set_appearance(appearance);
        let size = krilla::geom::Size::from_wh(180., 100.).unwrap();
        let rect = Rect::from_xywh(10., 10., 130., 24.).unwrap();
        let placement = |field: &FormField<krilla::form::kind::Text>| {
            field
                .new_widget_auto(rect, text_style())
                .with_annotation_name("copy".into())
        };
        doc.register_interactive_page_template("Sheet", size, |page| {
            let w = placement(&shared);
            page.add_widget_annotation(&mut shared, w.into());
            let w =
                local.new_widget_auto(Rect::from_xywh(10., 50., 130., 24.).unwrap(), text_style());
            page.add_widget_annotation(&mut local, w.into());
            // A forward target on page 0 is distinct from the identically named template widget.
            page.set_event_action(
                PageEvent::Open,
                Some(HideAction::widget(0, "copy".into(), false).into()),
            );
            page.set_close_action(Some(JavaScriptAction::new("/* close */").unwrap()));
        })
        .unwrap();
        assert!(doc.register_named_page("Visible", 0).is_none());
        let mut page = doc.start_page();
        let w = placement(&shared);
        page.add_widget_annotation(&mut shared, w.into());
        page.finish();
        doc.register_named_page("Visible", 0).unwrap();
        doc.set_field_tree(FieldTree {
            fields: vec![shared.into(), local.into()],
        });
        let bytes = doc.finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let reference = |marker: &str| {
            let before = pdf.split_once(marker).unwrap().0;
            let number = before
                .rsplit_once(" 0 obj ")
                .unwrap()
                .0
                .split_whitespace()
                .last()
                .unwrap();
            format!("{number} 0 R")
        };
        let template = reference("/Type /Template ");
        let visible = reference("/Type /Page ");
        assert!(pdf.contains(&format!("/Templates << /Names [(Sheet) {template}]")));
        assert!(pdf.contains(&format!("/Kids [{visible}]")));
        let widgets = |owner: &str| {
            let object = pdf
                .split_once(owner)
                .unwrap()
                .1
                .split_once("endobj")
                .unwrap()
                .0;
            object
                .split_once("/Annots [")
                .unwrap()
                .1
                .split_once(']')
                .unwrap()
                .0
        };
        let hidden = widgets("/Type /Template ");
        let shown = widgets("/Type /Page ");
        let (first, second) = hidden.split_once(" R ").unwrap();
        assert!(pdf.contains(&format!("/Kids [{first} R {shown}]")));
        assert!(pdf.contains(&format!("/T {shown} /H false")));
        assert_eq!(pdf.matches(&format!("/P {template} ")).count(), 2);
        assert!(pdf.contains("/Rect [10 66 140 90]"));
        assert!(pdf.contains("/C << /Type /Action /S /JavaScript /JS (/* close */)"));
        assert_eq!(
            second == reference("/T (local)"),
            layout == WidgetLayout::MergeSingle
        );
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("{prefix}_{layout:?}"), &bytes);
        }
    }
}

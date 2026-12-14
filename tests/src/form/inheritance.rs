use super::*;
use krilla::error::KrillaError;
use krilla::form::variable_text::TextAlignment;
use krilla::form::{FieldGroupDefaults, GroupFieldType, WidgetLayout};

fn object<'a>(pdf: &'a str, name: &str) -> &'a str {
    let (a, b) = pdf.split_once(&format!("/T ({name})")).unwrap();
    let start = a.rfind(" 0 obj").unwrap();
    &pdf[start..pdf.len() - b.len() + b.find("endobj").unwrap()]
}

fn editing() -> VariableAppearance {
    VariableAppearance {
        font: FormFont::Embedded(Font::new(crate::NOTO_SANS.clone(), 0).unwrap()),
        font_size: 0.,
        ..Default::default()
    }
}

#[test]
fn form_roots_and_widget_appearances_are_independent() {
    use krilla::action::JavaScriptAction;
    use krilla::form::appearance::{FontSize, TextFieldStyle};

    for settings in [crate::settings_1(), crate::settings_25()] {
        let mut doc = Document::new_with(settings);
        doc.set_widget_layout(WidgetLayout::MergeSingle);
        let mut page = doc.start_page();
        let mut surface = page.surface();
        surface.set_fill(Some(red_fill(1.)));
        surface.draw_path(&rect_to_path(5., 5., 20., 20.));
        let stream = square_stream(surface.stream_builder(), blue_fill(1.));
        surface.finish();
        let style = TextFieldStyle::new(
            Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
            FontSize::Auto,
        )
        .unwrap();
        let mut combo = FormField::combobox("choice".into())
            .with_options(vec![ChoiceOption::new("de".into(), Some("Deutsch".into()))])
            .with_value(Some(0))
            .with_text_style(&style);
        let widget = combo.new_widget_styled(wh_to_rect(120., 24.));
        page.add_widget_annotation(&mut combo, widget.into());
        let mut button = FormField::push_button("go".into());
        let mut widget = button.new_widget(wh_to_rect(10., 10.), stream);
        widget.set_action_focus(Some(JavaScriptAction::new("void 0;").unwrap()));
        page.add_widget_annotation(&mut button, widget.into());
        page.finish();
        let mut inner = FieldGroup::new("inner".into());
        inner.push(combo);
        let mut outer = FieldGroup::new("outer".into());
        outer.push(inner);
        let mut tree = FieldTree::new();
        tree.push(outer);
        tree.push(button);
        doc.set_field_tree(tree);
        let bytes = doc.finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let id = |name: &str| {
            pdf.split_once(&format!("/T ({name})"))
                .unwrap()
                .0
                .rsplit_once(" 0 obj ")
                .unwrap()
                .0
                .split_whitespace()
                .last()
                .unwrap()
        };
        let resolve = |reference: &str| {
            let number = reference.split_once(" 0 R").unwrap().0;
            pdf.split_once(&format!(" {number} 0 obj "))
                .unwrap()
                .1
                .split_once("endobj")
                .unwrap()
                .0
        };
        let form = resolve(pdf.split_once("/AcroForm ").unwrap().1);
        assert!(
            form.contains(&format!("/Fields [{} 0 R {} 0 R]", id("outer"), id("go"))),
            "{form}"
        );
        assert!(!form.contains("/NeedAppearances"));
        assert!(!form.contains("/XFA"));
        for (parent, child) in [("outer", "inner"), ("inner", "choice")] {
            assert!(object(&pdf, parent).contains(&format!("/Kids [{} 0 R]", id(child))));
            assert!(object(&pdf, child).contains(&format!("/Parent {} 0 R", id(parent))));
        }
        assert!(pdf.contains(&format!("/Annots [{} 0 R {} 0 R]", id("choice"), id("go"))));
        assert!(resolve(pdf.split_once("/Contents ").unwrap().1).contains("1 0 0 rg"));
        for (name, bbox) in [("choice", "[0 0 120 24]"), ("go", "[0 0 10 10]")] {
            let widget = object(&pdf, name);
            assert!(widget.contains("/Subtype /Widget"));
            let normal = resolve(widget.split_once("/AP << /N ").unwrap().1);
            assert!(normal.contains("/Subtype /Form"));
            assert!(
                normal.contains(&format!("/BBox {bbox}")),
                "{}",
                &normal[..normal.len().min(250)]
            );
        }
        let choice = object(&pdf, "choice");
        assert!(
            choice.contains("/V (de)") && choice.contains("/Opt [[(de) (Deutsch)]]"),
            "{choice}"
        );
        assert!(!choice.contains("/RV ") && !choice.contains("/DS "));
        let actions = object(&pdf, "go")
            .split_once("/AA << ")
            .unwrap()
            .1
            .split_once(">> >>")
            .unwrap()
            .0;
        assert!(actions.starts_with("/Fo "));
        for key in ["/K ", "/F ", "/V ", "/C "] {
            assert!(!actions.contains(key));
        }
    }
}

#[test]
fn default_appearance_has_only_editing_operators() {
    for settings in [crate::settings_1(), crate::settings_25()] {
        let mut doc = Document::new_with(settings);
        doc.start_page().finish();
        let mut fields = FieldTree::new();
        for (name, paint) in [
            ("plain", None),
            ("gray", Some(luma::Color::new(0).into())),
            ("rgb", Some(rgb::Color::new(255, 0, 0).into())),
            ("cmyk", Some(cmyk::Color::new(0, 0, 0, 255).into())),
        ] {
            fields.push(
                FormField::text(name.into()).with_appearance(VariableAppearance {
                    paint,
                    opacity: NormalizedF32::new(0.5).unwrap(),
                    ..editing()
                }),
            );
        }
        doc.set_field_tree(fields);
        let bytes = doc.finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        for name in ["plain", "gray", "rgb", "cmyk"] {
            let da = object(&pdf, name)
                .split_once("/DA (")
                .unwrap()
                .1
                .split_once(')')
                .unwrap()
                .0
                .replace("\\n", " ");
            let operators = da
                .split_whitespace()
                .filter(|s| !s.starts_with('/') && s.parse::<f32>().is_err())
                .collect::<Vec<_>>();
            assert!(
                matches!(
                    operators.as_slice(),
                    ["Tf", "gs"]
                        | ["Tf", "gs", "g" | "rg" | "k"]
                        | ["Tf", "gs", "cs", "scn" | "sc"]
                ),
                "{da}"
            );
            assert_eq!(operators.len() == 2, name == "plain");
        }
    }
}

#[test]
fn nested_text_and_document_defaults() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let mut doc = Document::new_with(crate::settings_26());
        doc.set_metadata(crate::metadata_2());
        doc.set_widget_layout(layout);
        doc.set_strict_form_appearances(true);
        let mut page = doc.start_page();
        let mut outer = FieldGroup::new("order".into());
        let mut nested = FieldGroup::new("section".into());
        let mut first = FormField::text("first".into()).with_alt_name(Some("First".into()));
        let mut second = FormField::text("second".into())
            .with_text_alignment(TextAlignment::Left)
            .with_read_only(false)
            .with_value(Some("local".into()))
            .with_max_length(Some(5))
            .with_alt_name(Some("Second".into()));
        for (i, field) in [&mut first, &mut second].into_iter().enumerate() {
            let rect = Rect::from_xywh(25., 25. + 50. * i as f32, 130., 24.).unwrap();
            let widget = field.new_widget_styled(rect);
            page.add_widget_annotation(field, widget.into());
        }
        page.finish();
        nested.push(first);
        nested.push(second);
        nested.push(
            FormField::text("blank".into())
                .with_value(Some(String::new()))
                .with_max_length(Some(0))
                .with_default_value(Some(String::new())),
        );
        outer.push(nested);
        outer.push(FormField::text("outer".into()).with_multiline(true));
        doc.set_field_tree(FieldTree {
            fields: vec![outer.into()],
        });
        // Configure after registering widgets and adding the tree.
        doc.set_field_group_defaults(
            "order.section".into(),
            FieldGroupDefaults::new()
                .with_max_length(6)
                .with_appearance(VariableAppearance {
                    font_size: 11.,
                    ..editing()
                })
                .with_text_alignment(TextAlignment::Center)
                .with_required(true)
                .with_text_default_value("child".into()),
        );
        doc.set_field_group_defaults(
            "order".into(),
            FieldGroupDefaults::new()
                .with_alt_name("Order details".into())
                .with_mapping_name("order_data".into())
                .with_max_length(8)
                .with_read_only(true)
                .with_text_value("shared".into())
                .with_text_default_value("parent".into()),
        );
        doc.set_form_default_appearance(editing());
        doc.set_form_default_alignment(TextAlignment::Right);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        // The document default and the first typed group share one font.
        assert_eq!(text.matches("/DA (/ff0 0 Tf)").count(), 2);
        assert!(text.contains("/Q 2"));
        let top = object(&text, "order");
        assert!(top.contains("/DA (/ff0 0 Tf)"));
        assert!(top.contains("/MaxLen 8"));
        for key in ["/TU (Order details)", "/TM (order_data)"] {
            assert!(top.contains(key));
            assert_eq!(text.matches(key).count(), 1);
        }
        for key in ["/FT /Tx", "/V (shared)", "/DV (parent)", "/Ff 1"] {
            assert!(top.contains(key), "{key} in {top}");
        }
        let section = object(&text, "section");
        assert!(section.contains("/MaxLen 6"));
        assert!(section.contains("/DA (/ff0 11 Tf)"));
        assert!(section.contains("/Q 1"));
        assert!(text.contains("/f0 11 Tf"));
        assert!(!text.contains("/ff1 "));
        assert!(section.contains("/Ff 3"));
        assert!(section.contains("/DV (child)"));
        let first = object(&text, "first");
        for key in ["/FT ", "/Ff ", "/V ", "/DV ", "/DA ", "/Q ", "/MaxLen "] {
            assert!(!first.contains(key), "{key} in {first}");
        }
        let second = object(&text, "second");
        for key in ["/V (local)", "/Ff 2", "/Q 0", "/MaxLen 5"] {
            assert!(second.contains(key), "{key} in {second}");
        }
        assert!(object(&text, "blank").contains("/V ()"));
        assert!(object(&text, "blank").contains("/MaxLen 0"));
        assert!(object(&text, "blank").contains("/DV ()"));
        assert!(object(&text, "outer").contains("/Ff 4097"));
        if crate::STORE.is_some() && layout == WidgetLayout::MergeSingle {
            crate::write_snapshot_to_store("inheritance_A4", &pdf);
        }
    }
}

#[test]
fn inheritance_requires_compatible_field_kinds_and_known_groups() {
    for (name, defaults) in [
        ("missing", FieldGroupDefaults::new()),
        ("x.y", FieldGroupDefaults::new().with_required(true)),
        ("x", FieldGroupDefaults::new().with_max_length(5)),
        (
            "x",
            FieldGroupDefaults::new().with_appearance(VariableAppearance::default()),
        ),
        (
            "x",
            FieldGroupDefaults::new()
                .with_field_type(GroupFieldType::Button)
                .with_text_alignment(TextAlignment::Left),
        ),
        (
            "x",
            FieldGroupDefaults::new().with_text_value("text".into()),
        ),
        (
            "x",
            FieldGroupDefaults::new().with_field_type(GroupFieldType::Choice),
        ),
        (
            "x",
            FieldGroupDefaults::new()
                .with_field_type(GroupFieldType::Button)
                .with_text_default_value("text".into()),
        ),
    ] {
        let mut doc = Document::new();
        doc.start_page().finish();
        let mut group = FieldGroup::new("x".into());
        group.push(FormField::checkbox("y".into(), true));
        doc.set_field_tree(FieldTree {
            fields: vec![group.into()],
        });
        doc.set_field_group_defaults(name.into(), defaults);
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidFieldDefaults(_))
        ));
    }
}

#[test]
fn group_limit_applies_before_comb_layout_and_leaf_overrides() {
    let build = |limit, local| {
        let mut doc = Document::new_with(crate::settings_1());
        let mut page = doc.start_page();
        let mut code = FormField::text("code".into())
            .with_value(Some("AB".into()))
            .with_max_length(local)
            .with_comb(true);
        let widget = code.new_widget_auto(wh_to_rect(100., 24.), text_style());
        page.add_widget_annotation(&mut code, widget.into());
        page.finish();
        let mut group = FieldGroup::new("x".into());
        group.push(code);
        doc.set_field_tree(FieldTree {
            fields: vec![group.into()],
        });
        doc.set_field_group_defaults("x".into(), FieldGroupDefaults::new().with_max_length(limit));
        doc.finish()
    };
    let pdf = build(2, None).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(object(&text, "x").contains("/MaxLen 2"));
    assert!(object(&text, "x").contains("/DA "));
    assert!(!object(&text, "code").contains("/MaxLen "));
    assert!(matches!(
        build(1, None),
        Err(KrillaError::InvalidTextAppearance(_))
    ));
    build(1, Some(2)).unwrap();
    assert!(matches!(
        build(-1, Some(2)),
        Err(KrillaError::InvalidFieldDefaults(_))
    ));
}

#[test]
fn nested_limits_check_effective_current_and_reset_values() {
    let build = |leaf| {
        let mut doc = Document::new_with(crate::settings_1());
        doc.start_page().finish();
        let mut section = FieldGroup::new("section".into());
        section.push(leaf);
        let mut root = FieldGroup::new("root".into());
        root.push(section);
        root.push(FormField::text("unrestricted".into()));
        doc.set_field_tree(FieldTree {
            fields: vec![root.into()],
        });
        doc.set_field_group_defaults(
            "root".into(),
            FieldGroupDefaults::new()
                .with_text_value("ABC".into())
                .with_text_default_value("DEF".into()),
        );
        doc.set_field_group_defaults(
            "root.section".into(),
            FieldGroupDefaults::new().with_max_length(2),
        );
        doc.finish()
    };
    let leaf = || FormField::text("code".into());
    let pdf = build(
        leaf()
            .with_value(Some("AB".into()))
            .with_default_value(Some("DE".into())),
    )
    .unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(object(&text, "root").contains("/V (ABC)"));
    assert!(object(&text, "root").contains("/DV (DEF)"));
    assert!(object(&text, "section").contains("/MaxLen 2"));
    assert!(object(&text, "code").contains("/V (AB)"));
    assert!(object(&text, "code").contains("/DV (DE)"));

    let pdf = build(leaf().with_max_length(Some(3))).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let code = object(&text, "code");
    assert!(code.contains("/MaxLen 3"));
    assert!(!code.contains("/V ") && !code.contains("/DV "));

    // Either inherited value alone can exceed the effective limit.
    for field in [
        leaf().with_value(Some("AB".into())),
        leaf().with_default_value(Some("DE".into())),
    ] {
        assert!(matches!(
            build(field),
            Err(KrillaError::InvalidTextAppearance(
                "text field value exceeds MaxLen"
            ))
        ));
    }
}

#[test]
fn inheritance_preserves_type_specific_flags_and_local_appearance() {
    let mut doc = Document::new_with(crate::settings_1());
    doc.start_page().finish();
    let mut group = FieldGroup::new("x".into());
    let mut child = FieldGroup::new("child".into());
    child.push(FormField::combobox("combo".into()).with_edit(true));
    child.push(
        FormField::listbox("list".into())
            .with_text_alignment(TextAlignment::Left)
            .with_export(true)
            .with_appearance(VariableAppearance::default()),
    );
    group.push(child);
    doc.set_field_tree(FieldTree {
        fields: vec![group.into()],
    });
    doc.set_form_default_appearance(editing());
    doc.set_field_group_defaults(
        "x.child".into(),
        FieldGroupDefaults::new()
            .with_appearance(VariableAppearance {
                font_size: 9.,
                ..editing()
            })
            .with_text_alignment(TextAlignment::Right),
    );
    doc.set_field_group_defaults(
        "x".into(),
        FieldGroupDefaults::new()
            .with_field_type(GroupFieldType::Choice)
            .with_export(false),
    );
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/FT /Ch").count(), 1);
    assert!(object(&text, "x").contains("/Ff 4"));
    let default = object(&text, "x")
        .split_once("/DA ")
        .unwrap()
        .1
        .split_once(')')
        .unwrap()
        .0;
    assert_eq!(text.matches(&format!("/DA {default})")).count(), 2);
    let child = object(&text, "child");
    assert!(child.contains(" 9 Tf)") && child.contains("/Q 2"));
    assert!(object(&text, "combo").contains("/Ff 393220"));
    assert!(!object(&text, "combo").contains("/DA "));
    assert!(!object(&text, "combo").contains("/Q "));
    assert!(object(&text, "list").contains("/Q 0"));
    assert!(object(&text, "list").contains("/Ff 0"));
    assert!(object(&text, "list").contains("/DA "));
    assert!(!object(&text, "list").contains(default));
}

#[test]
fn document_appearance_reaches_fields_without_a_typed_ancestor() {
    let mut doc = Document::new_with(crate::settings_1());
    doc.start_page().finish();
    doc.set_form_default_appearance(VariableAppearance {
        font_size: 14.0,
        ..Default::default()
    });
    let mut mixed = FieldGroup::new("mixed".into());
    mixed.push(FormField::checkbox("check".into(), false));
    mixed.push(FormField::listbox("list".into()));
    mixed.push(FormField::combobox("combo".into()));
    let mut typed = FieldGroup::new("typed".into());
    typed.push(FormField::text("inherited".into()));
    typed.push(FormField::text("local".into()).with_appearance(VariableAppearance::default()));
    mixed.push(typed);
    doc.set_field_group_defaults(
        "mixed.typed".into(),
        FieldGroupDefaults::new().with_field_type(GroupFieldType::Text),
    );
    doc.set_field_tree(FieldTree {
        fields: vec![FormField::text("top".into()).into(), mixed.into()],
    });
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    for name in ["top", "list", "combo", "typed"] {
        assert!(object(&text, name).contains("/DA (/ff0 14 Tf)"));
    }
    for name in ["mixed", "check", "inherited"] {
        assert!(!object(&text, name).contains("/DA "));
    }
    assert!(object(&text, "local").contains("/DA (/ff0 0 Tf)"));
    assert!(!text.contains("/ff1 "));
}

#[test]
fn inherited_values_are_checked_before_drawing() {
    for field in [
        FormField::text("value".into()).with_password(true),
        FormField::text("value".into()).with_max_length(Some(1)),
    ] {
        let mut doc = Document::new();
        doc.start_page().finish();
        let mut group = FieldGroup::new("x".into());
        group.push(field);
        doc.set_field_tree(FieldTree {
            fields: vec![group.into()],
        });
        doc.set_field_group_defaults(
            "x".into(),
            FieldGroupDefaults::new().with_text_default_value("long".into()),
        );
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidTextAppearance(_))
        ));
    }
    let mut doc = Document::new();
    doc.start_page().finish();
    doc.set_form_default_appearance(VariableAppearance {
        font_size: f32::NAN,
        ..Default::default()
    });
    doc.set_field_tree(FieldTree {
        fields: vec![FormField::text("v".into()).into()],
    });
    assert!(matches!(
        doc.finish(),
        Err(KrillaError::InvalidTextAppearance(_))
    ));
}

#[test]
fn shared_button_and_signature_types() {
    let mut doc = Document::new_with(crate::settings_1());
    doc.start_page().finish();
    let mut buttons = FieldGroup::new("buttons".into());
    buttons.push(FormField::push_button("go".into()));
    buttons.push(FormField::checkbox("ok".into(), true));
    buttons.push(FormField::radio("response".into(), None));
    let mut signatures = FieldGroup::new("signatures".into());
    signatures.push(FormField::signature("signature".into()));
    doc.set_field_group_defaults(
        "buttons".into(),
        FieldGroupDefaults::new()
            .with_field_type(GroupFieldType::Button)
            .with_required(true),
    );
    doc.set_field_group_defaults(
        "signatures".into(),
        FieldGroupDefaults::new()
            .with_field_type(GroupFieldType::Signature)
            .with_required(true),
    );
    doc.set_field_tree(FieldTree {
        fields: vec![buttons.into(), signatures.into()],
    });
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/FT /Btn").count(), 1);
    assert_eq!(text.matches("/FT /Sig").count(), 1);
    assert!(object(&text, "buttons").contains("/FT /Btn"));
    assert!(object(&text, "signatures").contains("/FT /Sig"));
    assert!(object(&text, "signatures").contains("/Ff 2\n"));
    assert!(!object(&text, "signature").contains("/Ff "));
    assert!(object(&text, "response").contains("/Ff 32770"));
    assert!(object(&text, "go").contains("/Ff 65538"));
    assert!(object(&text, "ok").contains("/V /Yes"));
}

#[test]
fn inherited_choice_values() {
    let mut doc = Document::new_with(crate::settings_1());
    let mut group = FieldGroup::new("root".into());
    let mut nested = FieldGroup::new("multi".into());
    let options = vec![
        ChoiceOption::new("z".into(), Some("Zulu".into())),
        ChoiceOption::new("a".into(), Some("Alpha".into())),
        ChoiceOption::new("m".into(), Some("Mike".into())),
    ];
    let mut combo = FormField::combobox("combo".into())
        .with_options(options.clone())
        .with_sorted(true);
    let mut list = FormField::listbox("list".into())
        .with_options(options.clone())
        .with_sorted(true)
        .with_multiple_options(true);
    let mut page = doc.start_page();
    let widget = combo.new_widget_auto(wh_to_rect(150., 24.), text_style());
    page.add_widget_annotation(&mut combo, widget.into());
    let widget = list.new_widget_auto(Rect::from_xywh(0., 30., 150., 80.).unwrap(), text_style());
    page.add_widget_annotation(&mut list, widget.into());
    page.finish();
    group.push(combo);
    group.push(FormField::combobox("free".into()).with_edit(true));
    nested.push(list);
    nested.push(
        FormField::listbox("local".into())
            .with_options(options)
            .with_value(vec![2]),
    );
    group.push(nested);
    doc.set_field_tree(FieldTree {
        fields: vec![group.into()],
    });
    doc.set_field_group_defaults(
        "root".into(),
        FieldGroupDefaults::new()
            .with_choice_value(vec!["z".into()])
            .with_choice_default_value(vec!["m".into()]),
    );
    doc.set_field_group_defaults(
        "root.multi".into(),
        FieldGroupDefaults::new().with_choice_value(vec!["a".into(), "z".into()]),
    );
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let root = object(&text, "root");
    assert!(root.contains("/FT /Ch") && root.contains("/V (z)") && root.contains("/DV (m)"));
    assert!(object(&text, "multi").contains("/V [(a) (z)]"));
    assert!(object(&text, "list").contains("/I [0 2]"));
    assert!(object(&text, "local").contains("/V (m)"));
    assert_eq!(text.matches(" Tm").count(), 4);
    for name in ["combo", "list", "free"] {
        let leaf = object(&text, name);
        assert!(!leaf.contains("/V ") && !leaf.contains("/DV "));
    }
}

#[test]
fn inherited_button_states() {
    for indexed in [false, true] {
        let mut doc = Document::new_with(crate::settings_1());
        let mut check = FormField::checkbox_inherited("check".into());
        let mut radio = FormField::radio("radio".into(), None);
        let (current, reset) = if indexed {
            let exports = vec!["First".into(), "Second".into()];
            check.set_export_values(Some(exports.clone()));
            radio.set_export_values(Some(exports));
            ("1", "0")
        } else {
            check.set_on_name(Some("Accepted".into()));
            ("Accepted", "Off")
        };
        let mut page = doc.start_page();
        for (i, name) in ["Other", "Accepted"].into_iter().enumerate() {
            let y = 30. * i as f32;
            let widget = check.new_widget_auto(Rect::from_xywh(0., y, 20., 20.).unwrap());
            page.add_widget_annotation(&mut check, widget.into());
            let widget =
                radio.new_widget_auto(Rect::from_xywh(40., y, 20., 20.).unwrap(), name.into());
            page.add_widget_annotation(&mut radio, widget.into());
        }
        page.finish();
        let mut group = FieldGroup::new("buttons".into());
        group.push(check);
        group.push(radio);
        group.push(FormField::checkbox("local".into(), false).with_default_checked(Some(false)));
        doc.set_field_tree(FieldTree {
            fields: vec![group.into()],
        });
        doc.set_field_group_defaults(
            "buttons".into(),
            FieldGroupDefaults::new()
                .with_button_value(current.into())
                .with_button_default_value(reset.into()),
        );
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let buttons = object(&text, "buttons");
        assert!(buttons.contains(&format!("/V /{current}")));
        assert!(buttons.contains(&format!("/DV /{reset}")));
        for name in ["check", "radio"] {
            let leaf = object(&text, name);
            assert!(!leaf.contains("/V ") && !leaf.contains("/DV "));
        }
        assert!(object(&text, "local").contains("/V /Off"));
        assert!(object(&text, "local").contains("/DV /Off"));
        assert_eq!(
            text.matches(&format!("/AS /{current}")).count(),
            if indexed { 2 } else { 3 }
        );
        assert_eq!(
            text.matches("/AS /Off").count(),
            if indexed { 2 } else { 1 }
        );
    }
}

#[test]
fn invalid_group_values() {
    use krilla::form::Node;
    let choice = || FieldGroupDefaults::new().with_choice_value(vec!["a".into()]);
    let button = || FieldGroupDefaults::new().with_button_default_value("Missing".into());
    let duplicate = ChoiceOption::new("a".into(), None);
    for (field, defaults) in [
        (Node::from(FormField::combobox("missing".into())), choice()),
        (
            FormField::listbox("ambiguous".into())
                .with_options(vec![duplicate.clone(), duplicate])
                .into(),
            choice(),
        ),
        (
            FormField::combobox("multiple".into())
                .with_edit(true)
                .into(),
            FieldGroupDefaults::new().with_choice_value(vec!["a".into(), "b".into()]),
        ),
        (FormField::checkbox("unknown".into(), true).into(), button()),
        (FormField::push_button("push".into()).into(), button()),
        (
            FormField::listbox("mixed".into()).into(),
            choice().with_button_default_value("Off".into()),
        ),
    ] {
        let mut doc = Document::new();
        doc.start_page().finish();
        let mut group = FieldGroup::new("root".into());
        group.push(field);
        doc.set_field_tree(FieldTree {
            fields: vec![group.into()],
        });
        doc.set_field_group_defaults("root".into(), defaults);
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidChoice(_) | KrillaError::InvalidFieldDefaults(_))
        ));
    }
}

#[test]
fn group_actions_resolve_per_event() {
    use krilla::action::JavaScriptAction;
    use krilla::form::FieldEvent::*;

    let js = |s: &str| Some(JavaScriptAction::new(s).unwrap());
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let mut doc = Document::new_with(crate::settings_1());
        doc.set_widget_layout(layout);
        let mut root = FieldGroup::new("cost".into());
        let mut amount = FormField::text("amount".into())
            .with_appearance(editing())
            .with_action_format(js("event.value = '$' + event.value;"));
        let mut page = doc.start_page();
        let mut widget = amount.new_widget_styled(wh_to_rect(100., 25.));
        widget.set_action_focus(js("void 0;"));
        page.add_widget_annotation(&mut amount, widget.into());
        page.finish();
        root.push(amount);
        root.push(FormField::combobox("currency".into()));
        root.push(FormField::checkbox("paid".into(), false));
        root.push(FormField::signature("approval".into()));
        let mut nested = FieldGroup::new("details".into());
        nested.push(FormField::listbox("options".into()));
        nested.push(
            FormField::text("custom".into())
                .with_action_validate(None)
                .with_action_format(None),
        );
        nested.push(FormField::text("local".into()).with_action_validate(js("event.rc = true;")));
        root.push(nested);
        doc.set_field_tree(FieldTree {
            fields: vec![root.into()],
        });
        doc.set_field_group_defaults(
            "cost".into(),
            FieldGroupDefaults::new()
                .with_action(Validate, js("event.rc = event.value != '9';"))
                .with_action(Keystroke, js("void 1;"))
                .with_action(Format, js("event.value = String(event.value);")),
        );
        doc.set_field_group_defaults(
            "cost.details".into(),
            FieldGroupDefaults::new()
                .with_action(Validate, js("event.rc = event.value != '8';"))
                .with_action(Keystroke, None),
        );
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        for name in ["cost", "details", "paid", "approval", "custom"] {
            assert!(!object(&text, name).contains("/AA "), "{name}");
        }
        let amount = object(&text, "amount");
        assert_eq!(amount.matches("/AA ").count(), 1);
        assert!(amount.contains("/F <<"));
        assert_eq!(
            amount.contains("/Fo <<"),
            layout == WidgetLayout::MergeSingle
        );
        let reference = |name, key: &str| {
            let body = object(&text, name).split_once("/AA <<").unwrap().1;
            let value = body
                .split_once(key)
                .unwrap()
                .1
                .split_once(" 0 R")
                .unwrap()
                .0;
            value.parse::<u32>().unwrap()
        };
        for key in ["/V ", "/K "] {
            assert_eq!(reference("amount", key), reference("currency", key));
        }
        assert_ne!(reference("options", "/V "), reference("amount", "/V "));
        // A nested group overriding validation still receives the outer formatter.
        assert_eq!(reference("currency", "/F "), reference("options", "/F "));
        assert!(!object(&text, "options").contains("/K "));
        assert!(object(&text, "local").contains("/V <<"));
        assert_eq!(text.matches("event.rc = event.value != '9';").count(), 1);
    }
}

#[test]
fn group_calculations_use_effective_fields() {
    use krilla::action::JavaScriptAction;
    use krilla::configure::ValidationError;
    use krilla::form::FieldEvent::Calculate;

    let build = |settings, order: &[&str], source: &str| {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(crate::metadata_2());
        let mut group = FieldGroup::new("g".into());
        group.push(FormField::text("input".into()).with_action_calculate(None));
        group.push(FormField::text("result".into()).with_location(Some(crate::loc(1))));
        group.push(FormField::combobox("copy".into()).with_location(Some(crate::loc(2))));
        doc.set_field_tree(FieldTree {
            fields: vec![group.into()],
        });
        doc.set_field_group_defaults(
            "g".into(),
            FieldGroupDefaults::new().with_action(
                Calculate,
                Some(JavaScriptAction::copy_field_value(source).unwrap()),
            ),
        );
        doc.set_calculation_order(order.iter().map(|s| s.to_string()).collect());
        doc.finish()
    };
    let order = ["g.copy", "g.result"];
    for invalid in [&[][..], &["g"], &["g.result"], &["g.copy", "g.copy"]] {
        assert!(matches!(
            build(crate::settings_1(), invalid, "g.input"),
            Err(KrillaError::InvalidCalculationOrder(_))
        ));
    }
    assert!(matches!(
        build(crate::settings_1(), &order, "missing"),
        Err(KrillaError::UnknownActionField(_))
    ));
    let pdf = build(crate::settings_1(), &order, "g.input").unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!object(&text, "input").contains("/AA "));
    assert_eq!(text.matches("/S /JavaScript").count(), 1);
    let ids = ["copy", "result"].map(|name| {
        let before = text.split_once(&format!("/T ({name})")).unwrap().0;
        before
            .rsplit_once(" 0 obj")
            .unwrap()
            .0
            .split_whitespace()
            .last()
            .unwrap()
    });
    assert!(text.contains(&format!("/CO [{} 0 R {} 0 R]", ids[0], ids[1])));
    let errors = crate::validation_errors(build(crate::settings_7(), &order, "g.input"));
    for id in [1, 2] {
        assert!(
            errors.contains(&ValidationError::ContainsAdditionalActions(Some(
                crate::loc(id)
            )))
        );
    }
}

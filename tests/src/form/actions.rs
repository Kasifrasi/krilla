use super::*;
use crate::{metadata_2, settings_1, settings_26, settings_27, settings_28, NOTO_SANS};
use krilla::action::JavaScriptAction;
use krilla::error::KrillaError;
use krilla::form::{appearance::TextWidgetStyle, kind::Text};
use krilla::SerializeSettings;

fn js(script: &str) -> JavaScriptAction {
    JavaScriptAction::new(script).unwrap()
}

fn calculated(name: &str, script: &str) -> FormField<Text> {
    FormField::text(name.into())
        .with_read_only(true)
        .with_action_calculate(Some(js(script)))
}

fn example(settings: SerializeSettings, shared: bool) -> Document {
    let mut doc = Document::new_with(settings);
    doc.set_metadata(metadata_2());
    let mut page = doc.start_page();
    let mut fields = FieldTree::new();
    let quantity = FormField::text("quantity".into())
        .with_value(Some("2".into()))
        .with_action_keystroke(Some(js(if shared {
            r"event.rc = event.willCommit || /^\d*$/.test(event.change);"
        } else {
            "event.rc = true;"
        })))
        .with_action_validate(Some(js(r"event.rc = /^\d+$/.test(event.value);")));
    let subtotal = calculated(
        "subtotal",
        if shared {
            "event.value = twice(this.getField('quantity').value);"
        } else {
            "event.value = Number(this.getField('quantity').value) * 2;"
        },
    )
    .with_value(Some("4".into()));
    let mut total = calculated(
        "total",
        if shared {
            "event.value = addFee(this.getField('subtotal').value);"
        } else {
            "event.value = Number(this.getField('subtotal').value) + 1;"
        },
    )
    .with_value(Some("5".into()))
    .with_action_format(Some(js("event.value = '[' + event.value + ']';")));
    total.set_display_value(Some("[5]".into()));
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    // Field order deliberately differs from the calculation order.
    for (i, mut field) in [quantity, total, subtotal].into_iter().enumerate() {
        field.set_appearance(VariableAppearance {
            font: FormFont::Embedded(font.clone()),
            font_size: 12.0,
            ..Default::default()
        });
        let mut widget = field.new_widget_auto(
            Rect::from_xywh(10.0, 10.0 + i as f32 * 40.0, 120.0, 25.0).unwrap(),
            TextWidgetStyle::new(font.clone(), 12.0),
        );
        if i == 0 {
            widget.set_action_focus(Some(js("var focused = true;")));
        }
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    doc.set_calculation_order(vec!["subtotal".into(), "total".into()]);
    if shared {
        // Register in reverse order. Names must be compared as encoded bytes.
        doc.register_document_javascript(
            "02-Gebühr",
            js("function addFee(x) { return Number(x) + 1; }"),
        )
        .unwrap();
        doc.register_document_javascript(
            "01-double",
            js("function twice(x) { return Number(x) * 2; }"),
        )
        .unwrap();
        doc.set_open_action(Some(js("this.calculateNow();")));
    }
    doc
}

#[test]
fn pdfbox_reference() {
    for (name, settings) in [
        ("actions", settings_1()),
        ("actions_A4", settings_26()),
        ("actions_A4F", settings_27()),
        ("actions_A4E", settings_28()),
    ] {
        let pdf = example(settings, false).finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/AA ").count(), 3);
        assert_eq!(text.matches("/S /JavaScript").count(), 6);
        for key in ["K", "V", "F", "Fo"] {
            assert_eq!(text.matches(&format!("/{key} <<")).count(), 1);
        }
        assert_eq!(text.matches("/C <<").count(), 2);
        assert!(text.contains("/V (5)"));
        assert_eq!(text.matches("/CO [").count(), 1);
    }
}

#[test]
fn encoded_script_limit() {
    for (source, inline) in [
        ("x".repeat(32767), true),
        ("x".repeat(32768), false),
        ("ä".repeat(16382), true),
        ("ä".repeat(16383), false),
        ("🦀".repeat(8192), false),
    ] {
        let mut doc = document();
        doc.set_open_action(Some(js(&source)));
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let payload = text.split_once("/JS ").unwrap().1;
        assert_eq!(payload.starts_with(['(', '<']), inline);
        if !inline {
            assert!(payload.lines().next().unwrap().ends_with(" 0 R"));
        }
    }
}

#[test]
fn long_scripts() {
    let source = |name: &str| js(&format!("/*{}*/\r\n// {name}", "ä🦀".repeat(6000)));
    for (name, settings) in [
        ("long_scripts", settings_1()),
        ("long_scripts_A4", settings_26()),
    ] {
        let mut doc = Document::new_with(settings);
        doc.set_metadata(metadata_2());
        doc.register_document_javascript("helpers", source("document"))
            .unwrap();
        doc.set_open_action(Some(source("open")));
        let mut field = FormField::text("notes".into())
            .with_action_validate(Some(source("validate")))
            .with_appearance(VariableAppearance {
                font: FormFont::Embedded(Font::new(NOTO_SANS.clone(), 0).unwrap()),
                font_size: 12.0,
                ..Default::default()
            });
        let mut page = doc.start_page();
        let widget = field
            .new_widget_auto(wh_to_rect(100.0, 24.0), super::text_style())
            .with_action_focus(Some(source("focus")));
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        let refs = text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("/JS ") && line.ends_with(" 0 R"))
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(refs.len(), 4);
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
    }
}

fn document() -> Document {
    let mut doc = Document::new_with(settings_1());
    doc.start_page().finish();
    doc
}

pub(super) fn assert_invalid_order(fields: FieldTree, names: Vec<&str>) {
    let mut doc = document();
    doc.set_field_tree(fields);
    doc.set_calculation_order(names.iter().map(|name| (*name).to_owned()).collect());
    assert!(
        matches!(doc.finish(), Err(KrillaError::InvalidCalculationOrder(_))),
        "expected invalid calculation order for {names:?}"
    );
}

#[test]
fn invalid_orders() {
    for names in [
        vec![],
        vec!["total"],
        vec!["total", "total"],
        vec!["total", "costs"],
        vec!["total", "costs.Sum"],
        vec!["total", "quantity"],
        vec!["total", "unknown"],
    ] {
        let mut fields = FieldTree::new();
        fields.push(calculated("total", "a()"));
        fields.push(FormField::text("quantity".into()));
        let mut group = FieldGroup::new("costs".into());
        group.push(calculated("sum", "b()"));
        fields.push(group);
        assert_invalid_order(fields, names);
    }
    let mut doc = document();
    doc.set_calculation_order(vec!["missing".into()]);
    assert!(matches!(
        doc.finish(),
        Err(KrillaError::InvalidCalculationOrder(_))
    ));
    for name in ["total", "a.b", ""] {
        let mut doc = document();
        let mut fields = FieldTree::new();
        fields.push(FormField::checkbox("total".into(), false));
        fields.push(calculated(name, "a()"));
        doc.set_field_tree(fields);
        doc.set_calculation_order(vec![name.into()]);
        assert!(matches!(
            doc.finish(),
            Err(KrillaError::InvalidCalculationOrder(_))
        ));
    }
}

#[test]
fn nested_calculations_and_widget_events() {
    let mut doc = Document::new_with(settings_1());
    let mut fields = FieldTree::new();
    for name in ["first", "second"] {
        let mut group = FieldGroup::new(name.into());
        let mut field = calculated("sum", name);
        if name == "first" {
            for source in ["focus1()", "focus2()"] {
                let mut page = doc.start_page();
                let widget = field
                    .new_widget(
                        wh_to_rect(50.0, 20.0),
                        square_stream(page.surface().stream_builder(), red_fill(1.0)),
                    )
                    .with_action_mouse_press(Some(
                        ResetFormAction::new(ActionFieldFilter::All).into(),
                    ))
                    .with_action_focus(Some(js(source)));
                page.add_widget_annotation(&mut field, widget.into());
                page.finish();
            }
        }
        group.push(field);
        fields.push(group);
    }
    doc.set_field_tree(fields);
    doc.set_calculation_order(vec!["second.sum".into(), "first.sum".into()]);
    let pdf = doc.finish().unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("nested_actions", &pdf);
    }
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AA ").count(), 4);
    for marker in ["/Fo <<", "/D <<", "/S /ResetForm"] {
        assert_eq!(text.matches(marker).count(), 2);
    }
    for source in ["focus1()", "focus2()"] {
        assert_eq!(text.matches(source).count(), 1);
    }
    let field_ref = |name| {
        let prefix = text.split_once(&format!("/JS ({name})")).unwrap().0;
        prefix
            .rsplit_once(" 0 obj")
            .unwrap()
            .0
            .split_whitespace()
            .last()
            .unwrap()
    };
    let first = field_ref("first");
    let second = field_ref("second");
    assert_ne!(first, second);
    assert!(text.contains(&format!("/CO [{second} 0 R {first} 0 R]")));
    assert_eq!(text.matches(&format!("/Parent {first} 0 R")).count(), 2);
}

#[test]
fn clearing_actions_removes_dictionaries() {
    let mut doc = document();
    let mut field = calculated("result", "a()").with_action_validate(Some(js("b()")));
    field.set_action_validate(None);
    field.set_action_calculate(None);
    let mut page = doc.start_page();
    let mut widget = field
        .new_widget(
            wh_to_rect(50.0, 20.0),
            square_stream(page.surface().stream_builder(), red_fill(1.0)),
        )
        .with_action_focus(Some(js("focus()")));
    widget.set_action_focus(None);
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(!text.contains("/AA ") && !text.contains("/CO "));
}

#[test]
fn mixed_appearances_and_unicode_script() {
    let mut doc = Document::new_with(settings_1());
    let mut field = FormField::text("mixed".into())
        .with_value(Some("old".into()))
        .with_action_format(Some(js(
            "// Größe (🦀)\r\nevent.value = '[' + event.value + ']';",
        )));
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let mut page = doc.start_page();
    for (i, width) in [120.0, 68.0].into_iter().enumerate() {
        let rect = Rect::from_xywh(10.0, 10.0 + 40.0 * i as f32, width, 24.0).unwrap();
        let widget = field.new_widget_auto(rect, TextWidgetStyle::new(font.clone(), 12.0));
        page.add_widget_annotation(&mut field, widget.into());
    }
    let mut surface = page.surface();
    let mut builder = surface.stream_builder();
    let mut manual = builder.surface_with_bbox(wh_to_rect(100.0, 24.0));
    manual.start_variable_text();
    manual.draw_text(
        Point::from_xy(2.0, 16.0),
        font,
        12.0,
        "custom",
        false,
        TextDirection::Auto,
    );
    manual.end_variable_text();
    manual.finish();
    let stream = builder.finish();
    surface.finish();
    let widget = field.new_widget(Rect::from_xywh(10.0, 90.0, 100.0, 24.0).unwrap(), stream);
    page.add_widget_annotation(&mut field, widget.into());
    page.finish();
    field.set_value(Some("5".into()));
    field.set_display_value(Some("[5]".into()));
    let mut fields = FieldTree::new();
    fields.push(field);
    doc.set_field_tree(fields);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/Subtype /Widget").count(), 3);
    assert_eq!(text.matches("/AA ").count(), 1);
    assert!(text.contains("/V (5)"));
    assert!(!text.contains("/CO "));
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("mixed_appearances", &pdf);
    }
}

// ISO 32000-2 §§7.7.2, 7.7.4 and 12.6.4.17. The opening action and
// document scripts are independent of widget and field actions.
#[test]
fn shared_functions_and_open_action() {
    for (name, settings) in [
        ("document_scripts", settings_1()),
        ("document_scripts_A4", settings_26()),
        ("document_scripts_A4F", settings_27()),
        ("document_scripts_A4E", settings_28()),
    ] {
        let pdf = example(settings, true).finish().unwrap();
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(name, &pdf);
        }
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/OpenAction ").count(), 1);
        assert_eq!(text.matches("/JavaScript <<").count(), 1);
        assert_eq!(text.matches("/S /JavaScript").count(), 9);
        assert_eq!(text.matches("/AA ").count(), 3);
        assert!(text.contains("/V (5)"));
    }
}

#[test]
fn document_scripts_without_forms() {
    use krilla::destination::{NamedDestination, XyzDestination};
    let generate = |names: [&str; 3]| {
        let mut doc = document();
        doc.register_named_destination(NamedDestination::new(
            "start".into(),
            XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
        ))
        .unwrap();
        for name in names {
            doc.register_document_javascript(name, js(&format!("// {name}")))
                .unwrap();
        }
        for name in ["", "init", &"ä".repeat(16383), &"a".repeat(32768)] {
            assert!(doc
                .register_document_javascript(name, js("ignored()"))
                .is_none());
        }
        doc.set_open_action(Some(js("ignored()")));
        doc.set_open_action(None);
        doc.finish().unwrap()
    };
    let pdf = generate(["init2", "é", "init"]);
    assert_eq!(pdf, generate(["init", "init2", "é"]));
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/Names <<").count(), 1);
    assert!(text.contains("/Dests <<"));
    assert_eq!(text.matches("/S /JavaScript").count(), 3);
    assert!(
        !text.contains("/OpenAction") && !text.contains("ignored") && !text.contains("/AcroForm")
    );
    assert!(text.find("(init)").unwrap() < text.find("(init2)").unwrap());

    let mut doc = document();
    doc.set_open_action(Some(js("old()")));
    doc.set_open_action(Some(js("this.calculateNow();")));
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/OpenAction ") && !text.contains("/Names "));
    assert_eq!(text.matches("/S /JavaScript").count(), 1);
    assert!(!text.contains("old()"));
}

// Anonymized two-stage calculation. The writer supplies a complete fallback
// before the reader invokes any scripts. All arithmetic uses integer cents.
#[test]
fn funds_request() {
    let mut doc = Document::new_with(settings_1());
    let helpers = r#"
function cents(doc, name) {
    var raw = doc.getField(name).valueAsString;
    if (raw === "") return 0;
    var parts = raw.split(".");
    return Number(parts[0]) * 100 + Number(((parts[1] || "") + "00").slice(0, 2));
}
function money(n) { return (n / 100).toFixed(2); }
function allBlank(doc, names) {
    for (var i = 0; i < names.length; i++) {
        if (doc.getField(names[i]).valueAsString !== "") return false;
    }
    return true;
}"#;
    doc.register_document_javascript("helpers", js(helpers))
        .unwrap();
    doc.set_open_action(Some(js("this.calculateNow();")));
    let mut page = doc.start_page();
    let mut fields = FieldTree::new();
    let font = Font::new(NOTO_SANS.clone(), 0).unwrap();
    let costs = [10010, 2520];
    let deductions = [1000, 500, 30];
    let total = costs.iter().sum::<i32>();
    let request = total - deductions.iter().sum::<i32>();
    let mut initial = Vec::new();
    for (i, (name, amount)) in [
        ("cost1", costs[0]),
        ("cost2", costs[1]),
        ("own", deductions[0]),
        ("third", deductions[1]),
        ("balance", deductions[2]),
        ("request", request),
        ("total", total),
    ]
    .into_iter()
    .enumerate()
    {
        let value = format!("{}.{:02}", amount / 100, amount % 100);
        initial.push(value.clone());
        let mut field = match name {
            "total" => calculated(name, r#"event.value = allBlank(this, ["cost1","cost2"]) ? "" :
                money(cents(this,"cost1") + cents(this,"cost2"));"#),
            "request" => calculated(name, r#"event.value = allBlank(this, ["total","own","third","balance"]) ? "" :
                money(cents(this,"total") - cents(this,"own") - cents(this,"third") - cents(this,"balance"));"#),
            _ => FormField::text(name.into())
                .with_action_keystroke(Some(js("event.rc = event.willCommit || /^[0-9.]*$/.test(event.change);")))
                .with_action_validate(Some(js(
                r#"event.rc = /^(?:[0-9]{1,9}(?:\.[0-9]{1,2})?)?$/.test(event.value);"#))),
        }.with_value(Some(value)).with_appearance(VariableAppearance{
            font:FormFont::Embedded(font.clone()),font_size:12.0,..Default::default()
        });
        let widget = field.new_widget_auto(
            Rect::from_xywh(10.0, 10.0 + 40.0 * i as f32, 160.0, 25.0).unwrap(),
            TextWidgetStyle::new(font.clone(), 12.0),
        );
        page.add_widget_annotation(&mut field, widget.into());
        fields.push(field);
    }
    page.finish();
    doc.set_field_tree(fields);
    doc.set_calculation_order(vec!["total".into(), "request".into()]);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(&initial[5..], ["110.00", "125.30"]);
    for value in initial {
        assert!(text.contains(&format!("/V ({value})")));
    }
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("funds_request", &pdf);
    }
}

// Inspect each owner before a reader can merge dictionaries or refresh /AP.
// ISO 32000-2 §12.6.3, trigger events.
#[test]
fn isolated_javascript_triggers() {
    for key in ["K", "V", "F", "C", "Fo"] {
        let mut doc = Document::new_with(settings_1());
        doc.set_widget_layout(krilla::form::WidgetLayout::Separate);
        let mut page = doc.start_page();
        let mut field = FormField::text("value".into()).with_value(Some("5".into()));
        let mut widget = field.new_widget_auto(wh_to_rect(100.0, 24.0), text_style());
        let action = Some(js("/* trigger */"));
        match key {
            "K" => field.set_action_keystroke(action),
            "V" => field.set_action_validate(action),
            "F" => field.set_action_format(action),
            "C" => field.set_action_calculate(action),
            "Fo" => widget.set_action_focus(action),
            _ => unreachable!(),
        }
        page.add_widget_annotation(&mut field, widget.into());
        page.finish();
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        if key == "C" {
            doc.set_calculation_order(vec!["value".into()]);
        }
        let pdf = doc.finish().unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/AA ").count(), 1);
        assert_eq!(text.matches("/S /JavaScript").count(), 1);
        assert_eq!(text.contains("/CO "), key == "C");
        assert!(text.contains("/V (5)"));
        let owner = text.split("endobj").find(|s| s.contains("/AA ")).unwrap();
        assert_eq!(owner.contains("/Subtype /Widget"), key == "Fo");
        assert_eq!(owner.contains("/FT /Tx"), key != "Fo");
        let expected = format!(
            "/AA <<
    /{key} <<
      /Type /Action
      /S /JavaScript
      /JS (/* trigger */)
    >>
  >>"
        );
        assert!(
            owner.contains(&expected),
            "{key} action missing from {owner}"
        );
        if crate::STORE.is_some() {
            crate::write_snapshot_to_store(&format!("trigger_{key}"), &pdf);
        }
    }
}

#[test]
fn widget_action_sets_are_local_and_replaceable() {
    use krilla::annotation::WidgetActions;
    let mut doc = Document::new_with(settings_1());
    let mut page = doc.start_page();
    let mut field = FormField::text("notes".into());
    let events = WidgetActions {
        mouse_enter: Some(js("enter()").into()),
        mouse_exit: Some(js("exit()").into()),
        mouse_press: Some(js("press()").into()),
        mouse_release: Some(js("release()").into()),
        focus: Some(js("old()").into()),
        blur: Some(js("blur()").into()),
        ..Default::default()
    };
    for i in 0..2 {
        let widget = field
            .new_widget_auto(
                Rect::from_xywh(10., 10. + 40. * i as f32, 140., 25.).unwrap(),
                text_style(),
            )
            .with_actions(events.clone())
            .with_action_focus(Some(js("focus()")));
        let widget = if i == 0 {
            widget
        } else {
            widget.with_actions(WidgetActions::default())
        };
        page.add_widget_annotation(&mut field, widget.into());
    }
    page.finish();
    let mut tree = FieldTree::new();
    tree.push(field);
    doc.set_field_tree(tree);
    let pdf = doc.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/AA <<").count(), 1);
    assert_eq!(text.matches("/S /JavaScript").count(), 6);
    assert!(!text.contains("old()"));
    for (key, source) in [
        ("E", "enter"),
        ("X", "exit"),
        ("D", "press"),
        ("U", "release"),
        ("Fo", "focus"),
        ("Bl", "blur"),
    ] {
        let action = text
            .split_once(&format!("/{key} <<"))
            .unwrap()
            .1
            .split_once(">>")
            .unwrap()
            .0;
        assert!(action.contains(&format!("/JS ({source}())")));
    }
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("widget_events", &pdf);
    }
}

#[test]
fn field_sequences_start_with_scripts_and_validate_followups() {
    use krilla::action::{Action, HideAction};
    use krilla::form::FieldEvent;
    let build = |name: &str| {
        let mut doc = Document::new_with(settings_1());
        let mut fields = FieldTree::new();
        let mut f = FormField::text("value".into()).with_action_sequence(
            FieldEvent::Keystroke,
            js("obsolete"),
            HideAction::new("absent".into(), false),
        );
        f.set_action_keystroke(None);
        f.set_action_sequence(FieldEvent::Validate, js("event.rc = true;"), js("void 0;"));
        let next = Action::from(HideAction::new(name.into(), false)).then(js("void 1;"));
        f.set_action_sequence(FieldEvent::Calculate, js("event.value = 7;"), next);
        let mut page = doc.start_page();
        let style = TextWidgetStyle::new(Font::new(NOTO_SANS.clone(), 0).unwrap(), 10.);
        let widget = f.new_widget_auto(wh_to_rect(50., 20.), style);
        page.add_widget_annotation(&mut f, widget.into());
        page.finish();
        fields.push(f);
        doc.set_field_tree(fields);
        doc.set_calculation_order(vec!["value".into()]);
        doc.finish()
    };
    assert!(matches!(
        build("missing"),
        Err(KrillaError::UnknownActionField(_))
    ));
    let pdf = build("value").unwrap();
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store("field_sequence", &pdf);
    }
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/CO ["));
    assert!(!text.contains("obsolete"));
    let owner = text
        .split("endobj")
        .find(|s| s.contains("/T (value)") && s.contains("/AA "))
        .unwrap();
    let mut rest = owner;
    for key in [
        "/V <<",
        "/S /JavaScript",
        "/JS (event.rc = true;)",
        "/Next <<",
        "/JS (void 0;)",
        "/C <<",
        "/S /JavaScript",
        "/JS (event.value = 7;)",
        "/Next [",
        "/S /Hide",
        "/JS (void 1;)",
    ] {
        rest = rest
            .split_once(key)
            .unwrap_or_else(|| panic!("missing {key} in {owner}"))
            .1;
    }
}

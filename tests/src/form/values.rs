use super::*;
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::kind::Text;

fn finish(mut field: FormField<Text>, automatic: bool) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new_with(crate::settings_1());
    let mut page = doc.start_page();
    if automatic {
        let widget = field.new_widget_auto(wh_to_rect(100., 24.), text_style());
        page.add_widget_annotation(&mut field, widget.into());
    }
    page.finish();
    let mut group = FieldGroup::new("group".into());
    group.push(field);
    let mut fields = FieldTree::new();
    fields.push(group);
    doc.set_field_tree(fields);
    doc.finish()
}

#[test]
fn password_cannot_be_prefilled_or_masked_by_an_override() {
    for automatic in [false, true] {
        let password = || FormField::text("answer".into()).with_password(true);
        for mut field in [
            password().with_value(Some("example".into())),
            password().with_default_value(Some("example".into())),
        ] {
            field.set_display_value(Some(String::new()));
            let error = finish(field, automatic).unwrap_err();
            assert!(matches!(error, KrillaError::InvalidTextAppearance(_)));
            assert!(!error.to_string().contains("example"));
        }
        let mut field = password();
        field.set_display_value(Some("example".into()));
        assert!(matches!(
            finish(field, automatic),
            Err(KrillaError::InvalidTextAppearance(_))
        ));
        finish(password().with_value(Some(String::new())), automatic).unwrap();
    }
}

#[test]
fn file_select_is_a_text_flag_incompatible_with_comb_and_rich_text() {
    use krilla::form::rich_text::RichText;

    let file = || FormField::text("attachment".into()).with_file_select(true);
    let pdf = finish(file().with_required(true), false).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/Ff 1048578\n"));
    let comb = || file().with_comb(true).with_max_length(Some(3));
    for field in [comb(), file().with_rich_value(Some(RichText::new()))] {
        assert!(matches!(
            finish(field, false),
            Err(KrillaError::InvalidTextAppearance(_))
        ));
    }
    finish(comb().with_file_select(false), false).unwrap();
}

#[test]
fn max_len_applies_to_values_and_defaults_in_graphemes() {
    for comb in [false, true] {
        for automatic in [false, true] {
            let code = || {
                FormField::text("code".into())
                    .with_comb(comb)
                    .with_max_length(Some(2))
            };
            let exact = "a\u{308}b";
            finish(
                code()
                    .with_value(Some(exact.into()))
                    .with_default_value(Some(exact.into())),
                automatic,
            )
            .unwrap();
            for field in [
                code().with_value(Some(format!("{exact}c"))),
                code().with_default_value(Some(format!("{exact}c"))),
            ] {
                assert!(matches!(
                    finish(field, automatic),
                    Err(KrillaError::InvalidTextAppearance(_))
                ));
            }
        }
    }
}

#[test]
fn ordinary_display_can_exceed_stored_length() {
    let mut field = FormField::text("amount".into())
        .with_max_length(Some(1))
        .with_value(Some("1".into()));
    field.set_display_value(Some("1.00".into()));
    let pdf = finish(field, true).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/V (1)"));
    let empty = || FormField::text("empty".into()).with_max_length(Some(0));
    finish(empty().with_value(Some(String::new())), false).unwrap();
    assert!(matches!(
        finish(empty().with_value(Some("x".into())), false),
        Err(KrillaError::InvalidTextAppearance(_))
    ));
}

#[test]
fn disabling_spell_check_requires_final_edit_flag() {
    let combo = || {
        FormField::combobox("choice".into())
            .with_options(vec![ChoiceOption::new("item".into(), None)])
    };
    for (field, valid) in [
        (combo().with_spellcheck(false), false),
        (
            combo()
                .with_edit(true)
                .with_spellcheck(false)
                .with_edit(false),
            false,
        ),
        (combo().with_spellcheck(false).with_edit(true), true),
        (combo().with_spellcheck(false).with_spellcheck(true), true),
    ] {
        let mut doc = Document::new();
        doc.start_page().finish();
        let mut tree = FieldTree::new();
        tree.push(field);
        doc.set_field_tree(tree);
        let result = doc.finish();
        if valid {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(KrillaError::InvalidChoice(_))));
        }
    }
}

#[test]
fn single_line_values_and_defaults_are_checked_before_drawing() {
    for multiline in [false, true] {
        let field = || FormField::text("answer".into()).with_multiline(multiline);
        let mut formatted = field().with_value(Some("a\rb".into()));
        formatted.set_display_value(Some("ab".into()));
        for (field, automatic) in [
            (field().with_value(Some("a\nb".into())), false),
            (field().with_default_value(Some("a\r\nb".into())), true),
            (formatted, true),
        ] {
            let result = finish(field, automatic);
            if multiline {
                result.unwrap();
            } else {
                assert!(matches!(result, Err(KrillaError::InvalidTextAppearance(_))));
            }
        }
    }
}

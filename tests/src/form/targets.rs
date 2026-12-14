use super::*;
use krilla::action::{
    Action, FdfAnnotations, FdfForm, FdfOptions, SubmissionCharset, SubmissionOptions,
};
use krilla::annotation::{LinkAnnotation, Target};
use krilla::error::{KrillaError, KrillaResult};
use krilla::form::WidgetLayout;

fn example(layout: WidgetLayout, action: Action) -> KrillaResult<Vec<u8>> {
    let mut doc = Document::new_with(crate::settings_1());
    doc.set_widget_layout(layout);
    let mut page = doc.start_page();
    let mut button = FormField::push_button("apply".into());
    let stream = square_stream(page.surface().stream_builder(), blue_fill(1.0));
    let widget = button
        .new_widget(wh_to_rect(10.0, 10.0), stream)
        .with_action_mouse_press(Some(action));
    page.add_widget_annotation(&mut button, widget.into());
    page.finish();

    // Register the targets after the action, with repeated partial names
    // and no widgets. Both groups and leaves are valid action targets.
    let mut fields = FieldTree::new();
    fields.push(button);
    let mut rows = FieldGroup::new("rows".into());
    for name in ["first", "last"] {
        let mut row = FieldGroup::new(name.into());
        row.push(FormField::text("value".into()));
        rows.push(row);
    }
    fields.push(rows);
    doc.set_field_tree(fields);
    doc.finish()
}

fn submit(filter: ActionFieldFilter) -> Action {
    SubmitFormAction::new("https://example.invalid".into())
        .with_fields(filter)
        .into()
}

#[test]
fn accepts_qualified_fields_and_groups_in_both_layouts() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        let include =
            ActionFieldFilter::Include(vec!["rows.first".into(), "rows.last.value".into()]);
        let pdf = example(layout, ResetFormAction::new(include).into()).unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains("/Fields [(rows.first) (rows.last.value)]"));

        let pdf = example(
            layout,
            submit(ActionFieldFilter::Exclude(vec!["rows".into()])),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Fields [(rows)]"));
        assert!(text.contains("/Flags 2049")); // FDF ExclFKey and Include/Exclude.
    }
}

#[test]
fn rejects_unqualified_and_unknown_targets_in_both_layouts() {
    for layout in [WidgetLayout::MergeSingle, WidgetLayout::Separate] {
        for name in [
            "",
            "value",
            "rows.first.Value",
            "rows.last.missing",
            "rows.empty",
        ] {
            let names = vec!["rows.first.value".into(), name.into()];
            for action in [
                submit(ActionFieldFilter::Include(names.clone())),
                ResetFormAction::new(ActionFieldFilter::Exclude(names)).into(),
            ] {
                assert_eq!(
                    example(layout, action).err(),
                    Some(KrillaError::UnknownActionField(name.into()))
                );
            }
        }
    }
}

#[test]
fn keeps_explicit_empty_filters_distinct_from_omission() {
    for (fields, flags) in [
        (ActionFieldFilter::Include(vec![]), 2048),
        (ActionFieldFilter::Exclude(vec![]), 2049),
        (ActionFieldFilter::All, 2048),
    ] {
        let explicit = fields != ActionFieldFilter::All;
        let pdf = example(WidgetLayout::MergeSingle, submit(fields)).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.contains("/Fields []"), explicit);
        assert!(text.contains(&format!("/Flags {flags}")));
    }
}

#[test]
fn form_action_filters_and_masks_are_local() {
    use krilla::page::PageEvent;

    for settings in [crate::settings_1, crate::settings_25] {
        for (filter, fields, exclude) in [
            (ActionFieldFilter::All, None, false),
            (
                ActionFieldFilter::Include(vec![]),
                Some("/Fields []"),
                false,
            ),
            (ActionFieldFilter::Exclude(vec![]), Some("/Fields []"), true),
            (
                ActionFieldFilter::Include(vec!["rows.value".into()]),
                Some("/Fields [(rows.value)]"),
                false,
            ),
            (
                ActionFieldFilter::Include(vec!["rows".into()]),
                Some("/Fields [(rows)]"),
                false,
            ),
            (
                ActionFieldFilter::Exclude(vec!["rows".into()]),
                Some("/Fields [(rows)]"),
                true,
            ),
        ] {
            // Referencing the form clears ExclFKey, leaving only the filter bit.
            let submit = SubmitFormAction::new("https://example.invalid".into())
                .with_format(SubmissionFormat::FdfWith(FdfOptions {
                    form: FdfForm::Reference,
                    ..Default::default()
                }))
                .with_fields(filter.clone());
            for (action, subtype) in [
                (Action::from(submit), "/S /SubmitForm"),
                (Action::from(ResetFormAction::new(filter)), "/S /ResetForm"),
            ] {
                let mut doc = Document::new_with(settings());
                doc.start_page()
                    .set_event_action(PageEvent::Open, Some(action));
                let mut rows = FieldGroup::new("rows".into());
                rows.push(FormField::checkbox("value".into(), false).with_export(false));
                let mut tree = FieldTree::new();
                tree.push(rows);
                doc.set_field_tree(tree);
                let pdf = doc.finish().unwrap();
                let data = String::from_utf8_lossy(&pdf);
                let object =
                    |key: &str| data.split("endobj").find(|obj| obj.contains(key)).unwrap();
                assert!(object("/T (value)").contains("/Ff 4\n"));
                // Inspect the page action separately from the AcroForm Fields array.
                let page = object("/Type /Page\n");
                assert!(page.contains(subtype));
                let entry =
                    |prefix: &str| page.lines().map(str::trim).find(|s| s.starts_with(prefix));
                assert_eq!(entry("/Fields "), fields);
                assert_eq!(entry("/Flags "), exclude.then_some("/Flags 1"));
                assert_eq!(entry("/CharSet "), None);
            }
        }
    }
}

#[test]
fn import_data_records_xfdf_in_pdf20() {
    use krilla::action::ImportDataAction;
    use krilla::page::PageEvent;

    let mut doc = Document::new_with(crate::settings_25());
    let import = ImportDataAction::new("forms/test.xfdf").unwrap();
    doc.start_page()
        .set_event_action(PageEvent::Open, Some(import.into()));
    let pdf = doc.finish().unwrap();
    let data = String::from_utf8_lossy(&pdf);
    let action = data
        .split_once("/S /ImportData")
        .unwrap()
        .1
        .split_once("endobj")
        .unwrap()
        .0;
    assert!(action.contains("/F <<"));
    assert!(action.contains("/F (forms/test.xfdf)"));
    assert!(action.contains("/UF (forms/test.xfdf)"));
}

#[test]
fn rejects_link_action_target_without_a_field_tree() {
    let mut doc = Document::new_with(crate::settings_1());
    let action = submit(ActionFieldFilter::Exclude(vec!["missing".into()]));
    doc.start_page()
        .add_annotation(LinkAnnotation::new(wh_to_rect(10.0, 10.0), Target::Action(action)).into());
    assert_eq!(
        doc.finish().err(),
        Some(KrillaError::UnknownActionField("missing".into()))
    );
}

#[test]
fn submit_flags_distinguish_the_wire_formats() {
    // ISO 32000-1, Table 237. In particular GET also requires ExportFormat.
    let fields = SubmissionOptions {
        include_empty: true,
        canonical_dates: true,
        charset: None,
    };
    for (format, flags) in [
        (SubmissionFormat::UrlEncoded(HttpMethod::Post), 4),
        (SubmissionFormat::UrlEncoded(HttpMethod::Get), 12),
        (SubmissionFormat::Xfdf, 32),
        (SubmissionFormat::Pdf, 256),
        (
            SubmissionFormat::UrlEncodedWith {
                method: HttpMethod::Get,
                submit_coordinates: true,
                options: fields,
            },
            12 + 16 + 2 + 512,
        ),
        (SubmissionFormat::XfdfWith(fields), 32 + 2 + 512),
        (
            SubmissionFormat::FdfWith(FdfOptions {
                annotations: FdfAnnotations::CurrentUser,
                include_append_saves: true,
                form: FdfForm::Embed,
                ..Default::default()
            }),
            64 + 128 + 1024 + 8192,
        ),
        (
            SubmissionFormat::FdfWith(FdfOptions {
                annotations: FdfAnnotations::All,
                form: FdfForm::Reference,
                ..Default::default()
            }),
            128,
        ),
    ] {
        let action = SubmitFormAction::new("https://example.invalid/a%20b/ä c?q=1&x=%2F".into())
            .with_format(format);
        let pdf = example(WidgetLayout::Separate, action.into()).unwrap();
        let data = String::from_utf8_lossy(&pdf);
        let submit = data.split_once("/S /SubmitForm").unwrap().1;
        let submit = submit.split_once("endobj").unwrap().0;
        assert!(submit.contains("/FS /URL\n"));
        assert!(submit.contains("/F (https://example.invalid/a%20b/%C3%A4%20c?q=1&x=%2F)"));
        assert!(submit.contains(&format!("/Flags {flags}\n")), "{format:?}");
    }
}

#[test]
fn submit_urls_and_options_are_checked_at_export() {
    let export = |settings, action: SubmitFormAction| {
        let mut doc = Document::new_with(settings);
        doc.start_page().add_annotation(
            LinkAnnotation::new(wh_to_rect(10.0, 10.0), Target::Action(action.into())).into(),
        );
        doc.finish()
    };
    for url in [
        "",
        "relative",
        "https:///empty",
        "https://[::1",
        "https://[abc]/",
        "https://[::1]other/",
        "https://[v1.]/",
        "https://host:port/",
        "https://user@:443/",
        "https://one@two@host/",
        "https://a\\b/",
        "https://host/#a#b",
        "https://example.invalid/%0g",
        "mailto:a\nb",
    ] {
        let action = SubmitFormAction::new(url.into());
        assert!(matches!(
            export(crate::settings_1(), action),
            Err(KrillaError::InvalidSubmitForm(_))
        ));
    }
    for url in [
        "https://[::1]:8080/a",
        "https://[v1.future]/",
        "https://example.invalid/path#fragment",
    ] {
        let action = SubmitFormAction::new(url.into());
        assert!(matches!(
            export(crate::settings_1(), action.clone()),
            Err(KrillaError::InvalidSubmitForm(_))
        ));
        export(crate::settings_25(), action).unwrap();
    }
    for (settings, tilde) in [(crate::settings_1(), "%7E"), (crate::settings_25(), "~")] {
        let action = SubmitFormAction::new("https://example.invalid/~p%23?q=~".into());
        let pdf = export(settings, action).unwrap();
        assert!(String::from_utf8_lossy(&pdf)
            .contains(&format!("https://example.invalid/{tilde}p%23?q={tilde}")));
    }
    for url in [
        "https://a:b@example.invalid/",
        "mailto:a@example.invalid",
        "file:///tmp/test",
    ] {
        export(crate::settings_1(), SubmitFormAction::new(url.into())).unwrap();
    }
    let pdf = export(
        crate::settings_25(),
        SubmitFormAction::new("https://[::1]/a[b]?x[]=1#[]".into()),
    )
    .unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("https://[::1]/a%5Bb%5D?x%5B%5D=1#%5B%5D"));
    let action = SubmitFormAction::new("https://example.invalid".into());
    let embedded = action
        .clone()
        .with_format(SubmissionFormat::FdfWith(FdfOptions {
            form: FdfForm::Embed,
            ..Default::default()
        }));
    assert!(matches!(
        export(crate::settings_17(), embedded),
        Err(KrillaError::InvalidSubmitForm(_))
    ));
    for (charset, name) in [
        (SubmissionCharset::Utf8, "utf-8"),
        (SubmissionCharset::Utf16, "utf-16"),
        (SubmissionCharset::ShiftJis, "Shift-JIS"),
        (SubmissionCharset::BigFive, "BigFive"),
        (SubmissionCharset::Gbk, "GBK"),
        (SubmissionCharset::Uhc, "UHC"),
    ] {
        let encoded = action
            .clone()
            .with_format(SubmissionFormat::UrlEncodedWith {
                method: HttpMethod::Post,
                submit_coordinates: false,
                options: SubmissionOptions {
                    charset: Some(charset),
                    ..Default::default()
                },
            });
        assert!(matches!(
            export(crate::settings_1(), encoded.clone()),
            Err(KrillaError::InvalidSubmitForm(_))
        ));
        let pdf = export(crate::settings_30(), encoded).unwrap();
        let data = String::from_utf8_lossy(&pdf);
        let submit = data.split_once("/S /SubmitForm").unwrap().1;
        let submit = submit.split_once("endobj").unwrap().0;
        assert!(submit.contains(&format!("/CharSet ({name})")));
    }
}

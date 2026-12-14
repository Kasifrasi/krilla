//! Small, paired examples for the external AcroForm verification suite.
//! Each edition runs independently. Feature-specific edge cases stay with their modules.
use super::*;
use krilla::configure::{ConfigurationBuilder, PdfVersion};
use krilla::form::appearance::{FontSize, TextFieldStyle};
use krilla::form::kind::SignaturePermissions;
use krilla::form::rich_text::{RichText, RichTextStyle};
use krilla::SerializeSettings;

fn example(version: PdfVersion, section: &str) {
    let settings = SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_version(version)
            .finish()
            .unwrap(),
        ..crate::settings_1()
    };
    let mut doc = Document::new_with(settings);
    let mut fields = FieldTree::new();
    let mut page = doc.start_page_with(PageSettings::from_wh(612., 792.).unwrap());
    let rect = Rect::from_xywh(20., 22., 110., 20.).unwrap();
    let style = || {
        TextFieldStyle::new(
            Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
            FontSize::Auto,
        )
        .unwrap()
    };
    let expected = match section {
        "fields" => {
            let mut field = FormField::text("name".into())
                .with_text_style(&style())
                .with_value(Some("Ada".into()));
            let widget = field.new_widget_styled(rect);
            page.add_widget_annotation(&mut field, widget.into());
            let mut group = FieldGroup::new("person".into());
            group.push(field);
            fields.push(group);
            "/T (person)"
        }
        "buttons" => {
            let mut field = FormField::checkbox("agree".into(), true);
            let mut surface = page.surface();
            let off = square_stream(surface.stream_builder(), red_fill(1.));
            let on = square_stream(surface.stream_builder(), green_fill(1.));
            surface.finish();
            let widget = field.new_widget(rect, off, on);
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
            "/V /Yes"
        }
        "text" => {
            let value = RichText::new().with_span("Ada", RichTextStyle::default());
            let mut field = FormField::text("note".into())
                .with_rich_value(Some(value))
                .with_text_style(&style());
            let widget = field.new_widget_styled(rect);
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
            if version == PdfVersion::Pdf20 {
                "xfa:spec=\"3.3\""
            } else {
                "xfa:spec=\"2.4\""
            }
        }
        "choices" => {
            let mut field = FormField::combobox("language".into())
                .with_options(vec![
                    ChoiceOption::new("de".into(), Some("German".into())),
                    ChoiceOption::new("de".into(), Some("Deutsch".into())),
                ])
                .with_value(Some(1))
                .with_text_style(&style());
            let widget = field.new_widget_styled(rect);
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
            "/I [1]"
        }
        "signatures" => {
            let mut field = FormField::signature("approval".into());
            if version == PdfVersion::Pdf20 {
                field = field.with_lock_permissions(Some(SignaturePermissions::FillAndSign));
            }
            let stream = square_stream(page.surface().stream_builder(), blue_fill(1.));
            let widget = field.new_widget(rect, stream);
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
            "/FT /Sig"
        }
        "actions" => {
            let mut field = FormField::push_button("reset".into());
            let stream = square_stream(page.surface().stream_builder(), blue_fill(1.));
            let mut widget = field.new_widget(rect, stream);
            widget
                .set_action_mouse_press(Some(ResetFormAction::new(ActionFieldFilter::All).into()));
            page.add_widget_annotation(&mut field, widget.into());
            fields.push(field);
            "/S /ResetForm"
        }
        _ => unreachable!(),
    };
    page.finish();
    doc.set_field_tree(fields);
    let bytes = doc.finish().unwrap();
    let data = String::from_utf8_lossy(&bytes);
    assert!(data.contains(expected), "{section}: {expected}");
    assert!(data.contains("/AcroForm ") && data.contains("/AP "));
    assert!(!data.contains("/NeedAppearances"));
    if section == "signatures" {
        let lock = data
            .split_once("/Type /SigFieldLock")
            .unwrap()
            .1
            .split_once("endobj")
            .unwrap()
            .0;
        assert_eq!(lock.contains("/P 2\n"), version == PdfVersion::Pdf20);
    }
    if crate::STORE.is_some() {
        crate::write_snapshot_to_store(&format!("{version:?}_{section}"), &bytes);
    }
}

macro_rules! edition {
    ($module:ident, $version:ident, $($section:ident),+) => {
        mod $module {
            use super::*;
            $(
                #[test]
                fn $section() {
                    example(PdfVersion::$version, stringify!($section));
                }
            )+
        }
    };
}

edition!(pdf17, Pdf17, fields, buttons, text, choices, signatures, actions);
edition!(pdf20, Pdf20, fields, buttons, text, choices, signatures, actions);

#[test]
fn variable_field_flags_and_empty_options_in_both_editions() {
    // PDF 1.7 Tables 228, 230–231 and PDF 2.0 Tables 231, 233–234.
    // Inspect each field separately. A mask on a sibling must not satisfy the test.
    for settings in [crate::settings_1(), crate::settings_25()] {
        let mut doc = Document::new_with(settings);
        doc.start_page().finish();
        let style = TextFieldStyle::new(
            Font::new(crate::NOTO_SANS.clone(), 0).unwrap(),
            FontSize::Auto,
        )
        .unwrap();
        let mut fields = FieldTree::new();
        fields.push(
            FormField::text("plain".into())
                .with_text_style(&style)
                .with_spellcheck(false),
        );
        fields.push(
            FormField::listbox("empty".into())
                .with_text_style(&style)
                .with_commit_on_change(true),
        );
        fields.push(
            FormField::combobox("edit".into())
                .with_text_style(&style)
                .with_edit(true)
                .with_spellcheck(false)
                .with_commit_on_change(true)
                .with_options(vec![ChoiceOption::new("de".into(), Some("Deutsch".into()))])
                .with_value(Some(0)),
        );
        doc.set_field_tree(fields);
        let bytes = doc.finish().unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        let field = |name: &str| {
            pdf.split("endobj")
                .find(|obj| obj.contains(&format!("/T ({name})")))
                .unwrap()
        };
        let plain = field("plain");
        let list = field("empty");
        let combo = field("edit");
        let no_spell = 1 << 22;
        let immediate = 1 << 26;
        let editable_combo = (1 << 17) | (1 << 18);
        assert!(plain.contains(&format!("/Ff {no_spell}\n")));
        assert!(list.contains(&format!("/Ff {immediate}\n")));
        assert!(list.contains("/Opt []"));
        assert!(list.contains("/V null") && list.contains("/DV null") && !list.contains("/TI "));
        let flags = editable_combo | no_spell | immediate;
        assert!(combo.contains(&format!("/Ff {flags}\n")));
        assert!(combo.contains("/Opt [[(de) (Deutsch)]]"));
        assert!(combo.contains("/V (de)"));
        assert!(!combo.contains("/I "));
    }
}

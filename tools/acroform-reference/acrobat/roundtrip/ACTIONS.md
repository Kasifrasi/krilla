# Action checks

Run [actions.js](actions.js) once in the Acrobat Pro console on a new, empty two-page US Letter document with automatic calculations enabled. The script creates eight fields. Expect 16 PASS lines. Save a copy as `actions_saved.pdf`, close it and reopen it. The Windows runner also checks seven raw values after reopening.

Run the independent verifier from the repository root with the paths to PDFBox 3.0.8 and the saved file.

    java -cp pdfbox.jar tools/acroform-reference/acrobat/roundtrip/CheckActions.java actions_saved.pdf

The verifier checks 52 properties without executing the actions. These include the raw percentage fraction 0.125, both display strings `12.50%` and `12,50%`, field and widget triggers, the indirect calculation reference, page actions and a catalog save action. The script requests both separator styles explicitly on one installation. This does not test different operating-system locales.

## Manual checks on a separate copy

1. Select the first field (`bounded`). Its text should turn blue. Replace 3 with 101 and press Tab. Verify that the field returns to [3] and the next field remains 7. Check the black text after focus leaves. The automated test only assigns values.
2. Select the first field again, paste a nonnumeric value and commit. Record the observed rejection, field value and calculated result separately from the range test.
3. Click **Toggle detail**. Confirm that the field showing Visible disappears. Click again to restore it. Hide the field, then navigate to page two and back. The page actions should restore it. Hide it again, save a new copy and reopen it. The save action should also restore it.
4. Record the Acrobat build, locale, step and actual result. A serialized action alone cannot demonstrate mouse or keyboard behavior.

## Structural transfer and document checks

Use the existing Krilla tests to check TRANSFER-01 and DOC-01. Run this command from the repository root. The current selectors match 12 tests. Confirm the count so renamed tests are not silently missed.

    cargo test --locked -p tests -- form::targets:: form::lifecycle::page_actions_can_import_fdf_and_chain_a_reset form::fields::named_pages_and_hidden_templates form::fields::template_widgets_share_the_field_tree_without_consuming_page_indices form::lifecycle::reader_requirements_are_explicit_and_versioned form::lifecycle::requirement_extension_versions form::lifecycle::requirement_options_and_handlers

The tests inspect submission targets, flags, encoding, URL validation, import and reset chaining, named pages, templates and versioned requirements. No submission endpoint or import operation is invoked. AD04–06 remain recorded as omitted in [writer.tsv](../../writer.tsv).

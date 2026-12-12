# AcroForm reference tests

Use Java 17+ and the [Apache PDFBox 3.0.8 standalone jar](https://pdfbox.apache.org/download).
From the repository root, with the jar available in the working directory:

```sh
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/AcroFormReference.java generate reference.pdf
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/AcroFormReference.java generate-split reference-split.pdf
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/AcroFormReference.java verify actual.pdf
```

The generators write and reload two equivalent forms. The verifier accepts corresponding
Krilla output. All three commands check action type and decoded script text and resolve the two
indirect /CO references back to their field dictionaries in order. The field tree
lists total before subtotal, while /CO lists subtotal before total. The quantity
field owns /K and /V. Its widget owns /Fo. In the merged fixture they share
one /AA dictionary. In the split fixture /Kids points to a separate widget.

The verifier checks raw values, read-only flags and text extracted from each normal
appearance with PDFBox form fixups disabled. A fixture-only formatter regenerates
the initial total as [5] while preserving the stored value 5. This does not execute
JavaScript or verify clipping, alignment or actual rendering.

## Verify generated Krilla forms

Run the following commands after placing the standalone jar in the repository root.

```sh
STORE=1 cargo test --locked --workspace
for pdf in store/snapshots/actions*.pdf; do
    java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/AcroFormReference.java verify "$pdf" || exit 1
done
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/AcroFormReference.java verify-mixed store/snapshots/mixed_appearances.pdf
```

The mixed fixture checks that the two automatic appearances reflect the final
value and the manual stream retains its own text. It also checks decoded
Unicode and CRLF in the format script. The [profile checks](IMPLEMENTATION_PLAN.md)
use the same generated PDFs.

## Automatic text widget regression

After running `cargo test -p tests form::`, check the two-page Krilla snapshot
directly. The snapshot is a PDF serialized in ASCII-compatible mode.

```sh
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/AcroFormReference.java verify-auto refs/snapshots/forms_auto_text.txt
```

This checks the nested field, page links, both widget bounds, raw 5 and displayed
[5] independently of the action fixture. To check the actual pixels, render
`forms_auto_text.txt` and `forms_auto_text_layout.txt` with annotations enabled.

## Sources

- [ISO 32000-1:2008 (Adobe PDF)](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf)
  §12.5.6.19 (widgets and merged dictionaries), §12.6.3 (trigger events),
  §12.6.4.16 (JavaScript actions), §12.7.2 (AcroForm /CO),
  and §12.7.3 (field dictionaries).
- [ISO 32000-2:2020, Errata Collection 3](https://pdfa.org/resource/iso-32000-2/)
  and [published corrections](https://pdf-issues.pdfa.org/32000-2-2020/).
- [PDFBox 3.0.8 FieldTriggers](https://github.com/apache/pdfbox/blob/3.0.8/examples/src/main/java/org/apache/pdfbox/examples/interactive/form/FieldTriggers.java)
  demonstrates the merged /AA case. The example comments out validation and
  omits /CO. This fixture exercises both.
- [PDFBox 3.0.8 PDFieldTest](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/test/java/org/apache/pdfbox/pdmodel/interactive/form/PDFieldTest.java)
  checks absence and presence of /AA. No direct getCalcOrder/setCalcOrder test
  was found in the tag's Java tests.

## Krilla integration

The pinned pdf-writer revision already exposes all four field triggers,
the JavaScript action subtype and payload, and AcroForm calculation order.
Resolve calculation order to Krilla field references after the existing
field-tree preparation step. Krilla currently writes widget references via field.children() even for
a single widget. Emit field actions in FormField::serialize_field and widget
actions alongside the existing annotation triggers. Test this shape in
tests/src/form.rs, including two widgets belonging to the same field. Keep the optional PDFBox
round trip outside the standard Cargo test run. lopdf is a possible
independent Rust reader if snapshots need supplementary structural assertions.

Reader tests remain separate. Change quantity from 2 to 3 and expect subtotal
6, total 7, and formatted total [7] in viewers that support these events.
Try alphabetic input to check validation. Record the viewer version and
JavaScript settings separately for Acrobat, Edge and PDF.js. Add a sanitized
MyAutomationSuite sample after the minimal fixture works.

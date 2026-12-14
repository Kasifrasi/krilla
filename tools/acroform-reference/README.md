# AcroForm reference tests

The [writer audit](writer-audit/README.md) separates serialization and deliberate
omissions from viewer behavior, signing and other external operations. Use it for
current test evidence by comparison ID and by writer topic.

See the [ECMAScript checks](ECMASCRIPT.md) for mixed calculations, numeric helpers and saved appearances.

## Running the suite

Run these commands from the repository root. The Rust suite runs without
Acrobat. The [edition runner](acrobat/editions/README.md) additionally needs
PDFBox, veraPDF and Python with pypdf.

```sh
cargo test --locked -p tests form::
python tools/acroform-reference/acrobat/editions/suite.py --without-adobe
```

A complete run places the fixture ledger and writer report in a new directory
under `target`. See [Acrobat verification](acrobat/README.md) for the live
comparisons, save-and-reopen checks and supplementary browser tests.

| Question | Evidence |
| --- | --- |
| What does each edition require? | [Version comparison](delta/README.md) |
| What does the writer actually test? | [Writer audit](writer-audit/README.md) |
| Which files and boundary cases are exercised? | [Fixtures](acrobat/editions/cases.tsv) and [boundary cases](acrobat/editions/boundaries.tsv) |
| Which additional API and regression checks run? | [Supplementary cases](acrobat/editions/regressions.tsv) |
| How can I reproduce an individual reader check? | [Viewer checks](VIEWER_CHECKS.md) and [Acrobat cases](acrobat/coverage/README.md) |

## Reading the annotated requirements

Choose the edition before reviewing an individual rule.

- [PDF 1.7](requirements.tsv) follows [ISO 32000-1:2008 §12.7](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf#page=438).
  Its second column points to the corresponding PDF 2.0 topic. It is not
  a claim of equivalent wording. The baseline includes tables 218 to 251.
- [PDF 2.0](requirements-2.0.tsv) independently follows
  [ISO 32000-2:2020 §12.7 with Errata Collection 3](https://pdfa.org/resource/iso-32000-2/).
  The page is the printed number at the start of the subclause or table,
  or a more specific page for selected entries. The index includes tables
  224 to 254. Check the [corrections](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html#127-forms)
  as well as the text. In the annotated edition some corrections are
  insertions and strikeouts. For Table 238 see also issue 410.
- Both maps group closely related conditions. Each includes the 29 leaf
  subclauses of its own edition. Reader-only work, standalone FDF, static
  forms and deprecated XFA form packets are explicit scope decisions.
  The shared icon fit dictionary remains in scope. PDF 2.0 routes rich
  text through 12.7.4.3, Table 228 and [XFA 3.3 chapter 27](https://pdfa.org/norm-refs/XFA-3_3.pdf#page=1187).
  The XFA rows sample the referenced vocabulary relevant to the writer,
  not a separate audit of XFA or of every referenced standard.

Join the comma-separated IDs in either map to [writer.tsv](writer.tsv).
Follow `T231.I` under PDF 1.7 or `T234.I` under PDF 2.0 to TX25 and
`ChoiceOption::ambiguous`. Inspect the assertions of the linked tests.
A locator beginning with T identifies a table and key or flag. Other
labels distinguish prose conditions within a clause. See [REVIEW.md](REVIEW.md)
for reproducible gaps and issues outside the key inventory.

- `reader` covers behavior after creation by a viewer, server, editor
  or signer. `partial` includes caller obligations and deliberate subsets.
  `check` flags unresolved questions. A `gap` is tracked under its own
  writer ID. It may have an implementation entry point and no passing
  regression. A test of neighboring behavior does not close that gap.
- Cross-cutting material such as §12.5 widgets, §12.6 events, external
  references and tagging remains indexed by writer ID. This is a review of
  AcroForm generation, not an inventory of those entire chapters.
  The [profile notes](../../crates/krilla/src/configure/) address constrained
  output separately. See [accessibility](ACCESSIBILITY.md) for user checks.

Keep all maps in sync. The checker validates declaration names, unique
addresses, table inventories, edition cross-references and test links.
Review the inventory digests only after comparing added and removed
provisions. The checker does not need a copy of the ISO publication.
A declaration link is an entry point for review. The counts for two
editions overlap and must not be added to estimate ISO conformance.

## Writer scope and evidence

[writer.tsv](writer.tsv) maps behavior to ISO 32000 clauses, Arlington keys,
implementation files and existing Rust cases. Use the map to review **new
AcroForm output**. It covers the field tree, values and appearances, widgets,
actions and unsigned signature fields. Adjacent authoring options have AD IDs.
Reader behavior, existing PDF updates, cryptographic operations and standalone
data files are outside this review. A submit or import instruction stored in a
PDF is still a writer feature.

One row describes a behavior, sometimes across multiple field types. A single
key such as Ff can participate in many rows. Clause pairs refer to 1.7 and 2.0
respectively. The references are starting points for review, including the
[PDF 2.0 corrections](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html).
A lone clause identifies the cited provision, which may be version-specific.
Use `Object.Key,OtherKey` for two keys of the same object. An asterisk is a
literal Arlington array or dictionary entry. Use `file.rs#name` for a declaration or `file.rs#Owner::method` for a method in a simple inherent impl. A dash means no applicable entry
or no direct source or test link.

| State | Meaning |
| --- | --- |
| yes | The described writer behavior is available. |
| partial | The assessment identifies a narrower supported subset. |
| gap | A meaningful authoring option is unavailable. This need not make exported PDFs invalid. |
| check | Interpretation or implementation needs independent review. |
| omit | Deliberate scope boundary, alternative encoding or inapplicable entry. |

From the repository root, run the offline consistency check with Python 3.
For the optional independent comparison, point `--model` to a local
[Arlington checkout](https://github.com/pdf-association/arlington-pdf-model/tree/cdc485e4238c55bbd6204f6fda31997245d54b71).
The checker reads both TSV editions and compares their key union. The reviewed
tables and selected cross-references are listed in the script. It does not
evaluate Arlington predicates or claim to cover every sentence of ISO 32000.

```sh
python3 tools/acroform-reference/check-writer.py
cargo test --locked --color never -p tests > writer-tests.log &&
  python3 tools/acroform-reference/check-writer.py --log writer-tests.log --model /path/to/arlington-pdf-model
```

A test link denotes evidence for the stated behavior, sometimes only its
supported subset. Only `--log` checks for a passing run. Supply a fresh log
from the same revision. For new rules, reuse an existing assertion when
possible. Add a case only for a distinct output or failure mode. If changing
the inventory, inspect the model difference before updating the fingerprint.
Treat [structural validation](STRUCTURE.md) and profile checks separately.

## PDFBox reference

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
Unicode and CRLF in the format script. The [profile checks](acrobat/editions/README.md)
use the same generated PDFs.

## Field and widget action ownership

The button snapshot is already checked in. For the other inputs, run
`STORE=1 cargo test --locked -p tests form::actions::` or use the workspace
run above. Pass the original filenames so the verifier selects the right fixture.

```sh
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyActionOwners.java \
  refs/snapshots/forms_button_actions.txt \
  store/snapshots/actions*.pdf store/snapshots/trigger_*.pdf \
  store/snapshots/widget_events.pdf store/snapshots/nested_actions.pdf
```

The check walks PDFBox's raw COS dictionaries and follows the original indirect
references. It verifies the exact /AA keys on merged fields and separate widgets,
including a widget whose events were cleared. Two pages in the nested fixture
have distinct focus actions. Both widgets belong to `first.sum`, while
`second.sum` has no widget and must still come first in /CO. No scripts run.

## Manual appearances without default features

The workspace test package enables simple-text. Exercise Krilla separately
to cover manual appearance streams, both widget layouts, calculation order,
and broken links between the field tree and pages.

```sh
cargo test --locked -p krilla --no-default-features --test manual_forms
```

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

### Rich text and alphabetical ordering

Supply a `RichTextStyle` on the first span of each paragraph. With multiline
text in PDF 1.6 or later, use `with_margins(top, right, bottom, left)`,
`with_first_line_indent` and `with_line_height` in points. Newlines start
paragraphs. `push_line_break` keeps the paragraph and its alignment without
repeating the indent. `with_justification(false)` expands spaces on all but
the final line. Use `true` for every line. Fixed values remain in points
during automatic fitting. A negative indent needs enough left margin.

Use `RichText::with_default_style` to override the field defaults for rich
text. The writer resolves the editing appearance and alignment before
writing `/DS`. The structured `/RV` retains local overrides. Automatic
editing sizes stay at zero in `/DA`. For a CMYK editing color, specify
an RGB equivalent if the default rich text color must be explicit.

For PDF 2.0, use `with_letter_spacing` for points or
`with_letter_spacing_em` for a gap relative to the font size. Shaped
clusters stay intact. `with_font_scale` accepts independent horizontal
and vertical percentages. `with_kerning` controls pair kerning. Combine
`with_underline` and `with_line_through` for word or continuous underlines
with a strike. `push_list` accepts plain items. `push_rich_list` supports
styled items, nested lists, hanging indents and compound numbering.
The fallback and drawing include markers. The structured value uses
XHTML list elements. These features use the XFA 3.3 rich text grammar
([chapter 27](https://pdfa.org/norm-refs/XFA-3_3.pdf#page=1204)).
All 34 list-style-type keywords are available, including four aliases.
Supply drawing fonts that cover the markers. Custom tab stops and arbitrary
markup are outside this API.

Enable `Document::set_strict_form_text_fit(true)` to reject overflow in
automatic initial appearances. The check covers each placement, including
fixed runs, scaled glyphs, decorations and hidden multiline rows. It rejects
unverifiable glyph bounds and intersecting ink boxes on different lines.
This conservative check can reject shapes that do not actually intersect.
Joining glyphs and combining marks may overlap within a line. Scrolling
past the list box viewport and later edits remain reader operations.

For choice fields, `with_sorted(true)` keeps Unicode code point order.
Use `with_sort_by` with a locale-aware comparator to sort by display label.
Original indices identify the selection and its reset value. The resolved
order is recorded in `/Opt` for all widgets of the field. No collation
library or locale identifier is embedded in the PDF.

### Sharing field scripts across a group

Use `FieldGroupDefaults::with_action` to supply a script to text fields, combo
boxes and list boxes below a group. For example, the following rule still
applies to a field that supplies its own format script.

```rust
use krilla::action::JavaScriptAction;
use krilla::form::{FieldEvent, FieldGroupDefaults};

let rule = JavaScriptAction::new("event.rc = Number(event.value) >= 0;")?;
doc.set_field_group_defaults(
    "costs".into(),
    FieldGroupDefaults::new().with_action(FieldEvent::Validate, Some(rule)),
);
```

Which handler runs is decided independently for each of the four events.
The field wins, followed by its nearest configured ancestor. An explicit
`None` on a field or nested group blocks the corresponding default. Buttons
and signatures are unaffected. For calculations, pass each resulting field
name once to `set_calculation_order`, even when multiple widgets display it.

Krilla writes the resolved entries into the terminal field's `/AA`. Identical
default scripts share an indirect action dictionary. The parent has no
`/AA` and changing a child triggers no additional group event. This avoids
depending on whether a viewer combines action dictionaries across ancestors.

### Choosing a widget layout

`WidgetLayout::MergeSingle` is the default for all field types, including
manual appearances. A single widget shares the terminal field's dictionary.
The page's /Annots, the field tree and any /CO entry refer to the same object.
Both sets of triggers share one /AA dictionary. In a field group, /Parent
still refers to the group. Repeated widgets always retain separate annotations
and a common field value, even across pages.

Use `Separate` for consumers that expect each terminal field to list its
widget in /Kids. An explicit field setting takes precedence over the
document setting. Krilla resolves the layout at export.

```rust
use krilla::form::{FormField, WidgetLayout};

doc.set_widget_layout(WidgetLayout::Separate);
let mut total = FormField::text("total".into())
    .with_widget_layout(WidgetLayout::MergeSingle);
```

For styled RGB text, write the color inside the text object after Tf.
An empty input still gets a font, size and color without showing any glyphs.
Password fields keep their empty initial drawing. The manual Edge comparison
in the [viewer notes](VIEWER_CHECKS.md#edge) motivates these choices.

Reader tests remain separate. Change quantity from 2 to 3 and expect subtotal
6, total 7, and formatted total [7] in viewers that support these events.
Try alphabetic input to check validation. Record the viewer version and
JavaScript settings separately for Acrobat, Edge and PDF.js. Use the synthetic funds request and the
[reader matrix](VIEWER_CHECKS.md#reader-checklist) to check calculation and persistence.

## Shared functions and opening actions

Use document scripts for shared functions and an opening action for optional
initialization. Set all initial field values and appearances in Rust first.
The reader may disable automatic execution or require explicit interaction.

```rust
use krilla::action::JavaScriptAction;
use krilla::Document;

let mut doc = Document::new();
doc.register_document_javascript(
    "01-double",
    JavaScriptAction::new("function twice(x) { return Number(x) * 2; }")?,
).expect("unique script name");
doc.set_open_action(Some(JavaScriptAction::new("this.calculateNow();")?));
```

See [the Rust fixtures](../../tests/src/form/actions.rs) for the calculation
order, widgets and fallback values. Use numbered script names to keep order
predictable and avoid reader event names such as OpenAction. PDF/A-1 through
PDF/A-3 reject both features. For PDF/A-4, validation of a file does not
establish permission to execute a script automatically. See ISO 19005-4
§6.6.2 and [the PDF Association discussion](https://pdfa.org/wp-content/uploads/2024/06/Understanding-private-data-in-PDFA.pdf).

After the STORE run above, inspect the script names, source text, opening
action, widgets and field reference order with PDFBox 3.0.8.

```sh
for pdf in store/snapshots/document_scripts.pdf store/snapshots/document_scripts_A4*.pdf; do
    java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/AcroFormReference.java verify-document "$pdf" || exit 1
done
```

### Optional PDF.js behavior test

Run this only on freshly generated, trusted fixtures. With Node.js 22.13+
and Chromium available, install the test dependencies outside the checkout.

```sh
deps=$(mktemp -d)
npm install --prefix "$deps" --ignore-scripts --omit=optional pdfjs-dist@5.6.205 playwright@1.62.1
NODE_PATH="$deps/node_modules" CHROMIUM="$(command -v chromium)" node tools/acroform-reference/verify-pdfjs.cjs
```

The test dispatches events to PDF.js QuickJS in headless Chromium. It
feeds the emitted updates into PDF.js annotation storage, saves in memory
and reads the resulting raw values back with PDF.js. Browser requests are
fulfilled locally. This exercises the scripting engine and persistence.
It does not drive the Firefox, Acrobat or Edge viewer UI.

The two-stage funds request uses synthetic amounts, a decimal point and
integer cents. It demonstrates the calculation order and blank handling.
It is not a production currency parser or an end-to-end MyAutomationSuite test.

### Optional Firefox viewer test

Use the Playwright installation above and freshly generated trusted fixtures
from `STORE=1 cargo test --locked --workspace`. Run from the repository root.

```sh
"$deps/node_modules/.bin/playwright" install firefox
NODE_PATH="$deps/node_modules" node tools/acroform-reference/verify-firefox.cjs
```

The test drives the built-in Firefox viewer. It checks multiline text,
checkboxes, radio buttons, combo and list selections, then edits a cost
and waits for the calculated results. It saves through the viewer's internal
PDF.js API and checks the stored and displayed values in a fresh Firefox
process with PDF scripting disabled. Pass `--keep-saved` to retain the edited
copy in a unique directory under `store/` for independent checks. Copy it
elsewhere before running the Rust tests with STORE enabled again. The native
save dialog and print preview still need manual testing.

### Large scripts

After generating the same fixtures, verify the decoded script contents for
document, open, field and widget actions in ordinary PDF and PDF/A-4.

```sh
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyScriptStreams.java store/snapshots/long_scripts*.pdf
```

### Comb and password widgets

Run after generating the workspace fixtures with STORE enabled.

```sh
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyComb.java store/snapshots/auto_comb_password.pdf
```

PDFBox inspects the original field flags, values and normal appearances
without refreshing the form. It then renders at 144 dpi and checks which
cells contain ink for each alignment. The password row must be blank.
The Firefox test above also checks the password input type and initial value.

### Shared field styles and per-widget settings

With the default simple-text feature, use a static TrueType editing font.
The field owns its editing appearance and alignment. Each widget can have
different dimensions, frame, rotation, visibility and events.

```rust
use krilla::annotation::{WidgetBorder, WidgetStyle};
use krilla::color::rgb;
use krilla::form::{FormField, appearance::{FontSize, TextFieldStyle}};
use krilla::form::variable_text::TextAlignment;

let amount = TextFieldStyle::new(font.clone(), FontSize::Auto)?
    .with_alignment(TextAlignment::Right);
let frame = WidgetStyle::new()
    .with_background(rgb::Color::new(237, 251, 245))
    .with_border(WidgetBorder::solid(0.9, rgb::Color::new(121, 170, 161)));
let mut field = FormField::text("amount".into())
    .with_text_style(&amount)
    .with_value(Some("125.31".into()));
let widget = field.new_widget_styled(rect).with_style(frame);
page.add_widget_annotation(&mut field, widget.into());
tree.push(field);
```

Auto retains zero in /DA and calculates a positive drawing size for each
widget. Multiline fitting tries whole sizes from 12 down to 4 points and
clips overflow by default. To check a custom normal appearance, enable
`Document::set_strict_form_values(true)` before constructing it. Draw any
background first on `surface_with_bbox`. Finish with one `start_variable_text`
and `end_variable_text` pair containing one opaque solid `draw_text` call
or no text for an empty value. Krilla compares the recorded source against
the final field text or visible combo label, including custom input.
It rejects stale or unverifiable artwork, overpainting, and display
overrides that differ from the stored value. For rich text, combs, list
boxes and toggles, use automatic appearances in this mode. This cannot
interpret graphics or certify contrast. Both strict checks are opt-in.

For optional Acrobat number, percentage and date format events, supply
an initial display string too. Viewers may disable JavaScript.

After generating the test store, compare two widths of one field, a
multiline field and a fixed-size amount before and after PDFBox refresh.

```sh
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyStyles.java store/snapshots/styled_auto.pdf
```

This fixture allows 0.1 pt for differences in text measurement between
the two engines. It does not impose that tolerance on arbitrary fonts.

## Repeated choice fields after editing

A reader can display the shared field value on reopen even if sibling widgets
still have old appearance streams. Check the original file and a saved copy
independently. For example, with 13 instances of a currency field, change EUR
to MZN in just the first widget, commit, and save. Substitute the fixture's
field name. The two strings following the count are the export value and the
visible label, which may differ.

```sh
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyRepeatedChoice.java currency 13 EUR EUR original.pdf
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyRepeatedChoice.java currency 13 MZN MZN saved.pdf
```

This checks short text labels in unrotated normal appearances, with PDFBox
form repair disabled. It cannot verify clipping, print output or glyph shapes.
Also render the saved copy with a second engine and inspect the first and last
widgets. See the [reader checks](VIEWER_CHECKS.md#reader-checklist).

### Supplying signature policy digests

Pass a policy OID, commitment types, the agreed PDF algorithm name and raw
digest bytes to `SignatureSeed::with_hashed_signature_policy`. The caller
handles canonicalization and hashing. Krilla checks the length of recognized
digests and serializes the bytes unchanged. Agree on the name with the signer
because a subfilter name alone may leave the hash function ambiguous.

# AcroForm actions and calculation order

See the [ECMAScript plan](ECMASCRIPT.md) for the action and reader test matrix.

Design proposal for the [preparation checklist](TODO.md). No Rust API in this document is released. Baseline is Krilla b9351b2 plus the [PDFBox 3.0.8 fixture](AcroFormReference.java). Keep the Java tools on the fork. The upstream patch should build and test with Rust alone.

## Progress on the implementation branch

The branch combines [automatic appearances](../../crates/krilla/src/interactive/form/appearance.rs)
with embedded editing fonts and [form actions](../../tests/src/form/actions.rs).
Automatic drawing requires the default `simple-text` feature. Script serialization
and calculation order also compile without it. Krilla embeds trusted scripts
and leaves execution to the reader. Supply initial values and display strings
even when the form includes a calculation or formatting action.

The initial normal appearance uses its own drawing font. For PDF 2.0 use
`FormFont::Embedded` with a supported static TrueType font in the variable
appearance. The default Helvetica editing font still fails in PDF 2.0.
The combined tests exercise /AP with a subset and /DA with a full font in /DR.

### Field and widget checks

Reject empty, untyped groups and widgets registered against the wrong field.
Fields may still have no widgets. Radio state validation covers manual and
automatic widgets across pages. A selected repeated name needs exactly one
active appearance unless RadiosInUnison is enabled (PDF 1.5 or later).
For groups with widgets and NoToggleToOff, reset uses the initial selection
unless another valid selection is supplied. An explicit Off reset is rejected.

Choice fields keep export values in /V and /DV for interoperability. Write /I
for multiple selections or for options with equal exports and different labels
(see [Table 234 errata](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html)).
Omit a redundant index for a unique single selection. Some editors update
only /V. Keep the interpretation of paired options in PDF 1.7 under review
and prefer distinct export values across options.

Borderless widgets declare zero border width. Invalid editing sizes and
non-solid editing colors fail at export. For static standalone TrueType fonts
that forbid subsetting, drawing and editing share a complete font program
and maintain separate Unicode maps. Unsupported full font formats fail.

For PDF/UA-1 provide /TU or a description in /Alt on the direct structure
element of every visible widget. Test hidden and cropped widgets independently.
The veraPDF suite includes missing descriptions as a negative control.

### Optional appearance checks

Call `doc.set_strict_form_appearances(true)` before finishing the document.
The preflight checks embedded editing font mappings for current and default
values, free combo entries and visible option labels. Opaque export codes
with separate labels need no glyphs. Automatic drawing checks the shaped
glyphs independently, including a formatted display override.

For a text, list or combo field, mark the replaceable text in its manual
normal appearance with `start_variable_text` and `end_variable_text`.
A graphics-only background needs no marker. An empty section can reserve a
place for a value alongside static text. The check tracks direct text drawing
and a completed section, without parsing nested artwork or deciding which
of several runs should be replaceable. These checks are off by default.
They cannot predict viewer font fallback, future input or script results.

### Next verification

1. Compare paired choice options and a free initial combo value in Reader.
   Exercise focus, print, edit, save and reopen with scripting disabled.
2. Check ResetForm with repeated radio values, with and without a default.
3. Reproduce the rejected numeric input in other readers before changing
   action generation. Firefox 153 reopened the input as empty with stale
   calculated results. Keep the failing `--check-rejection` assertion.
4. Test assisted navigation and labels with a screen reader. A positive
   structural validation does not establish the quality of the descriptions.

### Comb and password widgets

See [the independent rendering check](README.md#comb-and-password-widgets).
The [PDF 2.0 errata for §12.7.5.3](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html)
allow nonnegative MaxLen. Ordinary text accepts zero. Comb fields require a positive limit, PDF 1.5
or later, and compatible flags. The field tree is checked before rendering,
including nested fields with custom artwork or no widgets. Automatic comb
layout uses whole-cell alignment like PDFBox, counts extended
grapheme clusters for drawing and clips to each cell. Readers may count input
differently when editing a decomposed character. Cell dividers are caller artwork.

Password fields reject nonempty stored values, defaults and display
overrides. Firefox 153 treated a mask drawn in /AP as initial input when /V
was absent. Leave the initial stream empty. The password flag asks the reader
to mask typing. Custom streams remain the caller's responsibility. The field
check measures current and reset values in extended grapheme clusters for
all text fields with MaxLen, including those without automatic appearances.
An ordinary formatted display can be longer than the stored value.

### Profile verification

Run the following from the repository root. The test harness recreates the
store directory. The [CI check](../../.github/validate_pdfs.py) reads the XML
reports, checks the selected profiles and fails on missing files, unexpected
results or validator failures. CI uploads both XML files as `verapdf-reports`.

```sh
STORE=1 cargo test --locked --workspace
python3 .github/validate_pdfs.py /path/to/verapdf
```

Local verification with veraPDF 1.30.4 covered 63 positive PDFs and two
intentional failures. CI uses the version pinned in the workflow.

- Automatic appearances passed PDF/A-1a, 1b, 2a, 2b, 2u, 3a, 3b and 3u.
  Krilla rejects field and widget additional actions in those profiles.
- Combined automatic appearances and embedded editing fonts passed PDF/A-4,
  4e and 4f. The calculation example passed each of those profiles too.
- PDF/UA-1 checks include automatic text, embedded editing fonts, a button
  and a widget outside the crop box. A relaxed export keeps the UA claim when
  document JavaScript invalidates the combined PDF/A-3b claim. Two malformed structures must fail
  ISO 14289-1 §7.18.4 rules 1 and 2 respectively. Relaxed export drops
  the UA claim, so forcing UA-1 also produces a clause 5 metadata failure.
- PDFBox 3.0.8 verified all four calculation examples and the mixed widget
  example. See the [reproduction commands](README.md). Reader execution,
  keyboard access, editing, saving and printing still need manual review.

## First deliverable

Generate a fillable PDF with a validated quantity, a read-only subtotal and a formatted read-only total. On commit of quantity 3, a supporting reader should calculate 6 and 7, then display [7]. With scripting disabled, the original document must still show the supplied initial values.

Krilla already writes text fields, checkboxes, radio buttons, push buttons, list boxes, combo boxes and signature fields. Preserve their existing appearances, tagging, reset and submit behavior. Automatic drawing covers single-line and multiline text, comb fields, empty password fields, checkboxes, radio buttons, push button captions, combo boxes and list boxes. Document scripts and opening actions are now available on the fork. Editing existing PDFs, XFA, signing, automatic formula evaluation and Typst syntax remain separate proposals.

## Reference behavior

Follow PDFBox's object boundaries. See the [standards and fixture notes](README.md) and ISO 32000-1 §12.7.2, Table 218. A field calculation action requires an AcroForm calculation order. Its entries are indirect references to calculating fields. The strict input checks below are proposed Krilla API policy.

| PDFBox 3.0.8 | Krilla owner | PDF output and pinned writer method |
| --- | --- | --- |
| [PDFormFieldAdditionalActions](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/action/PDFormFieldAdditionalActions.java) | FormField in interactive/form.rs | Field /AA with /K form_calculate_partial, /F form_format, /V form_validate and /C form_calculate |
| [PDAnnotationAdditionalActions](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/action/PDAnnotationAdditionalActions.java) | WidgetAnnotation in interactive/annotation.rs | Widget /AA with /Fo widget_focus alongside /D annot_mouse_press |
| [PDActionJavaScript](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/action/PDActionJavaScript.java) | Shared script writer in interactive/action.rs | /S /JavaScript and /JS via js_string(TextStr) or js_stream(Ref) |
| [PDAcroForm.setCalcOrder](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/PDAcroForm.java) | AcroForm in interactive/form.rs | /CO via calculation_order |

Use [pdf-writer at 1aa52ae](https://github.com/typst/pdf-writer/tree/1aa52ae50f18a8a3d6b8b0048b7be4af07953cf1/src). No dependency bump expected. PDFBox can merge a field and its only widget. Krilla defaults to WidgetLayout::MergeSingle for all field types. Select WidgetLayout::Separate on the document or field to retain separate objects. Compare to generate-split and retain generate as a second check of the verifier.

## Example call site

Illustrative fragment. Page setup, style construction and two output widgets are omitted. Use the existing [text field test](../../tests/src/form.rs) for those. Script strings match the Java verifier.

```rust
let mut quantity = FormField::text("quantity".into()).with_value(Some("2".into()));
quantity.set_action_keystroke(Some(js("event.rc = true;")));
quantity.set_action_validate(Some(js(r"event.rc = /^\d+$/.test(event.value);")));
let mut widget = quantity.new_widget_auto(rect, style);
widget.set_action_focus(Some(js("var focused = true;")));
page.add_widget_annotation(&mut quantity, widget.into());

let mut subtotal = FormField::text("subtotal".into())
    .with_value(Some("4".into())).with_read_only(true);
subtotal.set_action_calculate(Some(js("event.value = Number(this.getField('quantity').value) * 2;")));
let mut total = FormField::text("total".into())
    .with_value(Some("5".into())).with_read_only(true);
total.set_action_calculate(Some(js("event.value = Number(this.getField('subtotal').value) + 1;")));
total.set_display_value(Some("[5]".into()));
total.set_action_format(Some(js("event.value = '[' + event.value + ']';")));
// Add automatic widgets for both outputs here.
page.finish();
let mut tree = FieldTree::new();
tree.push(quantity);
tree.push(total);
tree.push(subtotal);
document.set_field_tree(tree);
document.set_calculation_order(vec!["subtotal".into(), "total".into()]);
```

The fixture helper `js` calls `JavaScriptAction::new(source).unwrap()`. Scripts above 32,767 encoded bytes use compressed UTF-16BE streams. Propagate construction errors for scripts beyond the supported stream length. Use typed optional script setters and matching with_* builders. Keep the existing public Action enum exhaustive for downstream users. Limit focus to scripts initially. Adding a general Action variant would also expose scripts on links and require a compatibility review. Store the order privately on AcroForm via Document so existing FieldTree { fields } literals keep compiling.

## Implementation sequence

Paths below are relative to [crates/krilla/src](../../crates/krilla/src) unless indicated.

### 1. Lock down the baseline and profile rules

- [x] Capture the existing action-free text field and mouse-press snapshots. Confirm the current field /V value and widget /AP, /Parent and page /Annots references.
- [ ] Check the PDF 2.0 clauses and [errata](https://pdf-issues.pdfa.org/32000-2-2020/) before enabling new events in that version. Verify profile restrictions separately for scripts and additional actions. Record clause numbers in tests.
- [x] In configure/validate.rs, preserve the current ContainsAdditionalActions behavior below. Add a script-specific diagnostic if the profile restricts JavaScript beyond that check. Exercise strict and report-only export with otherwise conforming fixtures.

| Profile | Existing diagnostic for /AA | Required review |
| --- | --- | --- |
| Ordinary PDF | No profile rejection | Check version and string limits |
| PDF/A-1a, 1b, 2a, 2b, 2u, 3a, 3b, 3u | Rejected | Strict and relaxed tests cover field and widget locations separately and together |
| PDF/A-4, 4f, 4e | No rejection from this check | Supply initial values and appearances. Conforming interactive readers require explicit user invocation for JavaScript (ISO 19005-4 §6.6.2). |
| PDF/UA-1 | No rejection from this check | Check tagged widgets, alternate names, keyboard access and equivalent information without scripting |

### 2. Generate and verify widget appearance streams

Make initial rendering a deliverable of the first release. A PDF must display and print the correct initial values without executing JavaScript or asking the reader to regenerate appearances. The application supplies calculated values. Krilla draws them.

#### Reference and API

In PDFBox 3.0.8, [PDTextField.setValue](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/PDTextField.java) calls [PDTerminalField.applyChange](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/PDTerminalField.java). The text field constructs appearances through [AppearanceGeneratorHelper.setAppearanceValue](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/AppearanceGeneratorHelper.java) for each widget. PDFBox can use a scripting handler for formatting. PDAcroForm.refreshAppearances provides an explicit rebuild path. For Krilla's write-only API, generate from final field data before page serialization. See ISO 32000-1 §§12.5.5 and 12.7.3.3.

- [x] Keep new_widget(rect, stream) for custom artwork. Add an opt-in new_widget_auto(rect, style) for single-line plain text, including read-only results. A style supplies the drawing font, size, paint and insets. Use field alignment. Document the interaction with the existing VariableAppearance used for editing.
- [x] Add a field-level display override paired with the current value. For example, total.set_value(Some("5".into())) followed by total.set_display_value(Some("[5]".into())) writes /V (5) and draws [5]. Without an override draw /V or empty text. Clear stale overrides when the value changes. Keep /DV independent. Never infer the formatted text from /F.
- [x] Test setting the value after attaching two widgets. Both automatic streams must show the final text in their own geometry. A manual stream remains caller-owned, even on a field with another automatic widget.

#### Serialization and layout

- [x] Run a pre-page pass using widget parent references to resolve the final text fields before serialize_pages writes the annotations. Capture each widget's rectangle and style at registration. Build its stream before annotation serialization and font finalization. Report unresolved widgets or missing fields as errors. Keep calculation-order resolution independent.
- [x] Reuse the Stream and Surface path in forms_text_field, including start_variable_text and end_variable_text for /Tx marked content. Draw in local coordinates with a zero-origin /BBox sized to the widget. Apply the page transform only to /Rect. Clip to the inset area, balance graphics state, use font metrics for the baseline and measure shaped text for left, center and right alignment. Clip overflow at fixed size. Test empty, narrow and invalid rectangles.
- [x] Write /AP /N as a Form XObject with resolvable local font resources. Keep /DA and AcroForm /DR valid for editing. Avoid /NeedAppearances true. An embedded subset used for static drawing cannot guarantee arbitrary future input. Use FormFont::Embedded for a separate, fully embedded editing font.
- [x] Wrap multiline text at Unicode line breaks with shaped cluster fallback. Place graphemes in whole comb cells and leave password widgets empty for viewer input. Reject unsupported automatic modes. Never draw a password in clear text. Preserve existing button, choice and signature appearances.

#### Acceptance tests for appearances

| Case | Assertions |
| --- | --- |
| Empty, populated and formatted text | Resolve each /AP /N, /BBox and resource reference. Compare rendered crops against expected glyphs and alignment, including accented text and a long clipped value. Verify /V separately. |
| Two widgets on separate pages | Use different sizes and positions. Both show the final value. Check clipping, page coordinates and absence of duplicate transformations. |
| Checkbox and radio | Resolve /AS to a key in /AP /N and check consistency with field /V, including Off, selected, and unselected siblings. |
| Push button and custom streams | Preserve normal, rollover and down appearances (/N, /R, /D) and existing actions. Distinguish /AP /D from /AA /D. |
| Choice and signature | Keep existing snapshots. Confirm the selected display label and supplied signature artwork survive the new pass. |
| Screen and print | Render with annotations enabled and scripts disabled. Inspect print preview with printable widgets. Confirm initial [5] and the financial result. Repeat after editing and saving in a supporting reader. |

- [ ] Inspect original objects before any PDFBox refresh or repair. Use raw COS dictionaries for structural checks and an independent renderer for visual comparisons. Avoid byte comparisons across font subsets. A nonempty stream alone does not establish correct rendering.
- [x] The Java fixture uses a controlled formatter and refreshes the total after attaching /F. Its verifier checks stored 5 and displayed [5]. Reader-driven updates after edits are a separate interoperability test.

### 3. Write scripts and separate the event owners

- [x] Implement one JavaScriptAction serializer. Preserve decoded text including Unicode, parentheses, backslashes and line endings. Test encoded length limits. Verify oversized scripts through PDFBox for all four action owners.
- [x] In FormField::serialize_field write a single additional_actions dictionary only if a trigger exists. Keep field /V separate from /AA/V. Keep the original field and widget locations in validation diagnostics even when both sets of actions share a dictionary.
- [x] In WidgetAnnotation serialization open one dictionary for both existing mouse press and new focus. Preserve Action::serialize error propagation. Clearing the last action must remove /AA. Test two widgets with different focus scripts on the same field.
- [x] Land /K, /V, /F and /Fo together with tests. Expose /C only with step 4. Document that Krilla embeds supplied code and never evaluates it. Keep user-entered values separate from script source.

### 4. Resolve calculation order before writing the form

- [x] In page.rs, Page::add_widget_annotation already allocates or reuses FormField.identifier. Widgetless fields currently allocate a fallback in serialize_field. The existing preparation visitor only handles variable appearance resources.
- [x] When calculations or an explicit order exist, extend preparation to track group names and calculating leaves. Reuse each calculating leaf's identifier or allocate it once with sc.new_ref() and store it back. Preserve the existing allocation path for unaffected documents.
- [x] Resolve case-sensitive, fully qualified names such as costs.total. Track ambiguous paths including collisions with non-calculating leaves. Reject empty or dotted partial names on referenced paths, unknown names, groups, ambiguous matches, non-calculating targets and repeated entries. Require each calculating leaf exactly once. Allow equal leaf names under distinct groups.
- [x] No calculations and absent or empty order means omit /CO. Reject a nonempty order without calculations. With /C require an explicit complete order, even for one field. Never infer dependencies by parsing scripts. Preserve caller order and leave /Fields and /Kids unchanged.
- [x] Return a structured form error through error.rs, AcroForm preparation, SerializeContext::serialize_forms and the existing finish path in serialize.rs. Handle an order without a tree before the current field_tree.is_some() guard. Reject invalid input even without a conformance validator.
- [x] Write the resolved references through form.calculation_order in AcroForm::serialize. Verify identity against field objects, including a widgetless calculating field and a field appearing on two pages. Never put widget or group references in /CO.

### 5. Prove interoperability

- [x] Extend [tests/src/form.rs](../../tests/src/form.rs) with the cases above, one snapshot per trigger and the combined fixture. Run the focused form tests, then the workspace suite. Review existing snapshots for unrelated changes.
- [x] Generate actual.pdf with the Krilla example. Run the three [Java commands](README.md) using PDFBox 3.0.8. The verifier checks decoded scripts and ordered reference identity. Add separate checks for initial /V, /AP, read-only flags, widget ownership and absence of duplicate keys in raw output. PDFBox reload alone cannot prove execution.
- [x] Test the anonymized financial example below. Keep application-specific data and scripts outside the upstream patch.
- [ ] Record reader observations before claiming support. Separate unsupported events, disabled scripting and serialization defects. Include the tested PDF, versions and limitations in the PR notes.

## Acceptance examples

| Case | Expected result |
| --- | --- |
| Initial file, scripting disabled | Stored quantity 2, subtotal 4 and total 5. Supply appearance text 2, 4 and [5] explicitly. No viewer calculation required. |
| Commit 3 with event support | Subtotal 6, raw total 7, displayed [7]. Save and reopen to verify persistence. |
| Commit letters after 3 | Validation rejects the change. Prior committed values remain. |
| Synthetic funds request | Two costs 100.10 and 25.20 sum to 125.30. Subtract own funds 10.00, third-party funds 5.00 and balance 0.30. Expected stored and displayed request is 110.00. |
| Change second cost to 25.21 | Recalculate the total first to 125.31, then the request to 110.01. All inputs blank should yield blank outputs. |

The application computes in integer cents and supplies initial values and formatted strings for automatic rendering. Preserve that fallback. The synthetic fixture calls this.calculateNow() on open. This milestone alone does not establish parity with the full PDFBox workflow.

| Reader and version | Scripting setting | Initial display | Commit 3 / invalid input | Saved raw value / reopened display | Financial case |
| --- | --- | --- | --- | --- | --- |
| Acrobat Reader | Pending | — | — | — | — |
| Edge built-in viewer, version unrecorded | Calculation observed | — | — | Pending | Manual comparison of synthetic request variants, see below |
| PDF.js 5.6.205 in Chromium 158, scripted events | Enabled | Raw 5, stored appearance [5] | 6 and 7, formatted [7]. Typing letters leaves 3 intact. | Raw 7 reloaded. Reopened display pending. | 110.00 to 110.01 persisted. Blank inputs cleared both results. |
| Firefox 153 PDF.js | Enabled | [5] | 6 and [7] | Financial fixture saved via PDF.js and reopened in Firefox | 25.20 to 25.21 updated 125.31 and 110.01. Both persisted. |

### Automatic text size

In a 306 × 23 pt single-line field with Noto Sans and 2 pt insets,
Krilla and PDFBox 3.0.8 both drew a short place and date at 18.87 pt.
After a date edit, PDFium 153 saved 14 pt and Firefox 153 saved 15.55 pt.
With a longer place and date, Krilla and PDFBox drew 13.34 and 13.33 pt
respectively. These measurements refer to the normal appearance stream,
not the live editor. Keep the editing size at zero for automatic fitting.
Use a fixed size for predictable sizing and check for overflow separately.

### Edge

In a manual Edge comparison, merging single widgets restored calculation
(09A). Moving the RGB operator into the text object corrected the color
during typing (09B). Selecting the editing font at 10 pt in the empty
amount appearance corrected oversized input and caret height (09C).
These were diagnostic variants. Recheck a fresh Krilla export in Edge,
including save and reopen. A static render cannot exercise the live editor.

Run each available setting separately and record unavailable controls. Inspect saved values independently of the visible text. Do not mark the reader matrix complete from structural tests.


The [optional script test](README.md) simulates an invalid change before commit.
With validation only at commit, PDF.js 5.6.205 emitted an empty field value
for rejected letters. The shared-function example now also checks the proposed
change in /K. Applications should still validate submitted values independently.

### Reader checklist

Use synthetic data. Keep the original and the saved copy separate. Record
reader version, operating system, PDF identifier, scripting setting and results
for each row. Repeat in Edge and Acrobat Reader, with scripting disabled where
available. Avoid enabling scripts globally for this test.

| Step | Check |
| --- | --- |
| Open a populated request | Total 125.31 and request 110.01 appear before editing. |
| Tab through inputs | Check focus order, visible focus, amount size and color, and read-only outputs. |
| Change the second cost from 25.21 to 25,22 and commit | With calculation enabled expect 125.32 and 110.02. With scripts disabled check for stale totals. |
| Change the first currency to MZN | Check all 13 linked widgets. The independent bank currency stays USD. |
| Enter a two-line address with accents | Inspect line breaks, clipping and keyboard navigation. |
| Save, close and reopen with scripting off | Compare stored values, each normal appearance and the displayed values. |
| Open in another reader and inspect print preview | Compare totals, currency labels and printable fields with the saved copy. |

#### Local regression results

The five-language fixture run covered blank and populated forms in German,
English, French, Portuguese and Spanish, plus a direct German Krilla export
and a script-free control. An adapter exercised the application generator and
PDFBox sidecar outside the desktop shell. The JavaScript and TypeScript
calculations agreed on 12 cases in each language.

Firefox 153 saved all 12 forms and reopened them with scripting disabled.
The 11 scripted documents edited with scripting enabled had matching currency
values and all 13 normal appearances. In the control, only the first currency
appearance changed. Reopening in Firefox displayed MZN everywhere, but PDFium
153 rendered MZN followed by EUR. Disabling scripting while editing the direct
export reproduced the discrepancy. The original export had 13 matching EUR
appearances. Check saved copies with [VerifyRepeatedChoice](README.md#repeated-choice-fields-after-editing).
This is a reader interoperability limitation. Recompute amounts from the raw
inputs before processing a returned form.

### Krilla-only regression pass (2026-12-13)

The field tree now rejects empty, dotted and duplicate sibling names at
document finish. A group shares its namespace with terminal fields.
An explicit calculation order keeps the previous InvalidCalculationOrder
diagnostic. Other invalid names produce InvalidFieldName with the field
path. This additional public KrillaError variant can affect exhaustive
matches. Register manual widgets through Page::add_widget_annotation and
include their fields in the same document. Missing links now report
InvalidWidget. A field without a widget remains valid.

With Rust 1.100.1 on Linux the workspace passed 407 tests including doctests.
The optimized form suite passed 65 tests. The standalone manual_forms suite
passed four cases with default features disabled. Both reduced and all-feature
cargo checks passed. The automatic sizing algorithm is unchanged. PDFBox
3.0.8 regenerated the four styled_auto sizes within the fixture's 0.1 pt
tolerance. The largest difference was about 0.094 pt on the narrower code
widget. The action verifier passed 12 generated PDFs and the button snapshot.
veraPDF 1.31.40 confirmed 65 positive files and identified both negative controls.

The direct funds_request test has two calculations. Firefox 153 saved a change
from 25.20 to 25.21 and showed 125.31 and 110.01 in a fresh process with
scripting disabled. PDFBox independently read all three updated values and
the corresponding normal appearance text from the saved copy. PDF.js
5.6.205 passed both sandbox fixtures in Chromium 158. Chromium 143 lacked
Map.getOrInsertComputed, so that version could not run the sandbox check.

Next, build a standalone fixture with 12 line calculations and a final sum,
plus one editable currency field with 13 widgets across two pages. Exercise
edits at both ends and a custom value outside the list. Compare each saved
appearance with the field value. Check Acrobat Reader and Edge separately
and keep manual printing and accessibility checks open.

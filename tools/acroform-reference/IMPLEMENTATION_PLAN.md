# AcroForm actions and calculation order

Design proposal for the [preparation checklist](TODO.md). No Rust API in this document is released. Baseline is Krilla b9351b2 plus the [PDFBox 3.0.8 fixture](AcroFormReference.java). Keep the Java tools on the fork. The upstream patch should build and test with Rust alone.

## Progress on the implementation branch

The first Rust increment implements opt-in normal appearances for single-line
text under the default `simple-text` feature. See [TextWidgetStyle](../../crates/krilla/src/interactive/form/appearance.rs)
and [the form tests](../../tests/src/form.rs). The example below also uses
proposed actions and calculation order APIs that are still pending.

The implementation indexes final text fields by their existing PDF reference
when the first automatic widget is encountered. Each widget resolves its parent
before page serialization. This avoids copying text for every widget and supports
nested groups. The drawing font belongs to the initial stream. Configure the
variable appearance separately for reader edits.

Verified with `cargo test --locked --workspace`, `cargo check --locked -p krilla --no-default-features`,
PDFBox 3.0.8 [verify-auto](README.md) and a manual Poppler rendering of the two
layouts. The remaining work includes mixed manual and automatic streams on one
field, script-specific profile review, reader editing and printing, and steps 3–5.

### Profile verification

[Form validation tests](../../tests/src/validate/forms.rs) cover PDF/A-1 through
PDF/A-4 and PDF/UA-1. Compare the [veraPDF rules](https://github.com/veraPDF/veraPDF-validation-profiles/tree/fc5a92f2f8019232cc8890598a0f3a635588283f)
with the relevant ISO clauses. Reproduce the checks from the repository root
with veraPDF CLI 1.30.4. The test harness recreates the generated store directory.

```sh
STORE=1 cargo test --locked -p tests validate::forms
verapdf --format text store/snapshots/automatic*.pdf
verapdf --format xml -f ua1 store/snapshots/wrong_parent.pdf store/snapshots/shared_parent.pdf
```

- All eleven positive examples passed machine validation. Eight text examples
  cover PDF/A-1a, 1b, 2a, 2b, 2u, 3a, 3b and 3u. PDF/UA-1 covers a text
  field, a button with ResetForm and a widget outside the crop box.
- The last command intentionally fails. Check ISO 14289-1 §7.18.4 rules 1
  and 2 respectively. Relaxed export drops the UA claim, so forcing the UA
  profile also produces the expected metadata failure under clause 5.
- PDF/A-4, 4e and 4f require PDF 2.0. Krilla rejects the default Helvetica
  editing font in both strict and relaxed export. The embedded drawing font
  in /AP does not resolve /DA and /DR for future edits. These tests assert
  the export error. No PDF/A-4 text output was validated.
- Strict and relaxed tests distinguish widget /AA from ResetForm across all
  eleven archival profiles. Verify JavaScript separately when implemented.
  Do not assume a permitted dictionary implies a reader will execute a script.
- Human review still covers label quality, reading order, editability and
  keyboard interaction. The checks do not certify arbitrary user documents.

## First deliverable

Generate a fillable PDF with a validated quantity, a read-only subtotal and a formatted read-only total. On commit of quantity 3, a supporting reader should calculate 6 and 7, then display [7]. With scripting disabled, the original document must still show the supplied initial values.

Krilla already writes text fields, checkboxes, radio buttons, push buttons, list boxes, combo boxes and signature fields. Preserve their existing appearances, tagging, reset and submit behavior. Start with automatic single-line text appearances, text field events and widget focus. Leave document open actions, script libraries, editing existing PDFs, XFA, signing, automatic formula evaluation and Typst syntax to separate proposals.

## Reference behavior

Follow PDFBox's object boundaries. See the [standards and fixture notes](README.md) and ISO 32000-1 §12.7.2, Table 218. A field calculation action requires an AcroForm calculation order. Its entries are indirect references to calculating fields. The strict input checks below are proposed Krilla API policy.

| PDFBox 3.0.8 | Krilla owner | PDF output and pinned writer method |
| --- | --- | --- |
| [PDFormFieldAdditionalActions](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/action/PDFormFieldAdditionalActions.java) | FormField in interactive/form.rs | Field /AA with /K form_calculate_partial, /F form_format, /V form_validate and /C form_calculate |
| [PDAnnotationAdditionalActions](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/action/PDAnnotationAdditionalActions.java) | WidgetAnnotation in interactive/annotation.rs | Widget /AA with /Fo widget_focus alongside /D annot_mouse_press |
| [PDActionJavaScript](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/action/PDActionJavaScript.java) | Shared script writer in interactive/action.rs | /S /JavaScript and /JS via js_string(TextStr) |
| [PDAcroForm.setCalcOrder](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/PDAcroForm.java) | AcroForm in interactive/form.rs | /CO via calculation_order |

Use [pdf-writer at 1aa52ae](https://github.com/typst/pdf-writer/tree/1aa52ae50f18a8a3d6b8b0048b7be4af07953cf1/src). No dependency bump expected. PDFBox can merge a field and its only widget. Krilla already uses separate objects even for one widget. Compare to generate-split and retain generate as a second check of the verifier.

## Proposed call site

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

Here js is a fixture helper wrapping trusted source in JavaScriptAction. Use typed optional script setters and matching with_* builders. Keep the existing public Action enum exhaustive for downstream users. Limit focus to scripts initially. Adding a general Action variant would also expose scripts on links and require a compatibility review. Store the order privately on AcroForm via Document so existing FieldTree { fields } literals keep compiling.

## Implementation sequence

Paths below are relative to [crates/krilla/src](../../crates/krilla/src) unless indicated.

### 1. Lock down the baseline and profile rules

- [x] Capture the existing action-free text field and mouse-press snapshots. Confirm the current field /V value and widget /AP, /Parent and page /Annots references.
- [ ] Check the PDF 2.0 clauses and [errata](https://pdf-issues.pdfa.org/32000-2-2020/) before enabling new events in that version. Verify profile restrictions separately for scripts and additional actions. Record clause numbers in tests.
- [ ] In configure/validate.rs, preserve the current ContainsAdditionalActions behavior below. Add a script-specific diagnostic if the profile restricts JavaScript beyond that check. Exercise strict and report-only export with otherwise conforming fixtures.

| Profile | Existing diagnostic for /AA | Required review |
| --- | --- | --- |
| Ordinary PDF | No profile rejection | Check version and string limits |
| PDF/A-1a, 1b, 2a, 2b, 2u, 3a, 3b, 3u | Rejected | Assert field-only and widget-only failures at the correct location |
| PDF/A-4, 4f, 4e | No rejection from this check | Verify automatic versus user-triggered execution before claiming conformance |
| PDF/UA-1 | No rejection from this check | Check tagged widgets, alternate names, keyboard access and equivalent information without scripting |

### 2. Generate and verify widget appearance streams

Make initial rendering a deliverable of the first release. A PDF must display and print the correct initial values without executing JavaScript or asking the reader to regenerate appearances. The application supplies calculated values. Krilla draws them.

#### Reference and API

In PDFBox 3.0.8, [PDTextField.setValue](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/PDTextField.java) calls [PDTerminalField.applyChange](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/PDTerminalField.java). The text field constructs appearances through [AppearanceGeneratorHelper.setAppearanceValue](https://github.com/apache/pdfbox/blob/3.0.8/pdfbox/src/main/java/org/apache/pdfbox/pdmodel/interactive/form/AppearanceGeneratorHelper.java) for each widget. PDFBox can use a scripting handler for formatting. PDAcroForm.refreshAppearances provides an explicit rebuild path. For Krilla's write-only API, generate from final field data before page serialization. See ISO 32000-1 §§12.5.5 and 12.7.3.3.

- [x] Keep new_widget(rect, stream) for custom artwork. Add an opt-in new_widget_auto(rect, style) for single-line plain text, including read-only results. A style supplies the drawing font, size, paint and insets. Use field alignment. Document the interaction with the existing VariableAppearance used for editing.
- [x] Add a field-level display override paired with the current value. For example, total.set_value(Some("5".into())) followed by total.set_display_value(Some("[5]".into())) writes /V (5) and draws [5]. Without an override draw /V or empty text. Clear stale overrides when the value changes. Keep /DV independent. Never infer the formatted text from /F.
- [ ] Test setting the value after attaching two widgets. Both automatic streams must show the final text in their own geometry. A manual stream remains caller-owned, even on a field with another automatic widget.

#### Serialization and layout

- [x] Run a pre-page pass using widget parent references to resolve the final text fields before serialize_pages writes the annotations. Capture each widget's rectangle and style at registration. Build its stream before annotation serialization and font finalization. Report unresolved widgets or missing fields as errors. Keep calculation-order resolution independent.
- [x] Reuse the Stream and Surface path in forms_text_field, including start_variable_text and end_variable_text for /Tx marked content. Draw in local coordinates with a zero-origin /BBox sized to the widget. Apply the page transform only to /Rect. Clip to the inset area, balance graphics state, use font metrics for the baseline and measure shaped text for left, center and right alignment. Clip overflow at fixed size. Test empty, narrow and invalid rectangles.
- [ ] Write /AP /N as a Form XObject with resolvable local font resources. Keep /DA and AcroForm /DR valid for editing. Avoid /NeedAppearances true. An embedded subset used for static drawing cannot guarantee arbitrary future input. The current FormFont exposes only Standard fonts and has PDF 2.0 limitations. Test supported font/version pairs and report unsupported combinations. Track fully embedded editable fonts separately.
- [ ] Keep multiline, comb and password fields on the explicit stream path until dedicated layout and masking tests exist. Reject unsupported automatic modes. Never draw a password in clear text. Preserve existing button, choice and signature appearances.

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

- [ ] Implement one JavaScriptAction serializer. Preserve decoded text including Unicode, parentheses, backslashes and line endings. Test encoded length limits. Defer stream support if large scripts cannot be handled in this patch and return a clear error for unsupported sizes.
- [ ] In FormField::serialize_field write a single additional_actions dictionary only if a trigger exists. Keep field /V separate from /AA/V. Register ContainsAdditionalActions once per affected object with its location.
- [ ] In WidgetAnnotation serialization open one dictionary for both existing mouse press and new focus. Preserve Action::serialize error propagation. Clearing the last action must remove /AA. Test two widgets with different focus scripts on the same field.
- [ ] Land /K, /V, /F and /Fo together with tests. Expose /C only with step 4. Document that Krilla embeds supplied code and never evaluates it. Keep user-entered values separate from script source.

### 4. Resolve calculation order before writing the form

- [ ] In page.rs, Page::add_widget_annotation already allocates or reuses FormField.identifier. Widgetless fields currently allocate a fallback in serialize_field. The existing preparation visitor only handles variable appearance resources.
- [ ] When calculations or an explicit order exist, extend preparation to track group names and calculating leaves. Reuse each calculating leaf's identifier or allocate it once with sc.new_ref() and store it back. Preserve the existing allocation path for unaffected documents.
- [ ] Resolve case-sensitive, fully qualified names such as costs.total. Track ambiguous paths including collisions with non-calculating leaves. Reject empty or dotted partial names on referenced paths, unknown names, groups, ambiguous matches, non-calculating targets and repeated entries. Require each calculating leaf exactly once. Allow equal leaf names under distinct groups.
- [ ] No calculations and absent or empty order means omit /CO. Reject a nonempty order without calculations. With /C require an explicit complete order, even for one field. Never infer dependencies by parsing scripts. Preserve caller order and leave /Fields and /Kids unchanged.
- [ ] Return a structured form error through error.rs, AcroForm preparation, SerializeContext::serialize_forms and the existing finish path in serialize.rs. Handle an order without a tree before the current field_tree.is_some() guard. Reject invalid input even without a conformance validator.
- [ ] Write the resolved references through form.calculation_order in AcroForm::serialize. Verify identity against field objects, including a widgetless calculating field and a field appearing on two pages. Never put widget or group references in /CO.

### 5. Prove interoperability

- [ ] Extend [tests/src/form.rs](../../tests/src/form.rs) with the cases above, one snapshot per trigger and the combined fixture. Run the focused form tests, then the workspace suite. Review existing snapshots for unrelated changes.
- [ ] Generate actual.pdf with the Krilla example. Run the three [Java commands](README.md) using PDFBox 3.0.8. The verifier checks decoded scripts and ordered reference identity. Add separate checks for initial /V, /AP, read-only flags, widget ownership and absence of duplicate keys in raw output. PDFBox reload alone cannot prove execution.
- [ ] Test the anonymized financial example below. Keep application-specific data and scripts outside the upstream patch.
- [ ] Record reader observations before claiming support. Separate unsupported events, disabled scripting and serialization defects. Include the tested PDF, versions and limitations in the PR notes.

## Acceptance examples

| Case | Expected result |
| --- | --- |
| Initial file, scripting disabled | Stored quantity 2, subtotal 4 and total 5. Supply appearance text 2, 4 and [5] explicitly. No viewer calculation required. |
| Commit 3 with event support | Subtotal 6, raw total 7, displayed [7]. Save and reopen to verify persistence. |
| Commit letters after 3 | Validation rejects the change. Prior committed values remain. |
| Synthetic funds request | Two costs 100.10 and 25.20 sum to 125.30. Subtract own funds 10.00, third-party funds 5.00 and balance 0.30. Expected stored and displayed request is 110.00. |
| Change second cost to 25.21 | Recalculate the total first to 125.31, then the request to 110.01. All inputs blank should yield blank outputs. |

The application computes in integer cents and supplies initial values and formatted strings for automatic rendering. Preserve that fallback. Its document-open recalculation is a separate follow-up. This milestone alone does not establish parity with the full PDFBox workflow.

| Reader and version | Scripting setting | Initial display | Commit 3 / invalid input | Saved raw value / reopened display | Financial case |
| --- | --- | --- | --- | --- | --- |
| Acrobat Reader | Pending | — | — | — | — |
| Edge built-in viewer | Pending | — | — | — | — |
| Firefox PDF.js | Pending | — | — | — | — |

Run each available setting separately and record unavailable controls. Inspect saved values independently of the visible text. Do not mark the reader matrix complete from structural tests.

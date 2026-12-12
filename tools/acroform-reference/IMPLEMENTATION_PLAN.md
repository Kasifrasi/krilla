# AcroForm actions and calculation order

Design proposal for the [preparation checklist](TODO.md). No Rust API in this document is released. Baseline is Krilla b9351b2 plus the [PDFBox 3.0.8 fixture](AcroFormReference.java). Keep the Java tools on the fork. The upstream patch should build and test with Rust alone.

## First deliverable

Generate a fillable PDF with a validated quantity, a read-only subtotal and a formatted read-only total. On commit of quantity 3, a supporting reader should calculate 6 and 7, then display [7]. With scripting disabled, the original document must still show the supplied initial values.

Krilla already writes text fields, checkboxes, radio buttons, push buttons, list boxes, combo boxes and signature fields. Preserve their existing appearances, tagging, reset and submit behavior. Start with text field events and widget focus. Leave document open actions, script libraries, editing existing PDFs, XFA, signing, automatic formula evaluation and Typst syntax to separate proposals.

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

Illustrative fragment. Page setup, appearance streams and two output widgets are omitted. Use the existing [text field test](../../tests/src/form.rs) for those. Script strings match the Java verifier.

```rust
let mut quantity = FormField::text("quantity".into()).with_value(Some("2".into()));
quantity.set_action_keystroke(Some(js("event.rc = true;")));
quantity.set_action_validate(Some(js(r"event.rc = /^\d+$/.test(event.value);")));
let mut widget = quantity.new_widget(rect, appearance);
widget.set_action_focus(Some(js("var focused = true;")));
page.add_widget_annotation(&mut quantity, widget.into());

let mut subtotal = FormField::text("subtotal".into())
    .with_value(Some("4".into())).with_read_only(true);
subtotal.set_action_calculate(Some(js("event.value = Number(this.getField('quantity').value) * 2;")));
let mut total = FormField::text("total".into())
    .with_value(Some("5".into())).with_read_only(true);
total.set_action_calculate(Some(js("event.value = Number(this.getField('subtotal').value) + 1;")));
total.set_action_format(Some(js("event.value = '[' + event.value + ']';")));
// Add both output widgets here.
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

- [ ] Capture the existing action-free text field and mouse-press snapshots. Confirm the current field /V value and widget /AP, /Parent and page /Annots references.
- [ ] Check the PDF 2.0 clauses and [errata](https://pdf-issues.pdfa.org/32000-2-2020/) before enabling new events in that version. Verify profile restrictions separately for scripts and additional actions. Record clause numbers in tests.
- [ ] In configure/validate.rs, preserve the current ContainsAdditionalActions behavior below. Add a script-specific diagnostic if the profile restricts JavaScript beyond that check. Exercise strict and report-only export with otherwise conforming fixtures.

| Profile | Existing diagnostic for /AA | Required review |
| --- | --- | --- |
| Ordinary PDF | No profile rejection | Check version and string limits |
| PDF/A-1a, 1b, 2a, 2b, 2u, 3a, 3b, 3u | Rejected | Assert field-only and widget-only failures at the correct location |
| PDF/A-4, 4f, 4e | No rejection from this check | Verify automatic versus user-triggered execution before claiming conformance |
| PDF/UA-1 | No rejection from this check | Check tagged widgets, alternate names, keyboard access and equivalent information without scripting |

### 2. Write scripts and separate the event owners

- [ ] Implement one JavaScriptAction serializer. Preserve decoded text including Unicode, parentheses, backslashes and line endings. Test encoded length limits. Defer stream support if large scripts cannot be handled in this patch and return a clear error for unsupported sizes.
- [ ] In FormField::serialize_field write a single additional_actions dictionary only if a trigger exists. Keep field /V separate from /AA/V. Register ContainsAdditionalActions once per affected object with its location.
- [ ] In WidgetAnnotation serialization open one dictionary for both existing mouse press and new focus. Preserve Action::serialize error propagation. Clearing the last action must remove /AA. Test two widgets with different focus scripts on the same field.
- [ ] Land /K, /V, /F and /Fo together with tests. Expose /C only with step 3. Document that Krilla embeds supplied code and never evaluates it. Keep user-entered values separate from script source.

### 3. Resolve calculation order before writing the form

- [ ] In page.rs, Page::add_widget_annotation already allocates or reuses FormField.identifier. Widgetless fields currently allocate a fallback in serialize_field. The existing preparation visitor only handles variable appearance resources.
- [ ] When calculations or an explicit order exist, extend preparation to track group names and calculating leaves. Reuse each calculating leaf's identifier or allocate it once with sc.new_ref() and store it back. Preserve the existing allocation path for unaffected documents.
- [ ] Resolve case-sensitive, fully qualified names such as costs.total. Track ambiguous paths including collisions with non-calculating leaves. Reject empty or dotted partial names on referenced paths, unknown names, groups, ambiguous matches, non-calculating targets and repeated entries. Require each calculating leaf exactly once. Allow equal leaf names under distinct groups.
- [ ] No calculations and absent or empty order means omit /CO. Reject a nonempty order without calculations. With /C require an explicit complete order, even for one field. Never infer dependencies by parsing scripts. Preserve caller order and leave /Fields and /Kids unchanged.
- [ ] Return a structured form error through error.rs, AcroForm preparation, SerializeContext::serialize_forms and the existing finish path in serialize.rs. Handle an order without a tree before the current field_tree.is_some() guard. Reject invalid input even without a conformance validator.
- [ ] Write the resolved references through form.calculation_order in AcroForm::serialize. Verify identity against field objects, including a widgetless calculating field and a field appearing on two pages. Never put widget or group references in /CO.

### 4. Prove interoperability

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

The application computes in integer cents and supplies initial values and appearances. Preserve that fallback. Its document-open recalculation is a separate follow-up. This milestone alone does not establish parity with the full PDFBox workflow.

| Reader and version | Scripting setting | Initial display | Commit 3 / invalid input | Saved raw value / reopened display | Financial case |
| --- | --- | --- | --- | --- | --- |
| Acrobat Reader | Pending | — | — | — | — |
| Edge built-in viewer | Pending | — | — | — | — |
| Firefox PDF.js | Pending | — | — | — | — |

Run each available setting separately and record unavailable controls. Inspect saved values independently of the visible text. Do not mark the reader matrix complete from structural tests.

# Input changes and choice indices

The synthetic selection fixtures exercise J19, J20, J21 and J23 in both
widget layouts. Attach `JavaScriptAction::keystroke_uppercase_ascii` to a
text field or editable combo box for code entry. It changes only ASCII letters
in new input. The reader applies the change to the selected range. A nonempty
choice export in `event.changeEx` distinguishes a selection from ordinary
text input in readers that supply it. Free combo input need not provide an
export. See the [Acrobat event and field reference](https://opensource.adobe.com/dc-acrobat-sdk-docs/library/jsapiref/JS_API_AcroJS.html).

Use `JavaScriptAction::calculate_choice_labels` as a text field's calculation
and include that field in the calculation order. Supply the source choice
field's full name and a separator. The script reads `currentValueIndices`,
uses `getItemAt` to resolve labels and preserves unmatched values. Indices
refer to the exported option order, including any sorting. Initialize the
display field separately for readers with scripting disabled.

## Checks

Run from the root with Playwright, Firefox and Java 17+ with PDFBox installed.
Use the store from a workspace run or generate just the selection fixtures in
a clean checkout. Generating fixtures recreates the store. Run the viewer
only on the generated files. Use the saved directory printed by the script in
the last two commands.

```sh
STORE=1 cargo test --locked -p tests form::selection
node tools/acroform-reference/verify-selection.cjs --keep-saved
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyChoiceIndices.java initial store/snapshots/selection*.pdf
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyChoiceIndices.java edited krilla-selection-*/selection.saved.pdf
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyChoiceIndices.java edited krilla-selection-*/selection_separate.saved.pdf
```

The Firefox check captures the labels in `change` and exports in `changeEx`
for multi-select, single and cleared selections, verifies the calculated
indices and types a replacement code. It saves and opens the result in a
fresh process without scripting. The PDFBox check independently compares
the raw /V, /Opt and /I entries and the calculated text values.

## Open compatibility cases

- Firefox 153 displayed the edited selection correctly after reopening both
  layouts. The last PDFBox check failed. The separate field had /V [de es]
  but retained the old /I [0 2] instead of [1 2]. The merged copy and both
  originals passed. Check the original and the saved field dictionaries
  separately. ISO 32000-1 Table 231 requires /I for an array value. The
  [PDF 2.0 corrections to Table 234](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html)
  relax this requirement for unambiguous options.
- Run `node tools/acroform-reference/verify-selection.cjs --check-initial`
  to change only the origin before touching the destination list. Firefox
  153 kept France and Spain selected on screen but recalculated the summary
  as France alone and reported only index 0. Keep this assertion separate
  from the edit tests. Compare the same files in Acrobat Reader and PDFium.

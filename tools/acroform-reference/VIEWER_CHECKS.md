# Choice fields and saved appearances

These checks separate the field's stored value, the reader's live selection
and the drawing saved for each widget. All fixtures contain synthetic data.
Tests used PDFium 153.0.7999.0 via pypdfium2 5.13.0, Firefox 153 with its
built-in PDF.js viewer and PDFBox 3.0.8. The PDFium checks call its form
API directly. No JavaScript platform or external handler is supplied.

## Paired options (B29 and B31)

ISO 32000-1:2008 §12.7.4.4, Table 231 and the following paragraphs on
pp. 445–446 describe an export string followed by a display string. The
prose about /V refers to the second string for paired options. In contrast,
the tested interactive implementations select by the export string. For
interoperability, Krilla writes the export string to /V and /DV (TX21). To avoid the ambiguity entirely, use identical
display and export strings if your application permits it.

The [PDF 2.0 corrections to Table 234](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html)
require /I to distinguish different names sharing an export value and give
/V priority over conflicting indices. This correction alone does not settle
the interpretation of /V. In ISO 32000-2:2020 with EC3, 12.7.5.4
identifies the second element as the label without explicitly requiring
that label as the stored value. The export choice is unchanged.
Prefer unique export values. Omit a redundant
index for an unambiguous single selection.

The following results repeated with 1.4, 1.7 and 2.0 headers. Each control
is a non-editable combo derived from the same styled_choices fixture.
Only the header and selected dictionary entries vary. The controls retain
their old appearance and do not establish conformance to each version.

| /V and /I | PDFium selection API | Firefox selection with scripting disabled |
| --- | --- | --- |
| de, no index | Germany | Germany |
| Germany, no index | none | blank |
| de, index 2 pointing to us | Germany | United States |
| de, index 2 pointing to a second de | Deutschland | Deutschland |

Selecting Canada in the first control saved ca and retained the default us.
PDFium wrote /I [0]. Firefox omitted /I and reopened on Canada. PDFBox XFDF
export preserved de, Germany and ca for the corresponding stored values.
The PDFium copy of the control with a 2.0 header started with %PDF-1.0,
including when requesting version 20 explicitly. Do not infer preservation
of a PDF version or profile from a successful field edit.

## A shared currency across two pages

The repeated_choice example has six instances on page one and seven on
page two. Each quantity starts at one, with 12 line calculations followed
by a sum. The total is first in the tree and last in /CO.

PDFium edits used the first or last widget, chose MZN or typed GBP, removed
focus, saved and reopened. PDFBox read both the shared /V and the normal
appearance text for every widget. PDFium also compared the widget crops
at twice the page resolution in print-optimized mode.

| Page handles kept open during the edit | Shared value | Correct drawings |
| --- | --- | --- |
| Both pages, first or last widget | MZN or GBP | 13 of 13 |
| Only page one, first widget | MZN or GBP | 6 of 13 |
| Only page two, last widget | MZN or GBP | 7 of 13 |

In the last two cases every drawing on the unopened page still said EUR.
This is a save-path issue. Regenerate or independently verify every normal
appearance before relying on edited copies for printing. A correct value
in the editor is insufficient evidence.

In a Firefox test of the same 13-widget layout, switching from EUR to MZN
with scripting enabled updated all 13 drawings after changing the first
quantity from 1 to 3 (total 780 to 800). Without scripting, editing just
the first widget saved MZN alongside 12 stale EUR drawings even though
Firefox displayed MZN everywhere after reopening. The print-mode bitmap
comparison confirmed those stale copies.

## Focus and validation

With the input_formats example, PDFium's text replacement and save while
still editing kept both the old value and appearance (09:05). Removing
focus before saving persisted 00:00 in both places. Firefox's direct
saveDocument call during an edit instead wrote 00:00 with the old 09:05
drawing. See the [focused-input diagnostic](ECMASCRIPT.md).

The numeric rejection case also deserves a separate check. Firefox cleared
the rejected input, while the other operand remained 4 and the sum remained
7. Recompute results from independently validated inputs on import.

## Accessibility boundary

Playwright found 13 combo boxes in Firefox's annotation layer for
repeated_choice.pdf but no combo matching the accessible name Shared
currency, even though the PDF field has that /TU. For alt_widgets_UA1.pdf
the two checkboxes had I agree as the parent element's aria-label. Their
individual Playwright snapshots reported checked checkboxes without a
name. These DOM observations do not measure screen reader announcements.
Check actual keyboard navigation and speech output with assistive technology.

## Reproduction

Run in a fresh checkout with Python 3.10+ and Pillow, pypdf 6.21.4 and
pypdfium2 5.13.0. Run Python with assertions enabled. Use new output
directories and only the trusted synthetic examples.

```sh
STORE=1 cargo test --locked -p tests form::styles::choice_styles_preserve_selected_exports
cargo run --locked -p krilla --example repeated_choice
tool=tools/acroform-reference
python3 "$tool/verify-pdfium.py" choices store/snapshots/styled_choices.pdf choices-out
python3 "$tool/verify-pdfium.py" repeated repeated_choice.pdf repeated-out
java -jar pdfbox-app-3.0.8.jar export:xfdf -i=choices-out/1.7-export.pdf -o=selected.xfdf
java -cp pdfbox-app-3.0.8.jar "$tool/VerifyRepeatedChoice.java" currency 13 MZN MZN repeated-out/*-MZN.pdf
java -cp pdfbox-app-3.0.8.jar "$tool/VerifyRepeatedChoice.java" currency 13 GBP GBP repeated-out/*-GBP.pdf
```

The separate diagnostic below intentionally fails on the tested PDFium
build. Inspect both pages of each output independently.

```sh
python3 "$tool/verify-pdfium.py" partial repeated_choice.pdf partial-out
```

The scripts cover PDFium's selection, editing and rendering and PDFBox's
structural checks. For the Firefox controls, open each generated choice,
inspect its selected option, select Canada in the export control, save and
reopen. For the repeated example, repeat the first and last edit with
scripting enabled and disabled and run VerifyRepeatedChoice on each copy.
No physical printer, screen reader, Acrobat Reader or Edge was tested here.

## Group defaults and rejected inputs (TR26)

The probe used four empty text fields. All accepted digits. The first two
rejected 9, the second also formatted its value with an EUR suffix, the
third rejected 8 instead and the fourth disabled validation. A calculated
field summed the four raw values and displayed the result in two widgets.
Both widget layouts gave the same results.

- PDFium 153.0.7999.0 returned K and V for the first field, K, V and F for
  the second, K and the local V for the third, K alone for the fourth and
  C for both result widgets. This checks script lookup only.
- With four 7s, Firefox 153 (PDF.js 6.0.346) and MuPDF 1.26.11 showed 28
  in both widgets. PDF.js retained 28 after saving and reopening.
- Starting from blank fields, enter 9 four times, moving to the next
  field after each attempt. Both engines showed two blank fields followed
  by two 9s. MuPDF calculated 18. PDF.js displayed and saved 36, which
  persisted after reopening. A control using direct local handlers without
  any group defaults also saved 36 in PDF.js. Check the stored total as
  well as the visible inputs when testing rejected edits.

## Edge

In a separate manual Edge comparison (version unrecorded), merging single widgets restored calculation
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

## Reader checklist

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

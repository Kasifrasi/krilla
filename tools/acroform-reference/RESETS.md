# Document actions and reset controls

These checks supplement the [ECMAScript plan](ECMASCRIPT.md) for J02, J09,
J11, J13, J14, J17 and J18. Use only the synthetic fixtures from the Rust
tests. Krilla generates the scripts and never runs them.

Use `JavaScriptAction::reset_form()` for a scripted full reset or
`reset_fields(&["rows"])` for a set of qualified fields and groups. At
export, groups become an ordered list of terminal names. Each input appears
once even with repeated widgets or overlapping targets. Empty lists and
unknown names are errors. Use the existing native `ResetFormAction` for a
reset that does not require JavaScript.

Use `calculate_now()` on user activation to request a calculation pass.
`copy_field_value("rows.a")` copies a terminal field's value to the target
of its calculation event. The fixture also calls a document function using
`util.printf` and exercises positional and named `app.alert` arguments.
Dialogs are optional and cannot be relied on for validation or reporting.

```sh
STORE=1 cargo test --locked -p tests form::reset
node tools/acroform-reference/verify-reset.cjs --keep-saved
for file in reset_controls reset_controls_separate; do
  java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyCalculations.java --reset \
    "store/snapshots/$file.pdf" krilla-reset-*/"$file.saved.pdf"
done
```

The test needs Playwright and its Firefox installation. Generating snapshots
recreates the test store. The viewer test exercises both widget layouts.
It edits the second copy of A and verifies an explicit calculation update
from the reader. A group reset preserves the fee, while a full reset restores
its default. Finally, a new process loads the saved file with scripting off.

| Operation | A (both widgets) | B | Fee | Copy | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Open | 5 | 7 | 11 | 5 | 23 |
| Edit and recalculate | 9 | 7 | 11 | 9 | 27 |
| Reset rows | 2 | 3 | 11 | 2 | 16 |
| Reset all | 2 | 3 | 1 | 2 | 6 |

The check distinguishes amounts from display strings. Firefox 153 displayed
27.00 after editing and 27 after the recalculation button. In a separate
PDF.js 5.6.205 sandbox run, activation produced two calculation updates with
the same amount but different formatting. Keep the labels visible in the
test log and compare with Acrobat Reader. Checking the reopened control
alone cannot verify every appearance stream in the saved file. The PDFBox
check independently reads the original and saved
values, all six normal text appearances and both calculation references.

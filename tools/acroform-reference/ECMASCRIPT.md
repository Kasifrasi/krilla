# ECMAScript for interactive forms

This plan extends the [AcroForm work](IMPLEMENTATION_PLAN.md) on the fork.
The baseline is 0db0660. Krilla writes PDFs and never executes embedded
programs. A form must open with useful values and normal appearances when
the reader disables scripting.

## What to check

1. **PDF objects.** Use ISO 32000-1 §§12.6 and 12.7 and the
   [PDF 2.0 corrections](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html).
   Check owner, data type, event, version, action payload, name resolution and
   order independently of whether a reader runs the action.
2. **Scripts.** Use [ISO 21757-1](https://pdfa.org/resource/iso-21757-ecmascript/)
   and [its errata](https://pdf-issues.pdfa.org/21757-1-2020/) to review the
   PDF 2.0 ECMAScript API. Start with Doc, event, Field, this and util. Keep
   reader helper functions such as AFNumber_Format in a separate compatibility
   inventory until their exact normative status can be established. They are
   optional conveniences. Preserve arbitrary trusted source through
   JavaScriptAction::new. Treat field names and labels as data.
3. **Runtime.** Check stored values, default values, display strings and
   normal appearances independently. Record viewer version and whether scripts
   were enabled. After editing, reopen the saved copy in a fresh process with
   scripting disabled, then inspect the file independently. Report differences
   without adding viewer-specific branches to Krilla.
4. **Profiles.** Exercise script-free controls, PDF/A-1 through PDF/A-4
   (including 4e and 4f) and tagged PDFs. Distinguish user-triggered form
   events from automatic page and document events. Verify accepted output
   with veraPDF and keep negative controls for the validator itself.

## Work packages and acceptance

| Work | Acceptance |
| --- | --- |
| Field actions (E06–E08) | Text, list and combo expose K, V, F and C. Exclude buttons. Walk groups and resolve mixed CO to exact indirect fields. Reject unknown, repeated and missing targets. |
| Activation and filters (E15, E26) | Separate primary A from AA, avoid ambiguous mouse-up, validate qualified group and field names for reset and submit. Never send test data. |
| Lifecycle (E17, E20) | Keep page O/C, catalog WC/WS/DS/WP/DP, open action and name tree distinct. Check replacement, removal, streams and archival restrictions. |
| Typed helpers | Extend number, percent and date formatting with numeric editing, currency, bounded input and aggregate calculations. Test quoting, invalid arguments, initial values and decoded action source. |
| Reader exercise | Reverse field-tree order and calculate text → editable choice → text. Compare initial, edited and reopened values against the same expectations in each reader. |
| Follow-up | Check individual methods against the full standard, then test free input vs selection, rejection, reset, keyboard activation, disabled scripts, printing, screen readers and different locales. Compare Acrobat Reader, PDF.js and PDFium separately. |

Keep automatic sizing and supplied initial values independent of JavaScript.
No evaluation of arbitrary formulas, outbound requests, signing or XFA.
Complete the other outstanding AcroForm work (field states, fonts, tagging
and profiles) before starting the Typst integration.

## Reproduce the checks

Use a clean checkout with the default features, Node.js with Playwright and
its Firefox browser, and Java 17+ with the standalone PDFBox jar. The
workspace run recreates the store. Start in an empty output location for
the example and saved files. Use only these generated fixtures.

```sh
STORE=1 cargo test --locked --workspace
cargo test --locked -p krilla --no-default-features --lib --test manual_forms
python3 .github/validate_pdfs.py /path/to/verapdf
cargo run --locked -p krilla --example mixed_choice
node tools/acroform-reference/verify-mixed-choice.cjs --keep-saved
node tools/acroform-reference/verify-numeric.cjs
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyCalculations.java \
  mixed_choice.pdf krilla-mixed-*/mixed_choice.saved.pdf \
  store/snapshots/numeric_actions.pdf numeric_actions.saved.pdf
node tools/acroform-reference/verify-mixed-choice.cjs --grouped --keep-saved
```

The example requires one edit and one commit of the input. A reversed
calculation order leaves the fee and total stale. The numeric checks exercise
SUM, PRD, AVG, MIN and MAX, inclusive bounds and a localized currency label.
PDFBox verifies raw values, normal appearance text and indirect calculation
references in the original and the saved copies of both small forms.

For the grouped case, assign a string matching the choice export value even
when it looks numeric. The list and combo have all four additional actions.
The test logs any discrepancy between a free combo value and the native
selection control. The DOM check after reopening does not verify PDF drawing
commands. Inspect the saved list appearance independently.

### Reader observations requiring follow-up

Firefox 153 showed a blank native selection for a free value of 8 outside
the options 4 and 12. The initial PDF stored and drew 8. An edit from 2 to 3
calculated 6, 12, 13 and High. The saved list value was High but an independent
render of the saved list did not show the two labels correctly. The original
appearance displayed both labels. Keep the saved copy separate from the
original, especially when testing archival conformance.

The following diagnostic is intentionally separate from the positive suite.

```sh
node tools/acroform-reference/verify-numeric.cjs --check-rejection
```

It asserts that rejecting 101 preserves the previously accepted 3. Firefox
153 instead saved an empty input alongside the previous sum of 7. The
assertion fails on that version. Treat calculated amounts as untrusted on
import and verify inputs independently. Check these two cases in Acrobat
Reader and PDFium before deciding on compatibility guidance. No submission
or external request is part of these checks.

The page and catalog lifecycle tests verify objects and archival diagnostics.
Actual before/after-save and print callbacks require a separate interactive
test. Inspect the existing ASCIIHex encoder separately for a missing EOD
marker in ASCII-compatible test output.

## Percent, calendar and clock actions (J20, J21, J25, J26, J30)

The writer emits scripts for a viewer. The [language](https://ecma-international.org/publications-and-standards/standards/ecma-262/)
and the [PDF scripting API](https://pdfa.org/resource/iso-21757-ecmascript/)
serve different purposes. Keep Acrobat-style AF helpers in the reader
compatibility tests. They require a viewer that implements these functions.

| Input | Keystroke (K) | Format (F) | Optional validation (V) |
| --- | --- | --- | --- |
| Fraction | keystroke_percent | format_percent | validate_range for numeric bounds |
| Date | keystroke_date | format_date | validate_date |
| Time | keystroke_time | format_time | validate_time |

Use matching options for K and F. For example, 0.125 as a fraction with two
display decimals gives 12.50%. The stored fraction can have more digits than
the formatted percentage. The calendar uses three date patterns and the
clock supports 12 and 24 hours with or without seconds. In the viewer's
patterns, lowercase mm denotes month and uppercase MM denotes minutes.

The optional validation actions use ordinary ECMAScript and event.rc.
Each can be attached alone. A blank is allowed. Calendar validation checks
years 0001 to 9999, month lengths and the Gregorian leap year rule. Time
validation checks the entire string including seconds and AM/PM as applicable.
Validate imported data independently. A reader can skip scripts, clear a
rejected input, or normalize input before delivering the validate event.

With PDF.js 5.6.205, committing 2025-02-31 or 25:61 to the AF-only example
produced 2025-03-03 or 02:01. The separate calendar_validation fixture uses
plain text widgets and only validation actions, so the submitted strings reach
the validator directly. The sandbox test covers 62 commits including blank
fields, leap centuries, bad delimiters, midnight and noon. It checks rejection
separately from restoration of the previous field value.

### Reproduce the input checks

Generate the store with the workspace command above. Install Playwright,
Firefox and pdfjs-dist with its sandbox module. Set CHROMIUM to a compatible
browser executable. Use a fresh working directory with access to the store
and tools. The Firefox script does not overwrite existing saved copies.

```sh
node tools/acroform-reference/verify-pdfjs.cjs
node tools/acroform-reference/verify-formats.cjs
node tools/acroform-reference/verify-formats.cjs keyboard
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyFormats.java \
  store/snapshots/input_formats.pdf 0.25 25.00% 2026-12-13 2026-12-13 09:05 09:05
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyFormats.java \
  input_formats.saved.pdf 0.125 12.50% 2028-02-29 2028-02-29 23:59 23:59
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyFormats.java \
  input_formats.keyboard.pdf 0.125 12.50% 2028-02-29 2028-02-29 00:00 00:00
```

The two Firefox paths commit by clicking outside or moving focus with the
keyboard. Both reopen with scripting disabled. PDFBox checks the six action
strings, three stored values and normal appearances without executing scripts.
The original PDF/A-4 variant is included in the veraPDF suite. Edited copies
need independent conformance checks.

The following separate diagnostic saves with the last input still focused.
Run both commands even if the viewer assertion fails.

```sh
node tools/acroform-reference/verify-formats.cjs focused
java -cp pdfbox-app-3.0.8.jar tools/acroform-reference/VerifyFormats.java \
  input_formats.focused.pdf 0.125 12.50% 2028-02-29 2028-02-29 00:00 00:00
```

In Firefox 153 the PDF.js saveDocument call during an active edit stored
00:00 but retained the 09:05 appearance. Moving focus first produced 00:00
in both places. Compare the viewer's own save command and print workflow
in Acrobat Reader and PDFium. Keep this failure separate from the exporter
tests.

## Selection, document methods and combined actions

The [choice event tests](CHOICE_EVENTS.md) cover J19 and J23. Check the
reported selection as well as /I and /V after a save. The [reset tests](RESETS.md)
cover J09, J17 and J18 and exercise document functions, formatting and field
access. Both reports distinguish successful edits from observed viewer limits.
Use [the viewer checks](VIEWER_CHECKS.md) for all 13 copies of one field.

A sequence created with `Action::then` preserves order. One subsequent action
uses a dictionary and several use an array. A scripted group reset in a chain
goes through the same resolution as a standalone action. Script payloads can
still use streams. Check the PDF profile against every member of the sequence.
Widget page events PO, PC, PV and PI are distinct from page open and close.
See [review notes](REVIEW.md) for remaining acceptance work.

## Field, widget and util helpers (J11–J14, J20–J23, J29)

These methods on `JavaScriptAction` emit optional reader scripts. For instance,
a button's activation can select a route, update a tooltip and move keyboard
focus. Register a native initial selection and alternative name on the field
as well. Keep the focus request in an explicit user action to avoid a loop.

```rust
use krilla::action::JavaScriptAction as Js;
use krilla::annotation::WidgetAction;

let action = WidgetAction::from(Js::select_choice_indices("route.stops", &[0, 2])?)
    .then(Js::set_field_tooltip("route.code", "Six digits")?)
    .then(Js::focus_field("route.code")?);
let widget = button_widget.with_action_activate(Some(action));
```

| Purpose | Helper | Behavior and limits |
| --- | --- | --- |
| Focus and metadata | `focus_field`, `set_field_tooltip`, `set_field_read_only`, `set_field_required` | Operate on a terminal field. The reader chooses which widget receives focus. A read-only flag cannot protect the data against edits outside the UI. |
| Visibility | `set_field_visibility` | Maps the four `Visibility` values to the reader's display constants. This affects the field's widgets together. Use native `HideAction` for script-free show/hide. |
| Choice assignment | `select_choice_indices` | One index becomes a number. Several distinct indices become a numerically sorted array. Use the final PDF option order after sorting. The writer checks field kind, bounds and multiple-selection support at export. A scripted change to the option list after opening can invalidate these assumptions. |
| Replacing selected text | `keystroke_digits` | Checks the proposed value with `selStart`, `selEnd` and `change`, then checks the entire value at commit. Allows deletion and empty text. With no offsets the length check waits for commit. |
| Display and edit masks | `format_mask`, `keystroke_mask` | Calls `util.printx` or `AFSpecial_KeystrokeEx`. Supported positions are 9, A and X. Keep digit identifiers as strings. Test how each reader handles pasted separators and leading zeroes. |
| Date display | `format_date_as` | Converts with `util.scand` and `util.printd` only when the date survives a round trip in the source pattern. Pair with separate calendar validation if needed. |
| Required-field reminder | `calculate_missing_required` | Uses `numFields`, `getNthFieldName` and `getField` to enumerate unanswered required fields. Uses tooltips or names, skips the result itself and distinguishes a zero amount from a blank input. It never submits the form. |
| Decimal totals | `calculate_amount_sum` | Sums whole cents with the reader's ordinary ECMAScript arithmetic. Use canonical decimal amounts such as `-1.05`. Blank values count as zero. Invalid inputs and unsafe intermediate totals produce an empty result. |

Keep both calculation result fields in the explicit calculation order. For
amounts, use a period and up to two fraction digits in the input value.
Each field and intermediate sum must stay within ±9,007,199,254,740,991
cents. Precision already lost by a reader before it exposes the field value
cannot be recovered. Check imported values independently. Supply localized
currency display through a separate format action.

### Direct execution with synthetic data

```sh
cargo test --locked -p tests -- form::ecma form::selection form::reset form::helpers form::sequences form::targets
cargo test --locked -p krilla --no-default-features --lib action::fields -- --include-ignored
```

The second command requires Node.js. The opt-in test pipes only freshly
constructed typed helper bodies into Node. It takes no PDF or application
script as input. The test uses small in-memory stand-ins for the document,
fields, events and formatting APIs. It checks the generated calculations,
including a twelve-input sum changing from 780.00 to 800.00, selection
replacement, quote escaping, visibility, missing fields and date conversion.
The host functions simulate calls and responses. Real keyboard focus,
viewer-specific API support, saving, reopening, accessibility and archival
behavior require separate checks. This test makes no ISO 21757 conformance
claim.

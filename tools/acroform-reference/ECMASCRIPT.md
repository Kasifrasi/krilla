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

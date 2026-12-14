# Acrobat edit, save and reopen checks

Run the [edition suite](../editions/README.md) with `--roundtrip` to include
these checks. Each script exercises a distinct reader workflow. The PDFBox
checks inspect saved results independently of the live Acrobat object model.

## Reproduce the Adobe references

Run trusted synthetic examples only. Start each file on a fresh two-page US Letter document (612 by 792 points) in desktop Acrobat Pro with form scripts and automatic calculations enabled. Select the complete source in the JavaScript console, execute it with Ctrl+Enter and save the resulting PDF separately. The six scripts have no Windows dependencies.

| File | Output | Automatic checks before reopening |
|---|---|---|
| [fields.js](fields.js) | fields_saved.pdf | 19 for names, reset, checkbox, exports and signature |
| [currency.js](currency.js) | currency_saved.pdf | 11 for calculation order and 13 currency widgets |
| [events.js](events.js) | events_saved.pdf | 10 for grouped reset, full reset and formatting |
| [advanced.js](advanced.js) | advanced_saved.pdf | 36 for inheritance controls, radios, repeated exports, selection and signatures |
| [actions.js](actions.js) | actions_saved.pdf | 16 for validation, dates, percentages and event actions |
| [layout.js](layout.js) | layout_saved.pdf | 20 for fonts, multiline, comb, rotation and button states |

For advanced.js the last line calls advancedSeed for four additional console-only checks. Omit just that line to reproduce the unprivileged run. Acrobat denied setLock in document scripts. Do not change security preferences. For the privileged version use a separate copy and append --seed to the CheckAdvanced command.

Run the following from the PDF output directory with JDK 23 and PDFBox App 3.0.8. Blank.java creates the empty template. The Java verifiers work without Acrobat.

    java -cp pdfbox.jar path/to/Blank.java
    java -cp pdfbox.jar path/to/CheckSaved.java fields_saved.pdf currency_saved.pdf events_saved.pdf
    java -cp pdfbox.jar path/to/CheckAdvanced.java advanced_saved.pdf
    java -cp pdfbox.jar path/to/CheckActions.java actions_saved.pdf
    java -cp pdfbox.jar path/to/CheckLayout.java layout_saved.pdf

## Automated reproduction from the repository root

Use Windows, Acrobat Pro, Windows Script Host with JScript and VBScript,
PowerShell 7, Rust, JDK 23 and PDFBox App 3.0.8. The edition runner produces a
private capture and records the roundtrip output directory in `roundtrip.log`.
To repeat just this stage on an existing complete capture, run

```powershell
$tool = "tools/acroform-reference/acrobat"
$jar = "target/acrobat/pdfbox.jar"
$capture = "target/acroform-editions-REPLACE_WITH_ID"
pwsh -NoProfile -File "$tool/roundtrip/roundtrip.ps1" -PdfBox $jar -Snapshots "$capture/capture/snapshots"
```

Each run writes to a new directory under `target/acrobat`. Inspect
`report.json` for hashes, pass counts, snapshot findings and completion.
Any finding or missing assertion causes a nonzero exit code.

* run.js injects the six functions as temporary document scripts. It replaces the final console invocation with a result collector. It clears the temporary script and report text before saving. Closing and reopening adds 40 checks.
* compare.js exercises mixed_choice and repeated_choice. reference.vbs rebuilds the mixed fields on the original artwork for a supplementary comparison. The currency example starts from Blank.java.
* snapshots.js works on fresh copies of 20 known fixtures. The optional WSH argument /interactive adds an invalid value to numeric_actions. It deliberately presents a modal range warning. Run it in a different empty output directory with an absolute snapshot path. The default unattended path tests invalid input using actions.js instead.
* CheckSaved.java reads the stored objects without form fixups. StaleControl.java changes one drawing to EUR while the value remains MZN. The runner requires the specific widget 13 failure. InheritanceControls.java creates five diagnostic variants from the original without modifying the source. These variants are for diagnosis only.
* Never run the WSH adapters in the Acrobat console. The runners assume freshly generated local files. They should never be pointed at third-party PDFs.

## Investigating inherited values

A run may finish all assertions and still return a failure. Check
`snapshotComplete`, `snapshotFindings` and `inheritance.log` together.
For `inheritance_A4`, the field `order.section.first` inherits its current
value, default value, length limit and flags. The two flags are checked
individually. [inspect_forms.py](../inspect_forms.py) follows the parent
chain in the original file. [InheritanceControls.java](InheritanceControls.java)
writes separate variants and [inheritance.js](inheritance.js) reads each
variant through Acrobat.

Acrobat Pro 26.0032221 returned empty values, a zero limit and false for
both flags on the inherited field. The explicit copy returned the expected
`shared`, `child`, 6, read-only and required. These five assertions remain
active. The deliberate stale-currency control is separate and succeeds only
if PDFBox detects the changed appearance of widget 13.

## Independent tests

Use Python 3.11+ with pypdf and pypdfium2, Node.js, Playwright 1.62.1 with Firefox and Chromium, pdfjs-dist 5.6.205 and the project's veraPDF 1.31.40 CLI. Set NODE_PATH and PLAYWRIGHT_BROWSERS_PATH if using local dependencies outside the default locations. The Windows runner uses the default cargo output locations.

    python "$tool/viewers.py" $jar "target/acrobat/roundtrip-REPLACE_WITH_ID" --vera "C:/path/to/verapdf.bat" --capture $capture

This command stages a copy of the isolated capture under target, retains the browser outputs, and records each return code in results.json. Run it even if the snapshot check failed. The Adobe run directory needs mixed_choice.pdf and repeated_choice.pdf. An individual failure does not stop the remaining checks. For physical interactions see [ACTIONS.md](ACTIONS.md) and [ACCESSIBILITY.md](../../ACCESSIBILITY.md). No submissions are sent.

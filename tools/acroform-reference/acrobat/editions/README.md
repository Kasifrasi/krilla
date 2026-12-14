# AcroForm verification by PDF version

Run from the Krilla repository root. See [cases.tsv](cases.tsv) for every PDF and its producing Rust test. [boundaries.tsv](boundaries.tsv) lists extra assertions, including rejections that cannot produce a PDF. Both files are tab-separated UTF-8. Each fixture has one primary section even when it contains several field types.

## Commands

Use Python 3.11+ with pypdf (tested with 6.21.4), Cargo, Java 17+ with the PDFBox 3 app JAR, and the veraPDF CLI. The live comparison needs Windows Script Host and licensed Acrobat Pro with its JavaScript and COM interfaces. The defaults look for target/acrobat/pdfbox.jar and target/acrobat/vera/verapdf.bat. Override them with --jar and --vera.

```powershell
$tool = "tools/acroform-reference/acrobat/editions/suite.py"
python $tool
python $tool --edition 1.7
python $tool --edition 2.0
python $tool --edition 2.0 --section signatures
python $tool --section choices
python $tool --paired
python $tool --roundtrip
python $tool --edition 1.7 --section fields --without-adobe
```

The last option explicitly skips Adobe. The report marks that stage as skipped. For standalone Rust checks without an external toolchain use the filters below.

```powershell
cargo test --locked -p tests form::editions::pdf17
cargo test --locked -p tests form::editions::pdf20
cargo test --locked -p tests form::editions::pdf20::choices
cargo test --locked -p tests form::signature::pdf20_limits_each_signature_to_one_widget
```

| Selector | PDF 1.7 | PDF 2.0 | Main comparison |
|---|---|---|---|
| fields | 12.7.3 | 12.7.4 | Parent and child names, inheritance |
| buttons | 12.7.4.2 | 12.7.5.2 | On-state and value |
| text | 12.7.4.3 | 12.7.5.3 | Plain fallback, rich text and fonts |
| choices | 12.7.4.4 | 12.7.5.4 | Duplicate export, index and value |
| signatures | 12.7.4.5 | 12.7.5.5 | Unsigned widget, permissions and parser level |
| actions | 12.7.5 | 12.7.6 | Reset actions and event placement |
| templates | 12.7.6 | 12.7.7 | Shared fields and hidden pages |
| widgets | 12.5.6.19 | 12.5.6.19 | Widget references and normal appearances |
| accessibility | 14.8 and PDF/UA-1 | 14.8 and PDF/UA-2 | Structure, labels and negative controls |

## Complete and focused runs

Full runs inspect the captured form objects and generate the writer audit under
`writer/`. The logs are `form-objects.log` and `writer.log`. Use `--roundtrip`
for the optional [Acrobat editing and persistence checks](../roundtrip/README.md).
This requires an unfiltered Acrobat run and PowerShell 7.

[Supplementary tests](regressions.tsv) exercise API errors, fonts, layout,
profiles and regressions. A section run across both editions includes its
supplementary tests. Single-edition and paired selections omit these extra
tests because they have no independent edition attribution.

## How to read the evidence

1. The default runs the entire tests package. It rejects a missing or unlisted 1.7 or 2.0 AcroForm snapshot, changed producer, unexpected edition, or empty selection. Filtered runs execute the exact selected Rust producers plus the matching boundary tests. Shared tests may exercise several versions internally. Only selected examples go to external tools. Each run creates a fresh target/acroform-editions-* directory. The opt-in KRILLA_TEST_STORE redirects Cargo's STORE output without clearing the normal store. Do not set STORE manually for the standalone commands.
2. The six cases per edition under --paired use independently authored Acrobat JavaScript in [paired.js](paired.js). Run it on a fresh blank Letter page in the Acrobat console or let the runner supply edition-specific blanks. The Windows adapter [run-pairs.js](run-pairs.js) uses background PDDoc objects. The remaining cases reuse [models.js](../models.js) and [populate.js](../populate.js) to recreate names, types and placements from the Krilla output. These generated models are structural cross-checks. They do not independently predict field values or actions. Only synthetic blank or newly generated reference documents enter Acrobat. No external URL is opened and no submit action is triggered.
3. [AuditObjects.java](../AuditObjects.java) independently walks raw PDFBox dictionaries in both sources, including templates. It checks widget identity, repeated references, counts and edition. The six paired cases also check section-specific semantics in the saved dictionaries. Localized on-names may differ. The action pair deliberately compares a native ResetForm with an Acrobat JavaScript reset. The lock permission and formatting-version assertions apply to Krilla. The JavaScript signature is unsigned.
4. The Python comparison records differences in merged versus separate dictionaries, hidden template pages and non-widget fields. Adobe does not reproduce those last two cases with addField alone. Reused Adobe files are counted once per edition. Missing normal appearances in Adobe output remain visible as observations. No PDF is repaired. An identical tree says nothing about pixel identity, script execution or conformance.
5. veraPDF feature extraction checks the actual version, qualified field inventory and visible page widget count for every Krilla and Adobe PDF. Only fixtures with specified PDF/A or PDF/UA profiles undergo profile validation. Expected negative cases must fail the exact UA rules. no_contents_UA2 is also a positive PDF/A-4 case. General PDF 1.7 and 2.0 are not veraPDF conformance profiles.

Open index.html in the printed run directory. Each edition has its own PDFBox protocol, veraPDF XML files, raw object inventory, reference scripts and logs. results.tsv contains paths relative to edition/section (Krilla) or edition/references (Acrobat) and SHA-256 digests. The capture directory holds unfiltered test output for diagnostics. Keep the existing [Acrobat behavior suite](../README.md) for calculation, typing, editing and reopening scenarios. The edition suite focuses on the saved examples and does not replace those tests.

The source of the edition split is the [ISO comparison](../../delta/README.md). FDF processors, legacy XFA form payloads and viewer-only requirements have no invented Krilla output. Earlier PDF editions remain in the Rust suite outside these two report branches.

# AcroForm provision coverage

The runner joins the 435 review IDs from the edition comparison to observable tests. Each ID has an independent scope statement, an expected observation or a pending procedure, and both ISO locators. A comparison is an engineering interpretation. A passing Acrobat observation is not a certificate of PDF conformance.

## Reproduce

Run from the matching Krilla checkout. Use Windows, licensed Acrobat Pro with JavaScript and Windows Script Host, Python 3.11+ with pypdf and cryptography, a JDK with the PDFBox 3 app JAR, and the veraPDF CLI. This run used pypdf 6.21.4 and cryptography 50.0.2. The runner uses the repository's existing edition scanner, PDFBox object walker and delta builder. Supply a complete tests-package log, including the test names. A full edition run's rust.log also works.

```powershell
New-Item -ItemType Directory -Force target/delta
cargo test --locked --color never -p tests *> target/delta/coverage-rust.log
if ($LASTEXITCODE) { throw "Rust tests failed" }
python tools/acroform-reference/acrobat/coverage/coverage_run.py --rust-log target/delta/coverage-rust.log --jar target/acrobat/pdfbox.jar --vera target/acrobat/vera/verapdf.bat
```

The runner creates a new target/coverage-* directory. Missing IDs, unmatched keys, duplicate readings, missing test results, absent tools and failed external processes are errors. With --strict, observed mismatches also return exit code 1 after the report is written. Without --strict a completed run can include findings.

The existing edition suite checks the Krilla examples. This additional run generates purpose-built independent probes for the same ISO inventory. The Krilla column is linked to the supplied Rust test log. It is not a claim that every Rust test produces a mirrored Adobe PDF.

## Measurement protocol

- **Acrobat JS** executes in Acrobat Pro. The runner opens only fresh, local test documents. The scripts use the document JavaScript context through PDDoc and remove the temporary harness before saving. Do not run these scripts on third-party files. A .js file alone is insufficient for the seeded examples. The runner provides the prepared objects, assertion function and two-page context.
- **Saved PDF** checks typed objects in the Acrobat output. A synthetic seed, action dictionary or rich string surviving a save demonstrates preservation. It does not imply Acrobat can author the same object through JavaScript or will honor its policy.
- **FDF / offline** includes PDFBox FDF and XFDF controls, selected field transfer and a standalone tagged static checkbox. The FDF fixtures are separate file formats, repeated by edition for traceability. The fixtures do not submit data or contact external systems.
- **PDFBox and veraPDF** check the six saved documents and a tagged static control per edition. PDFBox traverses object identities, widget links and hidden pages. veraPDF extracts the version, field inventory and visible widget count. These are feature checks only. The PDF/A and PDF/UA profile validations belong to the separate edition suite.
- **Safety and scope** use only public synthetic certificate data. No document is signed. No private key, credential, upload, external receiver or timestamp authority is used. The conflict fixtures are intentionally contradictory. They must not be used as compliant examples.

## Read the report

Open index.html. The files coverage.tsv, observations.tsv and findings.tsv give one row per comparison, observation and mismatch respectively. Keys are local to the topic and edition. Shared assertions are counted once per topic and edition. Some IDs have multiple assertions and a single observation may inform several IDs. The input and saved files are identified by topic under 1.7 and 2.0. For formatting and conflict probes, inspect both the -input.pdf and the saved PDF. Logs record the in-session observation before the save.

The source files fields.tsv, controls.tsv, signatures.tsv and actions.tsv contain five tab-separated columns without a header. These are ID, scope level, comma-separated keys or a dash, scope and expected result. The W001 supplement lives in controls.tsv. Raw keys denote live Acrobat JavaScript, pdf: denotes saved objects and fdf: denotes local offline probes. The format: and conflict: prefixes select dedicated documents. Checks of the new appearance obligations are specific to PDF 2.0. A trace against both editions does not make a new 2.0 requirement retroactive.

- **Direct** verifies the specified example and the indicated property.
- **Partial** checks some aspects of a provision. The scope and expected-result columns describe what remains open. A passing partial observation never upgrades the whole rule.
- **Manual** requires a separate interaction, signer, processor or additional fixture.
- **Structural** identifies an unresolved structural or specification check.
- **Editorial** covers distinctions with no independent behavioral oracle.

A finding describes an observed mismatch with the stated test expectation. The logical field API is not the screen. In particular a discrepancy on conflicting AS and V or I and V requires separate rendering or interaction evidence. The text positioning probe distinguishes matrix operands from a separate Td operation. The PDFBox omitted-Rename case is an accessor observation. These results do not identify Krilla defects by themselves.

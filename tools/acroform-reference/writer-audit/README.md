# AcroForm writer evidence

Run from the repository root with the [edition suite prerequisites](../acrobat/editions/README.md).
A complete edition run already generates the report in its `writer/` directory. Run the standalone command below to regenerate it elsewhere. The writer run needs Python with pypdf, Cargo, PDFBox and veraPDF. Acrobat is optional.

```powershell
python tools/acroform-reference/acrobat/editions/suite.py --without-adobe
# Replace <capture> with the printed target/acroform-editions-... directory.
python tools/acroform-reference/writer-audit/audit.py <capture>
python -B tools/acroform-reference/writer-audit/test_audit.py
```

Use a fresh complete capture from the same checkout. The command checks the log, test identifiers, source inventory, delta identity, fixture manifest, hashes and PDF objects. An old successful log cannot establish the state of a later checkout. Run again after source changes. The default destination is `output/pdf/acroform-writer`.

## Reading the evidence

* `test-index.tsv` links executed Rust form tests to comparison IDs, writer topics, boundary checks, fixtures or supplementary regression cases. An unassigned test is visible for review. Supplementary cases do not increase normative coverage.
* `writer-only.tsv` contains every supported writer decision and intentional omission in the delta. `writer-17.tsv` and `writer-20.tsv` filter by clause presence, including the separate widget rule W001. Their populations overlap. A clause in both editions may share a test. Consult the Rust body for the settings actually exercised.
* `provisions.tsv` preserves every comparison, both locators and physical lines in the two requirements files. W001 comes from §12.5.2. The hand-reviewed assignments in this directory govern this report. For example, the legacy C004 assessment predates the rejection of a required radio selection without widgets.
* Each input row has an ID, role, proof, comma-separated test references and assertion scope. A direct check exercises the stated behavior in the supported profile. A partial check records an unresolved limit. Consumer behavior, external work and editorial changes have no writer score. Adding a new writer rule requires an executable reference. Test sharing is intentional. The tool checks linkage and execution. Reviewing whether the assertions establish the stated scope remains a human task.
* `writer-topics.tsv` follows a separate inventory of object keys, APIs and deliberate exclusions. Some widget and action topics extend beyond §12.7. A blank related column indicates a topic without a matching delta row. Probe counts are inspected objects by edition, including inherited field types. A zero means no parser probe for that edition. Rust links and parser probes are independent.
* `fixtures.tsv` identifies each captured PDF by edition, section, name and SHA-256. An @ reference selects the named counter in its probes column. Checks include absence of deprecated entries, effective button flags, indexed children in field order and resolution of normal appearance streams. Negative controls mutate in-memory dictionaries. PDFBox checks and veraPDF feature extraction cover the corpus. Profile results distinguish declared profiles, expected failures and files without a validation profile.
* `signatures.tsv` separates unsigned field output from later signing. PDF 1.7 §12.7.4.5 lacks the explicit single-widget limit of PDF 2.0 §12.7.5.5. S010 exercises both layouts. Lock dictionaries and seed values describe restrictions for a signer. A relying application still needs to enforce them.

## Limits for reviewers

A006 exercises version-specific URL handling with valid and invalid examples. The tests do not establish all scheme-specific syntax. C014 exercises indexed checkboxes with duplicate exports, a selected child and an inactive sibling. The PDF 2.0 equality language leaves the sibling case ambiguous. Other interpretation-sensitive choices include F089 (namespace spelling), C066 (export versus display value) and S091 (policy digest names). Their direct checks identify the selected encoding.

Track Acrobat interoperability separately in the [provision suite](../acrobat/coverage/README.md). In the earlier Acrobat run, S054–S057 returned GeneralError when reading seed levels and S072 returned undefined for LegalAttestation. Those observations cannot establish signer support. An end-to-end signing test would need a separate signer, test credentials, verification of signed byte ranges and checks after an incremental edit.

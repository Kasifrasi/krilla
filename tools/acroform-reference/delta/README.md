# AcroForm edition comparison

This independent review compares ISO 32000-1:2008 §12.7 with ISO 32000-2:2020 §12.7 including the supplied EC3 corrections. The English report is intended for upstream review. It is an engineering interpretation. The ISO texts control.

## Findings for Krilla

- **S010 · SG25** — §12.7.4.5 in 1.7 has no equivalent cardinality rule. In 2.0 §12.7.5.5 p.544 limits a signature field to at most one annotation. Keep the 2.0 rejection and the test for the existing 1.7 behavior. A shared producer can voluntarily emit at most one in both.
- **C061–C064 · TX25** — 1.7 Table 231 p.445 associates I with MultiSelect, requires it for array values or ambiguous exports, and discourages it outside MultiSelect. In 2.0 the EC3 correction to Table 234 p.543 removes the MultiSelect qualification and the independent array trigger. Different labels sharing one export require I even for a single choice. Explain why Krilla uses I in that case for 1.7 too. The older recommendation is weaker than a prohibition.
- **C009** — the explicit 1.7 pushbutton V and DV prohibition disappears in the corrected 2.0 text. Retaining omission is compatible with both. This observation alone gives no positive permission to store a persistent pushbutton value.
- **F013, F014, W001** — generate widget AP/N in both targets. EC3 Table 166 p.468 requires widget appearances except when both opposite corner coordinates coincide. A redraw flag does not discharge this duty.
- **F081 onward** — rich-text syntax now depends on the external XFA 3.3 reference. Deprecation of the XFA form payload does not independently deprecate rich text. Check the external grammar before claiming a feature first appeared in 2.0.
- **S091** — keep the interpretation of the policy hash algorithm value open pending a separate resolution of the referenced tables.

## Scope and reproducibility

The review covers all 286 and 308 rows of the two project inventories. Field dictionaries, variable text, controls, signatures, actions, page templates, FDF and legacy XFA are included. W001 adds the general widget AP requirement. This is not an exhaustive audit of the rest of ISO 32000, external XFA specifications, PDF/A, PDF/UA, viewer behavior or cryptographic validation.

Three parallel Astra reviews covered the field model, signatures and actions through XFA. The integrating review covered controls, widget AP, classification consistency and validation. The rows are judgments, not an ISO-published difference list. Provisions can split or converge. Several comparisons may describe independent effects of the same edit. A category count does not count distinct ISO edits or implementation defects.

| Category | Linked | Partial | Gap | Total |
|---|---:|---:|---:|---:|
| Added | 16 | 5 | 16 | 37 |
| Removed | 6 | 1 | 6 | 13 |
| Changed | 34 | 3 | 28 | 65 |
| Deprecated | 3 | 0 | 4 | 7 |
| Clarified | 11 | 5 | 12 | 28 |
| Editorial | 7 | 2 | 21 | 30 |
| Unchanged | 125 | 16 | 114 | 255 |
| **Total** | **202** | **32** | **201** | **435** |

Added and Removed cover introduction and withdrawal of provisions at the cited location, including conditional requirements and recommendations. Removal does not imply the opposite rule. Changed includes a changed governing normative reference. Deprecated requires an explicit deprecation. Clarified covers explanatory changes. Editorial covers presentation, renumbering and purely informational edits. Unchanged is scoped to the property in the comparison. A new table number can coexist with an unchanged rule.

Each input file has six tab-separated fields without a header. They contain the 1.7 and 2.0 line numbers, category, comparison, Krilla impact and evidence. Count the header as line 1 in the two parent requirements files. A dash denotes no directly mapped counterpart. The report shows the nearest provision for context. Page ranges refer to printed pages, sometimes spanning a whole table. T means table. Prose anchors are project labels. Fingerprints guard the input coordinates. Preserve row order when editing the comparison files because the IDs and proposed test families use it.

The generated TSV contains the full Rust test paths, writer IDs and implementation references relative to crates/krilla/src. Writer references provide context and can be broader than the comparison. The specific evidence and impact in this review take precedence over older inventory assessments. Linked means a relevant test passed or a snapshot probe succeeded. Partial also has an identified missing assertion. Gap means no direct automated proof is claimed here. A missing assertion may belong to a reader or signer, or concern editorial text. Each M-ID is a proposed review case. Use the procedure together with the specific evidence and the comparison as the expected outcome. These manual cases have not been executed. Tests against saved artifacts cannot establish the meaning of ISO wording.

## Inputs

- [ISO 32000-1:2008 via Adobe](https://opensource.adobe.com/dc-acrobat-sdk-docs/standards/pdfstandards/pdf/PDF32000_2008.pdf), SHA-256 `9de0ca9e8570d6209e8bd48a355be8eb6ec376acfc3fc3ae97cd8730351417ff`.
- [ISO 32000-2:2020](https://pdfa.org/resource/iso-32000-2/), sponsored EC3 edition, SHA-256 `e8e266043b55244d4fa0925ff4cb331153743bdcbfe11fba048ad5f76e1efe7d`. Inspect the strikeouts and insertions alongside the base page. Text extraction alone can reverse conclusions on pp.536 and 543. The [living corrections](https://pdf-issues.pdfa.org/32000-2-2020/clause12.html) may contain later changes. Neither standard is packaged.
- Reviewed local checkout based on `714d1d5416920b8577c5069cafc6cc270335e975` with local changes, including the two current inventory revisions. Use the matching working tree. The base commit alone does not identify those changes.

## Rebuild from the repository root

Use Python 3.10+ and pypdf (tested with 6.21.4). In PowerShell 7 run the following commands after creating target/delta if necessary.

```powershell
New-Item -ItemType Directory -Force target/delta
cargo test --offline --locked --color never -p tests *> target/delta/tests.log
if ($LASTEXITCODE) { throw "Cargo test failed" }
python tools/acroform-reference/check-writer.py --log target/delta/tests.log
python tools/acroform-reference/delta/build.py target/delta/tests.log
```

Open output/pdf/acroform-delta/index.html offline or import delta.tsv as UTF-8. Filter by writer ID, clause, category or evidence. The generator verifies source fingerprints, both inventory line sets, test names and log results. It does not derive the interpretations from PDFs.

The reviewed run passed 544 Rust tests in the tests package. All 158 test links in the parent writer mapping resolved. The comparisons directly cite 85 distinct Rust tests. These counts overlap. The supplementary probe selects store/snapshots PDFs with a literal /AcroForm marker and a matching catalog entry. It found 145 form documents and 308 widgets across PDF 1.4, 1.5, 1.7 and 2.0. The target editions contributed 84 documents with 206 widgets and 52 documents with 89 widgets respectively. The probe checks absence of NeedAppearances, resolves AP/N streams including state dictionaries and checks two named 1.7 fixtures. Compressed catalog markers may escape the prefilter. This run did not launch Acrobat or sign, transmit or import any data.

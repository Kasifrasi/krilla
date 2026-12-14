# AcroForm rich text in Acrobat Pro

Run `python tools/acroform-reference/acrobat/rich_text/run.py` from the repository root.
Use the [edition suite prerequisites](../editions/README.md), Pillow and Poppler's
`pdftoppm` on PATH. The same `--jar` and `--vera` overrides are available.
The live run uses the Windows Leelawadee UI and Arial fonts for additional
marker coverage. Override `KRILLA_RICH_FONTS` with a semicolon-separated list
of font files covering Khmer, Lao, Thai and Hebrew if needed.

Open `index.html` in the printed output directory. Each run creates fresh files
and uses Acrobat Pro through background PDDoc objects. Run only on these
synthetic inputs. No preference changes are needed. The Rust producers also
run independently with `cargo test --locked -p tests form::rich_text::adobe::`.

## Inputs and checks

ISO 32000-1 §12.7.4.3 and ISO 32000-2 §12.7.5.3 cover text fields.
The PDF 2.0 cases exercise the rich text grammar in XFA 3.3 chapter 27.
The 34 marker keywords include aliases. Tests use the structured value
(`/RV`), its plain fallback (`/V`), default style (`/DS`), default appearance
(`/DA`) and normal widget appearance (`/AP/N`). PDFBox audits objects and
veraPDF extracts features for all six documents per edition. These documents
have no PDF/A or PDF/UA claim.

| File | Procedure |
| --- | --- |
| krilla.pdf | Rust generates 11 fields in 1.7 and 56 in 2.0. |
| reference.pdf | Independent `richReference` JavaScript creates 7 and 11 fields on blank pages. Check saved properties, positions, reported spans and visible effects. |
| untouched.pdf | Open Krilla output and save a copy without probing fields. |
| control.pdf | Run the script wrapper and metadata operations without probing fields. |
| saved.pdf | Read spans through `richValue`, then save without assigning a value. |
| edited.pdf | Read spans, prefix the first with `!`, reassign `richValue` and save. |

Each stage starts from a fresh input. Compare the controls to isolate the
effect of reading a field from that of saving the document. The edit exercises
the JavaScript Span API. It does not simulate typing in Acrobat's UI.

## Interpreting results

The independent examples cover plain text, color, size, alignment, spacing
between words, underline and strikeout. PDF 2.0 adds double, word, double-word
and combined underline/strikeout. Other fields only have round-trip evidence.
Comparisons normalize line endings and nonbreaking spaces in plain text.
The probes check selected properties, not all CSS cascade rules.

Missing inputs, broken controls, independent mismatches and stale edited
appearances fail the run. Loss of tested markup in the Acrobat read or edit
path is a compatibility finding recorded in `results.tsv`. An unchanged
appearance can mask a changed rich value. Inspect `objects.json` for XHTML,
style and appearance hashes. Raster checks use Poppler at 144 dpi, not a
screenshot of Acrobat. Compare each producer to its own plain control because
the fonts differ. Check the per-stage renderer logs for substituted fonts
before interpreting marker shapes. A changed image alone does not establish
correct shaping or complete conformance.

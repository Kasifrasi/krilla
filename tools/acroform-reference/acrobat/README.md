# AcroForm verification

Use synthetic files produced by this repository. Run from the repository root.
Keep the original and the Acrobat-saved copy separate. The scripts do not need
a change to Acrobat's security preferences.

| Scope | Command or entry point |
| --- | --- |
| [Rich text, independent Acrobat fields and editing](rich_text/README.md) | `python tools/acroform-reference/acrobat/rich_text/run.py` |
| Rust capture, PDFBox, veraPDF and writer audit | `python tools/acroform-reference/acrobat/editions/suite.py --without-adobe` |
| The same checks with live Acrobat references | `python tools/acroform-reference/acrobat/editions/suite.py` |
| Include editing, saving, reopening and negative controls | `python tools/acroform-reference/acrobat/editions/suite.py --roundtrip` |
| Check individual comparison IDs | [Provision suite](coverage/README.md) with the full capture's `rust.log` |
| Supplementary browser and PDFium checks | [Viewer checks](roundtrip/README.md#independent-tests) |

The [edition runner](editions/README.md) supports filters by version and ISO
section. Complete captures have a separate [writer report](../writer-audit/README.md).
The [roundtrip suite](roundtrip/README.md) tests live values and saved drawings,
including a deliberately stale currency widget. Generated reports and PDFs stay
under `target`. The JavaScript console examples and the Windows automation
adapters serve different purposes. Only run the documented console examples
inside Acrobat.

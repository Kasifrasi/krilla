# Field inheritance and independent checks

The structural verifier checks Krilla's generated PDFs with pypdf. It reads
the original dictionaries and decoded content streams without executing
PDF actions. It checks a subset of the output contract. It cannot certify
an ISO profile, judge rendered pixels or replace the Arlington checker.

Run both checks on the complete snapshot directory. Keep their results
separate. No filenames or rules are excluded.

```sh
STORE=1 cargo test --locked --workspace
python3 tools/acroform-reference/verify-structure.py store/snapshots/*.pdf
arlington-pdf-model-checker --format text -v --loglevel 0 store/snapshots/*.pdf
```

## Document and field defaults

ISO 32000-1 §§12.7.2 and 12.7.3.1–3 distinguish the document default
(Table 218) from required inheritable entries for variable text (Table 222).
A field's parent chain does not include the AcroForm dictionary. The
relationship between those rules is under discussion in
[PDF Association issue 591](https://github.com/pdf-association/pdf-issues/issues/591).

Previously `inheritance_A4.pdf` supplied its editing appearance only on
AcroForm. Arlington reported six objects across the FieldTx-DA-7 and
AnnotWidgetFieldTx-DA-7 rules. The verifier independently found that no
field ancestor supplied /DA. Krilla now also writes the default at the
first typed text or choice group. Without such an ancestor, a variable
field receives its own /DA. A local override wins. The two copies in the
nested fixture refer to the same editing font in /DR.

The verifier checks /Parent links and resolves /FT, /Ff and /DA along the
field tree. It requires a usable Tf with a font in /DR and allows size
zero. Removing the group's /DA must fail even with a document default.
The regenerated fixture passed Arlington 2.0 and veraPDF PDF/A-4.

## Remaining findings

The rule descriptions below refer to veraPDF Arlington CLI 1.31.39,
`org/verapdf/pdfa/validation/ARLINGTON*.xml` in the CLI JAR. The corresponding
[Arlington TSV model](https://github.com/pdf-association/arlington-pdf-model/tree/cdc485e4238c55bbd6204f6fda31997245d54b71/tsv)
also helps distinguish model choices from generated predicate behaviour.

| Finding | Evidence and independent check |
| --- | --- |
| FieldBtn and AnnotWidgetFieldBtn /DA rule 7 | The rule requires /DA for buttons unconditionally. ISO 32000-1 §§12.5.5, 12.7.3.3 and 12.7.4.2 distinguish state drawings from variable text. These buttons have static artwork. The verifier checks the selected /AS, normal, rollover and down states, a Form XObject per supplied state, both on and off choices on toggles, and the absence of variable /Tx sections. Whether buttons require /DA remains disputed in [issue 323](https://github.com/pdf-association/pdf-issues/issues/323) and [issue 394](https://github.com/pdf-association/pdf-issues/issues/394). [Issue 318](https://github.com/pdf-association/pdf-issues/issues/318) concerns the string type. These results do not settle the broader question. |
| ActionHide-T-StringText-9 and ArrayOfActionHideAnnotsEntry-StringText-9 | In the CLI JAR, `GFAActionHide.getTIsFieldName` and `GFAArrayOfActionHideAnnotsEntry.getIsFieldName` reject strings containing a period. ISO 32000-1 §12.6.4.10 Table 210 specifies fully qualified names, which use periods per §12.7.3.2. The verifier resolves each name against the field tree and page widgets, following /Next chains. In `hide_sequence.pdf`, the single target is form.value and the array targets are form.apply and form.value. The latter field owns two widgets. |
| AddActionCatalog-1 | The allowlist contains DC instead of WC. ISO 32000-1 §12.6.3 Table 197 specifies WC. PDFBox's PDDocumentCatalogAdditionalActions.getWC also reads WC. The verifier checks the key and script payload of every catalog event. Three lifecycle fixtures each supply WC, WS, DS, WP and DP. |
| Metadata-1 | The separate PDF/A-4f custom XMP fixture puts /AF on the metadata stream to associate a RELAX NG schema. The checker omits /AF from the metadata key list. This finding lies outside the form verifier's scope and remains visible in the complete run. |

## Reproduced results

The initial 309-file run had 24 PDFs with deviations. Twenty had button
reports, including the Hide example. Three were lifecycle examples and one
was the inheritance example. A full run added nine older fixtures, including
eight with button reports and the metadata example. With the regenerated
inheritance PDF, the unmodified checker returned exit code 1, reporting
**286 passes and 32 PDFs with deviations** among 318. These counts describe
the tested corpus and are never used as acceptance criteria.

On that same set, pypdf 6.21.4 checked 181 variable field dictionaries,
68 button widgets, 16 catalog events and three Hide targets. Negative
in-memory probes removed the inherited /DA and a current button state,
substituted /DC, and broke single and array Hide targets. All five failed
the independent check as intended.

The expanded suite includes 343 PDFs. An unfiltered run on this suite
reported **308 passes and 35 PDFs with deviations**. The three additional
button reports concern the two icon fixtures and repeated_UA2. The independent
verifier checked all 343 files including 202 variable dictionaries, 72 button
widgets, 3 Hide targets and 16 catalog events.

Strict pdfcpu at ba722cec rejected four fields without widgets for a missing
/Rect in inheritance_A4, nested_actions, unsigned_signature_A4 and
rich_text_long. These are named terminal fields with no annotation. See ISO
32000-1 §12.7.1. Retain the data fields without synthesizing page annotations.
An isolated validator experiment distinguished such fields from widgets and
accepted all 343 files. It does not change pdfcpu or the checker used by CI.

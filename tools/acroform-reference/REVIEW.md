# AcroForm review and proposed patch order

These are proposed review units on the fork. Each unit should include its
Rust tests and diagnostic documentation. Keep Java, Python and browser
comparisons as independent verification. Never run untrusted PDF scripts.

| Order | Area | Main invariant and tests under tests/src/form |
| --- | --- | --- |
| 1 | Field tree and references | Resolve names and reject missing widgets before writing pages. Check merged and separate layouts in fields, inheritance, preflight and signature. |
| 2 | Button and choice state | Use the same widget order in /Kids, state names and /Opt. Keep reset distinct from current state. Test button_values, radio_states and values. |
| 3 | Appearance and resources | Separate the full editing font from drawing. Reuse shaped runs for measurement and painting. Test fallback, embedded_font, styles and widget_options. |
| 4 | Native actions and events | Validate each target and every member of /Next. Keep page, field and widget triggers separate. Test activation, sequences, targets and lifecycle. |
| 5 | Scripts and calculation order | Keep native actions independent of optional helpers. Validate indirect field references after grouping. Test actions, choice_actions, helpers, reset and selection. |
| 6 | Consumers | Pin both crates to the same revision. Exercise mixed calculation order, shared dropdown consistency, diagnostics and saved copies independently in the consumer. |

## API and implementation review

- Review exhaustive downstream matches on Action, SubmissionFormat, FormFont,
  Accessibility, KrillaError and ValidationError. BorderStyle and WidgetActions
  are new relative to the fork base. Use struct update syntax with Default for omitted entries. Decide
  on the appropriate release boundary before publishing.
- FieldGroup still accepts existing struct literals. Defaults are keyed by
  qualified group name. The closest /Ff replaces the entire inherited mask.
  /V and /DV resolve independently for text, choices, checkboxes and radio
  groups. Use checkbox_inherited for a checkbox without explicit local values.
  For indexed buttons the inherited value is the PDF state name. Choice groups
  use export strings. Ambiguous exports require explicit local indices.
  Typed groups can override document /DA and /Q. Verify /MaxLen before
  drawing combs. Without a document or group style, the first typed group
  reuses a descendant's resolved editing font. Leaf styles remain independent.
- For one placement, HideAction::widget takes a zero-based page and a page-local
  annotation name. Check /T against the actual /Annots reference, including
  forward references and merged widgets. HideAction::new targets whole fields.
- Native page events and /Next chains share the action writer. A field event
  always starts with JavaScript. FileSelect, ImportData and SubmitForm only
  encode instructions. Check URI escaping, data-format flags and PDF versions.
  Explicit catalog requirements are opt-in and prohibited under PDF/A.
  PDF 2.0 handler names must resolve to registered document scripts. Check
  forward references and penalty bounds. A version name and an extension
  dictionary are mutually exclusive. Group levels by developer prefix and
  keep the entries direct. Check the [Table 49 URL correction](https://pdf-issues.pdfa.org/32000-2-2020/clause07.html#7123-developer-extensions-dictionary).
  The caller supplies registered prefixes and authoritative version data.
- Named pages stay in the page tree. Hidden templates have no /Parent, /B,
  visible index or structure tags. Their widgets participate in the ordinary
  field tree. Verify shared /Kids order and /P links to both kinds of owner.
  Keep page /AA separate from widget /AA. PDF/A rejects either kind of page
  action. A reader instantiates the template and may rename the fields.
- A custom shared checkbox state and indexed per-widget export text have
  different semantics. Reject their combination. For /Opt, use separate
  widgets and resolve index names after registration. For partial rollover
  or down artwork, retain both states by reusing the normal drawing.
- Signature fields remain unsigned. Check /SigFlags, lock targets and the
  PDF 2.0 permission level. Do not claim AppendOnly or actual enforcement.
  Check legacy encodings independently from digest choices. Signature policy
  OIDs are distinct from certificate policies. The hash algorithm entry in
  ISO 32000-2 Table 238 points to subfilters in Table 260. This reference
  also appears in the Arlington list of possible values. The writer accepts
  an explicit PDF name agreed with the signing application and raw digest
  bytes as a pair. It does not choose an algorithm from /DigestMethod, check
  the policy hash, or claim interoperability for a specific spelling.
  Replacing the policy must discard the previous digest.
- With simple-text, automatic layout uses explicit fallback fonts and bidi
  runs. The editing font in /DA remains primary. Check strict glyph coverage
  separately. FontSize::Auto retains a zero editing size.
- Generated helper programs quote literals. Arbitrary trusted source is
  opaque. The library has no viewer, JavaScript runtime or network transport.

## Extended forms and verification

- Review [field inheritance and validator discrepancies](STRUCTURE.md)
  separately from [keyboard checks](ACCESSIBILITY.md). The latter exercise
  focus and role queries. Spoken output and physical prints remain untested.
- Review [ECMAScript helpers](ECMASCRIPT.md) with the tests in form/ecma.rs
  and the isolated Node.js harness. Only the generated programs are run in
  the harness. A PDF reader supplies the document, field, event and util APIs.
- The rich_text tests cover structured paragraphs, RGB spans, underline and
  strikeout, face selection, ordered families, size, baseline and alignment.
  Compare /RV, /V, /DS and /AP together. Long values use UTF-16BE
  streams. Check fixed margins and tracking against the normal appearance and
  preserve plain list markers only in the fallback and drawing. Arbitrary
  XHTML and CSS imports are outside this subset.
- In signature.rs verify that an unsigned placeholder, optional /SV constraints
  and /Lock are independent. Check the separate /SV, /Cert and /TimeStamp
  flag sets and version gates. Certificate bytes are opaque to the writer.
- In widget_options.rs check icon references in the same /MK as the caption.
  Manual icons need matching authored appearances. The icon-only constructor
  reuses its stream. PDF/A still rejects conditional appearances.
  For /OC check shared group references, membership policies, /Order and
  /OFF. The named configuration controls widget visibility from PDF 1.5.
  Annotation flags still apply. Layer expressions are outside this API.
- Embedded editing fonts now include TrueType collection faces and static
  instances of variable TrueType and CFF2. Instancing preserves the glyphs
  and Unicode mapping but drops advanced layout tables. PDF 1.6 and later allow
  complete static OpenType CFF1 faces. Check stable IDs and Unicode mappings
  even for unused characters. No-subsetting rights preclude instancing and
  rekeying but allow an unchanged name-keyed or identity CFF1 program.
- PDF/UA-2 is experimental. See tests/src/validate/ua2.rs and the positive and
  negative veraPDF checks. Full ISO 32005 containment and human assessment
  remain separate from this profile's form checks.

## Choice inheritance across readers

A PDFBox 3.0.8 comparison used two editable comboboxes in separate PDFs.
Each had the same options, two widgets and the same initial label. With /V
(EUR) and /DV (CHF) on the parent, PDField.getInheritableAttribute resolved
both strings, while PDChoice.getValue and getDefaultValue returned empty
lists. With the two entries on the leaf, those public methods returned EUR
and CHF. Poppler rendered both placements with the expected label in both
files. For consumers relying on these accessors, set the two values on the
leaf. Keep inheritance opt-in and avoid copying values to every child.

## PDF 2.0 acceptance items

The [EC3 index](requirements-2.0.tsv) compares PDF 2.0 with the same
Rust revision as the manual review. Preserve the existing PDF 1.7
behavior when considering a version-specific correction.

1. **SG25, 12.7.5.5, p. 544.** Create one unsigned signature field and
   attach one widget on each of two pages. For each of `MergeSingle` and
   `Separate`, finalization succeeded and the field had two children,
   each pointing back to that field. PDF 2.0 limits a signature field to
   one annotation. Validate after collecting placements. Check zero and
   one placement, reject two, and retain multiple widgets on other field
   types. A visual copy of a signature is not another signature widget.
2. **TX30, Table 228, p. 533.** All three rich fields in the synthetic
   PDF 2.0 sample had a prefixed producer identifier in RV. The optional
   [XFA 3.3 API version](https://pdfa.org/norm-refs/XFA-3_3.pdf#page=1223)
   uses dot-separated numbers. Omit the attribute for PDF 2.0 or encode
   a numeric identifier. PDF 1.7 Table 224 has a different rule. The
   XFA namespace question below is specific to the older table.
3. **AC19, Table 239 and 7.11.5.** The escaping helper accepts an
   unterminated bracket in an HTTP host. Its current checks do not replace
   structural URL validation. No request was sent.

Other questions for human review are NoToggleToOff without widgets,
the correspondence between V and AS for individually indexed checkbox
placements, and the algorithm-name cross-reference from Table 238 to
Table 260. The latter lists signature subfilters, not an unambiguous
mapping to policy digest names. These are separate from TR21 and TX21.

## Manual review findings

The following observations refer to `96cc140` compared with `b9351b2`.
They are review items, independent of the passing workspace tests.

| Priority | What to reproduce | Code and decision |
| --- | --- | --- |
| Medium | A radio group without widgets and with NoToggleToOff can have both V and DV equal to Off. Reproduced in PDF 1.7 and 2.0. | [validate_states](../../crates/krilla/src/interactive/form.rs) returns before checking the selection. Decide whether to reject this combination. See T226 and BT05. |
| Medium | With the same script body, changing the catalog from a named script to an opening action can leave the file IDs unchanged. Changing only initial layer visibility does so too. | [ChunkContainer](../../crates/krilla/src/chunk_container.rs) hashes before writing the catalog. This ordering predates the branch. Review identity inputs separately from AcroForm conformance. |
| Medium | The choice-label helper falls back to export strings when a simulated field returns the same selection in a different order than its indices. | [calculate_choice_labels](../../crates/krilla/src/interactive/form/selection.rs) compares positional pairs. Check inherited multi-select values with a duplicate-aware comparison. This result is from an isolated script probe, not a viewer test. |
| Low | A hidden zero-size signature with explicit zero border width fails where the default border succeeds. Both widget layouts reproduce it. | [WidgetStyle](../../crates/krilla/src/interactive/annotation/style.rs) checks available space even for a zero-width border. See SG06. |
| Review | The XFA namespace URI in the older table and its example differ by a trailing slash. | [xml](../../crates/krilla/src/interactive/form/rich_text.rs) uses the example spelling. Check T224.xmlns against consumers and the intended grammar. |

### Fit with the existing crate

The typed constructors, builder methods, version checks, serialization
context and central validation follow the existing design. Keep the
following moves separate from behavioral changes so reviewers can compare
the output before and after each move.

1. Existing directories with Rust submodules in the baseline generally use
   `mod.rs`. The branch uses a sibling module file and directory for
   interactive/{form,action,annotation}, form/appearance, text/cid and
   document. This is valid Rust. Decide on consistency before moving files
   and preserve public paths and both maps.
2. Extract `kind` and `variable_text` from the large form module. Move
   `prepare_fields` out of choices.rs into a private preflight module.
   Review the order of ownership checks and expensive appearance work.
3. Review the second script representation in WidgetAction and move shared
   literal escaping closer to Action. Keep the Node fixture inside the
   packaged crate but outside src when moving tests.
4. Isolate the ordinary page font behavior in text/cid.rs in review.
   License restrictions and full embedding can affect PDFs without forms.
   Review PDF/UA-2 separately using the documented limits of Accessibility::UA2.

## Scope of further acceptance

Desktop reader comparisons are deferred. Use the paired choice export
string for /V and /DV (TX21). Keep group handlers as per-event defaults on
eligible terminal fields and omit signature event handlers (TR21 and TR26).
Existing PDF editing, cryptographic signing, XFA and executing actions are
outside the writer's scope.

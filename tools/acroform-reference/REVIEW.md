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

- Review exhaustive downstream matches on Action, BorderStyle, SubmissionFormat,
  KrillaError and ValidationError. WidgetActions gained four page-event
  fields. Use struct update syntax with Default for omitted entries. Decide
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

## Scope of further acceptance

Desktop reader comparisons are deferred. Use the paired choice export
string for /V and /DV (TX21). Keep group handlers as per-event defaults on
eligible terminal fields and omit signature event handlers (TR21 and TR26).
Existing PDF editing, cryptographic signing, XFA and executing actions are
outside the writer's scope.

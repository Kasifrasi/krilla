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
  /V and /DV inheritance currently covers text. Local explicit values win.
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
- A custom shared checkbox state and indexed per-widget export text have
  different semantics. Reject their combination. For /Opt, use separate
  widgets and resolve index names after registration. For partial rollover
  or down artwork, retain both states by reusing the normal drawing.
- Signature fields remain unsigned. Check /SigFlags, lock targets and the
  PDF 2.0 permission level. Do not claim AppendOnly or actual enforcement.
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
  strikeout. Check /RV, /V, /DS and /AP together. Long values use UTF-16BE
  streams. Arbitrary XHTML and CSS imports are outside this subset.
- In signature.rs verify that an unsigned placeholder, optional /SV constraints
  and /Lock are independent. Check the separate /SV, /Cert and /TimeStamp
  flag sets and version gates. Certificate bytes are opaque to the writer.
- In widget_options.rs check icon references in the same /MK as the caption.
  Manual icons need matching authored appearances. The icon-only constructor
  reuses its stream. PDF/A still rejects conditional appearances.
- Embedded editing fonts now include TrueType collection faces and static
  instances of variable TrueType and CFF2. Instancing preserves the glyphs
  and Unicode mapping but drops advanced layout tables. Static CFF1 and
  instancing fonts with a no-subsetting restriction remain unsupported.
- PDF/UA-2 is experimental. See tests/src/validate/ua2.rs and the positive and
  negative veraPDF checks. Full ISO 32005 containment and human assessment
  remain separate from this profile's form checks.

## Scope of further acceptance

Desktop reader comparisons are deferred. Keep the paired choice interpretation
for PDF 1.7 under review without adapting field values to a particular reader.
Existing PDF editing, cryptographic signing, XFA and executing actions are
outside the writer's scope.

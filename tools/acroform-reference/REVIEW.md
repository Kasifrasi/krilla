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

- Review new public enum variants in Action, KrillaError and ValidationError
  against exhaustive downstream matches. WidgetActions gained four page-event
  fields. Use struct update syntax with Default for omitted entries. Decide
  on the appropriate release boundary before publishing.
- FieldGroup still accepts existing struct literals. Defaults are keyed by
  qualified group name. The closest /Ff replaces the entire inherited mask.
  /V and /DV inheritance currently covers text. Local explicit values win.
  Document /DA and /Q supply defaults for variable text.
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

## Remaining acceptance

1. Reproduce [selection](CHOICE_EVENTS.md), [reset](RESETS.md) and
   [multiplacement](VIEWER_CHECKS.md) edits in desktop Acrobat Reader and
   Edge. Include a focused edit, a committed edit and scripts disabled.
   Inspect /V, /DV, /I, /AS and every normal appearance in a fresh process.
2. Keep the paired choice interpretation for PDF 1.7 under review. Do not
   change export values to compensate for a particular viewer. Use unique
   single-string options where possible.
3. Check printed pages on paper and keyboard navigation with a screen
   reader. Record the OS, viewer and assistive technology versions, tab
   order, field names, announced value and page visibility. A conforming
   file alone cannot establish this behavior.
4. Review optional follow-ups separately, including rich text, signature
   seed values, button icons, additional editing font formats, PDF/UA-2 and
   further ECMAScript methods. Existing PDF editing, cryptographic signing,
   XFA and executing actions are outside this writer's test scope.

# AcroForm field actions and calculation order

## Completed groundwork

- [x] Map field triggers, widget actions, JavaScript actions and calculation order to the relevant ISO 32000-1 clauses. Record the official PDF 2.0 and errata sources.
- [x] Review the PDFBox 3.0.8 example and field tests. Record which cases need independent assertions.
- [x] Verify that Krilla's pinned `pdf-writer` revision can encode the four field triggers and the ordered array of field references.
- [x] Generate and reload merged and split field/widget fixtures with PDFBox. Check scripts and resolve both entries in `/CO` in order. See the [fixture and source notes](README.md).

## Design and test planning

- [ ] Cross-check the corresponding PDF 2.0 clauses and errata. Record when `/CO` is required and which selected PDF/A and PDF/UA profiles constrain actions.
- [x] Sketch a minimal Rust call site for the reference form. Show how callers attach `/K`, `/F`, `/V` and `/C` to a field, attach a focus action to a widget and specify calculation order independently of field-tree order.
- [x] Trace how a field gets its PDF reference. Decide how the API identifies fields inside groups and handles an unknown field, a repeated entry or an omitted calculation order.
- [x] Specify snapshot expectations for a field without actions, a field with one widget, and a field with two widgets. Include coexistence with existing widget actions and the expected validation outcome for each supported profile.
- [x] Select an anonymized MyAutomationSuite calculation chain. Record input, intermediate value, stored result and formatted display value.
- [x] Prepare a reader test sheet for Acrobat, Edge and PDF.js. For each reader record version, JavaScript setting, input, and observed result on commit and after reopening.

## Implementation and verification backlog

- [x] Add the agreed field and widget APIs and serialize actions through the existing writer. Resolve `/CO` to ordered, indirect field references.
- [x] Add the agreed Rust tests in `tests/src/form.rs`. Generate the equivalent Krilla PDF and run the optional PDFBox verifier against it.
- [x] Run the five-language regression through the generator adapter and PDFBox sidecar. Verify values and appearances separately in the [reader checks](IMPLEMENTATION_PLAN.md#reader-checklist).
- [ ] Repeat in the desktop application and complete the Edge and Acrobat Reader checks. For the minimal fixture, changing quantity from 2 to 3 should give subtotal 6, stored total 7 and displayed total `[7]`.
- [ ] Summarize the normative clauses, PDFBox comparison and observed reader behavior in the upstream PR.

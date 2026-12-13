# Keyboard navigation and field names

## Results

Firefox 153.0 with its built-in PDF viewer, PDF scripting disabled,
Playwright 1.62.1, Linux, headless. These are focus observations and
Playwright role queries. Spoken output remains unverified.

| Tagged fixture | Keyboard observation | Playwright role and name |
| --- | --- | --- |
| automatic_UA1 | Focused the single text box | Empty name. Its enclosing section had the title Amount. |
| repeated_UA1 | Both text boxes reached in both directions | Both unnamed despite Currency in the shared field's /TU |
| alt_widgets_UA1 | Both checkboxes reached in both directions | Both unnamed. Each enclosing region had the name I agree, matching the corresponding Form tag's /Alt. |
| Synthetic Typst examples in German, English, Spanish, French and Portuguese | All 25 editable controls reached in order, then in reverse, in each file | All 12 text boxes and 13 combo boxes in each file had empty names in the role queries. |

In each Typst file the order was quantity then currency for rows 1–6 on
page one, then the same pattern for rows 7–12 and the final currency on
page two. The 13 calculated amounts were skipped. A page container could
receive intermediate focus. The test focuses the first input directly
and tracks individual widget IDs across Tab and Shift+Tab. It does not
test entry from the toolbar, exit after the final control, continuous
reading order or speech.

For all five files, pypdf found /Tabs /S on both pages, /Marked true,
localized /TU strings and one currency field with 13 children. For example,
the German file has Menge, Betrag, Währung and Gesamtsumme. The visible
labels in the first row appeared as separate groups in Playwright's
ARIA snapshot. A role query on the control can miss context conveyed
through a group. Evaluate actual announcements before drawing conclusions
about any screen reader or attributing a problem to the PDF writer.

## Reproduce the keyboard test

Use only the synthetic fixtures. Install Playwright and its Firefox
build. From the Krilla checkout run the following commands.

```sh
STORE=1 cargo test --locked -p tests validate::forms::
node tools/acroform-reference/verify-keyboard.cjs store/snapshots
```

For the additional Typst checks, use a checkout with the native form
extensions, a matching CLI and pypdf. Set TYPST to the checkout path.

```sh
python3 "$TYPST/tools/acroform/check-example.py" "$TYPST/target/debug/typst" \
    --pdf-standard ua-1 --out example-ua
node tools/acroform-reference/verify-keyboard.cjs store/snapshots example-ua
```

Navigation errors fail the test. The script prints exact name matches
and empty names separately so improvements in a viewer remain visible.
A successful exit alone does not establish accessible naming.

## Pending desktop check

The test host denied creation of Unix domain sockets with EPERM.
Both Xvfb and the session D-Bus failed to start, blocking an Orca
48.1 session. No speech or AT-SPI events were obtained. The host also
exposed no local CUPS socket or USB/parallel printer device. No physical
print job was submitted.

To complete the speech check on a Linux desktop, use an isolated session
with a working AT-SPI bus and speech output. Start Orca and confirm it
announces a known labeled control first. The following optional command
opens Firefox visibly and slows the keyboard sequence for observation.

```sh
node tools/acroform-reference/verify-keyboard.cjs store/snapshots example-ua --headed
```

Repeat manually if announcements overlap. Record Orca and browser
versions, language, interaction mode, spoken label, role, value and
checkbox state. Compare the first and last currency controls, crossing
the page boundary in both directions. In browse mode, check whether
each quantity is distinguishable by row and whether the read-only line
amounts and grand total are available. Record skipped, repeated or
ambiguous announcements separately. Avoid recording unrelated desktop
content. Screen reader output and PDF/UA validation are independent
checks.

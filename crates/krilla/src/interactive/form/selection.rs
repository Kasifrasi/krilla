use super::format::literal;
use crate::action::JavaScriptAction;
use crate::error::{KrillaError, KrillaResult};

impl JavaScriptAction {
    /// Capitalize ASCII letters in newly typed or pasted codes. Attach to the
    /// keystroke event of a text field or editable combo box. The reader
    /// merges the change into the selected text range.
    ///
    /// Leave option selections with an export value, clipped input, deletions
    /// and final commits alone. This is an input aid, not a validation rule.
    /// A reader may omit changeEx or disable editable combo boxes.
    pub fn keystroke_uppercase_ascii() -> KrillaResult<Self> {
        Self::new(concat!(
            "if (!event.willCommit && !event.fieldFull && !event.changeEx && ",
            r#"typeof event.change === "string" && event.change.length) "#,
            "event.change = event.change.replace(/[a-z]/g, function (c) { return c.toUpperCase(); });",
        ))
    }

    /// Calculate a text field from the display labels of a choice field.
    ///
    /// Supply the fully qualified name of a list or combo box. Krilla checks
    /// that it names a choice field when exporting the calculation. Include the
    /// destination field in the [calculation order](crate::Document::set_calculation_order).
    ///
    /// Multiple labels are joined in selection-index order. A free combo
    /// entry is copied literally. Supply an initial result separately and
    /// prefer unique option exports because some readers cannot disambiguate
    /// options sharing an export value.
    pub fn calculate_choice_labels(field: &str, separator: &str) -> KrillaResult<Self> {
        if field.is_empty() {
            return Err(KrillaError::InvalidScriptArgument(
                "expected a nonempty choice field name",
            ));
        }
        // Never pass -1 to getItemAt. Readers can use it for the last item.
        // Compare export counts, since a reader can return values in a
        // different order. Prefix keys to avoid Object prototype names.
        let mut action = Self::new(format!(
            r#"event.value = (function (f) {{
  if (!f || !f.numItems) return f && f.value != null ? String(f.value) : "";
  var selected = f.currentValueIndices, values = f.value, labels = [];
  if (typeof selected === "number") selected = [selected];
  if (values == null) return "";
  if (typeof values !== "object") values = [values];
  var separator = {separator};
  if (!selected || selected.length !== values.length) return values.join(separator);
  var counts = {{}}, key, i;
  for (i = 0; i < values.length; i++) {{
    key = "$" + String(values[i]);
    counts[key] = (counts[key] || 0) + 1;
  }}
  for (i = 0; i < selected.length; i++) {{
    var index = selected[i];
    if (typeof index !== "number" || index % 1 !== 0 || index < 0 || index >= f.numItems)
      return values.join(separator);
    key = "$" + String(f.getItemAt(index, true));
    if (!counts[key]) return values.join(separator);
    counts[key]--;
    labels.push(f.getItemAt(index, false));
  }}
  return labels.join(separator);
}})(this.getField({field}));"#,
            field = literal(field),
            separator = literal(separator),
        ))?;
        action.operands = vec![field.to_owned()].into_boxed_slice();
        action.operand_kind = crate::action::OperandKind::Choice;
        Ok(action)
    }
}

impl JavaScriptAction {
    /// Allow up to `limit` ASCII digits, counting the replacement text only
    /// once. Attach to a text field's keystroke action. Empty input and
    /// deletion are allowed. A final commit checks the entire value. If the
    /// reader omits selection offsets, defer the length check until commit.
    pub fn keystroke_digits(limit: u32) -> KrillaResult<Self> {
        if limit == 0 {
            return Err(KrillaError::InvalidScriptArgument(
                "expected a positive digit limit",
            ));
        }
        Self::new(format!(
            r#"(function (e) {{
  var value = e.value == null ? "" : String(e.value);
  if (!e.willCommit) {{
    if (typeof e.change !== "string" || e.change === "") return;
    if (/[^0-9]/.test(e.change)) {{ e.rc = false; return; }}
    var start = e.selStart, end = e.selEnd;
    if (typeof start !== "number" || typeof end !== "number" ||
        start < 0 || start > end || end > value.length) return;
    value = value.slice(0, start) + e.change + value.slice(end);
  }}
  if (value.length > {limit} || /[^0-9]/.test(value)) e.rc = false;
}})(event);"#
        ))
    }
}

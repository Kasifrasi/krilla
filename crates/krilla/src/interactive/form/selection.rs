use super::format::literal;
use super::*;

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
    /// that the name exists when exporting the calculation. Include the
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
        // Match indices with the stored exports before using their labels.
        let mut action = Self::new(format!(
            r#"event.value = (function (f) {{
  if (!f || !f.numItems) return f && f.value != null ? String(f.value) : "";
  var selected = f.currentValueIndices, values = f.value, labels = [];
  if (typeof selected === "number") selected = [selected];
  if (values == null) return "";
  if (typeof values !== "object") values = [values];
  for (var i = 0; i < values.length; i++) {{
    var index = selected && selected[i], value = String(values[i]);
    if (typeof index === "number" && index >= 0 && index < f.numItems &&
        String(f.getItemAt(index, true)) === value)
      value = f.getItemAt(index, false);
    labels.push(value);
  }}
  return labels.join({separator});
}})(this.getField({field}));"#,
            field = literal(field),
            separator = literal(separator),
        ))?;
        action.operands = vec![field.to_owned()].into_boxed_slice();
        Ok(action)
    }
}

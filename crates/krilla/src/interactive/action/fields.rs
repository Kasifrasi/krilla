//! Typed helpers for named fields and form calculations.

use super::{JavaScriptAction, OperandKind};
use crate::annotation::Visibility;
use crate::error::{KrillaError, KrillaResult};
use crate::form::{format::literal, FieldTarget};

impl OperandKind {
    pub(super) fn check(self, target: FieldTarget) -> KrillaResult<()> {
        use KrillaError::InvalidScriptArgument as Invalid;
        match (self, target) {
            (Self::Any, _) => Ok(()),
            (_, FieldTarget::Group) => Err(Invalid("expected a terminal field")),
            (Self::Terminal, _) => Ok(()),
            (Self::Choice, FieldTarget::Choice { .. }) => Ok(()),
            (
                Self::Selection { last, multiple },
                FieldTarget::Choice {
                    count,
                    multiple: allowed,
                },
            ) => {
                if last >= count {
                    return Err(Invalid("choice index outside the option list"));
                }
                if multiple && !allowed {
                    return Err(Invalid("field does not allow multiple selections"));
                }
                Ok(())
            }
            _ => Err(Invalid("expected a list or combo box")),
        }
    }
}

impl JavaScriptAction {
    /// Request keyboard focus on a terminal field. Use on user activation,
    /// for example a button press. The reader chooses the widget and may
    /// ignore this request. Avoid calling it in a focus or blur handler.
    pub fn focus_field(field: &str) -> KrillaResult<Self> {
        Self::for_field(
            field,
            r#"if (f && typeof f.setFocus === "function") f.setFocus();"#,
            OperandKind::Terminal,
        )
    }

    /// Update a field's tooltip in a scripting reader. Provide the initial
    /// [alternative name](crate::form::FormField::with_alt_name) separately.
    pub fn set_field_tooltip(field: &str, tooltip: &str) -> KrillaResult<Self> {
        Self::for_field(
            field,
            &format!("if (f) f.userName = {};", literal(tooltip)),
            OperandKind::Terminal,
        )
    }

    /// Ask the reader to allow or prevent edits to a field. This is a user
    /// interface preference and provides no protection against modification.
    pub fn set_field_read_only(field: &str, read_only: bool) -> KrillaResult<Self> {
        Self::for_field(
            field,
            &format!("if (f) f.readonly = {read_only};"),
            OperandKind::Terminal,
        )
    }

    /// Change whether a field requires a value before submission. This action
    /// never submits data. Set the initial field flag independently.
    pub fn set_field_required(field: &str, required: bool) -> KrillaResult<Self> {
        Self::for_field(
            field,
            &format!("if (f) f.required = {required};"),
            OperandKind::Terminal,
        )
    }

    /// Set display and print behavior for a field's widgets in a scripting
    /// reader. For native show/hide actions see [super::HideAction].
    pub fn set_field_visibility(field: &str, visibility: Visibility) -> KrillaResult<Self> {
        let mode = match visibility {
            Visibility::Visible => "visible",
            Visibility::Hidden => "hidden",
            Visibility::ScreenOnly => "noPrint",
            Visibility::PrintOnly => "noView",
        };
        Self::for_field(
            field,
            &format!(r#"if (f && typeof display !== "undefined") f.display = display.{mode};"#),
            OperandKind::Terminal,
        )
    }

    /// Select one or more options in a named choice field on user activation.
    /// These are zero-based **reader indices** in the final, possibly sorted
    /// PDF option list. Use distinct indices. The writer checks field type,
    /// option bounds and multi-selection support at document finish.
    pub fn select_choice_indices(field: &str, indices: &[usize]) -> KrillaResult<Self> {
        let mut indices = indices.to_vec();
        indices.sort_unstable();
        let Some(&last) = indices.last() else {
            return Err(KrillaError::InvalidScriptArgument("expected a selection"));
        };
        if indices.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(KrillaError::InvalidScriptArgument("repeated choice index"));
        }
        let multiple = indices.len() > 1;
        let selection = if multiple {
            format!("{indices:?}")
        } else {
            last.to_string()
        };
        Self::for_field(
            field,
            &format!("if (f && f.numItems > {last}) f.currentValueIndices = {selection};"),
            OperandKind::Selection { last, multiple },
        )
    }

    /// Calculate a list of required, unanswered fields in reader enumeration
    /// order. Use the tooltip when present, otherwise the field name. Skip
    /// the result field itself. An unchecked button, an empty selection or
    /// a blank string counts as missing. Zero counts as an answer.
    ///
    /// This is a hint for the user. It neither validates nor submits data.
    pub fn calculate_missing_required(separator: &str) -> KrillaResult<Self> {
        Self::new(format!(
            r#"event.value = (function (doc) {{
  var missing = [];
  for (var i = 0; i < doc.numFields; i++) {{
    var name = doc.getNthFieldName(i);
    if (!name || (event.target && event.target.name === name)) continue;
    var field = doc.getField(name);
    if (!field || !field.required) continue;
    var value = field.value;
    if (value == null || /^\s*$/.test(String(value)) ||
        ((field.type === "checkbox" || field.type === "radiobutton") && value === "Off"))
      missing.push(field.userName || name);
  }}
  return missing.join({});
}})(this);"#,
            literal(separator)
        ))
    }

    /// Sum canonical decimal amounts exactly in integer cents. Supply fully
    /// qualified terminal field names. Whitespace-only and blank values count
    /// as zero. Use a period as the decimal separator and at most two fraction
    /// digits. A malformed amount, an unavailable field or an intermediate
    /// sum outside the safe integer range leaves the result blank.
    ///
    /// The calculation writes a decimal string with two fraction digits to
    /// `event.value`. Register the result field in the
    /// [calculation order](crate::Document::set_calculation_order). Localized
    /// display strings belong in a separate format action.
    pub fn calculate_amount_sum(fields: &[&str]) -> KrillaResult<Self> {
        if fields.is_empty() || fields.iter().any(|name| name.is_empty()) {
            return Err(KrillaError::InvalidScriptArgument(
                "expected one or more nonempty field names",
            ));
        }
        let names = fields
            .iter()
            .map(|name| literal(name))
            .collect::<Vec<_>>()
            .join(", ");
        let mut action = Self::new(format!(
            r#"event.value = (function (doc, names) {{
  var total = 0, limit = 9007199254740991;
  for (var i = 0; i < names.length; i++) {{
    var field = doc.getField(names[i]);
    if (!field) return "";
    var value = field.value;
    if (value == null) continue;
    if (typeof value !== "string" && typeof value !== "number") return "";
    var text = String(value).replace(/^\s+|\s+$/g, "");
    if (!text) continue;
    var parts = /^([+-]?)([0-9]+)(?:\.([0-9]{{1,2}}))?$/.exec(text);
    if (!parts) return "";
    var cents = Number(parts[2] + ((parts[3] || "") + "00").slice(0, 2));
    if (cents > limit) return "";
    total += parts[1] === "-" ? -cents : cents;
    if (Math.abs(total) > limit) return "";
  }}
  var digits = "00" + Math.abs(total);
  return (total < 0 ? "-" : "") + digits.slice(0, -2).replace(/^0+(?=[0-9])/, "") + "." + digits.slice(-2);
}})(this, [{names}]);"#
        ))?;
        action.operands = fields.iter().map(|name| name.to_string()).collect();
        action.operand_kind = OperandKind::Terminal;
        Ok(action)
    }

    pub(super) fn for_field(field: &str, body: &str, kind: OperandKind) -> KrillaResult<Self> {
        if field.is_empty() {
            return Err(KrillaError::InvalidScriptArgument("expected a field name"));
        }
        let mut action = Self::new(format!(
            "(function (f) {{ {body} }})(this.getField({}));",
            literal(field)
        ))?;
        action.operands = Box::new([field.to_owned()]);
        action.operand_kind = kind;
        Ok(action)
    }
}

#[cfg(test)]
mod tests {
    use crate::action::{JavaScriptAction as Js, Script};
    use crate::annotation::Visibility;
    use crate::form::format::DateFormat;

    #[test]
    fn escaped_fields_and_masks() {
        let quoted = Js::set_field_tooltip("a\"b", "A\n€").unwrap();
        let Script::Inline(source) = quoted.script else {
            panic!()
        };
        assert!(source.contains(r#"f.userName = "A\u000a\u20ac""#));
        assert!(source.contains(r#"this.getField("a\"b")"#));
        assert_eq!(
            Js::keystroke_mask("AA-99"),
            Js::new(r#"AFSpecial_KeystrokeEx("AA-99");"#)
        );
    }

    // Only the typed helpers constructed below are executed. This test never
    // accepts script source or PDFs from the command line.
    #[test]
    #[ignore = "requires Node.js"]
    fn run_generated_helpers() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut node = Command::new("node")
            .arg("-")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = node.stdin.take().unwrap();
        writeln!(input, "'use strict'; const actions = {{}};").unwrap();
        let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
        for (name, action) in [
            ("focus", Js::focus_field("row.code")),
            ("tooltip", Js::set_field_tooltip("row.code", "A\n€")),
            ("required", Js::set_field_required("row.code", true)),
            ("lock", Js::set_field_read_only("row.code", true)),
            ("unlock", Js::set_field_read_only("row.code", false)),
            (
                "screen",
                Js::set_field_visibility("row.code", Visibility::ScreenOnly),
            ),
            (
                "print",
                Js::set_field_visibility("row.code", Visibility::PrintOnly),
            ),
            (
                "show",
                Js::set_field_visibility("row.code", Visibility::Visible),
            ),
            (
                "hide",
                Js::set_field_visibility("row.code", Visibility::Hidden),
            ),
            ("single", Js::select_choice_indices("row.combo", &[0])),
            ("labels", Js::calculate_choice_labels("row.list", " | ")),
            ("multi", Js::select_choice_indices("row.list", &[12, 2, 0])),
            ("missing", Js::calculate_missing_required(" • ")),
            ("sum", Js::calculate_amount_sum(&["a", "b"])),
            ("twelve", Js::calculate_amount_sum(&names)),
            (
                "date",
                Js::format_date_as(DateFormat::Iso, DateFormat::DayMonthYear),
            ),
            ("mask", Js::format_mask("999-999")),
            ("edit", Js::keystroke_mask("999-999")),
            ("digits", Js::keystroke_digits(6)),
        ] {
            let Script::Inline(source) = action.unwrap().script else {
                panic!()
            };
            writeln!(input,"actions.{name} = function(event, util, display, AFSpecial_KeystrokeEx) {{\n{source}\n}};").unwrap();
        }
        input.write_all(include_bytes!("fields.tests.cjs")).unwrap();
        drop(input);
        assert!(node.wait().unwrap().success());
    }
}

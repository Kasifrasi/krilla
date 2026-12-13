//! Typed actions for the reader's document and application objects.
use std::collections::HashSet;

use super::{JavaScriptAction, KrillaError, KrillaResult, Script, SerializeContext};
use crate::form::format::literal;

impl JavaScriptAction {
    /// Ask the reader to recalculate in the document's
    /// [calculation order](crate::Document::set_calculation_order).
    /// Use a user-triggered action, not a calculation that calls itself.
    pub fn calculate_now() -> KrillaResult<Self> {
        Self::new("this.calculateNow();")
    }

    /// Ask a scripting reader to restore all fields to their defaults.
    /// For a native reset without JavaScript, see [super::ResetFormAction].
    pub fn reset_form() -> KrillaResult<Self> {
        Self::new("this.resetForm();")
    }

    /// Restore the specified fields or groups to their defaults.
    ///
    /// Supply nonempty, fully qualified names. At export, Krilla checks the
    /// final field tree and expands groups into terminal field names. A field
    /// is listed once even if multiple names or widgets refer to it.
    /// An empty list is an error. Use [Self::reset_form] to reset all fields.
    pub fn reset_fields(fields: &[&str]) -> KrillaResult<Self> {
        if fields.is_empty() || fields.iter().any(|name| name.is_empty()) {
            return Err(KrillaError::InvalidScriptArgument(
                "expected one or more nonempty field names",
            ));
        }
        Ok(Self {
            script: Script::ResetFields,
            operands: fields.iter().map(|name| name.to_string()).collect(),
        })
    }

    /// Copy the value of a named input into the calculation event's result.
    /// Use a fully qualified name and a terminal input with a scalar value.
    /// Unknown names and groups cause an export error. The reader determines
    /// the value type and can omit unavailable fields.
    pub fn copy_field_value(field: &str) -> KrillaResult<Self> {
        if field.is_empty() {
            return Err(KrillaError::InvalidScriptArgument("expected a field name"));
        }
        Ok(Self {
            script: Script::CopyFieldValue(field.into()),
            operands: Box::default(),
        })
    }

    /// Display a message on user activation, if the reader allows alerts.
    /// The message is quoted as data, not interpreted as script.
    pub fn alert(message: &str) -> KrillaResult<Self> {
        Self::new(format!("app.alert({});", literal(message)))
    }

    /// Display a message using named arguments. A reader may ignore the title
    /// or suppress the dialog. Do not rely on dialogs for required information.
    pub fn alert_with_title(message: &str, title: &str) -> KrillaResult<Self> {
        Self::new(format!(
            "app.alert({{cMsg: {}, cTitle: {}}});",
            literal(message),
            literal(title)
        ))
    }

    // Validate typed references for every script owner. Return a replacement
    // only when the script depends on the completed field tree.
    pub(crate) fn resolve(&self, sc: &SerializeContext) -> KrillaResult<Option<Self>> {
        sc.validate_action_fields(&self.operands)?;
        let fields = sc.action_field_names();
        match &self.script {
            Script::Inline(_) | Script::Stream(_) => return Ok(None),
            Script::CopyFieldValue(field) => {
                if !fields.contains(field) {
                    return Err(KrillaError::UnknownActionField(field.clone()));
                }
                let prefix = format!("{field}.");
                if fields.iter().any(|name| name.starts_with(&prefix)) {
                    return Err(KrillaError::InvalidScriptArgument(
                        "copy_field_value requires a terminal field",
                    ));
                }
                return Self::new(format!(
                    r#"(function (f) {{ if (f) event.value = f.value; }})(this.getField({}));"#,
                    literal(field)
                ))
                .map(Some);
            }
            Script::ResetFields => {}
        }
        let wanted: HashSet<_> = self.operands.iter().map(String::as_str).collect();
        // Every nonempty group has an immediate child. A prefix is a parent
        // only at a period boundary: "line" must never reset "line2".
        let groups: HashSet<_> = fields
            .iter()
            .filter_map(|name| name.rsplit_once('.').map(|(parent, _)| parent))
            .collect();
        let mut selected: Vec<_> = fields
            .iter()
            .map(String::as_str)
            .filter(|name| !groups.contains(name))
            .filter(|name| {
                wanted.contains(name)
                    || name
                        .match_indices('.')
                        .any(|(i, _)| wanted.contains(&name[..i]))
            })
            .collect();
        selected.sort_unstable();
        let names = selected
            .into_iter()
            .map(literal)
            .collect::<Vec<_>>()
            .join(", ");
        Self::new(format!("this.resetForm([{names}]);")).map(Some)
    }
}

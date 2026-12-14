//! Button state names and export text (ISO 32000-1, §12.7.4.2, Table 227).

use std::borrow::Cow;
use std::collections::HashSet;

use pdf_writer::types::FieldFlags;

use super::{FormField, PendingWidgets, WidgetLayout};
use crate::annotation::WidgetAnnotationKind;
use crate::error::{KrillaError, KrillaResult};
use crate::form::kind::{Checkbox, Radio};

impl<T> FormField<T> {
    fn check_exports(&mut self, count: usize) -> KrillaResult<()> {
        if count == 0 || count != self.annotations.len() {
            return Err(KrillaError::InvalidChoice(format!(
                "button {:?}: expected one export text per widget ({} widgets, {count} texts)",
                self.name,
                self.annotations.len()
            )));
        }
        // /Opt indexes /Kids, even when there is just one widget.
        self.widget_layout = Some(WidgetLayout::Separate);
        Ok(())
    }
}

impl Checkbox {
    pub(super) fn state_name(&self, selected: Option<usize>) -> Cow<'_, str> {
        match selected {
            None => Cow::Borrowed("Off"),
            Some(i) if self.export_values.is_some() => Cow::Owned(i.to_string()),
            Some(_) => Cow::Borrowed(self.on_name.as_deref().unwrap_or("Yes")),
        }
    }
}

impl FormField<Checkbox> {
    /// Set a shared on-state name for every copy of this checkbox. The default
    /// is `Yes`. Use a nonempty printable ASCII name other than `Off`.
    /// For Unicode text use [export values](Self::set_export_values) instead.
    pub fn set_on_name(&mut self, name: Option<String>) {
        self.kind.on_name = name;
    }

    /// Set the [on-state name](Self::set_on_name).
    pub fn with_on_name(mut self, name: Option<String>) -> Self {
        self.set_on_name(name);
        self
    }

    /// Set one export text per widget in registration order. Texts can repeat.
    /// This writes separate widgets with numbered states, even for one widget.
    /// A checked field initially selects the first widget. To select a different
    /// widget use [`Self::set_checked_index`]. For independent booleans create
    /// separate fields. Incompatible with [`Self::set_on_name`].
    pub fn set_export_values(&mut self, values: Option<Vec<String>>) {
        self.kind.export_values = values;
    }

    /// Set the [export texts](Self::set_export_values).
    pub fn with_export_values(mut self, values: Option<Vec<String>>) -> Self {
        self.set_export_values(values);
        self
    }

    /// Select a zero-based widget index when [export texts](Self::set_export_values)
    /// are present. Without export texts, index zero checks every copy.
    /// Use `None` to clear the field.
    pub fn set_checked_index(&mut self, index: Option<usize>) {
        self.kind.explicit_checked = true;
        self.kind.checked = index;
    }

    /// Select the [checked widget](Self::set_checked_index).
    pub fn with_checked_index(mut self, index: Option<usize>) -> Self {
        self.set_checked_index(index);
        self
    }

    /// Set the [widget index](Self::set_checked_index) restored by a reset.
    pub fn set_default_checked_index(&mut self, index: Option<usize>) {
        self.kind.explicit_default_checked = true;
        self.kind.default_checked = index;
    }

    /// Set the [widget index](Self::set_checked_index) restored by a reset.
    pub fn with_default_checked_index(mut self, index: Option<usize>) -> Self {
        self.set_default_checked_index(index);
        self
    }

    pub(super) fn prepare_states(&mut self, pending: &mut PendingWidgets<'_>) -> KrillaResult<()> {
        let invalid = |reason: &str| {
            KrillaError::InvalidChoice(format!("checkbox {:?}: {reason}", self.name))
        };
        let indexed = self.kind.export_values.is_some();
        if let Some(name) = &self.kind.on_name {
            if indexed {
                return Err(invalid(
                    "export texts require numbered states, not a custom on name",
                ));
            }
            if name.is_empty() || name == "Off" || !name.bytes().all(|b| (32..=126).contains(&b)) {
                return Err(invalid(
                    "expected a nonempty printable ASCII on name other than Off",
                ));
            }
        }
        let count = self.kind.export_values.as_ref().map_or(1, Vec::len);
        for index in [self.kind.checked, self.kind.default_checked]
            .into_iter()
            .flatten()
        {
            if index >= count {
                return Err(invalid(
                    "checked or reset index outside the available states",
                ));
            }
        }
        if indexed {
            self.check_exports(count)?;
        }
        for (i, id) in self.annotations.iter().enumerate() {
            let Some((_, WidgetAnnotationKind::DualState(widget))) = pending.get_mut(id) else {
                return Err(KrillaError::InvalidWidget("missing two-state widget"));
            };
            let on = self.kind.state_name(Some(i));
            let checked = self.kind.checked == Some(if indexed { i } else { 0 });
            if widget.on_state() != (on.as_ref(), checked) {
                widget.set_on_state(on.into_owned(), checked);
            }
        }
        Ok(())
    }
}

impl FormField<Radio> {
    /// Set one export text per widget in registration order. Texts may repeat
    /// or use Unicode. Use unique logical widget names for the current and
    /// reset values. The PDF stores numbered states in separate widgets.
    pub fn set_export_values(&mut self, values: Option<Vec<String>>) {
        self.kind.export_values = values;
    }

    /// Set the [export texts](Self::set_export_values).
    pub fn with_export_values(mut self, values: Option<Vec<String>>) -> Self {
        self.set_export_values(values);
        self
    }

    // Validate logical names first. Map each exactly once so that a logical
    // name like "1" cannot accidentally match a previously rewritten index.
    pub(super) fn prepare_exports(&mut self, pending: &mut PendingWidgets<'_>) -> KrillaResult<()> {
        let Some(values) = &self.kind.export_values else {
            return Ok(());
        };
        self.check_exports(values.len())?;
        let mut names = HashSet::new();
        let mut current = None;
        let mut default = None;
        for (i, id) in self.annotations.iter().enumerate() {
            let Some((_, WidgetAnnotationKind::DualState(widget))) = pending.get_mut(id) else {
                return Err(KrillaError::InvalidWidget("missing two-state widget"));
            };
            let (name, active) = widget.on_state();
            if !names.insert(name.to_owned()) {
                return Err(KrillaError::InvalidChoice(format!(
                    "radio group {:?}: use distinct widget names with export texts",
                    self.name
                )));
            }
            if active {
                current = Some(i.to_string());
            }
            if self.kind.default_value.as_deref() == Some(name) {
                default = Some(i.to_string());
            }
            widget.set_on_state(i.to_string(), active);
        }
        self.kind.value = current;
        self.kind.default_value = default;
        Ok(())
    }
}

// /Opt changes the PDF state names to canonical decimal widget indices.
fn state_index(name: &str, count: usize) -> KrillaResult<usize> {
    name.parse::<usize>()
        .ok()
        .filter(|&i| i < count && i.to_string() == name)
        .ok_or_else(|| KrillaError::InvalidChoice("invalid inherited button index".into()))
}

impl FormField<Checkbox> {
    pub(super) fn inherited_index(&self, name: &str) -> KrillaResult<Option<usize>> {
        if name == "Off" {
            Ok(None)
        } else if let Some(exports) = &self.kind.export_values {
            state_index(name, exports.len()).map(Some)
        } else if name == self.kind.state_name(Some(0)) {
            Ok(Some(0))
        } else {
            Err(KrillaError::InvalidChoice(format!(
                "checkbox {:?}: unknown inherited state",
                self.name
            )))
        }
    }
}

impl FormField<Radio> {
    pub(super) fn prepare_inherited_states(
        &mut self,
        pending: &mut PendingWidgets<'_>,
    ) -> KrillaResult<()> {
        let radio = &mut self.kind;
        // Restore logical names for the existing validation and /Opt mapping.
        if radio.export_values.is_some() {
            for (inherited, state) in [
                (radio.inherit_value, &mut radio.value),
                (radio.inherit_default_value, &mut radio.default_value),
            ] {
                if let Some(name) = state.as_mut().filter(|name| inherited && *name != "Off") {
                    let i = state_index(name, self.annotations.len())?;
                    let Some((_, WidgetAnnotationKind::DualState(widget))) =
                        pending.get(&self.annotations[i])
                    else {
                        return Err(KrillaError::InvalidWidget("missing two-state widget"));
                    };
                    *name = widget.on_state().0.to_owned();
                }
            }
        }
        // Keep a manually selected widget for repeated names. Otherwise
        // apply the inherited value exactly as new_widget would have done.
        if radio.inherit_value && !self.annotations.iter().any(|id| {
            matches!(pending.get(id), Some((_, WidgetAnnotationKind::DualState(w))) if w.on_state().1)
        }) {
            for id in &self.annotations {
                let Some((_, WidgetAnnotationKind::DualState(widget))) = pending.get_mut(id) else {
                    return Err(KrillaError::InvalidWidget("missing two-state widget"));
                };
                let name = widget.on_state().0;
                if Some(name) == radio.value.as_deref() {
                    widget.set_on_state(name.to_owned(), true);
                }
            }
        }
        // A reset must leave a selection when NoToggleToOff is set.
        if self.flags.contains(FieldFlags::NO_TOGGLE_TO_OFF) && !self.annotations.is_empty() {
            match radio.default_value.as_deref() {
                None => radio.default_value.clone_from(&radio.value),
                Some("Off") => {
                    return Err(KrillaError::InvalidChoice(format!(
                        "radio group {:?}: NoToggleToOff forbids an Off reset state",
                        self.name
                    )))
                }
                Some(_) => {}
            }
        }
        Ok(())
    }
}

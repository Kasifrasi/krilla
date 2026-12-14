//! Resolve interactive form defaults before validation and widget generation.

use std::collections::BTreeMap;
use std::sync::Arc;

use pdf_writer::types::{FieldFlags, FieldType};
use pdf_writer::{Name, TextStr};

use super::{
    text_stream, AcroForm, FieldActions, FieldEvent, FieldGroup, FieldHandler, FieldKind,
    FormField, Node, SerializableField, Visit, VisitContext,
};
use crate::action::JavaScriptAction;
use crate::configure::PdfVersion;
use crate::error::{KrillaError, KrillaResult};
use crate::form::variable_text::{
    TextAlignment, VariableAppearance, VariableAppearanceData, VariableText,
};
use crate::serialize::SerializeContext;
use crate::Document;

/// The field type inherited by the descendants of a field group.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroupFieldType {
    /// Push buttons, checkboxes and radio groups.
    Button,
    /// Text fields.
    Text,
    /// List boxes and combo boxes.
    Choice,
    /// Signature fields.
    Signature,
}

impl GroupFieldType {
    fn pdf_type(self) -> FieldType {
        match self {
            Self::Button => FieldType::Button,
            Self::Text => FieldType::Text,
            Self::Choice => FieldType::Choice,
            Self::Signature => FieldType::Signature,
        }
    }
}

#[derive(Clone, Debug)]
enum GroupValue {
    Text(String),
    Choice(Vec<String>),
    Button(String),
}

/// Local names and inheritable entries for a [field group](FieldGroup).
///
/// Configure a group with [Document::set_field_group_defaults]. Only the
/// alternative and mapping names are local to the group. For inherited entries,
/// explicit leaf settings and nearer defaults win.
/// Type and value defaults require compatible descendants. Mixed groups can
/// still provide common flags without specifying a type.
#[derive(Clone, Debug, Default)]
pub struct FieldGroupDefaults {
    actions: FieldActions,
    alt_name: Option<String>,
    mapping_name: Option<String>,
    appearance: Option<VariableAppearanceData>,
    alignment: Option<TextAlignment>,
    field_type: Option<GroupFieldType>,
    mask: FieldFlags,
    flags: FieldFlags,
    value: Option<GroupValue>,
    default_value: Option<GroupValue>,
    max_length: Option<i32>,
}

impl FieldGroupDefaults {
    /// Start with no local defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a default script for one event on descendant text fields, combo
    /// boxes and list boxes. Buttons and signatures are unaffected.
    ///
    /// The nearest setting wins per event. Passing `None` here or on a field
    /// disables just that event. Krilla writes the effective handlers to each
    /// terminal field, sharing identical default scripts by reference. No
    /// group event is emitted and readers need not inherit `/AA`.
    ///
    /// Include each field with an effective [FieldEvent::Calculate] handler
    /// exactly once in [Document::set_calculation_order].
    pub fn with_action(mut self, event: FieldEvent, script: Option<JavaScriptAction>) -> Self {
        self.actions.insert(
            event,
            script.map(|script| FieldHandler::Shared(Arc::new(script))),
        );
        self
    }

    /// Set the group's own alternative name (`/TU`). This does not supply
    /// accessible names for the child fields.
    pub fn with_alt_name(mut self, name: String) -> Self {
        self.alt_name = Some(name);
        self
    }

    /// Set the group's own mapping name (`/TM`) for export.
    pub fn with_mapping_name(mut self, name: String) -> Self {
        self.mapping_name = Some(name);
        self
    }

    /// Set the field type (/FT) shared by all descendants.
    pub fn with_field_type(mut self, field_type: GroupFieldType) -> Self {
        self.field_type = Some(field_type);
        self
    }

    /// Set the editing appearance (`/DA`) for this subtree. The group must
    /// define or inherit the text or choice type. Styled widgets also use this
    /// appearance for initial drawing unless the field overrides it.
    pub fn with_appearance(mut self, appearance: VariableAppearance) -> Self {
        self.appearance = Some(VariableAppearanceData::Value(appearance));
        self
    }

    /// Set the text alignment (`/Q`) for this subtree. The group must
    /// define or inherit the text or choice type.
    pub fn with_text_alignment(mut self, alignment: TextAlignment) -> Self {
        self.alignment = Some(alignment);
        self
    }

    /// Set the read-only flag unless overridden by a child.
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.mask.insert(FieldFlags::READ_ONLY);
        self.flags.set(FieldFlags::READ_ONLY, read_only);
        self
    }

    /// Set the required flag unless overridden by a child.
    pub fn with_required(mut self, required: bool) -> Self {
        self.mask.insert(FieldFlags::REQUIRED);
        self.flags.set(FieldFlags::REQUIRED, required);
        self
    }

    /// Set whether to include descendant fields when submitting the form.
    pub fn with_export(mut self, export: bool) -> Self {
        self.mask.insert(FieldFlags::NO_EXPORT);
        self.flags.set(FieldFlags::NO_EXPORT, !export);
        self
    }

    /// Set the initial text (/V). Implies [GroupFieldType::Text].
    /// Use an explicit empty string on a child to override this with blank text.
    pub fn with_text_value(mut self, value: String) -> Self {
        self.value = Some(GroupValue::Text(value));
        self
    }

    /// Set the reset text (/DV). Implies [GroupFieldType::Text].
    pub fn with_text_default_value(mut self, value: String) -> Self {
        self.default_value = Some(GroupValue::Text(value));
        self
    }

    /// Set the initial choice (/V) by export value, independent of option
    /// order. Supply one value, or several for multi-select lists. Each
    /// value must identify a unique option in every inheriting field.
    /// Editable combos also accept a single free-form value.
    pub fn with_choice_value(mut self, values: Vec<String>) -> Self {
        self.value = Some(GroupValue::Choice(values));
        self
    }

    /// Set the reset choice (/DV). See [Self::with_choice_value].
    pub fn with_choice_default_value(mut self, values: Vec<String>) -> Self {
        self.default_value = Some(GroupValue::Choice(values));
        self
    }

    /// Set the initial checkbox or radio state (/V) by PDF name, e.g.
    /// `Yes`, `Off`, or a zero-based widget number for buttons with /Opt.
    /// Use [FormField::checkbox_inherited] or [FormField::radio] with
    /// `None` to take the initial state from the group.
    pub fn with_button_value(mut self, name: String) -> Self {
        self.value = Some(GroupValue::Button(name));
        self
    }

    /// Set the reset state (/DV). See [Self::with_button_value].
    pub fn with_button_default_value(mut self, name: String) -> Self {
        self.default_value = Some(GroupValue::Button(name));
        self
    }

    /// Set a nonnegative character limit (`/MaxLen`) for descendant text fields.
    /// Implies [GroupFieldType::Text]. A local limit, including zero, takes precedence.
    pub fn with_max_length(mut self, limit: i32) -> Self {
        self.max_length = Some(limit);
        self
    }
}

impl Document {
    /// Supply defaults for a group using its fully qualified name, such as
    /// `"order.items"`. A later call replaces this group's settings. The
    /// group must exist in the final tree. Incompatible descendants or an
    /// unknown path cause [Document::finish] to fail.
    pub fn set_field_group_defaults(&mut self, path: String, defaults: FieldGroupDefaults) {
        self.serializer_context
            .global_objects
            .forms
            .groups
            .insert(path, defaults);
    }

    /// Set the document-wide default appearance (/DA) for text and choice fields.
    /// Explicit field appearances take precedence. Styled widgets use the
    /// effective appearance for initial drawing and require an embedded font.
    /// The default is also written into the field hierarchy so readers can
    /// resolve it by following /Parent alone.
    pub fn set_form_default_appearance(&mut self, appearance: VariableAppearance) {
        self.serializer_context
            .global_objects
            .forms
            .default_appearance = Some(appearance);
    }

    /// Set the document-wide default horizontal text alignment (/Q).
    /// Explicit field alignments take precedence, including left alignment.
    pub fn set_form_default_alignment(&mut self, alignment: TextAlignment) {
        self.serializer_context
            .global_objects
            .forms
            .default_alignment = Some(alignment);
    }
}

#[derive(Clone, Copy, Default)]
struct Inherited<'a> {
    actions: Option<&'a FieldActions>,
    field_type: Option<GroupFieldType>,
    appearance: Option<&'a VariableAppearance>,
    alignment: Option<TextAlignment>,
    flags: Option<FieldFlags>,
    value: Option<&'a GroupValue>,
    default_value: Option<&'a GroupValue>,
    max_length: Option<i32>,
}

impl Visit for FieldGroupDefaults {
    fn visit(&mut self, context: &mut VisitContext) {
        self.appearance.visit(context);
    }
}

impl FieldGroupDefaults {
    pub(super) fn appearance(&self) -> Option<&[u8]> {
        self.appearance.as_ref().map(|appearance| {
            appearance
                .serialized()
                .expect("group appearance must be serialized before writing fields")
        })
    }

    pub(super) fn defines_variable_text(&self) -> bool {
        matches!(
            self.field_type,
            Some(GroupFieldType::Text | GroupFieldType::Choice)
        )
    }

    fn resolve<'a>(
        &'a mut self,
        mut parent: Inherited<'a>,
        path: &str,
    ) -> KrillaResult<Inherited<'a>> {
        let invalid = || KrillaError::InvalidFieldDefaults(path.into());
        for value in self.value.iter().chain(&self.default_value) {
            let ty = match value {
                GroupValue::Text(_) => GroupFieldType::Text,
                GroupValue::Choice(values) if !values.is_empty() => GroupFieldType::Choice,
                GroupValue::Button(name) if !name.is_empty() && !name.contains('\0') => {
                    GroupFieldType::Button
                }
                _ => return Err(invalid()),
            };
            if *self.field_type.get_or_insert(ty) != ty {
                return Err(invalid());
            }
        }
        // Descendants can override /V, /DV and /MaxLen independently.
        // validate_limits checks their effective combination on each leaf.
        if let Some(limit) = self.max_length {
            if limit < 0
                || *self.field_type.get_or_insert(GroupFieldType::Text) != GroupFieldType::Text
            {
                return Err(invalid());
            }
        }
        if let Some(ty) = self.field_type {
            if parent.field_type.is_some_and(|p| ty != p) {
                return Err(invalid());
            }
            parent.field_type = Some(ty);
        }
        if (self.appearance.is_some() || self.alignment.is_some())
            && !matches!(
                parent.field_type,
                Some(GroupFieldType::Text | GroupFieldType::Choice)
            )
        {
            return Err(invalid());
        }
        if let Some(VariableAppearanceData::Value(appearance)) = &self.appearance {
            appearance.validate()?;
            parent.appearance = Some(appearance);
        }
        if !self.actions.is_empty() {
            inherit_actions(&mut self.actions, parent.actions);
            parent.actions = Some(&self.actions);
        }
        parent.alignment = self.alignment.or(parent.alignment);
        if !self.mask.is_empty() {
            // /Ff is inherited as a single integer, never bit by bit.
            self.flags |= parent.flags.unwrap_or_default() & !self.mask;
            parent.flags = Some(self.flags);
        }
        parent.value = self.value.as_ref().or(parent.value);
        parent.default_value = self.default_value.as_ref().or(parent.default_value);
        parent.max_length = self.max_length.or(parent.max_length);
        Ok(parent)
    }

    pub(super) fn check_text(&self, version: PdfVersion) -> KrillaResult<()> {
        for value in self.value.iter().chain(&self.default_value) {
            if let GroupValue::Text(text) = value {
                text_stream::check(version, text)?;
            }
        }
        Ok(())
    }

    pub(super) fn write(
        &self,
        field: &mut pdf_writer::writers::Field<'_>,
        sc: &mut SerializeContext,
        streams: &mut pdf_writer::Chunk,
    ) {
        if let Some(name) = &self.alt_name {
            field.alternate_name(TextStr(name));
        }
        if let Some(name) = &self.mapping_name {
            field.mapping_name(TextStr(name));
        }
        if let Some(ty) = self.field_type {
            field.field_type(ty.pdf_type());
        }
        if let Some(alignment) = self.alignment {
            field.vartext_quadding(alignment.into());
        }
        if !self.mask.is_empty() {
            field.field_flags(self.flags);
        }
        if let Some(limit) = self.max_length {
            field.text_max_len(limit);
        }
        for (key, entry) in [
            (Name(b"V"), &self.value),
            (Name(b"DV"), &self.default_value),
        ] {
            match entry {
                Some(GroupValue::Text(text)) => {
                    text_stream::write(field, key, text, text_stream::prepare(text, sc, streams))
                }
                Some(GroupValue::Button(name)) => {
                    field.pair(key, Name(name.as_bytes()));
                }
                Some(GroupValue::Choice(values)) => match values.as_slice() {
                    [single] => {
                        field.pair(key, TextStr(single));
                    }
                    many => {
                        field
                            .insert(key)
                            .array()
                            .items(many.iter().map(|v| TextStr(v)));
                    }
                },
                None => {}
            }
        }
    }
}

fn inherit_actions(actions: &mut FieldActions, parent: Option<&FieldActions>) {
    if let Some(parent) = parent {
        for (&event, handler) in parent {
            actions.entry(event).or_insert_with(|| handler.clone());
        }
    }
}

#[allow(private_bounds)]
impl<T: SerializableField> FormField<T> {
    fn inherit(&mut self, parent: Inherited<'_>, prefix: &str) -> KrillaResult<()> {
        if let Some(ty) = parent.field_type {
            if T::FIELD_TYPE != ty.pdf_type() {
                return Err(KrillaError::InvalidFieldDefaults(format!(
                    "{prefix}{}",
                    self.name
                )));
            }
            self.inherit_type = true;
        }
        if let Some(flags) = parent.flags {
            self.flags |= flags & !self.explicit_flags;
            self.inherit_flags = self.flags == flags;
        }
        Ok(())
    }
}

impl VariableText {
    fn inherit(&mut self, parent: Inherited<'_>) {
        if let Some(appearance) = parent.appearance.filter(|_| !self.explicit_appearance) {
            self.appearance = VariableAppearanceData::Value(appearance.clone());
            // Only a typed ancestor can supply /DA through the field tree.
            // Untyped groups can have both button and text descendants.
            self.inherit_appearance = parent.field_type.is_some();
        }
        self.default_alignment = parent.alignment.unwrap_or_default();
        if !self.explicit_alignment {
            self.text_alignment = self.default_alignment;
        }
    }
}

impl AcroForm {
    pub(super) fn resolve_defaults(&mut self) -> KrillaResult<()> {
        type Groups = BTreeMap<String, FieldGroupDefaults>;

        fn first_appearance(group: &FieldGroup) -> Option<&VariableAppearanceData> {
            match group.fields.first()? {
                Node::Group(child) => first_appearance(child),
                Node::Leaf(FieldKind::Text(f)) => Some(&f.kind.variable_text.appearance),
                Node::Leaf(FieldKind::ComboBox(f)) => Some(&f.kind.variable_text.appearance),
                Node::Leaf(FieldKind::ListBox(f)) => Some(&f.kind.variable_text.appearance),
                _ => None,
            }
        }

        fn visit(
            nodes: &mut [Node],
            parent: Inherited<'_>,
            prefix: &str,
            pending: &mut Groups,
            resolved: &mut Groups,
        ) -> KrillaResult<()> {
            for node in nodes {
                match node {
                    Node::Group(group) => {
                        let path = format!("{prefix}{}", group.name);
                        let mut local = pending.remove(&path);
                        let inherited = match &mut local {
                            Some(defaults) => defaults.resolve(parent, &path)?,
                            None => parent,
                        };
                        visit(
                            &mut group.fields,
                            inherited,
                            &format!("{path}."),
                            pending,
                            resolved,
                        )?;
                        if let Some(mut defaults) = local {
                            // Even an implicit /FT from MaxLen needs a usable /DA.
                            // Reuse a resolved descendant font without changing
                            // the effective editing style of any sibling.
                            if defaults.defines_variable_text()
                                && parent.field_type.is_none()
                                && parent.appearance.is_none()
                                && defaults.appearance.is_none()
                            {
                                defaults.appearance = first_appearance(group).cloned();
                            }
                            resolved.insert(path, defaults);
                        }
                    }
                    Node::Leaf(field) => match field {
                        FieldKind::Text(f) => {
                            f.inherit(parent, prefix)?;
                            inherit_actions(&mut f.actions, parent.actions);
                            let text = &mut f.kind;
                            if text.max_length.is_none() {
                                text.max_length = parent.max_length;
                                text.inherit_max_length = parent.max_length.is_some();
                            }
                            if let Some(GroupValue::Text(value)) =
                                parent.value.filter(|_| text.value.is_none())
                            {
                                text.value = Some(value.into());
                                text.inherit_value = true;
                            }
                            if let Some(GroupValue::Text(value)) = parent
                                .default_value
                                .filter(|_| text.default_value.is_none())
                            {
                                text.default_value = Some(value.into());
                                text.inherit_default_value = true;
                            }
                            text.variable_text.inherit(parent);
                        }
                        FieldKind::ListBox(f) => {
                            f.inherit(parent, prefix)?;
                            inherit_actions(&mut f.actions, parent.actions);
                            f.kind.variable_text.inherit(parent);
                            if let Some(GroupValue::Choice(values)) = parent.value {
                                f.inherit_choice(values, false)?;
                            }
                            if let Some(GroupValue::Choice(values)) = parent.default_value {
                                f.inherit_choice(values, true)?;
                            }
                        }
                        FieldKind::ComboBox(f) => {
                            f.inherit(parent, prefix)?;
                            inherit_actions(&mut f.actions, parent.actions);
                            f.kind.variable_text.inherit(parent);
                            if let Some(GroupValue::Choice(values)) = parent.value {
                                f.inherit_choice(values, false)?;
                            }
                            if let Some(GroupValue::Choice(values)) = parent.default_value {
                                f.inherit_choice(values, true)?;
                            }
                        }
                        FieldKind::PushButton(f) => {
                            f.inherit(parent, prefix)?;
                            if parent.value.is_some() || parent.default_value.is_some() {
                                return Err(KrillaError::InvalidFieldDefaults(format!(
                                    "{prefix}{}",
                                    f.name
                                )));
                            }
                        }
                        FieldKind::Checkbox(f) => {
                            f.inherit(parent, prefix)?;
                            if let Some(GroupValue::Button(name)) =
                                parent.value.filter(|_| !f.kind.explicit_checked)
                            {
                                f.kind.checked = f.inherited_index(name)?;
                                f.kind.inherit_value = true;
                            }
                            if let Some(GroupValue::Button(name)) = parent
                                .default_value
                                .filter(|_| !f.kind.explicit_default_checked)
                            {
                                f.kind.default_checked = f.inherited_index(name)?;
                                f.kind.inherit_default_value = true;
                            }
                        }
                        FieldKind::Radio(f) => {
                            f.inherit(parent, prefix)?;
                            let radio = &mut f.kind;
                            if let Some(GroupValue::Button(name)) =
                                parent.value.filter(|_| radio.value.is_none())
                            {
                                radio.value = Some(name.clone());
                                radio.inherit_value = true;
                            }
                            if let Some(GroupValue::Button(name)) = parent
                                .default_value
                                .filter(|_| radio.default_value.is_none())
                            {
                                radio.default_value = Some(name.clone());
                                radio.inherit_default_value = true;
                            }
                        }
                        FieldKind::Signature(f) => f.inherit(parent, prefix)?,
                    },
                }
            }
            Ok(())
        }

        if self.groups.is_empty()
            && self.default_appearance.is_none()
            && self.default_alignment.is_none()
        {
            return Ok(());
        }
        if let Some(appearance) = &self.default_appearance {
            appearance.validate()?;
        }
        let mut pending = std::mem::take(&mut self.groups);
        if let Some(tree) = &mut self.field_tree {
            visit(
                &mut tree.fields,
                Inherited {
                    appearance: self.default_appearance.as_ref(),
                    alignment: self.default_alignment,
                    ..Inherited::default()
                },
                "",
                &mut pending,
                &mut self.groups,
            )?;
        }
        if let Some(path) = pending.into_keys().next() {
            return Err(KrillaError::InvalidFieldDefaults(path));
        }
        Ok(())
    }
}

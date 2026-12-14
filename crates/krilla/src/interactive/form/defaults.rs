//! Resolve interactive form defaults before validation and widget generation.
use super::*;
use crate::Document;
use pdf_writer::types::FieldType;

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

/// Inheritable entries for a [field group](FieldGroup).
///
/// Configure a group with [Document::set_field_group_defaults]. Settings apply
/// to the entire subtree. Explicit leaf settings and nearer defaults win.
/// Type and value defaults require compatible descendants. Mixed groups can
/// still provide common flags without specifying a type.
#[derive(Clone, Debug, Default)]
pub struct FieldGroupDefaults {
    field_type: Option<GroupFieldType>,
    mask: FieldFlags,
    flags: FieldFlags,
    value: Option<String>,
    default_value: Option<String>,
}

impl FieldGroupDefaults {
    /// Start with no local defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the field type (/FT) shared by all descendants.
    pub fn with_field_type(mut self, field_type: GroupFieldType) -> Self {
        self.field_type = Some(field_type);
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
        self.value = Some(value);
        self
    }

    /// Set the reset text (/DV). Implies [GroupFieldType::Text].
    pub fn with_text_default_value(mut self, value: String) -> Self {
        self.default_value = Some(value);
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
    field_type: Option<GroupFieldType>,
    flags: Option<FieldFlags>,
    value: Option<&'a str>,
    default_value: Option<&'a str>,
}

impl FieldGroupDefaults {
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
        if (self.value.is_some() || self.default_value.is_some())
            && *self.field_type.get_or_insert(GroupFieldType::Text) != GroupFieldType::Text
        {
            return Err(invalid());
        }
        if let Some(ty) = self.field_type {
            if parent.field_type.is_some_and(|p| ty != p) {
                return Err(invalid());
            }
            parent.field_type = Some(ty);
        }
        if !self.mask.is_empty() {
            // /Ff is inherited as a single integer, never bit by bit.
            self.flags |= parent.flags.unwrap_or_default() & !self.mask;
            parent.flags = Some(self.flags);
        }
        parent.value = self.value.as_deref().or(parent.value);
        parent.default_value = self.default_value.as_deref().or(parent.default_value);
        Ok(parent)
    }

    pub(super) fn check_text(&self, version: PdfVersion) -> KrillaResult<()> {
        for value in self.value.iter().chain(&self.default_value) {
            text_stream::check(version, value)?;
        }
        Ok(())
    }

    pub(super) fn write(
        &self,
        field: &mut pdf_writer::writers::Field<'_>,
        sc: &mut SerializeContext,
        streams: &mut pdf_writer::Chunk,
    ) {
        if let Some(ty) = self.field_type {
            field.field_type(ty.pdf_type());
        }
        if !self.mask.is_empty() {
            field.field_flags(self.flags);
        }
        if let Some(value) = &self.value {
            text_stream::write(
                field,
                pdf_writer::Name(b"V"),
                value,
                text_stream::prepare(value, sc, streams),
            );
        }
        if let Some(value) = &self.default_value {
            text_stream::write(
                field,
                pdf_writer::Name(b"DV"),
                value,
                text_stream::prepare(value, sc, streams),
            );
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
    fn inherit(
        &mut self,
        parent: Inherited<'_>,
        appearance: Option<&VariableAppearance>,
        alignment: Option<TextAlignment>,
    ) {
        if let Some(appearance) = appearance.filter(|_| !self.explicit_appearance) {
            self.appearance = VariableAppearanceData::Value(appearance.clone());
            // Only a typed ancestor can supply /DA through the field tree.
            // Untyped groups can have both button and text descendants.
            self.inherit_appearance = parent.field_type.is_some();
        }
        self.default_alignment = alignment.unwrap_or_default();
        if !self.explicit_alignment {
            self.text_alignment = self.default_alignment;
        }
    }
}

impl AcroForm {
    pub(super) fn resolve_defaults(&mut self) -> KrillaResult<()> {
        type Groups = BTreeMap<String, FieldGroupDefaults>;
        fn visit(
            nodes: &mut [Node],
            parent: Inherited<'_>,
            prefix: &str,
            pending: &mut Groups,
            resolved: &mut Groups,
            appearance: Option<&VariableAppearance>,
            alignment: Option<TextAlignment>,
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
                            appearance,
                            alignment,
                        )?;
                        if let Some(defaults) = local {
                            resolved.insert(path, defaults);
                        }
                    }
                    Node::Leaf(field) => match field {
                        FieldKind::Text(f) => {
                            f.inherit(parent, prefix)?;
                            let text = &mut f.kind;
                            if let Some(value) = parent.value.filter(|_| text.value.is_none()) {
                                text.value = Some(value.into());
                                text.inherit_value = true;
                            }
                            if let Some(value) = parent
                                .default_value
                                .filter(|_| text.default_value.is_none())
                            {
                                text.default_value = Some(value.into());
                                text.inherit_default_value = true;
                            }
                            text.variable_text.inherit(parent, appearance, alignment);
                        }
                        FieldKind::ListBox(f) => {
                            f.inherit(parent, prefix)?;
                            f.kind.variable_text.inherit(parent, appearance, alignment);
                        }
                        FieldKind::ComboBox(f) => {
                            f.inherit(parent, prefix)?;
                            f.kind.variable_text.inherit(parent, appearance, alignment);
                        }
                        FieldKind::PushButton(f) => f.inherit(parent, prefix)?,
                        FieldKind::Checkbox(f) => f.inherit(parent, prefix)?,
                        FieldKind::Radio(f) => f.inherit(parent, prefix)?,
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
            VariableText {
                appearance: VariableAppearanceData::Value(appearance.clone()),
                ..Default::default()
            }
            .validate(false, std::iter::empty())?;
        }
        let mut pending = std::mem::take(&mut self.groups);
        if let Some(tree) = &mut self.field_tree {
            visit(
                &mut tree.fields,
                Inherited::default(),
                "",
                &mut pending,
                &mut self.groups,
                self.default_appearance.as_ref(),
                self.default_alignment,
            )?;
        }
        if let Some(path) = pending.into_keys().next() {
            return Err(KrillaError::InvalidFieldDefaults(path));
        }
        Ok(())
    }
}

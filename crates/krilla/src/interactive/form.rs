//! PDF forms, allowing you to add interactive widgets to the document,
//! such as text fields, checkboxes, radio buttons, and more.
//!
//! There is only a single form in the entire document, but it can have
//! multiple fields. These fields are organized in a tree structure.
//! Widgets place fields on pages. PDF 2.0 limits signature fields to one widget.
//!
//! # PDF versions
//!
//! The output version selects the rules for the entire form. In ISO 32000-1
//! (PDF 1.7) and ISO 32000-2 (PDF 2.0), the corresponding clauses are:
//!
//! | Subject | PDF 1.7 | PDF 2.0 |
//! | --- | --- | --- |
//! | Form dictionary | 12.7.2 | 12.7.3 |
//! | Fields and inheritance | 12.7.3 | 12.7.4 |
//! | Buttons, text, choices and signatures | 12.7.4 | 12.7.5 |
//! | Form actions | 12.7.5 | 12.7.6 |
//!
//! Krilla generates normal widget appearances for both versions (PDF 1.7
//! Table 164 and PDF 2.0 Table 166). This also avoids relying on the
//! `NeedAppearances` flag, deprecated in PDF 2.0.
//!
//! Version-specific features include [signature seeds](seed) and
//! [rich text](rich_text). Rich text uses the formatting syntax referenced
//! by the selected edition without embedding an XFA form.

#[cfg(feature = "simple-text")]
pub mod appearance;
mod buttons;
mod choices;
mod defaults;
pub mod format;
mod preflight;
pub mod rich_text;
pub mod seed;
mod selection;
mod text_stream;

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use pdf_writer::{types::FieldFlags, writers::Form, Finish, Ref, TextStr};

use crate::{
    action::{Action, JavaScriptAction},
    annotation::{
        DualStateAppearanceStream, NamedAppearanceStream, SimpleAppearanceStream, WidgetAnnotation,
        WidgetAnnotationKind,
    },
    chunk_container::ChunkContainer,
    configure::{PdfVersion, ValidationError},
    error::{KrillaError, KrillaResult},
    form::{
        kind::{Checkbox, ChoiceOption, Radio},
        variable_text::{TextAlignment, VariableAppearance, VariableAppearanceData, VariableText},
    },
    geom::Rect,
    page::{PageTarget, WidgetId},
    resource::ResourceDictionaryBuilder,
    serialize::SerializeContext,
    stream::Stream,
    surface::Location,
};

pub use defaults::{FieldGroupDefaults, GroupFieldType};

/// How terminal fields and their widget annotations are stored in the PDF.
///
/// ISO 32000-1 §12.7.3.1 permits merging a terminal field with its only
/// widget. This setting changes the object structure, not the field value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetLayout {
    /// Share a dictionary for a single widget. This is the default for viewer
    /// compatibility. In a manual test with Microsoft Edge's built-in PDF viewer,
    /// merging the field and its widget restored automatic form calculations.
    #[default]
    MergeSingle,
    /// Always write separate annotations linked through `/Kids` and `/Parent`.
    Separate,
}

pub(crate) struct AcroForm {
    groups: BTreeMap<String, FieldGroupDefaults>,
    default_appearance: Option<VariableAppearance>,
    default_alignment: Option<TextAlignment>,
    #[cfg(feature = "simple-text")]
    pub(crate) fallback_fonts: Vec<crate::text::Font>,
    has_signature_field: bool,
    pub(crate) strict_appearances: bool,
    #[cfg(feature = "simple-text")]
    pub(crate) strict_text_fit: bool,
    #[cfg(feature = "simple-text")]
    pub(crate) strict_values: bool,
    // Registration is infallible in the public API. Report misuse at finish.
    pub(crate) registration_error: Option<&'static str>,
    pub(crate) widget_layout: WidgetLayout,
    pub(crate) field_tree: Option<FieldTree>,
    pub(crate) calculation_order: Vec<String>,
    rd_builder: ResourceDictionaryBuilder,
}

// A document can interleave imported pages and native pages. Keep the actual
// widget here instead of indexing the native page vector by document page.
type PendingWidgets<'a> = HashMap<WidgetId, (Ref, &'a mut WidgetAnnotationKind)>;

impl AcroForm {
    // Resolve only after all pages are complete. A later page can add another
    // widget for the same field, making the merged representation invalid.
    pub(crate) fn single_widgets(
        &mut self,
        pages: &mut [(Ref, crate::page::InternalPage)],
    ) -> KrillaResult<HashMap<WidgetId, Ref>> {
        use crate::annotation::AnnotationType;
        use KrillaError::InvalidWidget;

        // Consume each page entry exactly once. Manual widgets need the same
        // checks as automatic ones, even without the simple-text feature.
        let mut pending = HashMap::new();
        for (_, page) in pages {
            for (index, annotation) in page.annotations.iter_mut().enumerate() {
                let AnnotationType::Widget(widget) = &mut annotation.annotation_type else {
                    continue;
                };
                let parent = match widget {
                    WidgetAnnotationKind::Simple(w) => w.parent,
                    WidgetAnnotationKind::Named(w) => w.parent,
                    WidgetAnnotationKind::DualState(w) => w.parent,
                }
                .ok_or(InvalidWidget(
                    "register widgets with Page::add_widget_annotation",
                ))?;
                pending.insert(WidgetId(page.target, index), (parent, widget));
            }
        }

        fn collect(
            nodes: &mut [Node],
            layout: WidgetLayout,
            strict: bool,
            pending: &mut PendingWidgets<'_>,
            singles: &mut HashMap<WidgetId, Ref>,
        ) -> KrillaResult<()> {
            for node in nodes {
                match node {
                    Node::Group(group) => {
                        collect(&mut group.fields, layout, strict, pending, singles)?
                    }
                    Node::Leaf(field) => match field {
                        FieldKind::Text(f) => {
                            f.resolve_widgets(layout, pending, singles, strict)?
                        }
                        FieldKind::PushButton(f) => {
                            f.resolve_widgets(layout, pending, singles, false)?
                        }
                        FieldKind::Checkbox(f) => {
                            f.prepare_states(pending)?;
                            f.resolve_widgets(layout, pending, singles, false)?
                        }
                        FieldKind::Radio(f) => {
                            f.prepare_inherited_states(pending)?;
                            f.validate_states(pending)?;
                            f.prepare_exports(pending)?;
                            f.resolve_widgets(layout, pending, singles, false)?;
                        }
                        FieldKind::ListBox(f) => {
                            f.resolve_widgets(layout, pending, singles, strict)?
                        }
                        FieldKind::ComboBox(f) => {
                            f.resolve_widgets(layout, pending, singles, strict)?
                        }
                        FieldKind::Signature(f) => {
                            // ISO 32000-1 §12.7.4.5 requires both dimensions
                            // to be zero for an intentionally hidden signature.
                            for id in &f.annotations {
                                if let Some((_, widget)) = pending.get(id) {
                                    let rect = widget.rect();
                                    if widget.style().visibility
                                        == crate::annotation::Visibility::Hidden
                                        && (rect.width() != 0.0 || rect.height() != 0.0)
                                    {
                                        return Err(KrillaError::InvalidWidget(
                                            "hidden signatures require zero width and height",
                                        ));
                                    }
                                }
                            }
                            f.resolve_widgets(layout, pending, singles, false)?
                        }
                    },
                }
            }
            Ok(())
        }

        let mut singles = HashMap::new();
        if let Some(tree) = &mut self.field_tree {
            collect(
                &mut tree.fields,
                self.widget_layout,
                self.strict_appearances,
                &mut pending,
                &mut singles,
            )?;
        }
        if !pending.is_empty() {
            return Err(InvalidWidget("widget has no field in the field tree"));
        }
        Ok(singles)
    }

    // ISO 32000-1 §12.7.2, Table 218. /CO references terminal fields,
    // including fields without any widgets. Keep tree order unchanged.
    pub(crate) fn resolve_order(&mut self, sc: &mut SerializeContext) -> KrillaResult<Vec<Ref>> {
        use KrillaError::InvalidCalculationOrder as Invalid;
        fn collect(
            nodes: &mut [Node],
            prefix: &mut String,
            sc: &mut SerializeContext,
            targets: &mut BTreeMap<String, Ref>,
        ) {
            for node in nodes {
                let target = match node {
                    Node::Group(group) => {
                        let len = prefix.len();
                        prefix.push_str(&group.name);
                        prefix.push('.');
                        collect(&mut group.fields, prefix, sc, targets);
                        prefix.truncate(len);
                        continue;
                    }
                    Node::Leaf(FieldKind::Text(f)) => f.calculation_target(sc),
                    Node::Leaf(FieldKind::ComboBox(f)) => f.calculation_target(sc),
                    Node::Leaf(FieldKind::ListBox(f)) => f.calculation_target(sc),
                    _ => None,
                };
                if let Some((name, id)) = target {
                    targets.insert(format!("{prefix}{name}"), id);
                }
            }
        }

        let mut targets = BTreeMap::new();
        if let Some(tree) = &mut self.field_tree {
            collect(&mut tree.fields, &mut String::new(), sc, &mut targets);
        }
        if self.calculation_order.is_empty() && !targets.is_empty() {
            return Err(Invalid(
                "calculation actions require an explicit order".into(),
            ));
        }
        let mut order = Vec::new();
        for name in &self.calculation_order {
            let id = targets.remove(name).ok_or_else(|| {
                Invalid(format!(
                    "unknown, repeated or non-calculating field {name:?}"
                ))
            })?;
            order.push(id);
        }
        if let Some(name) = targets.keys().next() {
            return Err(Invalid(format!("missing calculating field {name:?}")));
        }
        Ok(order)
    }

    pub(crate) fn prepare_for_serialization(
        &mut self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
    ) {
        let mut context = VisitContext {
            sc,
            chunk_container,
            rd_builder: &mut self.rd_builder,
            has_signature_field: &mut self.has_signature_field,
        };
        self.field_tree.visit(&mut context);
        for defaults in self.groups.values_mut() {
            defaults.visit(&mut context);
        }
    }

    pub(crate) fn serialize(
        mut self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        root_ref: Ref,
        order: Vec<Ref>,
    ) -> KrillaResult<()> {
        let mut chunk = sc.new_chunk();
        let mut form = chunk.indirect(root_ref).start::<Form>();
        let appearance = self
            .default_appearance
            .as_ref()
            .map(|appearance| appearance.serialize(sc, chunk_container, &mut self.rd_builder));

        if let Some(field_tree) = &self.field_tree {
            let fields = field_tree
                .fields
                .iter()
                .map(|node| {
                    node.serialize_node(
                        sc,
                        chunk_container,
                        None,
                        &self.groups,
                        "",
                        appearance.as_deref(),
                    )
                })
                .collect::<KrillaResult<Vec<_>>>()?;

            form.fields(fields);
        }

        // ISO 32000-1, Table 219 counts unsigned signature fields too.
        // No signature bytes have been written, so leave AppendOnly clear.
        if self.has_signature_field {
            form.sig_flags(pdf_writer::types::SigFlags::SIGNATURES_EXIST);
        }

        if !order.is_empty() {
            form.calculation_order(order);
        }

        if let Some(appearance) = &appearance {
            form.default_appearance(pdf_writer::Str(appearance));
        }
        if let Some(alignment) = self.default_alignment {
            form.quadding(alignment.into());
        }

        self.rd_builder.finish().to_pdf_resources(
            &mut form,
            sc,
            &mut chunk_container.non_stream.resource_dictionaries,
        );

        form.finish();

        chunk_container.non_stream.forms = Some((root_ref, chunk));
        Ok(())
    }
}

impl Default for AcroForm {
    fn default() -> Self {
        Self {
            groups: BTreeMap::new(),
            default_appearance: None,
            default_alignment: None,
            #[cfg(feature = "simple-text")]
            fallback_fonts: Vec::new(),
            has_signature_field: false,
            strict_appearances: false,
            #[cfg(feature = "simple-text")]
            strict_text_fit: false,
            #[cfg(feature = "simple-text")]
            strict_values: false,
            registration_error: None,
            widget_layout: WidgetLayout::default(),
            field_tree: Default::default(),
            calculation_order: Vec::new(),
            rd_builder: ResourceDictionaryBuilder::new_with_prefix("f").with_optional(true),
        }
    }
}

/// A field tree.
///
/// Every field and group needs a nonempty partial name without periods.
/// Siblings must have distinct names, including groups and leaves at the
/// same level. These constraints are checked when the document is finished.
#[derive(Default)]
pub struct FieldTree {
    /// The children of the field tree.
    pub fields: Vec<Node>,
}

// Scripts can be serialized after the field tree has been consumed. Keep just
// the information needed to resolve references and check selection bounds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldTarget {
    Group,
    Terminal,
    Signature,
    Choice { count: usize, multiple: bool },
}

impl FieldTree {
    /// Create a new field tree.
    pub fn new() -> Self {
        Default::default()
    }

    /// Append a new child to the field tree.
    pub fn push(&mut self, node: impl Into<Node>) {
        self.fields.push(node.into());
    }

    // A group and a terminal field share the same namespace. Keep the
    // qualified names for ResetForm and SubmitForm, including group targets.
    fn validate_names(&self) -> KrillaResult<HashMap<String, FieldTarget>> {
        fn visit(
            nodes: &[Node],
            prefix: &str,
            names: &mut HashMap<String, FieldTarget>,
        ) -> KrillaResult<()> {
            for node in nodes {
                let (name, target) = match node {
                    Node::Group(group) => (&group.name, FieldTarget::Group),
                    Node::Leaf(field) => match field {
                        FieldKind::Text(f) => (&f.name, FieldTarget::Terminal),
                        FieldKind::PushButton(f) => (&f.name, FieldTarget::Terminal),
                        FieldKind::Checkbox(f) => (&f.name, FieldTarget::Terminal),
                        FieldKind::Radio(f) => (&f.name, FieldTarget::Terminal),
                        FieldKind::ListBox(f) => (
                            &f.name,
                            FieldTarget::Choice {
                                count: f.kind.options.len(),
                                multiple: f.flags.contains(FieldFlags::MULTI_SELECT),
                            },
                        ),
                        FieldKind::ComboBox(f) => (
                            &f.name,
                            FieldTarget::Choice {
                                count: f.kind.options.len(),
                                multiple: false,
                            },
                        ),
                        FieldKind::Signature(f) => (&f.name, FieldTarget::Signature),
                    },
                };
                if name.is_empty()
                    || name.contains('.')
                    || names.insert(format!("{prefix}{name}"), target).is_some()
                {
                    return Err(KrillaError::InvalidFieldName(format!("{prefix}{name}")));
                }
                if let Node::Group(group) = node {
                    // An empty group would be a terminal field without a
                    // concrete field kind (ISO 32000-1, Table 220).
                    if group.fields.is_empty() {
                        return Err(KrillaError::EmptyFieldGroup(format!("{prefix}{name}")));
                    }
                    visit(&group.fields, &format!("{prefix}{name}."), names)?;
                }
            }
            Ok(())
        }
        let mut names = HashMap::new();
        visit(&self.fields, "", &mut names)?;
        Ok(names)
    }
}

/// A field group. It must contain at least one child at document finish.
pub struct FieldGroup {
    /// The name of the field group.
    /// The group name must not contain any period character (`.`).
    pub name: String,
    /// The children of the field group.
    pub fields: Vec<Node>,
}

impl FieldGroup {
    /// Create a new field group with the given name.
    pub fn new(name: String) -> Self {
        Self {
            name,
            fields: vec![],
        }
    }

    /// Append a new child to the field group.
    pub fn push(&mut self, node: impl Into<Node>) {
        self.fields.push(node.into());
    }

    fn serialize_group(
        &self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        parent_ref: Option<Ref>,
        defaults: &BTreeMap<String, FieldGroupDefaults>,
        prefix: &str,
        mut appearance: Option<&[u8]>,
    ) -> KrillaResult<Ref> {
        let ref_ = sc.new_ref();
        let path = format!("{prefix}{}", self.name);
        let prefix = format!("{path}.");
        // The AcroForm is not a field's /Parent. Provide an inheritable /DA
        // once at the first typed variable-text group (ISO 32000-1, Table 222).
        let local = defaults.get(&path);
        let fallback = local
            .filter(|defaults| defaults.defines_variable_text())
            .and_then(|_| appearance.take());
        let group_appearance = local.and_then(FieldGroupDefaults::appearance).or(fallback);
        let children: Vec<_> = self
            .fields
            .iter()
            .map(|node| {
                node.serialize_node(
                    sc,
                    chunk_container,
                    Some(ref_),
                    defaults,
                    &prefix,
                    appearance,
                )
            })
            .collect::<KrillaResult<_>>()?;

        let mut field = chunk_container.non_stream.fields.form_field(ref_);
        field.partial_name(TextStr(&self.name)).children(children);
        if let Some(defaults) = local {
            defaults.write(&mut field, sc, &mut chunk_container.streams.field_values);
        }
        if let Some(appearance) = group_appearance {
            field.vartext_default_appearance(pdf_writer::Str(appearance));
        }

        if let Some(parent_ref) = parent_ref {
            field.parent(parent_ref);
        }

        Ok(ref_)
    }
}

/// A node in a field tree.
// Allow unbalanced enum under the assumption there are way more Leafs than Groups
// under normal use.
#[allow(clippy::large_enum_variant)]
pub enum Node {
    /// A group node.
    Group(FieldGroup),
    /// A leaf node.
    Leaf(FieldKind),
}

impl Node {
    fn serialize_node(
        &self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        parent_ref: Option<Ref>,
        defaults: &BTreeMap<String, FieldGroupDefaults>,
        prefix: &str,
        appearance: Option<&[u8]>,
    ) -> KrillaResult<Ref> {
        match self {
            Self::Group(field_group) => field_group.serialize_group(
                sc,
                chunk_container,
                parent_ref,
                defaults,
                prefix,
                appearance,
            ),
            Self::Leaf(field_kind) => field_kind.serialize_field(sc, chunk_container, parent_ref),
        }
    }
}

impl<T> From<FormField<T>> for Node
where
    FormField<T>: Into<FieldKind>,
{
    fn from(value: FormField<T>) -> Self {
        Self::Leaf(value.into())
    }
}

impl From<FieldGroup> for Node {
    fn from(value: FieldGroup) -> Self {
        Self::Group(value)
    }
}

/// A type-agnostic field.
#[derive(Debug)]
pub enum FieldKind {
    /// A push button field.
    PushButton(FormField<kind::PushButton>),
    /// A checkbox field.
    Checkbox(FormField<kind::Checkbox>),
    /// A radio group field.
    Radio(FormField<kind::Radio>),
    /// A text field.
    Text(FormField<kind::Text>),
    /// A list box field.
    ListBox(FormField<kind::ListBox>),
    /// A combo box (dropdown) field.
    ComboBox(FormField<kind::ComboBox>),
    /// A signature field.
    Signature(FormField<kind::Signature>),
}

impl FieldKind {
    fn serialize_field(
        &self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        parent_ref: Option<Ref>,
    ) -> KrillaResult<Ref> {
        match self {
            Self::PushButton(f) => f.serialize_field(sc, chunk_container, parent_ref),
            Self::Checkbox(f) => f.serialize_field(sc, chunk_container, parent_ref),
            Self::Radio(f) => f.serialize_field(sc, chunk_container, parent_ref),
            Self::Text(f) => f.serialize_field(sc, chunk_container, parent_ref),
            Self::ListBox(f) => f.serialize_field(sc, chunk_container, parent_ref),
            Self::ComboBox(f) => f.serialize_field(sc, chunk_container, parent_ref),
            Self::Signature(f) => {
                f.kind.validate(sc)?;
                f.serialize_field(sc, chunk_container, parent_ref)
            }
        }
    }
}

impl From<FormField<kind::PushButton>> for FieldKind {
    fn from(value: FormField<kind::PushButton>) -> Self {
        Self::PushButton(value)
    }
}

impl From<FormField<kind::Checkbox>> for FieldKind {
    fn from(value: FormField<kind::Checkbox>) -> Self {
        Self::Checkbox(value)
    }
}

impl From<FormField<kind::Radio>> for FieldKind {
    fn from(value: FormField<kind::Radio>) -> Self {
        Self::Radio(value)
    }
}

impl From<FormField<kind::Text>> for FieldKind {
    fn from(value: FormField<kind::Text>) -> Self {
        Self::Text(value)
    }
}

impl From<FormField<kind::ComboBox>> for FieldKind {
    fn from(value: FormField<kind::ComboBox>) -> Self {
        Self::ComboBox(value)
    }
}

impl From<FormField<kind::ListBox>> for FieldKind {
    fn from(value: FormField<kind::ListBox>) -> Self {
        Self::ListBox(value)
    }
}

impl From<FormField<kind::Signature>> for FieldKind {
    fn from(value: FormField<kind::Signature>) -> Self {
        Self::Signature(value)
    }
}

/// A form field.
///
/// Fields can be created via [`FormField::push_button`],
/// [`FormField::checkbox`], [`FormField::radio`], [`FormField::text`],
/// [`FormField::listbox`], and [`FormField::combobox`].
///
/// Text fields, combo boxes and list boxes support keystroke, validation,
/// formatting and calculation scripts. Other fields use widget events.
/// When calculating a choice, assign the string export value to `event.value`
/// even for numeric options. Supply the initial selection separately.
///
/// ```compile_fail
/// use krilla::form::FormField;
/// FormField::push_button("reset".into()).with_action_calculate(None);
/// ```
#[derive(Debug, Default)]
pub struct FormField<T> {
    // The address of a field can change before registration. A shared
    // identity remains stable across moves and never enters the PDF.
    owner: Arc<()>,
    widget_layout: Option<WidgetLayout>,
    name: String,
    alt_name: Option<String>,
    mapping_name: Option<String>,
    flags: FieldFlags,
    explicit_flags: FieldFlags,
    inherit_type: bool,
    inherit_flags: bool,
    pub(crate) identifier: Option<Ref>,
    pub(crate) annotations: Vec<WidgetId>,
    kind: T,
    actions: FieldActions,
    location: Option<Location>,
}

impl<T> FormField<T> {
    /// Override the document's widget layout for this field. Multiple widgets
    /// always remain separate, even with [WidgetLayout::MergeSingle].
    pub fn set_widget_layout(&mut self, layout: WidgetLayout) {
        self.widget_layout = Some(layout);
    }

    /// Override the document's widget layout for this field.
    pub fn with_widget_layout(mut self, layout: WidgetLayout) -> Self {
        self.set_widget_layout(layout);
        self
    }

    /// The field's alternative name (/TU), if supplied. A producer can reuse
    /// this text for /Contents when it describes the individual widget.
    pub fn alt_name(&self) -> Option<&str> {
        self.alt_name.as_deref()
    }

    /// Set the alternative name of the field.
    /// This is used to refer to this field in the user interface,
    /// as well as for accessibility purposes.
    ///
    /// For PDF/UA-1, supply a nonempty name or set alternate text on
    /// the enclosing structure element of every visible widget.
    pub fn set_alt_name(&mut self, alt_name: Option<String>) {
        self.alt_name = alt_name;
    }

    /// Set the alternative name of the field.
    /// This is used to refer to this field in the user interface,
    /// as well as for accessibility purposes.
    ///
    /// For PDF/UA-1, supply a nonempty name or set alternate text on
    /// the enclosing structure element of every visible widget.
    pub fn with_alt_name(mut self, alt_name: Option<String>) -> Self {
        self.set_alt_name(alt_name);
        self
    }

    /// Set the mapping name of the field.
    /// This is used during submission/export.
    pub fn set_mapping_name(&mut self, mapping_name: Option<String>) {
        self.mapping_name = mapping_name;
    }

    /// Set the mapping name of the field.
    /// This is used during submission/export.
    pub fn with_mapping_name(mut self, mapping_name: Option<String>) -> Self {
        self.set_mapping_name(mapping_name);
        self
    }

    /// Set whether the field is read-only. Default: `false`.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.explicit_flags.insert(FieldFlags::READ_ONLY);
        self.flags.set(FieldFlags::READ_ONLY, read_only);
    }

    /// Set whether the field is read-only. Default: `false`.
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.set_read_only(read_only);
        self
    }

    /// Set whether the field is required. Default: `false`.
    pub fn set_required(&mut self, required: bool) {
        self.explicit_flags.insert(FieldFlags::REQUIRED);
        self.flags.set(FieldFlags::REQUIRED, required);
    }

    /// Set whether the field is required. Default: `false`.
    pub fn with_required(mut self, required: bool) -> Self {
        self.set_required(required);
        self
    }

    /// Set whether the field will be exported during submission. Default: `true`.
    pub fn set_export(&mut self, export: bool) {
        self.explicit_flags.insert(FieldFlags::NO_EXPORT);
        self.flags.set(FieldFlags::NO_EXPORT, !export);
    }

    /// Set whether the field will be exported during submission. Default: `true`.
    pub fn with_export(mut self, export: bool) -> Self {
        self.set_export(export);
        self
    }

    /// Set the location of the field.
    pub fn set_location(&mut self, location: Option<Location>) {
        self.location = location;
    }

    /// Set the location of the field.
    pub fn with_location(mut self, location: Option<Location>) -> Self {
        self.set_location(location);
        self
    }

    pub(crate) fn owns(&self, widget: &WidgetAnnotationKind) -> bool {
        let owner = match widget {
            WidgetAnnotationKind::Simple(w) => &w.owner,
            WidgetAnnotationKind::Named(w) => &w.owner,
            WidgetAnnotationKind::DualState(w) => &w.owner,
        };
        Arc::ptr_eq(&self.owner, owner)
    }

    fn resolve_widgets(
        &self,
        default: WidgetLayout,
        pending: &mut PendingWidgets<'_>,
        singles: &mut HashMap<WidgetId, Ref>,
        check_variable_text: bool,
    ) -> KrillaResult<()> {
        for id in &self.annotations {
            let (parent, widget) = pending.remove(id).ok_or(KrillaError::InvalidWidget(
                "field references a missing or previously claimed widget",
            ))?;
            // Separate documents can allocate the same page index and PDF ref.
            if self.identifier != Some(parent) || !self.owns(widget) {
                return Err(KrillaError::InvalidWidget(
                    "widget parent does not match field",
                ));
            }
            if check_variable_text
                && matches!(widget, WidgetAnnotationKind::Simple(w) if w.text_without_variable_section())
            {
                return Err(KrillaError::InvalidTextAppearance(
                    "text in a variable field appearance needs a /Tx section",
                ));
            }
            if self.annotations.len() == 1
                && self.widget_layout.unwrap_or(default) == WidgetLayout::MergeSingle
            {
                singles.insert(*id, parent);
            }
        }
        Ok(())
    }
}

impl FormField<kind::PushButton> {
    /// Create a push button field.
    /// The field name must not contain any period character (`.`).
    pub fn push_button(name: String) -> Self {
        Self {
            name,
            flags: FieldFlags::PUSHBUTTON,
            ..Default::default()
        }
    }

    /// Create a widget annotation for the push button field.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `appearance`: The appearance of the widget annotation.
    pub fn new_widget(
        &self,
        rect: Rect,
        appearance: Stream,
    ) -> WidgetAnnotation<NamedAppearanceStream> {
        WidgetAnnotation::named(self.owner.clone(), rect, "Yes".to_string(), appearance)
    }
}

impl FormField<kind::Checkbox> {
    /// Create a checkbox field.
    /// The field name must not contain any period character (`.`).
    pub fn checkbox(name: String, checked: bool) -> Self {
        Self {
            name,
            kind: Checkbox {
                checked: checked.then_some(0),
                explicit_checked: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Create a checkbox whose initial state is inherited from the closest
    /// enclosing group, or unchecked if no group provides a value.
    pub fn checkbox_inherited(name: String) -> Self {
        Self {
            name,
            ..Default::default()
        }
    }

    /// Set whether the checkbox is checked by default. `None` allows inheritance.
    pub fn set_default_checked(&mut self, checked: Option<bool>) {
        self.kind.explicit_default_checked = checked.is_some();
        self.kind.default_checked = checked.unwrap_or(false).then_some(0);
    }

    /// Set whether the checkbox is checked by default.
    pub fn with_default_checked(mut self, checked: Option<bool>) -> Self {
        self.set_default_checked(checked);
        self
    }

    /// Create a widget annotation for the checkbox field.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `off_appearance`: The appearance of the widget annotation when the checkbox is unchecked.
    /// - `on_appearance`: The appearance of the widget annotation when the checkbox is checked.
    pub fn new_widget(
        &self,
        rect: Rect,
        off_appearance: Stream,
        on_appearance: Stream,
    ) -> WidgetAnnotation<DualStateAppearanceStream> {
        WidgetAnnotation::dual(
            self.owner.clone(),
            rect,
            self.kind.checked.is_some(),
            "Off".to_string(),
            off_appearance,
            "Yes".to_string(),
            on_appearance,
        )
    }
}

impl FormField<kind::Radio> {
    /// Create a radio group field.
    /// The field name must not contain any period character (`.`).
    /// With [`None`], inherit the group value or leave all options unselected.
    /// Use `Some("Off".into())` to explicitly clear an inherited selection.
    pub fn radio(name: String, value: Option<String>) -> Self {
        Self {
            name,
            flags: FieldFlags::RADIO,
            kind: Radio {
                value,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Set the value restored by a reset. Use a value of one of the widgets.
    /// With [`None`], inherit the group default or clear the selection if
    /// allowed. Otherwise restore the initial selection for groups with widgets.
    pub fn set_default_value(&mut self, value: Option<String>) {
        self.kind.default_value = value;
    }

    /// Set the value restored by a reset. Use a value of one of the widgets.
    /// With [`None`], inherit the group default or clear the selection if
    /// allowed. Otherwise restore the initial selection for groups with widgets.
    pub fn with_default_value(mut self, value: Option<String>) -> Self {
        self.set_default_value(value);
        self
    }

    /// Set whether to allow unselecting all buttons of the radio group.
    /// If disabled, the group needs a widget and an initial selection, which
    /// also serves as its [default value](Self::set_default_value) unless overridden.
    /// Default: true
    pub fn set_allow_toggling_off(&mut self, allow_off: bool) {
        self.flags.set(FieldFlags::NO_TOGGLE_TO_OFF, !allow_off);
    }

    /// Set whether to allow unselecting all buttons of the radio group.
    /// If disabled, the group needs a widget and an initial selection, which
    /// also serves as its [default value](Self::set_default_value) unless overridden.
    /// Default: true
    pub fn with_allow_toggling_off(mut self, allow_off: bool) -> Self {
        self.set_allow_toggling_off(allow_off);
        self
    }

    /// Set whether to toggle on all buttons with the same value simultaneously (PDF 1.5+).
    /// Default: false
    pub fn set_radios_in_unison(&mut self, in_unison: bool) {
        self.flags.set(FieldFlags::RADIOS_IN_UNISON, in_unison);
    }

    /// Set whether to toggle on all buttons with the same value simultaneously (PDF 1.5+).
    /// Default: false
    pub fn with_radios_in_unison(mut self, in_unison: bool) -> Self {
        self.set_radios_in_unison(in_unison);
        self
    }

    /// Create a widget annotation for the radio group field, which is automatically marked as
    /// selected if the value matches the field's value.
    /// If [radios in unison](Self::set_radios_in_unison) is `false` (default) and two or more
    /// annotations share the same `value`, [`Self::new_widget_with_selected`] must be used instead.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `value`: The value the widget annotation represents in the radio group. Cannot be 'Off'.
    /// - `off_appearance`: The appearance of the widget annotation when the radio button is off.
    /// - `on_appearance`: The appearance of the widget annotation when the radio button is on.
    pub fn new_widget(
        &self,
        rect: Rect,
        value: String,
        off_appearance: Stream,
        on_appearance: Stream,
    ) -> WidgetAnnotation<DualStateAppearanceStream> {
        self.new_widget_with_selected(
            rect,
            self.kind.value.as_ref() == Some(&value),
            value,
            off_appearance,
            on_appearance,
        )
    }

    /// Create a widget annotation for the radio group field, manually specifying whether the radio
    /// button is selected.
    /// This must be used if [radios in unison](Self::set_radios_in_unison) is `false` (default)
    /// and two or more annotations share the same `value`.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `selected`: Whether this widget annotation (radio button) is selected.
    /// - `value`: The value the widget annotation represents in the radio group. Cannot be 'Off'.
    /// - `off_appearance`: The appearance of the widget annotation when the radio button is off.
    /// - `on_appearance`: The appearance of the widget annotation when the radio button is on.
    pub fn new_widget_with_selected(
        &self,
        rect: Rect,
        selected: bool,
        value: String,
        off_appearance: Stream,
        on_appearance: Stream,
    ) -> WidgetAnnotation<DualStateAppearanceStream> {
        WidgetAnnotation::dual(
            self.owner.clone(),
            rect,
            selected,
            "Off".to_string(),
            off_appearance,
            value,
            on_appearance,
        )
    }

    // ISO 32000-1, Table 226 and §12.7.4.2.4. The field stores one
    // value. Its widgets may repeat that name, even on different pages.
    fn validate_states(&self, pending: &PendingWidgets<'_>) -> KrillaResult<()> {
        let invalid = |reason: &str| {
            KrillaError::InvalidChoice(format!("radio group {:?}: {reason}", self.name))
        };
        let value = self.kind.value.as_deref().unwrap_or("Off");
        let default = self.kind.default_value.as_deref().unwrap_or("Off");
        // ISO 32000-1 §7.3.5 excludes NUL even when escaped. With /Opt
        // only numeric indices become PDF names, not the logical values.
        let check_name = |name: &str| {
            if self.kind.export_values.is_none() && name.contains('\0') {
                return Err(invalid("radio state names cannot contain NUL"));
            }
            Ok(())
        };
        check_name(value)?;
        check_name(default)?;
        if self.annotations.is_empty() {
            // Tables 226 (PDF 1.7) and 229 (PDF 2.0) require an actual
            // selected button, even if a field value was supplied.
            if self.flags.contains(FieldFlags::NO_TOGGLE_TO_OFF) {
                return Err(invalid("NoToggleToOff requires a selectable widget"));
            }
            return Ok(());
        }
        let unison = self.flags.contains(FieldFlags::RADIOS_IN_UNISON);
        if value == "Off" && self.flags.contains(FieldFlags::NO_TOGGLE_TO_OFF) {
            return Err(invalid("NoToggleToOff requires a selection"));
        }

        let mut selected = false;
        let mut has_default = default == "Off";
        for id in &self.annotations {
            let Some((_, WidgetAnnotationKind::DualState(widget))) = pending.get(id) else {
                return Err(invalid("missing two-state widget"));
            };
            let (name, active) = widget.on_state();
            check_name(name)?;
            if name == "Off" {
                return Err(invalid("Off is reserved for the unselected state"));
            }
            has_default |= name == default;
            if active {
                if name != value {
                    return Err(invalid("active widget does not match the field value"));
                }
                if selected && !unison {
                    return Err(invalid("multiple active widgets require RadiosInUnison"));
                }
                selected = true;
            } else if unison && name == value {
                return Err(invalid(
                    "RadiosInUnison requires all matching widgets to be active",
                ));
            }
        }
        if !selected && value != "Off" {
            return Err(invalid("no active widget for the field value"));
        }
        if !has_default {
            return Err(invalid("no widget for the default value"));
        }
        Ok(())
    }
}

/// A field event whose first action must be JavaScript (ISO 32000-1, Table 196).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FieldEvent {
    /// Text input or a selection change.
    Keystroke,
    /// Before committing a value.
    Validate,
    /// Before displaying the value.
    Format,
    /// Recalculate this field in the document calculation order.
    Calculate,
}

impl FieldEvent {
    fn key(self) -> pdf_writer::Name<'static> {
        pdf_writer::Name(match self {
            Self::Keystroke => b"K",
            Self::Validate => b"V",
            Self::Format => b"F",
            Self::Calculate => b"C",
        })
    }
}

// Absence means inherit. Keep explicit opt-outs through nested groups until
// the effective set of handlers is known at the terminal field.
#[derive(Clone, Debug)]
enum FieldHandler {
    Local(Box<Action>),
    Shared(Arc<JavaScriptAction>),
}

type FieldActions = BTreeMap<FieldEvent, Option<FieldHandler>>;

// ISO 32000-1 §12.6.3, Table 196 and Note 2. A button can have widget
// events, but cannot own any of these four field events.
trait SupportsFieldActions {}
impl SupportsFieldActions for kind::Text {}
impl SupportsFieldActions for kind::ComboBox {}
impl SupportsFieldActions for kind::ListBox {}

#[allow(private_bounds)]
impl<T: SupportsFieldActions> FormField<T> {
    /// Replace a field handler with a script followed by one or more actions.
    ///
    /// The script is always first. Use [`Action::then`] to chain further actions
    /// in `next`. The corresponding single-script setter clears the whole chain
    /// when passed `None`.
    pub fn set_action_sequence(
        &mut self,
        event: FieldEvent,
        script: JavaScriptAction,
        next: impl Into<Action>,
    ) {
        self.set_handler(event, Some(Action::from(script).then(next)));
    }

    /// Set a field script and its follow-up actions. See [`Self::set_action_sequence`].
    pub fn with_action_sequence(
        mut self,
        event: FieldEvent,
        script: JavaScriptAction,
        next: impl Into<Action>,
    ) -> Self {
        self.set_action_sequence(event, script, next);
        self
    }

    /// Set the script triggered by text input or a selection change.
    /// Passing `None` also suppresses the group default for this event.
    pub fn set_action_keystroke(&mut self, action: Option<JavaScriptAction>) {
        self.set_handler(FieldEvent::Keystroke, action.map(Action::from));
    }

    /// Set the script triggered by text input or a selection change.
    /// Passing `None` also suppresses the group default for this event.
    pub fn with_action_keystroke(mut self, action: Option<JavaScriptAction>) -> Self {
        self.set_action_keystroke(action);
        self
    }

    /// Set the script triggered before committing the value.
    /// Passing `None` also suppresses the group default for this event.
    pub fn set_action_validate(&mut self, action: Option<JavaScriptAction>) {
        self.set_handler(FieldEvent::Validate, action.map(Action::from));
    }

    /// Set the script triggered before committing the value.
    /// Passing `None` also suppresses the group default for this event.
    pub fn with_action_validate(mut self, action: Option<JavaScriptAction>) -> Self {
        self.set_action_validate(action);
        self
    }

    /// Set the script triggered when formatting the displayed value.
    /// Passing `None` also suppresses the group default for this event.
    pub fn set_action_format(&mut self, action: Option<JavaScriptAction>) {
        self.set_handler(FieldEvent::Format, action.map(Action::from));
    }

    /// Set the script triggered when formatting the displayed value.
    /// Passing `None` also suppresses the group default for this event.
    pub fn with_action_format(mut self, action: Option<JavaScriptAction>) -> Self {
        self.set_action_format(action);
        self
    }

    /// Set the script triggered when recalculating the value. Include this field in [`Document::set_calculation_order`](crate::Document::set_calculation_order).
    /// Passing `None` also suppresses the group default for this event.
    pub fn set_action_calculate(&mut self, action: Option<JavaScriptAction>) {
        self.set_handler(FieldEvent::Calculate, action.map(Action::from));
    }

    /// Set the script triggered when recalculating the value. Include this field in [`Document::set_calculation_order`](crate::Document::set_calculation_order).
    /// Passing `None` also suppresses the group default for this event.
    pub fn with_action_calculate(mut self, action: Option<JavaScriptAction>) -> Self {
        self.set_action_calculate(action);
        self
    }

    fn calculation_target(&mut self, sc: &mut SerializeContext) -> Option<(&str, Ref)> {
        self.actions.get(&FieldEvent::Calculate)?.as_ref()?;
        let id = *self.identifier.get_or_insert_with(|| sc.new_ref());
        Some((&self.name, id))
    }

    fn set_handler(&mut self, event: FieldEvent, action: Option<Action>) {
        self.actions.insert(
            event,
            action.map(|action| FieldHandler::Local(Box::new(action))),
        );
    }
}

const HARD_BREAKS: &[char] = &[
    '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
];

fn check_length(value: &str, limit: i32) -> KrillaResult<()> {
    use unicode_segmentation::UnicodeSegmentation;
    if value.graphemes(true).nth(limit as usize).is_some() {
        return Err(KrillaError::InvalidTextAppearance(
            "text field value exceeds MaxLen",
        ));
    }
    Ok(())
}

impl FormField<kind::Text> {
    /// Create a text field.
    /// The field name must not contain any period character (`.`).
    pub fn text(name: String) -> Self {
        Self {
            name,
            ..Default::default()
        }
    }

    /// Set whether the field should accept text across multiple lines.
    /// Default: false
    pub fn set_multiline(&mut self, multiline: bool) {
        self.flags.set(FieldFlags::MULTILINE, multiline);
    }

    /// Set whether the field should accept text across multiple lines.
    /// Default: false
    pub fn with_multiline(mut self, multiline: bool) -> Self {
        self.set_multiline(multiline);
        self
    }

    /// Compatibility alias for [Self::set_multiline].
    pub fn set_mutliline(&mut self, multiline: bool) {
        self.set_multiline(multiline);
    }

    /// Compatibility alias for [Self::with_multiline].
    pub fn with_mutliline(self, multiline: bool) -> Self {
        self.with_multiline(multiline)
    }

    /// Allow a reader to scroll text beyond the widget bounds (default: true).
    /// Disabling scrolling does not truncate the stored value. Check the
    /// initial layout when using a fixed size or a small widget. Even
    /// automatic multiline fitting has a minimum size of four points.
    pub fn set_scrollable(&mut self, scrollable: bool) {
        self.flags.set(FieldFlags::DO_NOT_SCROLL, !scrollable);
    }

    /// Allow a reader to scroll text beyond the widget bounds (default: true).
    pub fn with_scrollable(mut self, scrollable: bool) -> Self {
        self.set_scrollable(scrollable);
        self
    }

    /// Set whether the field should be treated as secret input (e.g., a password).
    /// Nonempty current values, defaults and display overrides fail at export.
    /// Keep custom appearance streams empty. Krilla does not inspect their contents.
    /// Default: false
    pub fn set_password(&mut self, password: bool) {
        self.flags.set(FieldFlags::PASSWORD, password);
    }

    /// Set whether to use secret input. See [Self::set_password].
    pub fn with_password(mut self, password: bool) -> Self {
        self.set_password(password);
        self
    }

    /// Mark this field as a file selector (PDF 1.4, `FileSelect`). A reader
    /// may submit the contents of the selected file. Krilla only writes the
    /// flag and never opens a file from the field value. Incompatible with
    /// comb and rich text fields.
    pub fn set_file_select(&mut self, file_select: bool) {
        self.flags.set(FieldFlags::FILE_SELECT, file_select);
    }

    /// Set whether the field selects a file. See [Self::set_file_select].
    pub fn with_file_select(mut self, file_select: bool) -> Self {
        self.set_file_select(file_select);
        self
    }

    /// Divide the field into cells (PDF 1.5 or later). Requires a positive
    /// [maximum length](Self::set_max_length) and single-line, non-password input.
    /// Default: false
    pub fn set_comb(&mut self, comb: bool) {
        self.flags.set(FieldFlags::COMB, comb);
    }

    /// Divide the field into cells (PDF 1.5 or later). Requires a positive
    /// [maximum length](Self::set_max_length) and single-line, non-password input.
    /// Default: false
    pub fn with_comb(mut self, comb: bool) -> Self {
        self.set_comb(comb);
        self
    }

    /// Set a nonnegative character limit. Comb fields require a positive limit.
    /// [`None`] inherits the nearest [group limit](FieldGroupDefaults::with_max_length),
    /// or leaves the length unrestricted when no group sets a limit.
    /// Krilla counts extended grapheme clusters in current and default values
    /// and rejects overflow at export. PDF readers may count differently during editing.
    pub fn set_max_length(&mut self, max_len: Option<i32>) {
        self.kind.max_length = max_len;
    }

    /// Set a character limit. See [Self::set_max_length].
    pub fn with_max_length(mut self, max_len: Option<i32>) -> Self {
        self.set_max_length(max_len);
        self
    }

    /// Set the value of the text field.
    /// Clears rich text and display overrides. Custom streams must be updated by the caller.
    /// Values over 32,767 encoded bytes use text streams and require PDF 1.5+.
    pub fn set_value(&mut self, value: Option<String>) {
        self.flags.remove(FieldFlags::RICH_TEXT);
        self.kind.rich = None;
        #[cfg(feature = "simple-text")]
        {
            self.kind.display_value = None;
        }
        self.kind.value = value;
    }

    /// Set the value of the text field.
    /// Clears rich text and display overrides. Custom streams must be updated by the caller.
    /// Values over 32,767 encoded bytes use text streams and require PDF 1.5+.
    pub fn with_value(mut self, value: Option<String>) -> Self {
        self.set_value(value);
        self
    }

    /// Set the default value of the text field.
    pub fn set_default_value(&mut self, value: Option<String>) {
        self.kind.default_value = value;
    }

    /// Set the default value of the text field.
    pub fn with_default_value(mut self, value: Option<String>) -> Self {
        self.set_default_value(value);
        self
    }

    /// Set whether to enable spell checking on this field.
    /// Default: true
    pub fn set_spellcheck(&mut self, spellcheck: bool) {
        self.flags.set(FieldFlags::DO_NOT_SPELL_CHECK, !spellcheck);
    }

    /// Set whether to enable spell checking on this field.
    /// Default: true
    pub fn with_spellcheck(mut self, spellcheck: bool) -> Self {
        self.set_spellcheck(spellcheck);
        self
    }

    /// Set the editing appearance. Styled widgets inherit these settings at export.
    /// Automatic widgets with an explicit drawing style use that style for the initial display.
    pub fn set_appearance(&mut self, appearance: VariableAppearance) {
        self.kind.variable_text.explicit_appearance = true;
        self.kind.variable_text.appearance = VariableAppearanceData::Value(appearance);
    }

    /// Set the editing appearance. Styled widgets inherit these settings at export.
    /// Automatic widgets with an explicit drawing style use that style for the initial display.
    pub fn with_appearance(mut self, appearance: VariableAppearance) -> Self {
        self.set_appearance(appearance);
        self
    }

    /// Set the horizontal alignment for automatic appearances and editing.
    /// Custom streams must position their own text.
    pub fn set_text_alignment(&mut self, alignment: TextAlignment) {
        self.kind.variable_text.explicit_alignment = true;
        self.kind.variable_text.text_alignment = alignment;
    }

    /// Set the horizontal alignment for automatic appearances and editing.
    /// Custom streams must position their own text.
    pub fn with_text_alignment(mut self, alignment: TextAlignment) -> Self {
        self.set_text_alignment(alignment);
        self
    }

    /// Create a widget annotation for the text field.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `appearance`: The appearance of the widget annotation, which should match the current
    ///   value of this field. It must contain [variable text marked content](crate::surface::Surface::start_variable_text).
    pub fn new_widget(
        &self,
        rect: Rect,
        appearance: Stream,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        WidgetAnnotation::simple(self.owner.clone(), rect, appearance)
    }

    fn validate_limits(&self, version: PdfVersion) -> KrillaResult<()> {
        use KrillaError::InvalidTextAppearance;

        self.validate_rich_text(version)?;
        // ISO 32000-2 §12.7.5.3, Table 232 (errata). Zero is valid for ordinary text.
        if self.kind.max_length.is_some_and(|n| n < 0) {
            return Err(InvalidTextAppearance("MaxLen cannot be negative"));
        }
        let comb = self.flags.contains(FieldFlags::COMB);
        if comb {
            // ISO 32000-1, Table 228. These constraints apply even without an /AP.
            if version < PdfVersion::Pdf15 {
                return Err(InvalidTextAppearance(
                    "comb fields require PDF 1.5 or later",
                ));
            }
            if self
                .flags
                .intersects(FieldFlags::MULTILINE | FieldFlags::PASSWORD | FieldFlags::FILE_SELECT)
            {
                return Err(InvalidTextAppearance("incompatible comb field flags"));
            }
            if self.kind.max_length.unwrap_or(0) == 0 {
                return Err(InvalidTextAppearance(
                    "comb fields require a positive MaxLen",
                ));
            }
        }

        // Validate the final values once, even for custom or absent widgets.
        // A formatted label can exceed MaxLen, but must fit a comb and must
        // never prefill a password. Do not copy sensitive text into errors.
        let password = self.flags.contains(FieldFlags::PASSWORD);
        let values = self.kind.value.iter().chain(&self.kind.default_value);
        for value in values.clone() {
            text_stream::check(version, value)?;
        }
        #[cfg(feature = "simple-text")]
        let values = values.chain(self.kind.display_value.iter().filter(|_| comb || password));
        for value in values {
            if password && !value.is_empty() {
                return Err(InvalidTextAppearance("password fields must start empty"));
            }
            if !self.flags.contains(FieldFlags::MULTILINE) && value.contains(HARD_BREAKS) {
                return Err(InvalidTextAppearance(
                    "single-line field values cannot contain line breaks",
                ));
            }
            if let Some(limit) = self.kind.max_length {
                check_length(value, limit)?;
            }
        }
        Ok(())
    }
}

impl FormField<kind::ListBox> {
    /// Create a listbox field.
    /// The field name must not contain any period character (`.`).
    pub fn listbox(name: String) -> Self {
        Self {
            name,
            ..Default::default()
        }
    }

    /// Set the options available on the listbox.
    pub fn set_options(&mut self, options: Vec<ChoiceOption>) {
        self.kind.options = options;
    }

    /// Set the options available on the listbox.
    pub fn with_options(mut self, options: Vec<ChoiceOption>) -> Self {
        self.set_options(options);
        self
    }

    /// Set whether to accept selecting more than one option at a time.
    /// Default: false
    pub fn set_multiple_options(&mut self, multiple_options: bool) {
        self.flags.set(FieldFlags::MULTI_SELECT, multiple_options);
    }

    /// Set whether to accept selecting more than one option at a time.
    /// Default: false
    pub fn with_multiple_options(mut self, multiple_options: bool) -> Self {
        self.set_multiple_options(multiple_options);
        self
    }

    /// Select [options](Self::set_options) by their original zero-based indices.
    /// An empty list clears the local selection and allows inheritance.
    /// Automatic widgets reflect the final selection. Update custom streams separately.
    pub fn set_value(&mut self, mut value: Vec<usize>) {
        value.sort_unstable(); // indexes must be sorted in the `/I` entry
        self.kind.value = value;
    }

    /// Set the [current selection](Self::set_value).
    pub fn with_value(mut self, value: Vec<usize>) -> Self {
        self.set_value(value);
        self
    }

    /// Choose the reset selection by original zero-based indices without
    /// changing the current selection. An empty list allows inheritance.
    /// Use unique [export values](kind::ChoiceOption) for a predictable reset.
    pub fn set_default_value(&mut self, value: Vec<usize>) {
        self.kind.default_value = value;
    }

    /// Set the [reset selection](Self::set_default_value).
    pub fn with_default_value(mut self, value: Vec<usize>) -> Self {
        self.set_default_value(value);
        self
    }

    /// Set the editing appearance. Styled widgets inherit these settings at export.
    /// Automatic widgets with an explicit drawing style use that style for the initial display.
    pub fn set_appearance(&mut self, appearance: VariableAppearance) {
        self.kind.variable_text.explicit_appearance = true;
        self.kind.variable_text.appearance = VariableAppearanceData::Value(appearance);
    }

    /// Set the editing appearance. Styled widgets inherit these settings at export.
    /// Automatic widgets with an explicit drawing style use that style for the initial display.
    pub fn with_appearance(mut self, appearance: VariableAppearance) -> Self {
        self.set_appearance(appearance);
        self
    }

    /// Set the horizontal alignment for automatic appearances and editing.
    /// Custom streams must position their own text.
    pub fn set_text_alignment(&mut self, alignment: TextAlignment) {
        self.kind.variable_text.explicit_alignment = true;
        self.kind.variable_text.text_alignment = alignment;
    }

    /// Set the horizontal alignment for automatic appearances and editing.
    /// Custom streams must position their own text.
    pub fn with_text_alignment(mut self, alignment: TextAlignment) -> Self {
        self.set_text_alignment(alignment);
        self
    }

    /// Create a widget annotation for the listbox field.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `appearance`: The appearance of the widget annotation, which should match the current
    ///   value of this field. It must contain [variable text marked content](crate::surface::Surface::start_variable_text).
    pub fn new_widget(
        &self,
        rect: Rect,
        appearance: Stream,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        WidgetAnnotation::simple(self.owner.clone(), rect, appearance)
    }
}

impl FormField<kind::ComboBox> {
    /// Create a combobox field.
    /// The field name must not contain any period character (`.`).
    pub fn combobox(name: String) -> Self {
        Self {
            name,
            flags: FieldFlags::COMBO,
            ..Default::default()
        }
    }

    /// Set the options available on the combobox.
    pub fn set_options(&mut self, options: Vec<ChoiceOption>) {
        self.kind.options = options;
    }

    /// Set the options available on the combobox.
    pub fn with_options(mut self, options: Vec<ChoiceOption>) -> Self {
        self.set_options(options);
        self
    }

    /// Set whether to allow a free-form text option in addition to the given available options.
    /// Default: false
    pub fn set_edit(&mut self, edit: bool) {
        self.flags.set(FieldFlags::EDIT, edit);
    }

    /// Set whether to allow a free-form text option in addition to the given available options.
    /// Default: false
    pub fn with_edit(mut self, edit: bool) -> Self {
        self.set_edit(edit);
        self
    }

    /// Set whether to enable spell checking on this field.
    /// Disabling spell checking requires [the edit flag](Self::set_edit) at export.
    /// Default: true
    pub fn set_spellcheck(&mut self, spellcheck: bool) {
        self.flags.set(FieldFlags::DO_NOT_SPELL_CHECK, !spellcheck);
    }

    /// Set whether to enable spell checking on this field.
    /// Disabling spell checking requires [the edit flag](Self::set_edit) at export.
    /// Default: true
    pub fn with_spellcheck(mut self, spellcheck: bool) -> Self {
        self.set_spellcheck(spellcheck);
        self
    }

    /// Select an [option](Self::set_options) by its original zero-based index,
    /// replacing any custom text. `None` clears the local selection and allows inheritance.
    /// Automatic widgets reflect the final selection. Update custom streams separately.
    pub fn set_value(&mut self, value: Option<usize>) {
        self.kind.custom_value = None;
        self.kind.value = value;
    }

    /// Set the [current selection](Self::set_value).
    pub fn with_value(mut self, value: Option<usize>) -> Self {
        self.set_value(value);
        self
    }

    /// Choose the reset option by its original zero-based index, replacing any
    /// custom reset text. `None` allows inheritance. The current selection is unchanged.
    /// Use unique [export values](kind::ChoiceOption) for a predictable reset.
    pub fn set_default_value(&mut self, value: Option<usize>) {
        self.kind.custom_default_value = None;
        self.kind.default_value = value;
    }

    /// Set the [reset selection](Self::set_default_value).
    pub fn with_default_value(mut self, value: Option<usize>) -> Self {
        self.set_default_value(value);
        self
    }

    /// Set the editing appearance. Styled widgets inherit these settings at export.
    /// Automatic widgets with an explicit drawing style use that style for the initial display.
    pub fn set_appearance(&mut self, appearance: VariableAppearance) {
        self.kind.variable_text.explicit_appearance = true;
        self.kind.variable_text.appearance = VariableAppearanceData::Value(appearance);
    }

    /// Set the editing appearance. Styled widgets inherit these settings at export.
    /// Automatic widgets with an explicit drawing style use that style for the initial display.
    pub fn with_appearance(mut self, appearance: VariableAppearance) -> Self {
        self.set_appearance(appearance);
        self
    }

    /// Set the horizontal alignment for automatic appearances and editing.
    /// Custom streams must position their own text.
    pub fn set_text_alignment(&mut self, alignment: TextAlignment) {
        self.kind.variable_text.explicit_alignment = true;
        self.kind.variable_text.text_alignment = alignment;
    }

    /// Set the horizontal alignment for automatic appearances and editing.
    /// Custom streams must position their own text.
    pub fn with_text_alignment(mut self, alignment: TextAlignment) -> Self {
        self.set_text_alignment(alignment);
        self
    }

    /// Create a widget annotation for the combobox field.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `appearance`: The appearance of the widget annotation, which should match the current
    ///   value of this field. It must contain [variable text marked content](crate::surface::Surface::start_variable_text).
    pub fn new_widget(
        &self,
        rect: Rect,
        appearance: Stream,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        WidgetAnnotation::simple(self.owner.clone(), rect, appearance)
    }
}

impl FormField<kind::Signature> {
    /// Create an unsigned signature field. This adds a placeholder for a
    /// signer, without a signature value, certificate or byte range.
    /// The default lock covers all fields on PDF 1.5+ and is omitted on PDF 1.4.
    /// In PDF 2.0 each signature field may have at most one widget.
    /// The field name must not contain any period character (`.`).
    pub fn signature(name: String) -> Self {
        Self {
            name,
            ..Default::default()
        }
    }

    /// Set which fields to lock when the document is signed via this signature field.
    /// Explicit locks require PDF 1.5+. Names must refer to fields or groups
    /// in the final tree, including their full path from the root.
    pub fn set_lock_field_filter(&mut self, field_filter: kind::SignatureLockFieldFilter) {
        self.kind.lock = kind::SignatureLock::Explicit(field_filter);
    }

    /// Set which fields to lock when the document is signed via this signature field.
    /// See [Self::set_lock_field_filter].
    pub fn with_lock_field_filter(mut self, field_filter: kind::SignatureLockFieldFilter) -> Self {
        self.set_lock_field_filter(field_filter);
        self
    }

    /// Lock all fields except the other signature fields (PDF 1.5+).
    /// Use this on an earlier signature to allow subsequent signatures.
    /// Independent document permissions or other locks may still restrict signing.
    pub fn with_lock_except_other_signatures(mut self) -> Self {
        self.kind.lock = kind::SignatureLock::ExceptOtherSignatures;
        self
    }

    /// Lock only the other signature fields (PDF 1.5+), leaving data fields
    /// outside this lock. The targets are resolved from the final field tree.
    pub fn with_lock_only_other_signatures(mut self) -> Self {
        self.kind.lock = kind::SignatureLock::OnlyOtherSignatures;
        self
    }

    /// Omit the optional signature field lock dictionary, including any
    /// document permissions. Use [Self::set_lock_field_filter] to re-enable it.
    pub fn clear_lock(&mut self) {
        self.kind.lock = kind::SignatureLock::Disabled;
        self.kind.permissions = None;
    }

    /// Omit the lock dictionary. See [Self::clear_lock].
    pub fn without_lock(mut self) -> Self {
        self.clear_lock();
        self
    }

    /// Set the changes permitted after signing (`/Lock` → `/P`, PDF 2.0).
    /// Requires an enabled lock. Pass `None` to omit the entry. This does
    /// not change field flags or apply any restrictions before signing.
    pub fn set_lock_permissions(&mut self, permissions: Option<kind::SignaturePermissions>) {
        self.kind.permissions = permissions;
    }

    /// Set permissions after signing. See [Self::set_lock_permissions].
    pub fn with_lock_permissions(
        mut self,
        permissions: Option<kind::SignaturePermissions>,
    ) -> Self {
        self.set_lock_permissions(permissions);
        self
    }

    /// Create a widget annotation for the signature field.
    ///
    /// - `rect`: The bounding box of the widget annotation that it should cover on the page.
    /// - `appearance`: The appearance of the widget annotation.
    pub fn new_widget(
        &self,
        rect: Rect,
        appearance: Stream,
    ) -> WidgetAnnotation<SimpleAppearanceStream> {
        WidgetAnnotation::simple(self.owner.clone(), rect, appearance)
    }
}

#[allow(private_bounds)]
impl<T: SerializableField> FormField<T> {
    fn serialize_field(
        &self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
        parent_ref: Option<Ref>,
    ) -> KrillaResult<Ref> {
        let root_ref = self.identifier.unwrap_or_else(|| sc.new_ref());
        let pre_serialize_data = self.kind.pre_serialize(sc, chunk_container);
        let mut field = chunk_container.non_stream.fields.form_field(root_ref);

        field.partial_name(TextStr(&self.name));
        if !self.inherit_flags {
            field.field_flags(self.flags);
        }

        if let Some(parent_ref) = parent_ref {
            field.parent(parent_ref);
        }

        if let Some(alt_name) = &self.alt_name {
            field.alternate_name(TextStr(alt_name));
        }
        // ISO 14289-1 §7.18.1 applies per visible widget. A hidden or
        // cropped sibling cannot make another widget's description optional.
        if self.alt_name.as_ref().is_none_or(String::is_empty)
            && sc.accessibility() == Some(crate::configure::Accessibility::UA1)
        {
            let widgets = &sc.validation_store().widgets;
            if self
                .annotations
                .iter()
                .filter_map(|id| id.tag())
                .any(|id| widgets.get(&id).is_some_and(|w| w.visible && !w.has_alt))
            {
                sc.register_validation_error(ValidationError::MissingFieldAltName(self.location));
            }
        }

        if let Some(mapping_name) = &self.mapping_name {
            field.mapping_name(TextStr(mapping_name));
        }

        let widget = sc.merged_widgets.remove(&root_ref);
        let widget_actions = widget.as_ref().and_then(|w| w.actions.as_deref());
        let mut field_actions = self
            .actions
            .iter()
            .filter_map(|(event, handler)| Some((event, handler.as_ref()?)))
            .peekable();
        let has_field_actions = field_actions.peek().is_some();
        // In the merged layout even field events are in the annotation's
        // /AA dictionary. PDF/UA-2 requires /Contents on that widget.
        if widget.is_some()
            && has_field_actions
            && sc.accessibility() == Some(crate::configure::Accessibility::UA2)
        {
            if let Some(info) = self.annotations[0]
                .tag()
                .and_then(|id| sc.validation_store().widgets.get_mut(&id))
            {
                info.has_additional_actions = true;
            }
        }
        // A merged field and annotation can only have one /AA dictionary.
        if has_field_actions || widget_actions.is_some() {
            let mut aa = field.additional_actions();
            if let Some(actions) = widget_actions {
                actions.write(
                    &mut aa,
                    sc,
                    &mut chunk_container.streams.scripts,
                    widget.as_ref().and_then(|w| w.location),
                )?;
            }
            if has_field_actions {
                sc.register_validation_error(ValidationError::ContainsAdditionalActions(
                    self.location,
                ));
                for (event, handler) in field_actions {
                    match handler {
                        FieldHandler::Local(action) => {
                            action.serialize(
                                sc,
                                &mut chunk_container.streams.scripts,
                                aa.insert(event.key()).start(),
                                self.location,
                            )?;
                        }
                        FieldHandler::Shared(script) => {
                            let id = chunk_container.streams.field_script(sc, script)?;
                            aa.pair(event.key(), id);
                        }
                    }
                }
            }
        }
        if !self.inherit_type {
            field.field_type(T::FIELD_TYPE);
        }
        self.kind.serialize_field(&mut field, pre_serialize_data);

        if let Some(widget) = widget {
            widget.write(
                field.into_annotation(),
                sc,
                &mut chunk_container.streams.scripts,
            )?;
            return Ok(root_ref);
        }

        if !self.annotations.is_empty() {
            let annotations = self.annotations.iter().map(|identifier| match *identifier {
                WidgetId(PageTarget::Visible(i), j) => sc.page_infos()[i].annotations()[j].0,
                WidgetId(PageTarget::Template(id), j) => sc.template_annotations[&id][j],
            });
            field.children(annotations);
        }

        Ok(root_ref)
    }
}

pub(crate) trait SerializableField {
    const FIELD_TYPE: pdf_writer::types::FieldType;
    type PreSerializeData: Default;

    fn pre_serialize(
        &self,
        _sc: &mut SerializeContext,
        _chunk_container: &mut ChunkContainer,
    ) -> Self::PreSerializeData {
        Default::default()
    }

    fn serialize_field<'a>(
        &self,
        field: &mut pdf_writer::writers::Field<'a>,
        pre_serialize_data: Self::PreSerializeData,
    );
}

/// Field kind structs.
pub mod kind {
    use pdf_writer::{types::FieldType, Finish, Name, Ref, TextStr};

    use crate::chunk_container::ChunkContainer;
    use crate::configure::PdfVersion;
    use crate::serialize::SerializeContext;

    use super::choices::ChoiceComparator;
    use super::variable_text::VariableText;
    use super::{rich_text, text_stream, SerializableField};

    /// A push button.
    /// Create a field of this type via [`FormField::push_button`](super::FormField::push_button).
    #[derive(Debug, Clone, Default)]
    pub struct PushButton;

    impl SerializableField for PushButton {
        const FIELD_TYPE: FieldType = FieldType::Button;
        type PreSerializeData = ();

        fn serialize_field<'a>(
            &self,
            _: &mut pdf_writer::writers::Field<'a>,
            _: Self::PreSerializeData,
        ) {
        }
    }

    /// A checkbox.
    /// Create a field of this type via [`FormField::checkbox`](super::FormField::checkbox).
    #[derive(Debug, Clone, Default)]
    pub struct Checkbox {
        pub(super) inherit_value: bool,
        pub(super) inherit_default_value: bool,
        pub(super) explicit_checked: bool,
        pub(super) explicit_default_checked: bool,
        pub(super) checked: Option<usize>,
        pub(super) default_checked: Option<usize>,
        pub(super) on_name: Option<String>,
        pub(super) export_values: Option<Vec<String>>,
    }

    impl SerializableField for Checkbox {
        const FIELD_TYPE: FieldType = FieldType::Button;
        type PreSerializeData = ();

        fn serialize_field<'a>(
            &self,
            field: &mut pdf_writer::writers::Field<'a>,
            _: Self::PreSerializeData,
        ) {
            if !self.inherit_value {
                field.pair(Name(b"V"), Name(self.state_name(self.checked).as_bytes()));
            }
            if !self.inherit_default_value {
                field.pair(
                    Name(b"DV"),
                    Name(self.state_name(self.default_checked).as_bytes()),
                );
            }
            if let Some(values) = &self.export_values {
                field.button_options(values.iter().map(|value| TextStr(value)));
            }
        }
    }

    /// A radio group.
    /// Create a field of this type via [`FormField::radio`](super::FormField::radio).
    #[derive(Debug, Clone, Default)]
    pub struct Radio {
        pub(super) inherit_value: bool,
        pub(super) inherit_default_value: bool,
        pub(super) export_values: Option<Vec<String>>,
        pub(super) value: Option<String>,
        pub(super) default_value: Option<String>,
    }

    impl SerializableField for Radio {
        const FIELD_TYPE: FieldType = FieldType::Button;
        type PreSerializeData = ();

        fn serialize_field<'a>(
            &self,
            field: &mut pdf_writer::writers::Field<'a>,
            _: Self::PreSerializeData,
        ) {
            if !self.inherit_value {
                field.radio_value(Name(self.value.as_deref().unwrap_or("Off").as_bytes()));
            }
            if !self.inherit_default_value {
                field.radio_default_value(Name(
                    self.default_value.as_deref().unwrap_or("Off").as_bytes(),
                ));
            }
            if let Some(values) = &self.export_values {
                field.button_options(values.iter().map(|value| TextStr(value)));
            }
        }
    }

    /// A text field.
    /// Create a field of this type via [`FormField::text`](super::FormField::text).
    #[derive(Debug, Clone, Default)]
    pub struct Text {
        pub(super) rich: Option<Box<rich_text::RichValue>>,
        #[cfg(feature = "simple-text")]
        pub(super) display_value: Option<String>,
        pub(super) variable_text: VariableText,
        pub(super) value: Option<String>,
        pub(super) default_value: Option<String>,
        pub(super) max_length: Option<i32>,
        pub(super) inherit_value: bool,
        pub(super) inherit_default_value: bool,
        pub(super) inherit_max_length: bool,
    }

    impl SerializableField for Text {
        const FIELD_TYPE: FieldType = FieldType::Text;
        type PreSerializeData = text_stream::Prepared;

        fn pre_serialize(
            &self,
            sc: &mut SerializeContext,
            chunks: &mut ChunkContainer,
        ) -> Self::PreSerializeData {
            let mut prepare =
                |s: &str| text_stream::prepare(s, sc, &mut chunks.streams.field_values);
            let value = self
                .value
                .as_deref()
                .filter(|_| !self.inherit_value)
                .and_then(&mut prepare);
            let reset = self
                .default_value
                .as_deref()
                .filter(|_| !self.inherit_default_value)
                .and_then(&mut prepare);
            let rich = self.rich.as_ref().and_then(|rich| prepare(&rich.xml));
            text_stream::Prepared { value, reset, rich }
        }

        fn serialize_field<'a>(
            &self,
            field: &mut pdf_writer::writers::Field<'a>,
            data: Self::PreSerializeData,
        ) {
            if let Some(value) = self.value.as_ref().filter(|_| !self.inherit_value) {
                text_stream::write(field, Name(b"V"), value, data.value);
            }
            if let Some(value) = self
                .default_value
                .as_ref()
                .filter(|_| !self.inherit_default_value)
            {
                text_stream::write(field, Name(b"DV"), value, data.reset);
            }
            if let Some(rich) = &self.rich {
                field.vartext_default_style(TextStr(&rich.css));
                text_stream::write(field, Name(b"RV"), &rich.xml, data.rich);
            }
            if let Some(len) = self.max_length.filter(|_| !self.inherit_max_length) {
                field.text_max_len(len);
            }

            self.variable_text.serialize(field);
        }
    }

    /// An option for a listbox or combobox.
    ///
    /// When different labels share an export value, Krilla writes the current
    /// selection indices in `/I`. PDF stores the reset value in `/DV`
    /// without a corresponding index. A reader cannot tell which of those
    /// labels to restore. Inherited selections must identify unique options.
    #[derive(Debug, Clone, Default)]
    pub struct ChoiceOption {
        /// The export value stored in `/V` or `/DV` when this option is selected
        /// as the current or default value. It also serves as the label when
        /// [`display_name`](Self::display_name) is [`None`].
        pub value: String,
        /// The user-facing name of the option.
        pub display_name: Option<String>,
    }

    impl ChoiceOption {
        pub(super) fn label(&self) -> &str {
            self.display_name.as_deref().unwrap_or(&self.value)
        }

        /// Create a new choice option.
        pub fn new(value: String, display_name: Option<String>) -> Self {
            Self {
                value,
                display_name,
            }
        }

        // PDF 1.7 Table 231 discourages /I for single selection, but /V
        // alone cannot distinguish different labels with the same export.
        // Follow corrected PDF 2.0 Table 234 for this ambiguity in both
        // versions. Avoid redundant indices that can go stale on editing.
        fn ambiguous(options: &[Self]) -> bool {
            let mut labels = std::collections::HashMap::new();
            options.iter().any(|option| {
                labels
                    .insert(&option.value, option.label())
                    .is_some_and(|previous| previous != option.label())
            })
        }

        fn serialize<'a>(&self, options: &mut pdf_writer::writers::ChoiceOptions<'a>) {
            match &self.display_name {
                Some(display_name) => options.export(TextStr(display_name), TextStr(&self.value)),
                None => options.option(TextStr(&self.value)),
            };
        }
    }

    /// A listbox.
    /// Create a field of this type via [`FormField::listbox`](super::FormField::listbox).
    #[derive(Debug, Clone, Default)]
    pub struct ListBox {
        pub(super) comparator: Option<ChoiceComparator>,
        pub(super) inherit_value: bool,
        pub(super) inherit_default_value: bool,
        pub(super) top_index: usize,
        pub(super) variable_text: VariableText,
        pub(super) value: Vec<usize>,
        pub(super) default_value: Vec<usize>,
        pub(super) options: Vec<ChoiceOption>,
    }

    impl ListBox {
        fn get_option_value<'a>(&'a self, index: usize) -> TextStr<'a> {
            self.options
                .get(index)
                .map(|option| TextStr(&option.value))
                .expect("listbox value index is greater than options length")
        }
    }

    impl SerializableField for ListBox {
        const FIELD_TYPE: FieldType = FieldType::Choice;
        type PreSerializeData = ();

        fn serialize_field<'a>(
            &self,
            field: &mut pdf_writer::writers::Field<'a>,
            _: Self::PreSerializeData,
        ) {
            if self.top_index != 0 {
                field.choice_top_index(self.top_index as i32);
            }
            // PDF 1.7 Table 231 also requires /I for an array-valued /V.
            // PDF 2.0 Table 234 still permits it for multiple selections.
            if self.value.len() > 1 || ChoiceOption::ambiguous(&self.options) {
                field.choice_indices(self.value.iter().map(|i| *i as i32));
            }

            if !self.inherit_value {
                let mut value = self.value.iter().map(|i| self.get_option_value(*i));
                match self.value.len() {
                    0 | 1 => field.choice_value(value.next()),
                    _ => field.choice_values(value),
                };
            }

            if !self.inherit_default_value {
                let mut default_value =
                    self.default_value.iter().map(|i| self.get_option_value(*i));
                match self.default_value.len() {
                    0 | 1 => field.choice_default_value(default_value.next()),
                    _ => field.choice_default_values(default_value),
                };
            }

            let mut options = field.choice_options();
            for opt in &self.options {
                opt.serialize(&mut options)
            }
            options.finish();

            self.variable_text.serialize(field);
        }
    }

    /// A combobox.
    /// Create a field of this type via [`FormField::combobox`](super::FormField::combobox).
    #[derive(Debug, Clone, Default)]
    pub struct ComboBox {
        pub(super) comparator: Option<ChoiceComparator>,
        pub(super) inherit_value: bool,
        pub(super) inherit_default_value: bool,
        pub(super) custom_value: Option<String>,
        pub(super) custom_default_value: Option<String>,
        pub(super) variable_text: VariableText,
        pub(super) value: Option<usize>,
        pub(super) default_value: Option<usize>,
        pub(super) options: Vec<ChoiceOption>,
    }

    impl ComboBox {
        fn get_option_value<'a>(&'a self, index: usize) -> TextStr<'a> {
            self.options
                .get(index)
                .map(|option| TextStr(&option.value))
                .expect("combobox value index is greater than options length")
        }
    }

    impl SerializableField for ComboBox {
        const FIELD_TYPE: FieldType = FieldType::Choice;
        type PreSerializeData = ();

        fn serialize_field<'a>(
            &self,
            field: &mut pdf_writer::writers::Field<'a>,
            _: Self::PreSerializeData,
        ) {
            if ChoiceOption::ambiguous(&self.options) {
                field.choice_indices(self.value.map(|i| i as i32));
            }

            if !self.inherit_value {
                let value = self
                    .custom_value
                    .as_deref()
                    .map(TextStr)
                    .or_else(|| self.value.map(|i| self.get_option_value(i)));
                field.choice_value(value);
            }

            if !self.inherit_default_value {
                let default_value = self
                    .custom_default_value
                    .as_deref()
                    .map(TextStr)
                    .or_else(|| self.default_value.map(|i| self.get_option_value(i)));
                field.choice_default_value(default_value);
            }

            let mut options = field.choice_options();
            for opt in &self.options {
                opt.serialize(&mut options)
            }
            options.finish();

            self.variable_text.serialize(field);
        }
    }

    /// Define which form fields to lock when signing.
    #[derive(Debug, Clone, Default, Hash, Eq, PartialEq)]
    pub enum SignatureLockFieldFilter {
        /// Lock all fields in the document.
        #[default]
        All,
        /// Lock only the fields with the given fully qualified names.
        Include(Vec<String>),
        /// Lock all fields in the document except the ones with the given fully qualified names.
        Exclude(Vec<String>),
    }

    impl SignatureLockFieldFilter {
        fn serialize(&self, lock_dict: &mut pdf_writer::writers::SignatureFieldLock) {
            match self {
                SignatureLockFieldFilter::All => {
                    lock_dict.action(pdf_writer::types::SignatureLockAction::All);
                }
                SignatureLockFieldFilter::Include(items) => {
                    lock_dict.action(pdf_writer::types::SignatureLockAction::Include);
                    lock_dict.fields(items.iter().map(|s| TextStr(s)));
                }
                SignatureLockFieldFilter::Exclude(items) => {
                    lock_dict.action(pdf_writer::types::SignatureLockAction::Exclude);
                    lock_dict.fields(items.iter().map(|s| TextStr(s)));
                }
            }
        }
    }

    /// Document changes permitted after signing (ISO 32000-2, Table 236).
    #[derive(Debug, Clone, Copy, Hash, Eq, PartialEq)]
    pub enum SignaturePermissions {
        /// No changes.
        NoChanges,
        /// Fill forms, instantiate page templates and sign.
        FillAndSign,
        /// Also create, delete and modify annotations.
        Annotations,
    }

    #[derive(Debug, Clone, Default)]
    pub(super) enum SignatureLock {
        #[default]
        Automatic,
        Disabled,
        Explicit(SignatureLockFieldFilter),
        ExceptOtherSignatures,
        OnlyOtherSignatures,
    }

    /// An unsigned signature field.
    /// Create a field of this type via [`FormField::signature`](super::FormField::signature).
    #[derive(Debug, Clone, Default)]
    pub struct Signature {
        pub(super) lock: SignatureLock,
        pub(super) seed: Option<Box<super::seed::SignatureSeed>>,
        pub(super) permissions: Option<SignaturePermissions>,
    }

    impl Signature {
        pub(super) fn validate(&self, sc: &SerializeContext) -> crate::error::KrillaResult<()> {
            use crate::error::KrillaError::InvalidWidget;
            let version = sc.serialize_settings().pdf_version();
            if let Some(seed) = &self.seed {
                seed.validate(version)?;
            }
            if let SignatureLock::Explicit(filter) = &self.lock {
                if version < PdfVersion::Pdf15 {
                    return Err(InvalidWidget("signature field locks require PDF 1.5"));
                }
                match filter {
                    SignatureLockFieldFilter::All => {}
                    SignatureLockFieldFilter::Include(names)
                    | SignatureLockFieldFilter::Exclude(names) => {
                        sc.validate_action_fields(names)?
                    }
                }
            }
            // PDF 2.0 Table 236 adds /P to the lock dictionary defined
            // in PDF 1.7 Table 233. The lock itself dates back to PDF 1.5.
            if self.permissions.is_some() {
                if version < PdfVersion::Pdf20 {
                    return Err(InvalidWidget("signature lock permissions require PDF 2.0"));
                }
                if matches!(self.lock, SignatureLock::Disabled) {
                    return Err(InvalidWidget("signature permissions require a field lock"));
                }
            }
            Ok(())
        }
    }

    impl SerializableField for Signature {
        const FIELD_TYPE: FieldType = FieldType::Signature;
        type PreSerializeData = (Option<Ref>, Option<Ref>);

        fn pre_serialize(
            &self,
            sc: &mut SerializeContext,
            chunk_container: &mut ChunkContainer,
        ) -> Self::PreSerializeData {
            use pdf_writer::types::AccessPermissions;
            let seed = self.seed.as_ref().map(|seed| {
                let id = sc.new_ref();
                seed.write(id, chunk_container);
                id
            });
            let filter = match &self.lock {
                SignatureLock::Disabled => return (None, seed),
                SignatureLock::Automatic
                    if sc.serialize_settings().pdf_version() < PdfVersion::Pdf15 =>
                {
                    return (None, seed)
                }
                SignatureLock::Automatic => &SignatureLockFieldFilter::All,
                SignatureLock::Explicit(filter) => filter,
                SignatureLock::ExceptOtherSignatures | SignatureLock::OnlyOtherSignatures => {
                    unreachable!("signature locks are resolved before serialization")
                }
            };

            let lock_dict_ref = sc.new_ref();
            let mut lock_dict = chunk_container
                .non_stream
                .fields
                .signature_field_lock(lock_dict_ref);
            filter.serialize(&mut lock_dict);
            if let Some(permissions) = self.permissions {
                lock_dict.access_permissions(match permissions {
                    SignaturePermissions::NoChanges => AccessPermissions::NoChanges,
                    SignaturePermissions::FillAndSign => AccessPermissions::FillAndSign,
                    SignaturePermissions::Annotations => AccessPermissions::Annotations,
                });
            }
            (Some(lock_dict_ref), seed)
        }

        fn serialize_field<'a>(
            &self,
            field: &mut pdf_writer::writers::Field<'a>,
            (lock_dict_ref, seed): Self::PreSerializeData,
        ) {
            if let Some(id) = seed {
                field.pair(Name(b"SV"), id);
            }
            if let Some(_ref) = lock_dict_ref {
                field.signature_field_lock(_ref);
            };
        }
    }
}

/// Appearance of variable text fields (text, listbox, combbox).
pub mod variable_text {
    use pdf_writer::{types::Quadding, Buf};

    use crate::{
        chunk_container::ChunkContainer,
        content::{set_solid_fill, ContentColorSpace},
        error::{KrillaError::InvalidTextAppearance, KrillaResult},
        graphics_state::ExtGState,
        num::NormalizedF32,
        paint::{InnerPaint, Paint},
        resource::ResourceDictionaryBuilder,
        serialize::SerializeContext,
        text::{Font, StandardFont},
        util::NameExt,
    };

    #[derive(Debug, Clone, Default)]
    pub(super) struct VariableText {
        pub(super) appearance: VariableAppearanceData,
        pub(super) text_alignment: TextAlignment,
        pub(super) default_alignment: TextAlignment,
        pub(super) explicit_alignment: bool,
        pub(super) explicit_appearance: bool,
        pub(super) inherit_appearance: bool,
    }

    pub(super) fn needs_glyph(ch: char) -> bool {
        // Line breaks, joining controls, bidi controls and variation
        // selectors do not need standalone glyphs.
        !(ch.is_control()
            || matches!(ch,
                        '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                        | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}'
                        | '\u{feff}' | '\u{e0100}'..='\u{e01ef}'))
    }

    impl VariableText {
        // Check the final editing style before any automatic widget can
        // inherit it, even for fields with no widgets or custom artwork.
        pub(super) fn validate<'a>(
            &self,
            strict: bool,
            texts: impl Iterator<Item = &'a str>,
        ) -> KrillaResult<()> {
            let VariableAppearanceData::Value(appearance) = &self.appearance else {
                return Err(InvalidTextAppearance("editing style already serialized"));
            };
            appearance.validate()?;
            if let (true, FormFont::Embedded(font)) = (strict, &appearance.font) {
                use skrifa::MetadataProvider;
                let map = font.font_ref().charmap();
                for ch in texts.flat_map(str::chars) {
                    if !needs_glyph(ch) {
                        continue;
                    }
                    if map.map(ch).is_none_or(|gid| gid.to_u32() == 0) {
                        return Err(InvalidTextAppearance(
                            "editing font lacks a required character",
                        ));
                    }
                }
            }
            Ok(())
        }

        pub(super) fn serialize<'a>(&self, field: &mut pdf_writer::writers::Field<'a>) {
            if self.text_alignment != self.default_alignment {
                field.vartext_quadding(self.text_alignment.into());
            }

            if self.inherit_appearance {
                return;
            }
            let buf = self.appearance.serialized().expect(
                "variable text field must have its default appearance serialized separately first",
            );
            let str = pdf_writer::Str(buf);
            field.vartext_default_appearance(str);
        }
    }

    #[derive(Debug, Clone)]
    pub(super) enum VariableAppearanceData {
        Value(VariableAppearance),
        Serialized(Buf),
    }

    impl VariableAppearanceData {
        pub(super) fn serialized(&self) -> Option<&[u8]> {
            match self {
                VariableAppearanceData::Value(_) => None,
                VariableAppearanceData::Serialized(buf) => Some(buf),
            }
        }
    }

    impl Default for VariableAppearanceData {
        fn default() -> Self {
            Self::Value(Default::default())
        }
    }

    /// Appearance of variable text fields.
    /// Defines how PDF processors should draw text when modifying the field's contents.
    #[derive(Debug, Clone)]
    pub struct VariableAppearance {
        /// The font family of the text.
        pub font: FormFont,
        /// The font size in points. Must be finite and nonnegative.
        /// If set to 0, the PDF processor should automatically size it to fit.
        pub font_size: f32,
        /// The color of the text. Export rejects gradients and patterns.
        pub paint: Option<Paint>,
        /// The opacity of the text.
        pub opacity: NormalizedF32,
    }

    impl VariableAppearance {
        pub(super) fn validate(&self) -> KrillaResult<()> {
            if !self.font_size.is_finite() || self.font_size < 0.0 {
                return Err(InvalidTextAppearance("invalid editing font size"));
            }
            if !matches!(self.paint, None | Some(Paint(InnerPaint::Color(_)))) {
                return Err(InvalidTextAppearance(
                    "variable text requires a solid color",
                ));
            }
            Ok(())
        }

        pub(super) fn serialize(
            &self,
            sc: &mut SerializeContext,
            chunk_container: &mut ChunkContainer,
            rd_builder: &mut ResourceDictionaryBuilder,
        ) -> Buf {
            let font_name = match &self.font {
                FormFont::Embedded(font) => sc.register_form_font(font),
                FormFont::Standard(font) => {
                    sc.register_font_identifier(crate::text::FontIdentifier::Standard(*font))
                }
            };
            let font_name = rd_builder.register_resource(font_name);

            let mut content = sc.new_content();
            content.set_font(font_name.to_pdf_name(), self.font_size);

            if self.opacity != NormalizedF32::ONE {
                let graphics_state = sc.register_resourceable(
                    chunk_container,
                    ExtGState::new().non_stroking_alpha(self.opacity),
                );
                let graphics_state = rd_builder.register_resource(graphics_state);
                content.set_parameters(graphics_state.to_pdf_name());
            }

            // The field tree has already rejected non-solid paints.
            if let Some(Paint(InnerPaint::Color(color))) = &self.paint {
                let color = color.to_regular();
                // Most readers only support device color spaces in the `/DA` field.
                let color_space = color.color_space_prefer_device(sc);
                let content_color_space = ContentColorSpace::from_color_space(
                    sc,
                    chunk_container,
                    rd_builder,
                    color_space.into(),
                );
                set_solid_fill(&mut content, content_color_space, &color.into());
            }

            content.finish()
        }
    }

    impl Default for VariableAppearance {
        fn default() -> Self {
            Self {
                font: FormFont::Standard(StandardFont::Helvetica),
                font_size: 0.0,
                paint: Default::default(),
                opacity: NormalizedF32::ONE,
            }
        }
    }

    /// A font family used to fill out a form field.
    #[derive(Debug, Clone)]
    pub enum FormFont {
        /// A fully embedded, standalone, static OpenType or TrueType font for editing.
        ///
        /// The font must have a Unicode character map and permit editable embedding.
        /// The complete font is shared across fields, independently of any subsets
        /// used for page content or a widget's initial appearance. This increases
        /// file size but lets readers use characters absent from the initial value.
        /// A font collection embeds only the selected face. Variable TrueType
        /// and CFF2 fonts become static TrueType instances containing all glyphs
        /// and the original Unicode map. Instances omit advanced layout tables.
        /// Static CFF requires PDF 1.6 or later. Fonts that forbid subsetting
        /// cannot be instantiated or converted to an identity CID mapping.
        /// Unsupported fonts produce [`KrillaError::Font`](crate::error::KrillaError::Font)
        /// when finishing the document.
        Embedded(Font),
        /// One of the 14 standard type 1 PDF fonts.
        ///
        /// krilla doesn't support them in PDF 2.0 yet; see
        /// [`KrillaError::StandardFont`](crate::error::KrillaError::StandardFont).
        Standard(StandardFont),
    }

    /// The horizontal alignment of text.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub enum TextAlignment {
        /// Left.
        #[default]
        Left,
        /// Center.
        Center,
        /// Right.
        Right,
    }

    impl From<TextAlignment> for Quadding {
        fn from(value: TextAlignment) -> Self {
            match value {
                TextAlignment::Left => Self::Left,
                TextAlignment::Center => Self::Center,
                TextAlignment::Right => Self::Right,
            }
        }
    }
}

// Visit all fields in a field tree
// Prepare variable text resources and detect signature fields.
trait Visit {
    fn visit(&mut self, context: &mut VisitContext);
}

struct VisitContext<'a> {
    sc: &'a mut SerializeContext,
    chunk_container: &'a mut ChunkContainer,
    rd_builder: &'a mut ResourceDictionaryBuilder,
    has_signature_field: &'a mut bool,
}

impl Visit for FieldTree {
    fn visit(&mut self, context: &mut VisitContext) {
        self.fields.visit(context);
    }
}

impl Visit for Node {
    fn visit(&mut self, context: &mut VisitContext) {
        match self {
            Node::Group(field_group) => field_group.visit(context),
            Node::Leaf(field_kind) => field_kind.visit(context),
        }
    }
}

impl Visit for FieldGroup {
    fn visit(&mut self, context: &mut VisitContext) {
        self.fields.visit(context);
    }
}

impl Visit for FieldKind {
    fn visit(&mut self, context: &mut VisitContext) {
        #[allow(clippy::single_match)]
        match self {
            FieldKind::Signature(_) => *context.has_signature_field = true,
            FieldKind::Text(form_field) => form_field.kind.variable_text.visit(context),
            FieldKind::ListBox(form_field) => form_field.kind.variable_text.visit(context),
            FieldKind::ComboBox(form_field) => form_field.kind.variable_text.visit(context),
            _ => {}
        }
    }
}

impl Visit for VariableText {
    fn visit(&mut self, context: &mut VisitContext) {
        if !self.inherit_appearance {
            self.appearance.visit(context);
        }
    }
}

impl Visit for VariableAppearanceData {
    fn visit(&mut self, context: &mut VisitContext) {
        if let VariableAppearanceData::Value(appearance) = self {
            let buf = appearance.serialize(context.sc, context.chunk_container, context.rd_builder);
            *self = VariableAppearanceData::Serialized(buf);
        }
    }
}

impl<T: Visit> Visit for Option<T> {
    fn visit(&mut self, context: &mut VisitContext) {
        if let Some(t) = self {
            t.visit(context);
        }
    }
}

impl<T: Visit> Visit for Vec<T> {
    fn visit(&mut self, context: &mut VisitContext) {
        self.iter_mut().for_each(|item| item.visit(context));
    }
}

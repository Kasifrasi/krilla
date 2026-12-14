//! Optional content membership for widgets (ISO 32000-1, 8.11).

use std::collections::{BTreeMap, HashMap, HashSet};

use pdf_writer::writers::Catalog;
use pdf_writer::{Name, Ref, TextStr};

use super::WidgetAnnotation;
use crate::configure::PdfVersion;
use crate::error::{KrillaError, KrillaResult};
use crate::serialize::SerializeContext;

/// A document-wide optional content group, identified by its display name.
///
/// Widgets on different pages can share a layer. Its initial state must agree
/// everywhere it is used. Layer visibility does not override annotation flags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WidgetLayer {
    name: String,
    visible: bool,
}

impl WidgetLayer {
    /// Create an initially visible layer with a non-blank display name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            visible: true,
        }
    }

    /// Set whether the layer is on when the document opens.
    pub fn with_initial_visibility(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

/// When a widget belonging to one or more layers should be visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerPolicy {
    /// All layers are on.
    AllOn,
    /// At least one layer is on.
    AnyOn,
    /// All layers are off.
    AllOff,
    /// At least one layer is off.
    AnyOff,
}

impl<T> WidgetAnnotation<T> {
    /// Show this widget while the given layer is on (PDF 1.5 or later).
    pub fn with_layer(self, layer: WidgetLayer) -> Self {
        self.with_layers(vec![layer], LayerPolicy::AnyOn)
    }

    /// Replace the widget's optional content membership (PDF 1.5 or later).
    /// Supply at least one layer, with distinct names.
    pub fn with_layers(mut self, layers: Vec<WidgetLayer>, policy: LayerPolicy) -> Self {
        self.options.layers = Some((layers.into_boxed_slice(), policy));
        self
    }
}

impl LayerPolicy {
    pub(super) fn write(
        self,
        layers: &[WidgetLayer],
        annotation: &mut pdf_writer::writers::Annotation<'_>,
        sc: &mut SerializeContext,
    ) -> KrillaResult<()> {
        if sc.serialize_settings().pdf_version() < PdfVersion::Pdf15 {
            return Err(KrillaError::InvalidWidget(
                "layers require PDF 1.5 or later",
            ));
        }
        if layers.is_empty() {
            return Err(KrillaError::InvalidWidget("empty layer list"));
        }
        let mut seen = HashSet::new();
        let mut ids = Vec::with_capacity(layers.len());
        for layer in layers {
            if layer.name.trim().is_empty() || layer.name.contains(char::is_control) {
                return Err(KrillaError::InvalidWidget("invalid layer name"));
            }
            if !seen.insert(&layer.name) {
                return Err(KrillaError::InvalidWidget("duplicate widget layer"));
            }
            let id = match sc.widget_layers.0.get(&layer.name) {
                Some(&(id, visible)) if visible == layer.visible => id,
                Some(_) => {
                    return Err(KrillaError::InvalidWidget(
                        "conflicting initial layer states",
                    ))
                }
                None => {
                    let id = sc.new_ref();
                    sc.widget_layers
                        .0
                        .insert(layer.name.clone(), (id, layer.visible));
                    id
                }
            };
            ids.push(id);
        }

        if ids.len() == 1 && matches!(self, Self::AllOn | Self::AnyOn) {
            annotation.pair(Name(b"OC"), ids[0]);
        } else {
            let policy = match self {
                Self::AllOn => Name(b"AllOn"),
                Self::AnyOn => Name(b"AnyOn"),
                Self::AllOff => Name(b"AllOff"),
                Self::AnyOff => Name(b"AnyOff"),
            };
            let mut membership = annotation.insert(Name(b"OC")).dict();
            membership.pair(Name(b"Type"), Name(b"OCMD"));
            membership.pair(Name(b"P"), policy);
            membership.insert(Name(b"OCGs")).array().items(ids);
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct WidgetLayers(BTreeMap<String, (Ref, bool)>);

impl WidgetLayers {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn write_groups(&self, chunk: &mut pdf_writer::Chunk) {
        for (name, &(id, _)) in &self.0 {
            let mut group = chunk.indirect(id).dict();
            group.pair(Name(b"Type"), Name(b"OCG"));
            group.pair(Name(b"Name"), TextStr(name));
        }
    }

    pub(crate) fn write_catalog(&self, catalog: &mut Catalog<'_>, remapper: &HashMap<Ref, Ref>) {
        if self.0.is_empty() {
            return;
        }
        let mut properties = catalog.insert(Name(b"OCProperties")).dict();
        let groups = self.0.values().map(|(id, _)| remapper[id]);
        properties
            .insert(Name(b"OCGs"))
            .array()
            .items(groups.clone());
        let mut config = properties.insert(Name(b"D")).dict();
        config.pair(Name(b"Name"), TextStr("Form layers"));
        config.insert(Name(b"Order")).array().items(groups);
        // The default base state is ON.
        let mut off = self
            .0
            .values()
            .filter(|(_, visible)| !visible)
            .map(|(id, _)| remapper[id])
            .peekable();
        if off.peek().is_some() {
            config.insert(Name(b"OFF")).array().items(off);
        }
    }
}

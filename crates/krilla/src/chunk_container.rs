use pdf_writer::{Chunk, Finish, Name, Pdf, Ref, Str, TextStr};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};
use xmp_writer::{RenditionClass, Settings, XmpWriter};

use crate::action::JavaScriptAction;
use crate::configure::{PdfVersion, ValidationError};
use crate::document::{
    name_tree_key, DocumentEvent, DocumentRequirement, RequirementExtension, RequirementHandler,
    RequirementOptions,
};
use crate::error::{KrillaError, KrillaResult};
use crate::interchange::metadata::Metadata;
use crate::metadata::PageLayout;
use crate::serialize::SerializeContext;
use crate::util::{stable_hash_base64, Deferred};

type DChunk = Deferred<Chunk>;

/// Collects all chunks that we create while building
/// the PDF and then writes them out in an orderly manner.
pub(crate) struct ChunkContainer {
    pub(crate) named_pages: BTreeMap<Vec<u8>, Ref>,
    pub(crate) page_templates: BTreeMap<Vec<u8>, Ref>,
    pub(crate) document_scripts: BTreeMap<Vec<u8>, JavaScriptAction>,
    pub(crate) open_action: Option<JavaScriptAction>,
    pub(crate) requirements:
        BTreeMap<DocumentRequirement, (RequirementOptions, Vec<RequirementExtension>)>,
    pub(crate) document_actions: BTreeMap<DocumentEvent, JavaScriptAction>,
    pub(crate) streams: StreamChunks,
    pub(crate) mixed: MixedChunks,
    pub(crate) metadata: Option<Metadata>,
    pub(crate) xmp_schema: Option<Ref>,
    pub(crate) non_stream: NonStreamChunks,
}

pub(crate) struct StreamChunks {
    field_scripts: HashMap<Arc<JavaScriptAction>, Ref>,
    pub(crate) scripts: Chunk,
    pub(crate) field_values: Chunk,
    pub(crate) fonts: Vec<Chunk>,
    pub(crate) shading_functions: Vec<Chunk>,
    pub(crate) patterns: Vec<Chunk>,
    pub(crate) pages: Vec<DChunk>,
    pub(crate) embedded_files: Vec<Chunk>,
    pub(crate) icc_profiles: Vec<Chunk>,
    pub(crate) x_objects: Vec<Chunk>,
    pub(crate) images: Vec<Deferred<KrillaResult<Chunk>>>,
}

pub(crate) struct MixedChunks {
    pub(crate) embedded_pdfs: Vec<Deferred<KrillaResult<EmbeddedPdfChunk>>>,
}

pub(crate) struct NonStreamChunks {
    pub(crate) page_tree: Option<(Ref, Chunk)>,
    pub(crate) outline: Option<(Ref, Chunk)>,
    pub(crate) forms: Option<(Ref, Chunk)>,
    pub(crate) page_label_tree: Option<(Ref, Chunk)>,
    pub(crate) destination_profiles: Option<(Ref, Chunk)>,
    pub(crate) struct_tree_root: Option<(Ref, Chunk)>,
    pub(crate) struct_elements: Option<Chunk>,
    pub(crate) page_labels: Chunk,
    pub(crate) annotations: Chunk,
    pub(crate) fields: Chunk,
    pub(crate) color_spaces: Chunk,
    pub(crate) destinations: Chunk,
    pub(crate) ext_g_states: Chunk,
    pub(crate) resource_dictionaries: Chunk,
    pub(crate) masks: Chunk,
    pub(crate) fonts: Chunk,
    pub(crate) shading_functions: Chunk,
    pub(crate) patterns: Chunk,
    pub(crate) pages: Chunk,
    pub(crate) embedded_files: Chunk,
}

impl ChunkContainer {
    pub(crate) fn new(sc: &SerializeContext) -> Self {
        Self {
            document_scripts: BTreeMap::new(),
            named_pages: BTreeMap::new(),
            page_templates: BTreeMap::new(),
            open_action: None,
            requirements: BTreeMap::new(),
            document_actions: BTreeMap::new(),
            streams: StreamChunks {
                field_scripts: HashMap::new(),
                scripts: sc.new_chunk(),
                field_values: sc.new_chunk(),
                fonts: vec![],
                shading_functions: vec![],
                patterns: vec![],
                pages: vec![],
                embedded_files: vec![],
                icc_profiles: vec![],
                x_objects: vec![],
                images: vec![],
            },
            mixed: MixedChunks {
                embedded_pdfs: vec![],
            },
            metadata: None,
            xmp_schema: None,
            non_stream: NonStreamChunks {
                page_tree: None,
                outline: None,
                forms: None,
                page_label_tree: None,
                destination_profiles: None,
                struct_tree_root: None,
                struct_elements: None,
                page_labels: sc.new_chunk(),
                annotations: sc.new_chunk(),
                fields: sc.new_chunk(),
                color_spaces: sc.new_chunk(),
                destinations: sc.new_chunk(),
                ext_g_states: sc.new_chunk(),
                resource_dictionaries: sc.new_chunk(),
                masks: sc.new_chunk(),
                fonts: sc.new_chunk(),
                shading_functions: sc.new_chunk(),
                patterns: sc.new_chunk(),
                pages: sc.new_chunk(),
                embedded_files: sc.new_chunk(),
            },
        }
    }

    pub(crate) fn finish(mut self, sc: &mut SerializeContext) -> KrillaResult<Pdf> {
        let mut remapped_ref = Ref::new(1);
        let mut remapper = HashMap::new();

        // Allows us to estimate the capacity we will need for the new PDF.
        let mut chunks_byte_len = 0;

        // This traverses the chunks in the order that we will write them to the PDF and assigns new
        // references as we go. This gives us the advantage that the PDF will be numbered with
        // monotonically increasing numbers, which, while it is not a strict requirement for a valid
        // PDF, makes it a lot cleaner and might make implementing features like object streams
        // easier down the road.
        //
        // It also allows us to estimate the capacity we will need for the new PDF.
        self.visit(sc, &mut |chunk| {
            for object_ref in chunk.refs() {
                let existing = remapper.insert(object_ref, remapped_ref.bump());
                debug_assert!(existing.is_none());
            }
            chunks_byte_len += chunk.len();
        })?;

        // Chunk length is not an exact number because the length might change as we renumber,
        // so we add a bit of a padding by multiplying with 1.1. The 200 is additional padding
        // for the document catalog. This hopefully allows us to avoid re-allocations in the general
        // case, and thus give us better performance.
        let capacity = (chunks_byte_len as f32 * 1.1 + 200.0) as usize;
        let mut pdf = sc.new_pdf_with_capacity(capacity);
        sc.serialize_settings().pdf_version().set_version(&mut pdf);

        if sc.serialize_settings().ascii_compatible
            && !sc
                .serialize_settings()
                .validators()
                .requires_binary_header()
        {
            pdf.set_binary_marker(b"AAAA")
        }

        // Write the chunks in all the fields.
        self.visit(sc, &mut |chunk| {
            chunk.renumber_into(&mut pdf, |old| remapper[&old]);
        })?;

        let missing_title = self.metadata.as_ref().is_none_or(|m| m.title.is_none());

        if missing_title {
            sc.register_validation_error(ValidationError::NoDocumentTitle);
        }

        // Write the PDF document info metadata.
        if let Some(metadata) = &self.metadata {
            metadata.serialize_document_info(
                &mut remapped_ref,
                &mut pdf,
                sc.serialize_settings().configuration,
            );
        }

        // Catalog actions use final object numbers, bypassing the page and
        // widget action serializer. Resolve the same typed field references.
        for action in self
            .document_scripts
            .values_mut()
            .chain(&mut self.open_action)
            .chain(self.document_actions.values_mut())
        {
            if let Some(resolved) = action.resolve(sc)? {
                *action = resolved;
            }
        }

        // Include script bodies in the instance ID. Allocate in name-tree
        // order so registration order does not change the PDF.
        if !self.document_scripts.is_empty() || self.open_action.is_some() {
            sc.register_validation_error(ValidationError::ContainsDocumentJavaScript);
        }
        let mut write_action = |action: &JavaScriptAction| {
            let id = remapped_ref.bump();
            let script = action.prepare(&sc.serialize_settings(), &mut pdf, || remapped_ref.bump());
            script.serialize(pdf.indirect(id).start());
            id
        };
        let scripts = self
            .document_scripts
            .iter()
            .map(|(key, action)| (key, write_action(action)))
            .collect::<Vec<_>>();
        let open_action = self.open_action.as_ref().map(write_action);

        // Write the dictionary before hashing so the trigger keys, as well
        // as their script bodies, contribute to the instance ID.
        let document_actions = if self.document_actions.is_empty() {
            None
        } else {
            sc.register_validation_error(ValidationError::ContainsDocumentActions);
            let settings = sc.serialize_settings();
            let scripts = self
                .document_actions
                .iter()
                .map(|(event, action)| {
                    (
                        event,
                        action.prepare(&settings, &mut pdf, || remapped_ref.bump()),
                    )
                })
                .collect::<Vec<_>>();
            let id = remapped_ref.bump();
            let mut aa = pdf
                .indirect(id)
                .start::<pdf_writer::writers::AdditionalActions>();
            for (event, script) in scripts {
                script.serialize(match event {
                    DocumentEvent::BeforeClose => aa.cat_before_close(),
                    DocumentEvent::BeforeSave => aa.cat_before_save(),
                    DocumentEvent::AfterSave => aa.cat_after_save(),
                    DocumentEvent::BeforePrint => aa.cat_before_print(),
                    DocumentEvent::AfterPrint => aa.cat_after_print(),
                });
            }
            Some(id)
        };

        let requirements = if self.requirements.is_empty() {
            None
        } else {
            sc.register_validation_error(ValidationError::ContainsDocumentRequirements);
            let id = remapped_ref.bump();
            let mut array = pdf.indirect(id).array();
            let output_version = sc.serialize_settings().pdf_version();
            for (requirement, (options, extensions)) in self.requirements {
                let (version, name) = match requirement {
                    DocumentRequirement::EnableJavaScripts => {
                        (PdfVersion::Pdf17, Name(b"EnableJavaScripts"))
                    }
                    DocumentRequirement::AcroFormInteract => {
                        (PdfVersion::Pdf20, Name(b"AcroFormInteract"))
                    }
                };
                if output_version < version {
                    return Err(KrillaError::UnsupportedRequirement(requirement));
                }
                // ISO 32000-1, 12.10.1 explicitly forbids RH in PDF 1.7.
                if output_version < PdfVersion::Pdf20
                    && (options != RequirementOptions::default() || !extensions.is_empty())
                {
                    return Err(KrillaError::InvalidRequirement(
                        "version, penalty and handlers require PDF 2.0",
                    ));
                }
                let mut dict = array.push().dict();
                dict.pair(Name(b"Type"), Name(b"Requirement"))
                    .pair(Name(b"S"), name);
                if !extensions.is_empty() {
                    RequirementExtension::write_all(&extensions, dict.insert(Name(b"V")).dict())?;
                } else if let Some(version) = options.version {
                    let name = match version {
                        PdfVersion::Pdf14 => Name(b"1.4"),
                        PdfVersion::Pdf15 => Name(b"1.5"),
                        PdfVersion::Pdf16 => Name(b"1.6"),
                        PdfVersion::Pdf17 => Name(b"1.7"),
                        PdfVersion::Pdf20 => Name(b"2.0"),
                    };
                    dict.pair(Name(b"V"), name);
                }
                if let Some(penalty) = options.penalty {
                    if penalty > 100 {
                        return Err(KrillaError::InvalidRequirement(
                            "penalty must be between 0 and 100",
                        ));
                    }
                    dict.pair(Name(b"Penalty"), i32::from(penalty));
                }
                if !options.handlers.is_empty() {
                    let mut handlers = dict.insert(Name(b"RH")).array();
                    for handler in options.handlers {
                        let mut entry = handlers.push().dict();
                        entry.pair(Name(b"Type"), Name(b"ReqHandler"));
                        match handler {
                            RequirementHandler::NoOp => {
                                entry.pair(Name(b"S"), Name(b"NoOp"));
                            }
                            RequirementHandler::JavaScript(name) => {
                                let key = name_tree_key(&name)
                                    .filter(|key| self.document_scripts.contains_key(key))
                                    .ok_or(KrillaError::InvalidRequirement(
                                        "handler must name a registered document script",
                                    ))?;
                                entry
                                    .pair(Name(b"S"), Name(b"JS"))
                                    .pair(Name(b"Script"), Str(&key));
                            }
                        }
                    }
                }
            }
            Some(id)
        };

        // Script names, opening triggers, template names and initial layer
        // visibility can differ only in the catalog. Keep the existing hash
        // boundary for documents that do not use these features.
        let body_end = pdf.as_bytes().len();
        let include_catalog = !scripts.is_empty()
            || open_action.is_some()
            || !self.named_pages.is_empty()
            || !self.page_templates.is_empty()
            || !sc.widget_layers.is_empty();

        let named_destinations = sc.global_objects.named_destinations.take();
        let embedded_files = sc.global_objects.embedded_files.take();

        let meta_ref = sc
            .serialize_settings()
            .xmp_metadata
            .then(|| remapped_ref.bump());
        let catalog_ref = remapped_ref.bump();

        let mut catalog = pdf.catalog(catalog_ref);
        let page_tree = self
            .non_stream
            .page_tree
            .as_ref()
            .expect("page tree should exist");
        catalog.pages(remapper[&page_tree.0]);
        sc.widget_layers.write_catalog(&mut catalog, &remapper);
        if let Some(id) = requirements {
            catalog.pair(Name(b"Requirements"), id);
        }
        if let Some(action) = open_action {
            catalog.pair(Name(b"OpenAction"), action);
        }
        if let Some(actions) = document_actions {
            catalog.pair(Name(b"AA"), actions);
        }

        if let Some(meta_ref) = meta_ref {
            catalog.metadata(meta_ref);
        }

        if let Some(pl) = &self.non_stream.forms {
            catalog.pair(Name(b"AcroForm"), remapper[&pl.0]);
        }

        if let Some(pl) = &self.non_stream.page_label_tree {
            catalog.pair(Name(b"PageLabels"), remapper[&pl.0]);
        }

        if let Some(oi) = &self.non_stream.destination_profiles {
            catalog.pair(Name(b"OutputIntents"), remapper[&oi.0]);
        }

        if let Some(lang) = self.metadata.as_ref().and_then(|m| m.language.as_ref()) {
            catalog.lang(TextStr(lang));
        } else {
            sc.register_validation_error(ValidationError::NoDocumentLanguage);
        }

        if let Some(st) = &self.non_stream.struct_tree_root {
            catalog.pair(Name(b"StructTreeRoot"), remapper[&st.0]);
            let mut mark_info = catalog.mark_info();
            mark_info.marked(true);
            if sc.serialize_settings().pdf_version() >= PdfVersion::Pdf16
                && sc.serialize_settings().pdf_version() < PdfVersion::Pdf20
            {
                // We always set suspects to false because it's required by PDF/UA.
                mark_info.suspects(false);
            }
            mark_info.finish();
        }

        let write_doc_title = sc
            .serialize_settings()
            .validators()
            .requires_display_doc_title()
            || self.metadata.as_ref().is_some_and(|m| m.display_doc_title);
        let text_direction = self.metadata.as_ref().and_then(|m| m.text_direction);

        if write_doc_title || text_direction.is_some() {
            let mut vp = catalog.viewer_preferences();

            if write_doc_title {
                vp.display_doc_title(true);
            }

            if let Some(dir) = text_direction {
                vp.direction(dir.to_pdf());
            }
        }

        let page_layout = self.metadata.as_ref().and_then(|m| m.page_layout);
        if let Some(layout) = page_layout {
            // TwoPageLeft and TwoPageRight are only available PDF 1.5+
            if sc.serialize_settings().pdf_version() >= PdfVersion::Pdf15
                || !matches!(layout, PageLayout::TwoPageLeft | PageLayout::TwoPageRight)
            {
                catalog.page_layout(layout.to_pdf());
            }
        }

        if let Some(ol) = &self.non_stream.outline {
            catalog.outlines(remapper[&ol.0]);
        }

        let settings = sc.serialize_settings();
        let validators = settings.validators();
        let write_embedded_files = self.non_stream.embedded_files.len() != 0
            || validators.requires_embedded_files_when_empty();

        if !named_destinations.is_empty()
            || write_embedded_files
            || !scripts.is_empty()
            || !self.named_pages.is_empty()
            || !self.page_templates.is_empty()
        {
            // Cannot use pdf-writer API here because it requires Ref's, while
            // we write our destinations directly into the array.
            let mut names = catalog.names();

            if !named_destinations.is_empty() {
                let mut dest_name_tree = names.destinations();
                let mut dest_name_entries = dest_name_tree.names();

                // "The Names entries in the leaf (or root) nodes shall
                // contain the tree’s keys and their associated values,
                // arranged in key-value pairs and shall be sorted lexically
                // in ascending order by key. Shorter keys shall appear
                // before longer ones beginning with the same byte sequence.
                // Any encoding of the keys may be used as long as it is
                // self-consistent; keys shall be compared for equality on
                // a simple byte-by-byte basis."
                let mut sorted = named_destinations.into_iter().collect::<Vec<_>>();
                // Note that named destinations are guaranteed to be unique,
                // hence just comparing by the name is enough.
                sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

                for (name, (dest_ref, _)) in sorted {
                    dest_name_entries.insert(Str(name.as_bytes()), remapper[&dest_ref]);
                }

                dest_name_entries.finish();
                dest_name_tree.finish();
            }

            if !self.named_pages.is_empty() {
                let mut tree = names.pages();
                let mut entries = tree.names();
                for (key, id) in &self.named_pages {
                    entries.insert(Str(key), remapper[id]);
                }
            }

            if !self.page_templates.is_empty() {
                let mut tree = names.templates();
                let mut entries = tree.names();
                for (key, id) in &self.page_templates {
                    entries.insert(Str(key), remapper[id]);
                }
            }

            if !scripts.is_empty() {
                let mut tree = names.javascript();
                let mut entries = tree.names();
                for (key, id) in scripts {
                    entries.insert(Str(key), id);
                }
            }

            if write_embedded_files {
                let mut embedded_files_name_tree = names.embedded_files();
                let mut embedded_name_entries = embedded_files_name_tree.names();

                for (name, _ref) in &embedded_files {
                    embedded_name_entries.insert(Str(name.as_bytes()), remapper[_ref]);
                }
            }
        }

        if !embedded_files.is_empty() && settings.supports_associated_files() {
            let mut associated_files = catalog.insert(Name(b"AF")).array().typed();
            for _ref in embedded_files.values() {
                associated_files.item(remapper[_ref]).finish();
            }
        }

        catalog.finish();

        let id_end = if include_catalog {
            pdf.as_bytes().len()
        } else {
            body_end
        };
        let instance_id = stable_hash_base64(&pdf.as_bytes()[..id_end]);

        let document_id = if let Some(metadata) = &self.metadata {
            if let Some(document_id) = &metadata.document_id {
                stable_hash_base64(&(sc.serialize_settings().pdf_version().as_str(), document_id))
            } else if metadata.title.is_some() && metadata.authors.is_some() {
                stable_hash_base64(&(
                    sc.serialize_settings().pdf_version().as_str(),
                    &metadata.title,
                    &metadata.authors,
                ))
            } else {
                instance_id.clone()
            }
        } else {
            instance_id.clone()
        };

        let mut xmp = XmpWriter::with_settings(Settings {
            pretty: sc.serialize_settings().pretty,
        });
        if let Some(metadata) = &self.metadata {
            metadata
                .serialize_xmp_metadata(&mut xmp, sc, &instance_id)
                .map_err(KrillaError::Xmp)?;
        }

        pdf.set_file_id((
            document_id.as_bytes().to_vec(),
            instance_id.as_bytes().to_vec(),
        ));

        // Note that the list of validators here contains only the ones the file
        // actually conforms with.
        let validators = sc.seal_validation(pdf.limits(), remapped_ref);

        if let Some(meta_ref) = meta_ref {
            let extension_schemas = self
                .metadata
                .as_ref()
                .map(|m| m.extension_schemas(validators))
                .unwrap_or_default();
            validators.write_xmp(&mut xmp, extension_schemas);

            xmp.num_pages(sc.page_infos().len() as u32);
            xmp.format("application/pdf");
            xmp.instance_id(&instance_id);
            xmp.document_id(&document_id);
            xmp.rendition_class(RenditionClass::Proof);
            sc.serialize_settings().pdf_version().write_xmp(&mut xmp);

            let xmp_buf = xmp.finish(None);
            let mut stream = pdf.stream(meta_ref, xmp_buf.as_bytes());
            stream
                .pair(Name(b"Type"), Name(b"Metadata"))
                .pair(Name(b"Subtype"), Name(b"XML"));
            if let Some(schema_ref) = self.xmp_schema {
                stream
                    .insert(Name(b"AF"))
                    .array()
                    .item(remapper[&schema_ref]);
            }
            stream.finish();
        }

        Ok(pdf)
    }
}

pub(crate) struct EmbeddedPdfChunk {
    pub(crate) original_chunk: Chunk,
    pub(crate) root_ref_mappings: HashMap<Ref, Ref>,
    pub(crate) new_chunk: OnceLock<Chunk>,
}

/// Visits all chunks in a type.
trait Visit {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()>;
}

impl Visit for EmbeddedPdfChunk {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        // Now, we have a chunk that contains everything we need to fully embed the PDF, including
        // the pages we wanted to extract into, as well as all their dependencies. The
        // problem is: during the document creation, we already assigned references to the
        // pages (stored in `SerializerContex::page_infos`), but `hayro_write` created new references
        // for those (stored in `result.root_refs`).

        // Because of this, embedded PDF chunks will be renumbered twice: First, we preprocess the
        // chunk such that page/XObjects are reassigned their original references from the serialize
        // context, and all other objects are assigned new, unique references provided by the
        // serialize context. Then, we renumber them once again by treating them like any other chunk.

        // Since we are calling `visit` twice, we also cache the renumbered chunk.

        let renumbered = self.new_chunk.get_or_init(|| {
            let mut remapper = self.root_ref_mappings.clone();

            self.original_chunk
                .renumber(|old| *remapper.entry(old).or_insert_with(|| sc.new_ref()))
        });

        renumbered.visit(sc, f)
    }
}

impl Visit for ChunkContainer {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        self.non_stream.visit(sc, f)?;
        self.mixed.visit(sc, f)?;
        self.streams.visit(sc, f)?;
        Ok(())
    }
}

impl StreamChunks {
    // Only emit a group default if a terminal field uses it. References are
    // local to one export, even when callers reuse cloned group settings.
    pub(crate) fn field_script(
        &mut self,
        sc: &mut SerializeContext,
        script: &Arc<JavaScriptAction>,
    ) -> KrillaResult<Ref> {
        if let Some(&id) = self.field_scripts.get(script) {
            return Ok(id);
        }
        let resolved = script.resolve(sc)?;
        let payload = resolved.as_ref().unwrap_or(script).prepare(
            &sc.serialize_settings(),
            &mut self.scripts,
            || sc.new_ref(),
        );
        let id = sc.new_ref();
        payload.serialize(self.scripts.indirect(id).start());
        self.field_scripts.insert(script.clone(), id);
        Ok(id)
    }
}

impl Visit for StreamChunks {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        self.fonts.visit(sc, f)?;
        self.shading_functions.visit(sc, f)?;
        self.patterns.visit(sc, f)?;
        self.pages.visit(sc, f)?;
        self.embedded_files.visit(sc, f)?;
        self.icc_profiles.visit(sc, f)?;
        self.x_objects.visit(sc, f)?;
        self.scripts.visit(sc, f)?;
        self.field_values.visit(sc, f)?;
        self.images.visit(sc, f)?;

        Ok(())
    }
}

impl Visit for MixedChunks {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        self.embedded_pdfs.visit(sc, f)?;

        Ok(())
    }
}

impl Visit for NonStreamChunks {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        self.page_tree.visit(sc, f)?;
        self.outline.visit(sc, f)?;
        self.forms.visit(sc, f)?;
        self.page_label_tree.visit(sc, f)?;
        self.destination_profiles.visit(sc, f)?;
        self.struct_tree_root.visit(sc, f)?;
        self.struct_elements.visit(sc, f)?;
        self.page_labels.visit(sc, f)?;
        self.annotations.visit(sc, f)?;
        self.fields.visit(sc, f)?;
        self.color_spaces.visit(sc, f)?;
        self.destinations.visit(sc, f)?;
        self.ext_g_states.visit(sc, f)?;
        self.resource_dictionaries.visit(sc, f)?;
        self.masks.visit(sc, f)?;
        self.fonts.visit(sc, f)?;
        self.shading_functions.visit(sc, f)?;
        self.patterns.visit(sc, f)?;
        self.pages.visit(sc, f)?;
        self.embedded_files.visit(sc, f)?;

        Ok(())
    }
}

impl Visit for Chunk {
    fn visit(&self, _: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        f(self);
        Ok(())
    }
}

impl Visit for Option<Chunk> {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        if let Some(chunk) = self {
            chunk.visit(sc, f)?;
        }
        Ok(())
    }
}

impl Visit for Option<(Ref, Chunk)> {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        if let Some((_, chunk)) = self {
            chunk.visit(sc, f)?;
        }
        Ok(())
    }
}

impl<T: Visit + Send + Sync + 'static> Visit for Deferred<T> {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        self.wait().visit(sc, f)
    }
}

impl<T: Visit> Visit for KrillaResult<T> {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        self.as_ref().map_err(|e| e.clone())?.visit(sc, f)
    }
}

impl<T: Visit> Visit for Vec<T> {
    fn visit(&self, sc: &mut SerializeContext, f: &mut impl FnMut(&Chunk)) -> KrillaResult<()> {
        for field in self {
            field.visit(sc, f)?;
        }
        Ok(())
    }
}

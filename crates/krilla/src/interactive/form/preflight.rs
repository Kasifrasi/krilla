//! Resolve inheritance and validate fields before widget layout and serialization.

use std::collections::HashMap;

use pdf_writer::types::FieldFlags;

use super::{kind, AcroForm, FieldKind, FieldTarget, FormField, Node};
use crate::configure::PdfVersion;
use crate::error::{KrillaError, KrillaResult};

impl AcroForm {
    // Check final field settings once, before drawing any widgets. Fields with
    // custom artwork or no widgets must obey the same rules.
    pub(crate) fn prepare_fields(
        &mut self,
        version: PdfVersion,
    ) -> KrillaResult<HashMap<String, FieldTarget>> {
        if let Some(reason) = self.registration_error {
            return Err(KrillaError::InvalidWidget(reason));
        }
        self.resolve_defaults()?;
        for defaults in self.groups.values() {
            defaults.check_text(version)?;
        }
        let Some(tree) = &mut self.field_tree else {
            return Ok(HashMap::new());
        };
        let names = match tree.validate_names() {
            Err(KrillaError::InvalidFieldName(path)) if !self.calculation_order.is_empty() => {
                // Preserve the error reported by calculation order resolution.
                return Err(KrillaError::InvalidCalculationOrder(format!(
                    "invalid or ambiguous field name {path:?}"
                )));
            }
            result => result?,
        };
        let mut signatures: Vec<_> = names
            .iter()
            .filter(|(_, target)| **target == FieldTarget::Signature)
            .map(|(name, _)| name.as_str())
            .collect();
        signatures.sort_unstable();
        prepare_nodes(
            &mut tree.fields,
            version,
            self.strict_appearances,
            "",
            &signatures,
        )?;
        Ok(names)
    }
}

fn prepare_nodes(
    nodes: &mut [Node],
    version: PdfVersion,
    strict: bool,
    prefix: &str,
    signatures: &[&str],
) -> KrillaResult<()> {
    for node in nodes {
        match node {
            Node::Group(group) => prepare_nodes(
                &mut group.fields,
                version,
                strict,
                &format!("{prefix}{}.", group.name),
                signatures,
            )?,
            Node::Leaf(FieldKind::Text(field)) => field.prepare(version, strict)?,
            Node::Leaf(FieldKind::ListBox(field)) => field.prepare(version, strict)?,
            Node::Leaf(FieldKind::ComboBox(field)) => field.prepare(version, strict)?,
            Node::Leaf(FieldKind::Signature(field)) => {
                use kind::{SignatureLock as Lock, SignatureLockFieldFilter as Filter};
                // Resolve against all terminal names, including later siblings and
                // widgetless fields. PDF has only All, Include and Exclude.
                let others = || {
                    let current = format!("{prefix}{}", field.name);
                    signatures
                        .iter()
                        .copied()
                        .filter(|name| *name != current)
                        .map(str::to_owned)
                        .collect()
                };
                match field.kind.lock {
                    Lock::ExceptOtherSignatures => {
                        field.kind.lock = Lock::Explicit(Filter::Exclude(others()))
                    }
                    Lock::OnlyOtherSignatures => {
                        field.kind.lock = Lock::Explicit(Filter::Include(others()))
                    }
                    _ => {}
                }
                // PDF 2.0 §12.7.5.5 adds a limit absent from PDF 1.7 §12.7.4.5.
                // Count placements across pages before merging a lone widget.
                if version >= PdfVersion::Pdf20 && field.annotations.len() > 1 {
                    return Err(KrillaError::InvalidWidget(
                        "PDF 2.0 signature fields allow at most one widget",
                    ));
                }
            }
            Node::Leaf(FieldKind::Radio(field)) => {
                if field.flags.contains(FieldFlags::RADIOS_IN_UNISON) && version < PdfVersion::Pdf15
                {
                    return Err(KrillaError::InvalidChoice(format!(
                        "radio group {:?}: RadiosInUnison requires PDF 1.5",
                        field.name
                    )));
                }
            }
            Node::Leaf(FieldKind::PushButton(_) | FieldKind::Checkbox(_)) => {}
        }
    }
    Ok(())
}

impl FormField<kind::Text> {
    fn prepare(&mut self, version: PdfVersion, strict: bool) -> KrillaResult<()> {
        self.kind.variable_text.validate(
            strict,
            self.kind
                .value
                .iter()
                .chain(&self.kind.default_value)
                .map(String::as_str),
        )?;
        self.validate_limits(version)?;
        if let Some(rich) = &mut self.kind.rich {
            rich.prepare(
                self.kind.value.as_deref().unwrap_or_default(),
                &self.kind.variable_text,
                version,
                self.flags.contains(FieldFlags::MULTILINE),
            )?;
        }
        Ok(())
    }
}

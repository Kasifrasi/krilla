//! Selection and presentation options common to list boxes and combo boxes.
use super::*;
use std::cmp::Ordering;
use std::fmt;

type CompareLabels = dyn Fn(&str, &str) -> Ordering + Send + Sync;

#[derive(Clone)]
pub(super) struct ChoiceComparator(Arc<CompareLabels>);

impl fmt::Debug for ChoiceComparator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChoiceComparator(..)")
    }
}

macro_rules! choice_settings {
    ($kind:ty) => {
        impl FormField<$kind> {
            /// Enable Unicode code point ordering or disable sorting. Either
            /// setting clears a comparator supplied via [Self::set_sort_by].
            /// Selection indices always refer to the original option order.
            pub fn set_sorted(&mut self, sorted: bool) {
                self.kind.comparator = None;
                self.flags.set(FieldFlags::SORT, sorted);
            }
            /// Set Unicode ordering or disable sorting. See [Self::set_sorted].
            pub fn with_sorted(mut self, sorted: bool) -> Self {
                self.set_sorted(sorted);
                self
            }

            /// Sort display labels using the caller's alphabetical order.
            /// The comparator must define a total order.
            /// Ties keep their original order. Labels fall back to export
            /// values when no display name is supplied.
            ///
            /// Krilla sets the PDF Sort flag and sorts once before drawing
            /// widgets. Current and reset indices refer to the original options.
            /// Only the resulting order is stored in the PDF.
            ///
            /// A caller using ICU4X 2 with compiled data can capture a collator
            /// for the form language.
            ///
            /// ```text
            /// let locale = "de-DE".parse::<icu_locale_core::Locale>()?;
            /// let collator = icu_collator::Collator::try_new(locale.into(), Default::default())?;
            /// field.set_sort_by(move |a, b| collator.compare(a, b));
            /// ```
            pub fn set_sort_by(
                &mut self,
                compare: impl Fn(&str, &str) -> Ordering + Send + Sync + 'static,
            ) {
                self.kind.comparator = Some(ChoiceComparator(Arc::new(compare)));
                self.flags.insert(FieldFlags::SORT);
            }

            /// Sort display labels with a custom comparator. See [Self::set_sort_by].
            pub fn with_sort_by(
                mut self,
                compare: impl Fn(&str, &str) -> Ordering + Send + Sync + 'static,
            ) -> Self {
                self.set_sort_by(compare);
                self
            }

            /// Commit a selection immediately instead of waiting for focus loss (PDF 1.5+).
            pub fn set_commit_on_change(&mut self, commit: bool) {
                self.flags.set(FieldFlags::COMMIT_ON_SEL_CHANGE, commit);
            }
            /// Commit a selection immediately (PDF 1.5+).
            pub fn with_commit_on_change(mut self, commit: bool) -> Self {
                self.set_commit_on_change(commit);
                self
            }
        }
    };
}
choice_settings!(kind::ListBox);
choice_settings!(kind::ComboBox);

impl FormField<kind::ListBox> {
    /// Set the zero-based first visible row after sorting.
    pub fn set_top_index(&mut self, index: usize) {
        self.kind.top_index = index;
    }
    /// Set the zero-based first visible row after sorting.
    pub fn with_top_index(mut self, index: usize) -> Self {
        self.set_top_index(index);
        self
    }
}

impl FormField<kind::ComboBox> {
    /// Replace the selected index with free text. Free text requires [Self::set_edit].
    /// Passing `None` clears the local value and allows inheritance.
    pub fn set_custom_value(&mut self, text: Option<String>) {
        self.kind.value = None;
        self.kind.custom_value = text;
    }
    /// Set the [current free text](Self::set_custom_value).
    pub fn with_custom_value(mut self, text: Option<String>) -> Self {
        self.set_custom_value(text);
        self
    }

    /// Replace the reset selection with free text without changing the current
    /// value. Free text requires [Self::set_edit]. Passing `None` clears the
    /// local reset value, so a group default still applies if present.
    pub fn set_custom_default_value(&mut self, text: Option<String>) {
        self.kind.default_value = None;
        self.kind.custom_default_value = text;
    }

    /// Set free text for reset. See [Self::set_custom_default_value].
    pub fn with_custom_default_value(mut self, text: Option<String>) -> Self {
        self.set_custom_default_value(text);
        self
    }
}

fn check_flags(flags: FieldFlags, version: PdfVersion) -> KrillaResult<()> {
    if flags.contains(FieldFlags::COMMIT_ON_SEL_CHANGE) && version < PdfVersion::Pdf15 {
        return Err(KrillaError::InvalidChoice(
            "immediate selection requires PDF 1.5".into(),
        ));
    }
    Ok(())
}

fn sort(options: &mut Vec<ChoiceOption>, comparator: Option<&ChoiceComparator>) -> Vec<usize> {
    let mut indexed: Vec<_> = options.drain(..).enumerate().collect();
    indexed.sort_by(|(_, a), (_, b)| match comparator {
        Some(compare) => (compare.0)(a.label(), b.label()),
        None => a.label().cmp(b.label()),
    });
    let mut remap = vec![0; indexed.len()];
    for (old, option) in indexed {
        remap[old] = options.len();
        options.push(option);
    }
    remap
}

impl AcroForm {
    // Check final field settings once, before drawing any widgets. Fields with
    // custom artwork or no widgets must obey the same rules.
    pub(crate) fn prepare_fields(
        &mut self,
        version: PdfVersion,
    ) -> KrillaResult<HashMap<String, FieldTarget>> {
        use KrillaError::InvalidChoice;

        fn check(
            name: &str,
            options: usize,
            multiple: bool,
            selected: &[usize],
        ) -> KrillaResult<()> {
            if !multiple && selected.len() > 1 {
                return Err(InvalidChoice(format!(
                    "{name:?} does not allow multiple selections"
                )));
            }
            let mut seen = HashSet::new();
            for &index in selected {
                if index >= options {
                    return Err(InvalidChoice(format!(
                        "{name:?} has no option at index {index}"
                    )));
                }
                if selected.len() > 1 && !seen.insert(index) {
                    return Err(InvalidChoice(format!(
                        "{name:?} repeats option index {index}"
                    )));
                }
            }
            Ok(())
        }

        fn visit(nodes: &mut [Node], version: PdfVersion, strict: bool) -> KrillaResult<()> {
            for node in nodes {
                match node {
                    Node::Group(group) => visit(&mut group.fields, version, strict)?,
                    Node::Leaf(FieldKind::Text(field)) => {
                        field.kind.variable_text.validate(
                            strict,
                            field
                                .kind
                                .value
                                .iter()
                                .chain(&field.kind.default_value)
                                .map(String::as_str),
                        )?;
                        field.validate_limits(version)?;
                        if let Some(rich) = &mut field.kind.rich {
                            rich.prepare(
                                field.kind.value.as_deref().unwrap_or_default(),
                                &field.kind.variable_text,
                                version,
                                field.flags.contains(FieldFlags::MULTILINE),
                            )?;
                        }
                    }
                    Node::Leaf(FieldKind::ListBox(field)) => {
                        let list = &mut field.kind;
                        list.variable_text
                            .validate(strict, list.options.iter().map(ChoiceOption::label))?;
                        check_flags(field.flags, version)?;
                        if list.top_index != 0 && list.top_index >= list.options.len() {
                            return Err(InvalidChoice(format!(
                                "{:?} has an invalid first visible row",
                                field.name
                            )));
                        }
                        let multiple = field.flags.contains(FieldFlags::MULTI_SELECT);
                        for selected in [&list.value, &list.default_value] {
                            check(&field.name, list.options.len(), multiple, selected)?;
                        }
                        if field.flags.contains(FieldFlags::SORT) {
                            let remap = sort(&mut list.options, list.comparator.as_ref());
                            for values in [&mut list.value, &mut list.default_value] {
                                for i in values.iter_mut() {
                                    *i = remap[*i];
                                }
                                values.sort_unstable();
                            }
                        }
                    }
                    Node::Leaf(FieldKind::ComboBox(field)) => {
                        let combo = &mut field.kind;
                        let custom = combo
                            .custom_value
                            .iter()
                            .chain(&combo.custom_default_value)
                            .map(String::as_str);
                        combo.variable_text.validate(
                            strict,
                            combo.options.iter().map(ChoiceOption::label).chain(custom),
                        )?;
                        check_flags(field.flags, version)?;
                        // ISO 32000-1, Table 230. Check the final flags, not setter order.
                        if field.flags.contains(FieldFlags::DO_NOT_SPELL_CHECK)
                            && !field.flags.contains(FieldFlags::COMBO | FieldFlags::EDIT)
                        {
                            return Err(InvalidChoice(format!(
                                "{:?} requires an editable combo box to disable spell checking",
                                field.name
                            )));
                        }
                        if (combo.custom_value.is_some() || combo.custom_default_value.is_some())
                            && !field.flags.contains(FieldFlags::EDIT)
                        {
                            return Err(InvalidChoice(format!(
                                "{:?} requires an editable combo box for custom text",
                                field.name
                            )));
                        }
                        for selected in [combo.value, combo.default_value] {
                            check(&field.name, combo.options.len(), false, selected.as_slice())?;
                        }
                        if field.flags.contains(FieldFlags::SORT) {
                            let remap = sort(&mut combo.options, combo.comparator.as_ref());
                            for index in [&mut combo.value, &mut combo.default_value]
                                .into_iter()
                                .flatten()
                            {
                                *index = remap[*index];
                            }
                        }
                    }
                    // ISO 32000-2 §12.7.5.5 limits the entire field across
                    // all pages, independently of the chosen widget layout.
                    Node::Leaf(FieldKind::Signature(field))
                        if version >= PdfVersion::Pdf20 && field.annotations.len() > 1 =>
                    {
                        return Err(KrillaError::InvalidWidget(
                            "PDF 2.0 signature fields allow at most one widget",
                        ));
                    }
                    Node::Leaf(FieldKind::Radio(field))
                        if field.flags.contains(FieldFlags::RADIOS_IN_UNISON)
                            && version < PdfVersion::Pdf15 =>
                    {
                        return Err(InvalidChoice(format!(
                            "radio group {:?}: RadiosInUnison requires PDF 1.5",
                            field.name
                        )));
                    }
                    _ => {}
                }
            }
            Ok(())
        }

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
        visit(&mut tree.fields, version, self.strict_appearances)?;
        Ok(names)
    }
}

// A group stores export values, whereas the leaf owns /Opt, /I and the
// display labels. Resolve before sorting so the usual remapping applies.
fn option_indices<'a>(
    name: &str,
    options: &[ChoiceOption],
    values: &'a [String],
) -> KrillaResult<HashMap<&'a str, usize>> {
    // Index only the requested exports. This keeps multi-select resolution
    // linear in the combined number of selections and options.
    let requested: HashSet<_> = values.iter().map(String::as_str).collect();
    let mut indices = HashMap::new();
    for (index, option) in options.iter().enumerate() {
        if let Some(&value) = requested.get(option.value.as_str()) {
            if indices.insert(value, index).is_some() {
                return Err(KrillaError::InvalidChoice(format!(
                    "{name:?} needs an explicit index for an ambiguous inherited export"
                )));
            }
        }
    }
    Ok(indices)
}

impl FormField<kind::ListBox> {
    pub(super) fn inherit_choice(&mut self, values: &[String], reset: bool) -> KrillaResult<()> {
        let list = &mut self.kind;
        let (indices, inherited) = if reset {
            (&mut list.default_value, &mut list.inherit_default_value)
        } else {
            (&mut list.value, &mut list.inherit_value)
        };
        if !indices.is_empty() {
            return Ok(());
        }
        let options = option_indices(&self.name, &list.options, values)?;
        for value in values {
            indices.push(*options.get(value.as_str()).ok_or_else(|| {
                KrillaError::InvalidChoice(format!("{:?} lacks an inherited option", self.name))
            })?);
        }
        indices.sort_unstable();
        *inherited = true;
        Ok(())
    }
}

impl FormField<kind::ComboBox> {
    pub(super) fn inherit_choice(&mut self, values: &[String], reset: bool) -> KrillaResult<()> {
        let combo = &mut self.kind;
        let (index, custom, inherited) = if reset {
            (
                &mut combo.default_value,
                &mut combo.custom_default_value,
                &mut combo.inherit_default_value,
            )
        } else {
            (
                &mut combo.value,
                &mut combo.custom_value,
                &mut combo.inherit_value,
            )
        };
        if index.is_some() || custom.is_some() {
            return Ok(());
        }
        let [value] = values else {
            return Err(KrillaError::InvalidChoice(format!(
                "{:?} cannot inherit multiple selections",
                self.name
            )));
        };
        *index = option_indices(&self.name, &combo.options, values)?
            .get(value.as_str())
            .copied();
        if index.is_none() {
            // The common validation rejects free text without /Edit.
            *custom = Some(value.clone());
        }
        *inherited = true;
        Ok(())
    }
}

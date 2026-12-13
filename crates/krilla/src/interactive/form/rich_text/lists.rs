//! Structured XFA 3.3 lists. Flatten the tree once so both the XHTML writer
//! and widget layout see the same inline spans and logical byte offsets.
use super::*;

/// A list element. [ListMarker] can override the default at each level.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListStyle {
    /// An ordered list (`ol`), decimal by default.
    Ordered,
    /// An unordered list (`ul`), with bullets determined by nesting depth.
    Unordered,
}

impl ListStyle {
    pub(super) fn tag(self) -> &'static str {
        match self {
            Self::Ordered => "ol",
            Self::Unordered => "ul",
        }
    }
}

/// Supported XFA 3.3 `list-style-type` values. Alphabetic counters below
/// one and Roman counters outside 1–3999 fall back to decimal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ListMarker {
    /// A solid round bullet.
    Disc,
    /// A hollow round bullet.
    Circle,
    /// A solid square bullet.
    Square,
    /// Indentation without a visible marker.
    None,
    /// Decimal digits.
    Decimal,
    /// Zero-pad single digits.
    DecimalLeadingZero,
    /// Lowercase Latin letters, continuing with aa after z.
    LowerLatin,
    /// Uppercase Latin letters.
    UpperLatin,
    /// Lowercase Greek letters.
    LowerGreek,
    /// Uppercase Greek letters.
    UpperGreek,
    /// Lowercase Roman numerals.
    LowerRoman,
    /// Uppercase Roman numerals.
    UpperRoman,
    /// Arabic-Indic digits.
    ArabicIndic,
    /// Persian digits.
    Persian,
    /// Khmer digits.
    Khmer,
    /// Lao digits.
    Lao,
    /// Thai digits.
    Thai,
}

impl ListMarker {
    fn css(self) -> &'static str {
        match self {
            Self::Disc => "disc",
            Self::Circle => "circle",
            Self::Square => "square",
            Self::None => "none",
            Self::Decimal => "decimal",
            Self::DecimalLeadingZero => "decimal-leading-zero",
            Self::LowerLatin => "lower-latin",
            Self::UpperLatin => "upper-latin",
            Self::LowerGreek => "lower-greek",
            Self::UpperGreek => "upper-greek",
            Self::LowerRoman => "lower-roman",
            Self::UpperRoman => "upper-roman",
            Self::ArabicIndic => "arabic-indic",
            Self::Persian => "persian",
            Self::Khmer => "khmer",
            Self::Lao => "lao",
            Self::Thai => "thai",
        }
    }

    fn label(self, number: i64) -> String {
        let digits = |zero: char| {
            number
                .to_string()
                .chars()
                .map(|c| {
                    c.to_digit(10)
                        .and_then(|d| char::from_u32(zero as u32 + d))
                        .unwrap_or(c)
                })
                .collect::<String>()
        };
        let mut label = match self {
            Self::Disc => return "•".into(),
            Self::Circle => return "◦".into(),
            Self::Square => return "▪".into(),
            Self::None => return String::new(),
            Self::DecimalLeadingZero if number < 0 => format!("{number:03}"),
            Self::DecimalLeadingZero => format!("{number:02}"),
            Self::LowerLatin => alphabetic(number, "abcdefghijklmnopqrstuvwxyz"),
            Self::UpperLatin => alphabetic(number, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            Self::LowerGreek => alphabetic(number, "αβγδεζηθικλμνξοπρστυφχψω"),
            Self::UpperGreek => alphabetic(number, "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩ"),
            Self::LowerRoman => roman(number).to_ascii_lowercase(),
            Self::UpperRoman => roman(number),
            Self::ArabicIndic => digits('٠'),
            Self::Persian => digits('۰'),
            Self::Khmer => digits('០'),
            Self::Lao => digits('໐'),
            Self::Thai => digits('๐'),
            Self::Decimal => number.to_string(),
        };
        label.push('.');
        label
    }
}

fn alphabetic(mut number: i64, alphabet: &str) -> String {
    if number < 1 {
        return number.to_string();
    }
    let base = alphabet.chars().count() as i64;
    let mut result = String::new();
    while number > 0 {
        number -= 1;
        result.insert(0, alphabet.chars().nth((number % base) as usize).unwrap());
        number /= base;
    }
    result
}

fn roman(mut number: i64) -> String {
    if !(1..=3999).contains(&number) {
        return number.to_string();
    }
    let mut result = String::new();
    for (n, letters) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while number >= n {
            result.push_str(letters);
            number -= n;
        }
    }
    result
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in super::super) struct ListOptions {
    kind: ListStyle,
    marker: Option<ListMarker>,
    start: Option<i32>,
    compound: Option<bool>,
}

impl ListOptions {
    pub(super) fn open(self, out: &mut String) {
        write!(out, "<{}", self.kind.tag()).unwrap();
        if let Some(start) = self.start {
            write!(out, r#" start="{start}""#).unwrap();
        }
        if self.marker.is_some() || self.compound.is_some() {
            out.push_str(" style=\"");
            if let Some(marker) = self.marker {
                write!(out, "list-style-type:{};", marker.css()).unwrap();
            }
            if let Some(compound) = self.compound {
                let mode = if compound { "compound" } else { "simple" };
                write!(out, "xfa-list-item-tags:{mode};").unwrap();
            }
            out.push('"');
        }
        out.push('>');
    }
}

/// One rich list item with optional child lists.
#[derive(Clone, Debug)]
pub struct RichTextListItem {
    content: RichText,
    value: Option<i32>,
    children: Vec<RichTextList>,
}

impl RichTextListItem {
    /// Use inline spans and [line breaks](RichText::push_line_break).
    /// The first span sets paragraph properties. XFA ignores first-line
    /// indents on list items. Set defaults on the enclosing field value only. Add nested lists with [Self::with_child].
    pub fn new(content: RichText) -> Self {
        Self {
            content,
            value: None,
            children: Vec::new(),
        }
    }

    /// Create an unstyled item.
    pub fn plain(text: &str) -> Self {
        Self::new(RichText::new().with_span(text, RichTextStyle::default()))
    }

    /// Set this item's counter and continue numbering from it.
    pub fn with_value(mut self, value: i32) -> Self {
        self.value = Some(value);
        self
    }

    /// Append a nested list after this item's text.
    pub fn with_child(mut self, list: RichTextList) -> Self {
        self.children.push(list);
        self
    }
}

/// A list for [RichText::push_rich_list]. Requires a multiline PDF 2.0 field.
#[derive(Clone, Debug)]
pub struct RichTextList {
    options: ListOptions,
    items: Vec<RichTextListItem>,
}

impl RichTextList {
    /// Start a list with the default markers for its type and depth.
    pub fn new(kind: ListStyle) -> Self {
        Self {
            options: ListOptions {
                kind,
                marker: None,
                start: None,
                compound: None,
            },
            items: Vec::new(),
        }
    }

    /// Override the marker independently of the list element.
    pub fn with_marker(mut self, marker: ListMarker) -> Self {
        self.options.marker = Some(marker);
        self
    }

    /// Set the first counter of an ordered list. Defaults to one.
    pub fn with_start(mut self, start: i32) -> Self {
        self.options.start = Some(start);
        self
    }

    /// Prefix counters with their ancestors (e.g. `2.a.`). Children
    /// inherit this setting unless they explicitly override it.
    pub fn with_compound(mut self, compound: bool) -> Self {
        self.options.compound = Some(compound);
        self
    }

    /// Append an item.
    pub fn push_item(&mut self, item: RichTextListItem) {
        self.items.push(item);
    }

    /// Append an [item](Self::push_item).
    pub fn with_item(mut self, item: RichTextListItem) -> Self {
        self.push_item(item);
        self
    }

    fn flatten(
        self,
        out: &mut RichText,
        depth: u8,
        prefix: &str,
        inherited: bool,
    ) -> KrillaResult<()> {
        let options = self.options;
        if self.items.is_empty() || (options.start.is_some() && options.kind != ListStyle::Ordered)
        {
            return Err(InvalidTextAppearance(
                "empty rich text list or invalid list start",
            ));
        }
        let marker = options.marker.unwrap_or(match options.kind {
            ListStyle::Ordered => ListMarker::Decimal,
            ListStyle::Unordered => match depth {
                0 | 1 => ListMarker::Disc,
                2 => ListMarker::Circle,
                _ => ListMarker::Square,
            },
        });
        let compound = options.compound.unwrap_or(inherited);
        let mut next = i64::from(options.start.unwrap_or(1));
        if !out.spans.is_empty() {
            out.special("\n", SpanKind::Separator);
        }
        out.special("", SpanKind::ListStart(options));
        for (index, item) in self.items.into_iter().enumerate() {
            if index != 0 {
                out.special("\n", SpanKind::Separator);
            }
            let mut content = item.content;
            if content.defaults != RichTextStyle::default() {
                return Err(InvalidTextAppearance(
                    "set rich text defaults on the field value",
                ));
            }
            let mut start = 0;
            for span in &mut content.spans {
                let part = &content.text[start..span.end];
                match span.kind {
                    SpanKind::Text if !part.contains(HARD_BREAKS) => {}
                    SpanKind::LineBreak => {}
                    _ => {
                        return Err(InvalidTextAppearance(
                            "expected inline content in rich text list item",
                        ))
                    }
                }
                span.style.paragraph.indent = Default::default();
                start = span.end;
            }
            let current = item.value.map(i64::from).unwrap_or(next);
            next = current + 1;
            let label = marker.label(current);
            let mut plain = "  ".repeat(usize::from(depth));
            if !label.is_empty() {
                if compound {
                    plain.push_str(prefix);
                }
                plain.push_str(&label);
                plain.push(' ');
            }
            out.special(
                &plain,
                SpanKind::Marker {
                    depth,
                    value: item.value,
                },
            );
            if let Some(first) = content.spans.first() {
                let marker = out.spans.last_mut().unwrap();
                marker.style.alignment = first.style.alignment;
                marker.style.paragraph = first.style.paragraph;
            }
            out.extend(content);
            if !item.children.is_empty() {
                let depth = depth
                    .checked_add(1)
                    .ok_or(InvalidTextAppearance("rich text list too deep"))?;
                let mut prefix = format!("{prefix}{label}");
                if !prefix.is_empty() && !prefix.ends_with('.') {
                    prefix.push('.');
                }
                for child in item.children {
                    child.flatten(out, depth, &prefix, compound)?;
                }
            }
            out.special("", SpanKind::ItemEnd);
        }
        out.special("", SpanKind::ListEnd(options.kind));
        Ok(())
    }
}

impl RichText {
    /// Append a block of single-line list items. The plain value and normal
    /// drawing include the markers, while XHTML uses native list elements.
    /// Requires a multiline PDF 2.0 field. Raw markup is escaped.
    pub fn push_list(&mut self, kind: ListStyle, items: &[&str]) -> KrillaResult<()> {
        let mut list = RichTextList::new(kind);
        for item in items {
            list.push_item(RichTextListItem::plain(item));
        }
        self.push_rich_list(list)
    }

    /// Append a rich list. Each level reserves 36 points for the indent
    /// in automatic widgets. The plain value indents children by two spaces.
    /// Empty lists, invalid starts, more than 256 levels, and item content
    /// containing paragraphs or list blocks fail without changing this value.
    ///
    /// ```
    /// use krilla::form::rich_text::{ListMarker, ListStyle, RichText, RichTextList, RichTextListItem};
    /// let details = RichTextList::new(ListStyle::Ordered)
    ///     .with_marker(ListMarker::LowerLatin)
    ///     .with_item(RichTextListItem::plain("Street"));
    /// let list = RichTextList::new(ListStyle::Ordered)
    ///     .with_compound(true)
    ///     .with_item(RichTextListItem::plain("Address").with_child(details));
    /// let mut value = RichText::new();
    /// value.push_rich_list(list).unwrap();
    /// assert_eq!(value.plain_text(), "1. Address\n  1.a. Street");
    /// ```
    pub fn push_rich_list(&mut self, list: RichTextList) -> KrillaResult<()> {
        let mut block = Self::new();
        list.flatten(&mut block, 0, "", false)?;
        if !self.spans.is_empty() {
            self.special("\n", SpanKind::Separator);
        }
        self.extend(block);
        Ok(())
    }

    fn extend(&mut self, other: Self) {
        let offset = self.text.len();
        self.text.push_str(&other.text);
        self.spans.extend(other.spans.into_iter().map(|mut span| {
            span.end += offset;
            span
        }));
    }
}

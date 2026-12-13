//! Optional field actions for readers supporting Acrobat JavaScript functions.
//! The reader runs these scripts. Supply a formatted
//! initial appearance separately if the stored value is not the display string.
use super::*;

/// Decimal and thousands separators used by Acrobat's number formatting functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separators {
    /// 1,234.56
    CommaDot,
    /// 1234.56
    Dot,
    /// 1.234,56
    DotComma,
    /// 1234,56
    Comma,
}

impl Separators {
    fn code(self) -> u8 {
        match self {
            Self::CommaDot => 0,
            Self::Dot => 1,
            Self::DotComma => 2,
            Self::Comma => 3,
        }
    }
}

/// Common date patterns for a reader's format event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateFormat {
    /// 31.12.2026
    DayMonthYear,
    /// 12/31/2026
    MonthDayYear,
    /// 2026-12-31
    Iso,
}

impl JavaScriptAction {
    /// Build a number format action for [FormField::set_action_format].
    /// This does not alter the value or validate input.
    pub fn format_number(decimals: u8, separators: Separators) -> KrillaResult<Self> {
        Self::format_currency(decimals, separators, Currency::Suffix(""))
    }

    /// Build a percent format action. The stored value 0.25 represents 25 percent.
    pub fn format_percent(decimals: u8, separators: Separators) -> KrillaResult<Self> {
        Self::new(format!(
            "AFPercent_Format({decimals}, {});",
            separators.code()
        ))
    }

    /// Build a date format action for readers that support AFDate_FormatEx.
    pub fn format_date(format: DateFormat) -> KrillaResult<Self> {
        let pattern = match format {
            DateFormat::DayMonthYear => "dd.mm.yyyy",
            DateFormat::MonthDayYear => "mm/dd/yyyy",
            DateFormat::Iso => "yyyy-mm-dd",
        };
        Self::new(format!(r#"AFDate_FormatEx("{pattern}");"#))
    }
}

/// Where to place a currency label, including any desired spacing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Currency<'a> {
    /// Before the number, for example `"$"`.
    Prefix(&'a str),
    /// After the number, for example `" EUR"`.
    Suffix(&'a str),
}

/// An operation supported by the reader's `AFSimple_Calculate` function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calculation {
    /// Add the values.
    Sum,
    /// Multiply the values.
    Product,
    /// Compute the arithmetic mean.
    Average,
    /// Select the smallest value.
    Minimum,
    /// Select the largest value.
    Maximum,
}

// ECMAScript string literal, independent of PDF string escaping. Encode control
// characters, line separators and non-ASCII text as UTF-16 code units so the
// source is safe for older engines as well as both PDF storage forms.
fn literal(value: &str) -> String {
    use std::fmt::Write;
    let mut result = String::from("\"");
    for unit in value.encode_utf16() {
        match unit {
            34 => result.push_str("\\\""),
            92 => result.push_str("\\\\"),
            32..=126 => result.push(unit as u8 as char),
            _ => write!(result, "\\u{unit:04x}").unwrap(),
        }
    }
    result.push('"');
    result
}

impl JavaScriptAction {
    /// Format a number with a currency label. Attach to the format event.
    /// Use a plain label without percent directives because some readers
    /// interpolate the label into a printf format string.
    pub fn format_currency(
        decimals: u8,
        separators: Separators,
        currency: Currency<'_>,
    ) -> KrillaResult<Self> {
        let (label, prepend) = match currency {
            Currency::Prefix(label) => (label, true),
            Currency::Suffix(label) => (label, false),
        };
        if label.contains('%') {
            return Err(KrillaError::InvalidScriptArgument(
                "currency label contains a percent sign",
            ));
        }
        Self::new(format!(
            "AFNumber_Format({decimals}, {}, 0, 0, {}, {prepend});",
            separators.code(),
            literal(label)
        ))
    }

    /// Build a numeric keystroke action. Pair it with matching format settings.
    /// Readers differ in how strictly they enforce the number of decimal places.
    pub fn keystroke_number(decimals: u8, separators: Separators) -> KrillaResult<Self> {
        Self::new(format!(
            r#"AFNumber_Keystroke({decimals}, {}, 0, 0, "", false);"#,
            separators.code()
        ))
    }

    /// Validate a number against inclusive bounds using `AFRange_Validate`.
    /// Attach to the validate event. This alone does not require a nonempty
    /// value or enforce numeric input. A reader may clear a rejected value
    /// without recalculating other fields. Check values on import as well.
    pub fn validate_range(min: f64, max: f64) -> KrillaResult<Self> {
        if !min.is_finite() || !max.is_finite() || min > max {
            return Err(KrillaError::InvalidScriptArgument(
                "expected finite bounds with min <= max",
            ));
        }
        Self::new(format!("AFRange_Validate(true, {min}, true, {max});"))
    }

    /// Build an aggregate calculation from fully qualified field or group names.
    /// Attach to the calculate event and include the result field in the
    /// [calculation order](crate::Document::set_calculation_order). On export
    /// Krilla checks these names against the final field tree. The reader
    /// determines how empty and non-numeric inputs are treated and rounded.
    pub fn calculate(operation: Calculation, fields: &[&str]) -> KrillaResult<Self> {
        if fields.is_empty() || fields.iter().any(|name| name.is_empty()) {
            return Err(KrillaError::InvalidScriptArgument(
                "expected one or more nonempty field names",
            ));
        }
        let code = match operation {
            Calculation::Sum => "SUM",
            Calculation::Product => "PRD",
            Calculation::Average => "AVG",
            Calculation::Minimum => "MIN",
            Calculation::Maximum => "MAX",
        };
        let names = fields
            .iter()
            .map(|name| literal(name))
            .collect::<Vec<_>>()
            .join(", ");
        let mut action = Self::new(format!(r#"AFSimple_Calculate("{code}", [{names}]);"#))?;
        action.operands = fields.iter().map(|name| name.to_string()).collect();
        Ok(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn javascript_strings_preserve_data() {
        assert_eq!(
            literal("A\"B\\C,\n\0\u{2028}\u{2029}€😀"),
            r#""A\"B\\C,\u000a\u0000\u2028\u2029\u20ac\ud83d\ude00""#
        );
        assert_eq!(literal("\"); broken(); //"), r#""\"); broken(); //""#);
    }
}

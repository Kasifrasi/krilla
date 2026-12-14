//! Optional field actions for readers supporting Acrobat JavaScript functions.
//! The reader runs these scripts. Supply a formatted
//! initial appearance separately if the stored value is not the display string.

use crate::action::JavaScriptAction;
use crate::error::{KrillaError, KrillaResult};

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

/// Common date patterns for a reader's keystroke and format events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateFormat {
    /// 31.12.2026
    DayMonthYear,
    /// 12/31/2026
    MonthDayYear,
    /// 2026-12-31
    Iso,
}

impl DateFormat {
    fn pattern(self) -> &'static str {
        match self {
            Self::DayMonthYear => "dd.mm.yyyy",
            Self::MonthDayYear => "mm/dd/yyyy",
            Self::Iso => "yyyy-mm-dd",
        }
    }
}

/// Common time patterns for a reader's keystroke and format events.
/// The reader interprets local clock times without a time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeFormat {
    /// 23:05
    Hour24,
    /// 23:05:07
    Hour24Seconds,
    /// 11:05 pm
    Hour12,
    /// 11:05:07 pm
    Hour12Seconds,
}

impl TimeFormat {
    fn pattern(self) -> &'static str {
        // Acrobat's patterns distinguish minutes (MM) from months (mm).
        match self {
            Self::Hour24 => "HH:MM",
            Self::Hour24Seconds => "HH:MM:ss",
            Self::Hour12 => "h:MM tt",
            Self::Hour12Seconds => "h:MM:ss tt",
        }
    }
}

impl JavaScriptAction {
    /// Build a number format action for [FormField::set_action_format](super::FormField::set_action_format).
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

    /// Build a keystroke action for a percentage entered as a fraction.
    /// Pair with [Self::format_percent] using the same settings. The reader
    /// controls which numeric input it accepts and how many digits it allows.
    pub fn keystroke_percent(decimals: u8, separators: Separators) -> KrillaResult<Self> {
        Self::new(format!(
            "AFPercent_Keystroke({decimals}, {});",
            separators.code()
        ))
    }

    /// Build a date format action for readers that support AFDate_FormatEx.
    pub fn format_date(format: DateFormat) -> KrillaResult<Self> {
        Self::new(format!(r#"AFDate_FormatEx("{}");"#, format.pattern()))
    }

    /// Ask the reader to check date input. Pair with [Self::format_date].
    /// Readers may accept alternate spellings or normalize invalid dates.
    pub fn keystroke_date(format: DateFormat) -> KrillaResult<Self> {
        Self::new(format!(r#"AFDate_KeystrokeEx("{}");"#, format.pattern()))
    }

    /// Check a nonempty date on [validation](super::FormField::set_action_validate).
    ///
    /// The script rejects impossible Gregorian dates, including year zero.
    /// It requires four year digits and two digits each for month and day.
    /// Empty values remain allowed. The check uses the value supplied by
    /// the reader, which may have normalized the user's input already.
    /// Validate stored values separately when importing any form.
    pub fn validate_date(format: DateFormat) -> KrillaResult<Self> {
        // Only fixed patterns and capture indices enter the generated source.
        // Avoid Date.parse, locale-dependent parsing and normalization of
        // out-of-range dates. Keep all intermediate names local to the action.
        let (pattern, year, month, day) = match format {
            DateFormat::Iso => (r"^(\d{4})-(\d{2})-(\d{2})$", 1, 2, 3),
            DateFormat::MonthDayYear => (r"^(\d{2})\/(\d{2})\/(\d{4})$", 3, 1, 2),
            DateFormat::DayMonthYear => (r"^(\d{2})\.(\d{2})\.(\d{4})$", 3, 2, 1),
        };
        Self::new(format!(
            r#"if (event.value !== "") event.rc = (function (m) {{
  if (!m) return false;
  var y = +m[{year}], month = +m[{month}], d = +m[{day}];
  var leap = y % 4 === 0 && (y % 100 !== 0 || y % 400 === 0);
  var days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  return y > 0 && month >= 1 && month <= 12 && d >= 1 && d <= days[month - 1];
}})(/{pattern}/.exec(event.value));"#
        ))
    }

    /// Check a nonempty clock time on [validation](super::FormField::set_action_validate).
    ///
    /// Require two digits for 24-hour times. Accept one or two hour digits
    /// followed by minutes, optional seconds according to the chosen pattern,
    /// and a space plus AM or PM (case insensitive) for 12-hour times.
    /// Minutes and seconds must have two digits in the range 00 through 59.
    /// The script accepts an empty value and checks only the reader's input.
    pub fn validate_time(format: TimeFormat) -> KrillaResult<Self> {
        let pattern = match format {
            TimeFormat::Hour24 => r"^([01]\d|2[0-3]):[0-5]\d$",
            TimeFormat::Hour24Seconds => r"^([01]\d|2[0-3]):[0-5]\d:[0-5]\d$",
            TimeFormat::Hour12 => r"^(0?[1-9]|1[0-2]):[0-5]\d [ap]m$",
            TimeFormat::Hour12Seconds => r"^(0?[1-9]|1[0-2]):[0-5]\d:[0-5]\d [ap]m$",
        };
        Self::new(format!(
            r#"if (event.value !== "") event.rc = /{pattern}/i.test(event.value);"#
        ))
    }

    /// Build a time format action for [FormField::set_action_format](super::FormField::set_action_format).
    pub fn format_time(format: TimeFormat) -> KrillaResult<Self> {
        Self::new(format!(r#"AFTime_FormatEx("{}");"#, format.pattern()))
    }

    /// Ask the reader to check time input. Pair with [Self::format_time].
    /// This does not enforce a particular parser or validate the initial value.
    pub fn keystroke_time(format: TimeFormat) -> KrillaResult<Self> {
        Self::new(format!(r#"AFTime_KeystrokeEx("{}");"#, format.pattern()))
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
pub(crate) fn literal(value: &str) -> String {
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

// Restrict both helpers to common mask positions and literal separators.
fn checked_mask(mask: &str) -> KrillaResult<String> {
    let slot = |c: char| matches!(c, '9' | 'A' | 'X');
    if !mask.chars().any(slot)
        || !mask
            .chars()
            .all(|c| slot(c) || matches!(c, '-' | ' ' | '.' | '/' | '(' | ')' | '+'))
    {
        return Err(KrillaError::InvalidScriptArgument(
            "expected a mask with 9, A or X positions and simple separators",
        ));
    }
    Ok(literal(mask))
}

impl JavaScriptAction {
    /// Format a code using the reader's `util.printx` function. Use `9` for
    /// a digit, `A` for a letter or `X` for an alphanumeric character.
    /// Literal separators are spaces, hyphens, periods, slashes, parentheses
    /// and plus signs. For example, `999-999` displays `001234` as `001-234`.
    /// Store identifiers as strings to preserve leading zeroes.
    pub fn format_mask(mask: &str) -> KrillaResult<Self> {
        Self::new(format!(
            r#"if (event.value != null && event.value !== "" && typeof util !== "undefined" && typeof util.printx === "function") event.value = util.printx({}, String(event.value));"#,
            checked_mask(mask)?
        ))
    }

    /// Ask the reader to apply `AFSpecial_KeystrokeEx` with the same mask
    /// language as [Self::format_mask]. Readers may insert separators into
    /// the stored value. For unformatted digits see [Self::keystroke_digits].
    pub fn keystroke_mask(mask: &str) -> KrillaResult<Self> {
        Self::new(format!("AFSpecial_KeystrokeEx({});", checked_mask(mask)?))
    }

    /// Display a stored calendar date in another pattern with the reader's
    /// `util.scand` and `util.printd`. Only convert exact round trips so a
    /// lenient parser cannot silently display a different date. Leave blank
    /// and malformed values unchanged. Validate input separately.
    pub fn format_date_as(input: DateFormat, output: DateFormat) -> KrillaResult<Self> {
        Self::new(format!(
            r#"(function (e) {{
  if (!e.value || typeof util === "undefined" ||
      typeof util.scand !== "function" || typeof util.printd !== "function") return;
  var date = util.scand("{input}", String(e.value));
  if (date && isFinite(date.getTime()) && util.printd("{input}", date) === String(e.value))
    e.value = util.printd("{output}", date);
}})(event);"#,
            input = input.pattern(),
            output = output.pattern()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{literal, DateFormat, JavaScriptAction, Separators, TimeFormat};
    #[test]
    fn javascript_strings_preserve_data() {
        assert_eq!(
            literal("A\"B\\C,\n\0\u{2028}\u{2029}€😀"),
            r#""A\"B\\C,\u000a\u0000\u2028\u2029\u20ac\ud83d\ude00""#
        );
        assert_eq!(literal("\"); broken(); //"), r#""\"); broken(); //""#);
    }

    #[test]
    fn matching_date_and_time_actions() {
        use JavaScriptAction as Js;
        for (format, pattern) in [
            (DateFormat::DayMonthYear, "dd.mm.yyyy"),
            (DateFormat::MonthDayYear, "mm/dd/yyyy"),
            (DateFormat::Iso, "yyyy-mm-dd"),
        ] {
            assert_eq!(
                Js::keystroke_date(format),
                Js::new(format!(r#"AFDate_KeystrokeEx("{pattern}");"#))
            );
            assert_eq!(
                Js::format_date(format),
                Js::new(format!(r#"AFDate_FormatEx("{pattern}");"#))
            );
        }
        for (format, pattern) in [
            (TimeFormat::Hour24, "HH:MM"),
            (TimeFormat::Hour24Seconds, "HH:MM:ss"),
            (TimeFormat::Hour12, "h:MM tt"),
            (TimeFormat::Hour12Seconds, "h:MM:ss tt"),
        ] {
            assert_eq!(
                Js::keystroke_time(format),
                Js::new(format!(r#"AFTime_KeystrokeEx("{pattern}");"#))
            );
            assert_eq!(
                Js::format_time(format),
                Js::new(format!(r#"AFTime_FormatEx("{pattern}");"#))
            );
        }
    }

    #[test]
    fn matching_percent_actions() {
        use JavaScriptAction as Js;
        for (separators, code) in [
            (Separators::CommaDot, 0),
            (Separators::Dot, 1),
            (Separators::DotComma, 2),
            (Separators::Comma, 3),
        ] {
            for n in [0, 2] {
                assert_eq!(
                    Js::keystroke_percent(n, separators),
                    Js::new(format!("AFPercent_Keystroke({n}, {code});"))
                );
                assert_eq!(
                    Js::format_percent(n, separators),
                    Js::new(format!("AFPercent_Format({n}, {code});"))
                );
            }
        }
    }
}

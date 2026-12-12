//! Optional format events for readers supporting Acrobat JavaScript functions.
//! These only affect presentation in a supporting viewer. Supply a formatted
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
        Self::new(format!(
            r#"AFNumber_Format({decimals}, {}, 0, 0, "", false);"#,
            separators.code()
        ))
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

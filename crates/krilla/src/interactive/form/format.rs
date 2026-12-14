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

#[cfg(test)]
mod tests {
    use super::literal;

    #[test]
    fn javascript_strings_preserve_data() {
        assert_eq!(
            literal("A\"B\\C,\n\0\u{2028}\u{2029}€😀"),
            r#""A\"B\\C,\u000a\u0000\u2028\u2029\u20ac\ud83d\ude00""#
        );
        assert_eq!(literal("\"); broken(); //"), r#""\"); broken(); //""#);
    }
}

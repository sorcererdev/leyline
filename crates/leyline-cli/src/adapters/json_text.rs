//! A value as the commands write it in JSON, on stdout or in a file: indented by two
//! spaces, then a newline.

use serde::Serialize;

/// `value` as JSON indented by two spaces, with a trailing newline.
pub(crate) fn json_text<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_indented_by_two_spaces_and_ends_with_a_newline() {
        let value = serde_json::json!({ "a": [1] });
        assert_eq!(json_text(&value).unwrap(), "{\n  \"a\": [\n    1\n  ]\n}\n");
    }
}

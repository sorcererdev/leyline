//! A value as the commands write it in JSON, on stdout or in a file: indented by two
//! spaces, then a newline.

use serde::Serialize;

use crate::adapters::rows_formatter::RowsFormatter;

/// `value` as JSON indented by two spaces, with a trailing newline.
pub(crate) fn json_text<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    Ok(text)
}

/// `value` as `json_text` writes it, except that inside the value of the top-level key
/// `lines` a list that is itself an item of a list is written on one line.
pub(crate) fn description_json<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut bytes = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut bytes, RowsFormatter::new());
    value.serialize(&mut serializer)?;
    bytes.push(b'\n');
    String::from_utf8(bytes).map_err(serde::ser::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_indented_by_two_spaces_and_ends_with_a_newline() {
        let value = serde_json::json!({ "a": [1] });
        assert_eq!(json_text(&value).unwrap(), "{\n  \"a\": [\n    1\n  ]\n}\n");
    }

    fn parsed(text: &str) -> serde_json::Value {
        serde_json::from_str(text).unwrap()
    }

    fn with_lines() -> serde_json::Value {
        serde_json::json!({
            "a": [[1, 2]],
            "lines": {
                "between": [[1, 2, 3], [4, 5, 6]],
                "left_out": 0,
                "not_yet": [7, 8],
                "unfollowed": []
            }
        })
    }

    #[test]
    fn rows_inside_lines_are_written_on_one_line() {
        let text = description_json(&with_lines()).unwrap();
        let wanted = "{\n  \"a\": [\n    [\n      1,\n      2\n    ]\n  ],\n  \"lines\": {\n    \"between\": [\n      [1, 2, 3],\n      [4, 5, 6]\n    ],\n    \"left_out\": 0,\n    \"not_yet\": [\n      7,\n      8\n    ],\n    \"unfollowed\": []\n  }\n}\n";
        assert_eq!(text, wanted);
    }

    #[test]
    fn an_empty_row_and_a_row_of_one() {
        let value = serde_json::json!({ "lines": { "between": [[], [5]] } });
        let wanted = "{\n  \"lines\": {\n    \"between\": [\n      [],\n      [5]\n    ]\n  }\n}\n";
        assert_eq!(description_json(&value).unwrap(), wanted);
    }

    #[test]
    fn without_lines_the_text_is_json_text() {
        for value in [
            serde_json::json!({ "a": [[1, 2]], "lines": null }),
            serde_json::json!({ "a": [[1, 2]] }),
        ] {
            assert_eq!(
                description_json(&value).unwrap(),
                json_text(&value).unwrap()
            );
        }
    }

    #[test]
    fn only_the_outermost_lines_counts() {
        let value = serde_json::json!({ "reach": { "lines": [[1, 2]] } });
        assert_eq!(
            description_json(&value).unwrap(),
            json_text(&value).unwrap()
        );
    }

    #[test]
    fn a_row_may_hold_what_is_not_a_number() {
        let value = serde_json::json!({
            "lines": { "between": [[1, "a\"b", null, true, [2, 3], {"k": 1}]] }
        });
        let text = description_json(&value).unwrap();
        assert_eq!(parsed(&text), value);
        let wanted = "      [1, \"a\\\"b\", null, true, [2, 3], {\"k\": 1}]\n";
        assert!(text.contains(wanted), "{text}");
    }

    #[test]
    fn a_key_after_lines_is_written_as_json_text_writes_it() {
        // No rows inside `lines`, or no `lines` key at all: the whole text is the pretty
        // printer's.
        for value in [
            serde_json::json!({ "lines": 0, "z": [[1, 2]] }),
            serde_json::json!({ "k": "lines", "z": [[1]] }),
        ] {
            assert_eq!(
                description_json(&value).unwrap(),
                json_text(&value).unwrap(),
                "{value}"
            );
        }
        // A row inside `lines`, then `z`: only the row is on one line.
        let value = serde_json::json!({ "lines": { "between": [[1, 2]] }, "z": [[1, 2]] });
        let text = description_json(&value).unwrap();
        let wanted = "{\n  \"lines\": {\n    \"between\": [\n      [1, 2]\n    ]\n  },\n  \"z\": [\n    [\n      1,\n      2\n    ]\n  ]\n}\n";
        assert_eq!(text, wanted);
        let pretty = json_text(&value).unwrap();
        let z = |t: &str| t[t.find("\"z\"").unwrap()..].to_string();
        assert_eq!(z(&text), z(&pretty));
    }

    #[test]
    fn the_same_value_either_way() {
        let value = with_lines();
        let one = description_json(&value).unwrap();
        let other = json_text(&value).unwrap();
        assert_eq!(parsed(&one), parsed(&other));
    }
}

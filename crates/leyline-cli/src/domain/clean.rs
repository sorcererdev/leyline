//! Text made safe to write to a terminal.

/// Whether `c` is a Unicode format character that can hide text or change the order it
/// is shown in: zero-width spaces and joiners, the marks and overrides of direction (the
/// Arabic letter mark among them), the invisible operators, and the byte order mark.
fn hides_or_reorders(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// `s` safe to write to a terminal: every control character (C0, including tab and
/// newline, DEL and C1) and every format character that can hide or reorder text (see
/// [`hides_or_reorders`]) is replaced by its `char::escape_default` form, such as `\n`,
/// `\u{1b}` or `\u{202e}`, so that no value can start a line of its own, send an
/// escape sequence, or show other than it is. Every string written in human output and
/// every stderr message passes through here.
pub(crate) fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() || hides_or_reorders(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_escapes_controls_and_what_hides_or_reorders_text() {
        assert_eq!(clean("a\nb\u{1b}[31m"), "a\\nb\\u{1b}[31m");
        assert_eq!(
            clean("x\u{200B}\u{200F}\u{202A}\u{202E}\u{2060}\u{2064}\u{2066}\u{2069}\u{FEFF}y"),
            "x\\u{200b}\\u{200f}\\u{202a}\\u{202e}\\u{2060}\\u{2064}\\u{2066}\\u{2069}\\u{feff}y"
        );
        assert_eq!(clean("a\u{061C}b"), "a\\u{61c}b");
        // Neighbours of those ranges, and text that is merely not ASCII, are kept.
        assert_eq!(
            clean("\u{061B}\u{061D}\u{200A}\u{2010}\u{202F}\u{2065}\u{206A}\u{FEFE}é名"),
            "\u{061B}\u{061D}\u{200A}\u{2010}\u{202F}\u{2065}\u{206A}\u{FEFE}é名"
        );
    }
}

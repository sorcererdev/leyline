//! The form an answer takes on stdout: text for a person to read, or JSON.

/// The form an answer takes on stdout.
#[derive(Clone, Copy)]
pub(crate) enum Format {
    /// The table or the lines a command prints for a person.
    Text,
    /// The JSON a command prints with `--json`.
    Json,
}

impl Format {
    /// `Json` when `--json` was given, else `Text`.
    pub(crate) fn from_json_flag(json: bool) -> Format {
        if json { Format::Json } else { Format::Text }
    }
}

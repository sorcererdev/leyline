//! The formatter behind `description_json`: the pretty printer's layout, except that a
//! list that is an item of a list, inside the value of the outermost object's key
//! `lines`, is written on one line.

use std::io;

use serde_json::ser::{CharEscape, Formatter, PrettyFormatter};

/// The key whose value has its rows on one line.
const KEY: &[u8] = b"lines";

/// The pretty printer's layout, but for the rows inside the outermost object's `lines`:
/// a list or object that is an item of a list there is written on one line, its items
/// parted by `", "` and its keys by `": "`, at any depth inside it. What comes after
/// `lines` is the pretty printer's again, as is everything before it.
pub(crate) struct RowsFormatter<'a> {
    pretty: PrettyFormatter<'a>,
    /// Lists and objects open now.
    depth: usize,
    /// The text of the key being written at depth one, kept only while it can still be
    /// `KEY`.
    key: Vec<u8>,
    at_key: bool,
    /// The last key at depth one was `KEY`, spelled plainly.
    key_is_lines: bool,
    /// The value being written is that of the outermost object's `lines`.
    in_lines: bool,
    /// The value about to be written is an item of a list.
    item_of_list: bool,
    /// Lists and objects open inside the row being written; zero when not in a row.
    in_row: usize,
}

impl RowsFormatter<'_> {
    pub(crate) fn new() -> Self {
        RowsFormatter {
            pretty: PrettyFormatter::new(),
            depth: 0,
            key: Vec::new(),
            at_key: false,
            key_is_lines: false,
            in_lines: false,
            item_of_list: false,
            in_row: 0,
        }
    }
}

impl Formatter for RowsFormatter<'_> {
    fn begin_array<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.depth += 1;
        if self.in_row > 0 {
            self.in_row += 1;
            return writer.write_all(b"[");
        }
        if self.in_lines && self.item_of_list {
            self.in_row = 1;
            return writer.write_all(b"[");
        }
        self.pretty.begin_array(writer)
    }

    fn end_array<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.depth -= 1;
        if self.in_row > 0 {
            self.in_row -= 1;
            return writer.write_all(b"]");
        }
        self.pretty.end_array(writer)
    }

    fn begin_array_value<W>(&mut self, writer: &mut W, first: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.item_of_list = true;
        if self.in_row > 0 {
            return writer.write_all(if first { b"" } else { b", " });
        }
        self.pretty.begin_array_value(writer, first)
    }

    fn end_array_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.in_row > 0 {
            return Ok(());
        }
        self.pretty.end_array_value(writer)
    }

    fn begin_object<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.depth += 1;
        if self.in_row > 0 {
            self.in_row += 1;
            return writer.write_all(b"{");
        }
        self.pretty.begin_object(writer)
    }

    fn end_object<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.depth -= 1;
        if self.in_row > 0 {
            self.in_row -= 1;
            return writer.write_all(b"}");
        }
        self.pretty.end_object(writer)
    }

    fn begin_object_key<W>(&mut self, writer: &mut W, first: bool) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.in_row > 0 {
            return writer.write_all(if first { b"" } else { b", " });
        }
        if self.depth == 1 {
            self.at_key = true;
            self.key_is_lines = true;
            self.key.clear();
        }
        self.pretty.begin_object_key(writer, first)
    }

    fn end_object_key<W>(&mut self, _writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.at_key {
            self.at_key = false;
            self.key_is_lines = self.key_is_lines && self.key == KEY;
        }
        Ok(())
    }

    fn begin_object_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        self.item_of_list = false;
        if self.depth == 1 && self.in_row == 0 {
            self.in_lines = self.key_is_lines;
        }
        if self.in_row > 0 {
            return writer.write_all(b": ");
        }
        self.pretty.begin_object_value(writer)
    }

    fn end_object_value<W>(&mut self, writer: &mut W) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.in_row > 0 {
            return Ok(());
        }
        if self.depth == 1 {
            self.in_lines = false;
        }
        self.pretty.end_object_value(writer)
    }

    fn write_string_fragment<W>(&mut self, writer: &mut W, fragment: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.at_key && self.key.len() <= KEY.len() {
            self.key.extend_from_slice(fragment.as_bytes());
        }
        writer.write_all(fragment.as_bytes())
    }

    fn write_char_escape<W>(&mut self, writer: &mut W, escape: CharEscape) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        if self.at_key {
            // A key with an escape in it is not spelled `lines`.
            self.key_is_lines = false;
        }
        self.pretty.write_char_escape(writer, escape)
    }
}

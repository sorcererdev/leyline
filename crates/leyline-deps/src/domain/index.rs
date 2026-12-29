//! An index as the engine reads it: for each document, each occurrence's line, columns,
//! symbol and whether it is a definition. Read from SCIP's binary form.

use std::ops::Range;

use protobuf::Message;
use scip::types::occurrence::Typed_range;

/// What an indexer said about a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    /// The indexer's name and version, as the index gives them.
    pub tool: String,
    pub tool_version: String,
    pub documents: Vec<Document>,
    /// Each relation the index marks as an implementation, in the order the index
    /// gives them.
    pub relations: Vec<Relation>,
    /// How many occurrences spanned lines and were dropped.
    pub multi_line: u32,
}

/// `symbol` implements `of`: a method the method it overrides, a class its base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub symbol: String,
    pub of: String,
}

/// One file of the tree, by its path from the tree's root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub path: String,
    pub occurrences: Vec<Occurrence>,
}

/// A symbol at columns `start..end` of a line, both 0-based, in the unit the indexer
/// counts columns in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    pub line: u32,
    pub start: u32,
    pub end: u32,
    pub symbol: String,
    /// The occurrence defines the symbol.
    pub definition: bool,
}

/// What an indexer counts a column in. The index does not say: it is known per indexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Columns {
    Utf8,
    Utf16,
    Utf32,
}

#[derive(thiserror::Error, Debug)]
pub enum IndexError {
    #[error("the index cannot be read: {0}")]
    Unreadable(String),
}

/// The symbol role bit of a definition.
const DEFINITION: i32 = 1;

/// Reads an index in SCIP's binary form.
/// An occurrence that spans lines is dropped and counted in `multi_line`. Of the
/// relations of the symbols the index describes, in its documents and outside them, only
/// those marked as implementations are kept.
pub fn read_scip(bytes: &[u8]) -> Result<Index, IndexError> {
    let scip = scip::types::Index::parse_from_bytes(bytes)
        .map_err(|e| IndexError::Unreadable(e.to_string()))?;
    let mut multi_line = 0u32;
    let mut documents = Vec::with_capacity(scip.documents.len());
    for document in &scip.documents {
        let mut occurrences = Vec::with_capacity(document.occurrences.len());
        for o in &document.occurrences {
            let Some((line, start, end)) = one_line(o, &document.relative_path)? else {
                multi_line += 1;
                continue;
            };
            occurrences.push(Occurrence {
                line,
                start,
                end,
                symbol: o.symbol.clone(),
                definition: o.symbol_roles & DEFINITION != 0,
            });
        }
        documents.push(Document {
            path: document.relative_path.clone(),
            occurrences,
        });
    }
    let relations = scip
        .documents
        .iter()
        .flat_map(|d| &d.symbols)
        .chain(&scip.external_symbols)
        .flat_map(|info| {
            info.relationships
                .iter()
                .filter(|r| r.is_implementation)
                .map(|r| Relation {
                    symbol: info.symbol.clone(),
                    of: r.symbol.clone(),
                })
        })
        .collect();
    let tool = &scip.metadata.tool_info;
    Ok(Index {
        tool: tool.name.clone(),
        tool_version: tool.version.clone(),
        documents,
        relations,
        multi_line,
    })
}

/// The line and columns of an occurrence; `None` when it spans lines. A range is
/// `[line, start, end]` or `[start line, start, end line, end]`, or the same as a
/// typed range.
fn one_line(
    o: &scip::types::Occurrence,
    path: &str,
) -> Result<Option<(u32, u32, u32)>, IndexError> {
    let range: Vec<i32> = match (&o.range[..], &o.typed_range) {
        ([], Some(Typed_range::SingleLineRange(r))) => {
            vec![r.line, r.start_character, r.end_character]
        }
        ([], Some(Typed_range::MultiLineRange(r))) => {
            vec![r.start_line, r.start_character, r.end_line, r.end_character]
        }
        (range, _) => range.to_vec(),
    };
    let unreadable = || {
        IndexError::Unreadable(format!(
            "an occurrence of {} in {path} has the range {range:?}",
            o.symbol
        ))
    };
    let numbers: Vec<u32> = range
        .iter()
        .map(|&n| u32::try_from(n))
        .collect::<Result<_, _>>()
        .map_err(|_| unreadable())?;
    match numbers[..] {
        [line, start, end] => Ok(Some((line, start, end))),
        [line, start, end_line, end] if end_line == line => Ok(Some((line, start, end))),
        [_, _, _, _] => Ok(None),
        _ => Err(unreadable()),
    }
}

/// The byte range in `source` of columns `start..end` on `line`; None when the line or a
/// column is not there.
///
/// Lines end at `\n`. A column is there when it falls between two characters of the
/// line or at its end. Invalid UTF-8 counts one unit for each byte of it. For many
/// occurrences of one file, [`Lines`] finds the line once instead of each time.
pub fn byte_range(
    source: &[u8],
    line: u32,
    start: u32,
    end: u32,
    unit: Columns,
) -> Option<Range<usize>> {
    Lines::of(source).byte_range(line, start, end, unit)
}

/// The start of each line of a source, found once, so that [`Lines::byte_range`] costs
/// the length of its own line and not that of the lines before it.
pub(crate) struct Lines<'s> {
    source: &'s [u8],
    /// The byte where each line starts: 0, and one past each `\n`.
    starts: Vec<usize>,
}

impl<'s> Lines<'s> {
    pub(crate) fn of(source: &'s [u8]) -> Lines<'s> {
        let mut starts = vec![0];
        starts.extend(
            source
                .iter()
                .enumerate()
                .filter(|&(_, &b)| b == b'\n')
                .map(|(i, _)| i + 1),
        );
        Lines { source, starts }
    }

    /// As [`byte_range`].
    pub(crate) fn byte_range(
        &self,
        line: u32,
        start: u32,
        end: u32,
        unit: Columns,
    ) -> Option<Range<usize>> {
        if start > end {
            return None;
        }
        let line = usize::try_from(line).ok()?;
        let offset = *self.starts.get(line)?;
        let stop = self
            .starts
            .get(line + 1)
            .map_or(self.source.len(), |next| next - 1);
        let text = &self.source[offset..stop];
        let start = offset + byte_of(text, start, unit)?;
        let end = offset + byte_of(text, end, unit)?;
        Some(start..end)
    }
}

/// The byte offset in `line` of column `column`, if it falls between characters.
fn byte_of(line: &[u8], column: u32, unit: Columns) -> Option<usize> {
    let column = column as usize;
    if unit == Columns::Utf8 {
        return (column == line.len() || column < line.len() && !is_continuation(line[column]))
            .then_some(column);
    }
    let mut units = 0usize;
    let mut bytes = 0usize;
    for chunk in line.utf8_chunks() {
        for c in chunk.valid().chars() {
            if units == column {
                return Some(bytes);
            }
            units += match unit {
                Columns::Utf16 => c.len_utf16(),
                _ => 1,
            };
            bytes += c.len_utf8();
        }
        for _ in chunk.invalid() {
            if units == column {
                return Some(bytes);
            }
            units += 1;
            bytes += 1;
        }
    }
    (units == column).then_some(bytes)
}

fn is_continuation(byte: u8) -> bool {
    byte & 0b1100_0000 == 0b1000_0000
}

#[cfg(test)]
mod tests {
    use super::*;

    fn related(symbol: &str, of: &str, implementation: bool) -> scip::types::SymbolInformation {
        let mut info = scip::types::SymbolInformation::new();
        info.symbol = symbol.to_string();
        let mut relationship = scip::types::Relationship::new();
        relationship.symbol = of.to_string();
        relationship.is_implementation = implementation;
        info.relationships.push(relationship);
        info
    }

    #[test]
    fn read_scip_reads_implementations() {
        let mut scip = scip::types::Index::new();
        let mut document = scip::types::Document::new();
        document.relative_path = "a.py".to_string();
        document
            .symbols
            .push(related("s m p 1 C#run().", "s m p 1 B#run().", true));
        document
            .symbols
            .push(related("s m p 1 C#go().", "s m p 1 B#go().", false));
        scip.documents.push(document);
        scip.external_symbols
            .push(related("s m p 1 C#", "s m q 1 Base#", true));
        let index = read_scip(&scip.write_to_bytes().unwrap()).unwrap();
        assert_eq!(
            index.relations,
            vec![
                Relation {
                    symbol: "s m p 1 C#run().".to_string(),
                    of: "s m p 1 B#run().".to_string(),
                },
                Relation {
                    symbol: "s m p 1 C#".to_string(),
                    of: "s m q 1 Base#".to_string(),
                },
            ]
        );
    }

    /// The byte range as it was found before [`Lines`]: by walking the lines before it.
    fn by_walking(
        source: &[u8],
        line: u32,
        start: u32,
        end: u32,
        unit: Columns,
    ) -> Option<Range<usize>> {
        if start > end {
            return None;
        }
        let mut lines = source.split(|&b| b == b'\n');
        let mut offset = 0usize;
        for _ in 0..line {
            offset += lines.next()?.len() + 1;
        }
        let text = lines.next()?;
        let start = offset + byte_of(text, start, unit)?;
        let end = offset + byte_of(text, end, unit)?;
        Some(start..end)
    }

    #[test]
    fn the_table_gives_what_walking_gives() {
        // Mixed line endings, non-ASCII text, invalid UTF-8, an empty line and no final
        // line ending.
        let source = "a = 1\r\né = f(\"😀\"); g\n\n\rx\ry\r\n\u{1F600}z = \"ü\"\nend"
            .as_bytes()
            .iter()
            .copied()
            .chain([b'\n', b'q', 0xff, b'w'])
            .collect::<Vec<u8>>();
        let lines = Lines::of(&source);
        let mut compared = 0;
        for unit in [Columns::Utf8, Columns::Utf16, Columns::Utf32] {
            for line in 0..10 {
                for start in 0..20 {
                    for end in 0..20 {
                        let walked = by_walking(&source, line, start, end, unit);
                        assert_eq!(
                            lines.byte_range(line, start, end, unit),
                            walked,
                            "{unit:?} line {line} {start}..{end}"
                        );
                        assert_eq!(byte_range(&source, line, start, end, unit), walked);
                        compared += usize::from(walked.is_some());
                    }
                }
            }
        }
        assert!(compared > 100, "only {compared} ranges were there");
    }
}

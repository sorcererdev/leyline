# JSON output

Every command takes `--json`. Output is one object, two-space indented, with a trailing
newline. Keys are written in the order shown here. Fields may be added in later versions;
none will be removed or reordered.

## `montjoie defs [PATH] --json`

`PATH`, when given, keeps the definitions in that file or under that directory. It is
read like a path given to git: relative to the directory the command runs from (the
current directory, or `-C DIR`) when that directory is inside the repository's working
tree, and relative to the root in a bare repository. A leading `./` and a trailing `/` are
ignored, `.` is that directory and `..` its parent; an absolute path must be inside the
working tree. A `PATH` that resolves outside the repository is an error (exit code 1,
`montjoie: path is outside the repository: PATH`). A `PATH` that matches no indexed file
exits 0 and writes one line to stderr, `montjoie: no indexed file matches PATH`; with
`--json` stdout is still the usual object, with `"definitions": []` and the `skipped`
counts, so a successful run always gives a JSON consumer a document; without `--json`
nothing is written to stdout.

```json
{
  "commit": "<full commit id>",
  "definitions": [
    {
      "address": "src/shop.py:Shop.open",
      "path": "src/shop.py",
      "name": "Shop.open",
      "kind": "function",
      "language": "python",
      "start_line": 13,
      "end_line": 15,
      "start_byte": 141,
      "end_byte": 196,
      "shape": "<64 hex>",
      "skeleton": "<64 hex>",
      "partial": false,
      "tree": "<64 hex>",
      "size": 42
    }
  ],
  "skipped": {
    "large": 0,
    "non_utf8_paths": 0,
    "symlinks": 0,
    "submodules": 0,
    "ignored": 0
  }
}
```

- `commit`: the full id of the commit read (`--at`, default `HEAD`).
- `definitions`: sorted by `path`, then by position in the file.
  - `address`: `path:Qualified.name`; the module itself is `path` alone. Repeated names in
    one file get `#2`, `#3`.
  - `path`: the file's path as git stores it, `/`-separated.
  - `name`: the qualified name within the file; empty for the module.
  - `kind`: `module`, or the language's own kind (`function`, `class`, `constant`, ...).
  - `language`: the language's registered name.
  - `start_line`, `end_line`: 1-based, inclusive. A decorated definition starts at its decorator.
  - `start_byte`, `end_byte`: byte offsets into the file; the end is exclusive.
  - `shape`: BLAKE3-256 hex (64 lowercase characters) of the definition's normalised
    text with identifiers kept; see [Hash input](#hash-input).
  - `skeleton`: the same with identifiers renamed `$1`, `$2`, ... by first occurrence.
  - `partial`: some of the definition's source failed to parse.
  - `tree`: BLAKE3-256 hex over the definition and everything inside it: its `shape` and,
    in source order, the `tree` of each definition directly inside it; see
    [Hash input](#hash-input). Equal `tree` means equal code all the way down, where equal
    `shape` of a container covers only its own shell.
  - `size`: the number of items in the `shape` text: every anonymous token, every leaf
    and every placeholder (`$self`, `$hole`, `$missing`), and each piece of text between
    child nodes that the grammar hides. Nested definitions count as one `$hole`.
- `skipped.large`: language files over the size limit, not indexed.
- `skipped.non_utf8_paths`: files whose paths are not UTF-8, not indexed.
- `skipped.symlinks`: symbolic links in the commit's tree, whatever their names; never
  followed or read.
- `skipped.submodules`: submodule entries in the commit's tree; their contents belong to
  another repository and are not read.
- `skipped.ignored`: files in the commit's tree that the ignore file matches, whatever
  their names; not read. See [Options](#options).

The counts are the same whether or not `PATH` narrows the list. Every run also writes
them to stderr in one line:
`indexed N files (P parsed, C cached); skipped L large, U with non-UTF-8 paths, S symlinks, M submodules, I ignored`.

## `montjoie show TARGET --json`

One object: the fields of a `defs` entry in the same order (so `tree` and `size` come
before `normalized`), then:

- `normalized`: the definition's normalised text with identifiers kept: the text `shape`
  hashes, except that bytes of the source that are not valid UTF-8 are shown as U+FFFD
  while the hash is computed from the raw bytes (see [Hash input](#hash-input)).

`TARGET` is tried as an exact address, then as a name (the full name or its last
`.`-separated segment, each also without a `#2`-style ordinal, so `top` finds `top` and
`top#2` while `top#2` finds only `top#2`), then as a hex prefix of six or more characters of a `shape` or
`skeleton`; the first tier that matches anything decides. Matching nothing or several
definitions exits with code 2 and writes nothing to stdout.

## Hash input

`shape` and `skeleton` are each the BLAKE3 hash (256 bits) of these bytes, in order:

1. the ASCII bytes `montjoie`, then a `0x00` byte;
2. the language's registered name (`python`, `haskell`), then `0x00`;
3. the language's normalisation version (`normalization_version` in
   `languages/<name>/language.toml`) in decimal ASCII, then `0x00`;
4. `shape` or `skeleton`, then `0x00`;
5. the normalised text, as UTF-8.

`tree` is the BLAKE3 hash of the same header with `tree` as the flavour, then the 32 raw
bytes of the definition's `shape`, then the 32 raw bytes of the `tree` of each definition
directly inside it, in source order. A definition with nothing inside it still has a
`tree`, which is not its `shape`.

The normalised text is the `normalized` field of `show --json` (for `skeleton`, with identifiers written `$1`,
`$2`, ... in order of first occurrence instead of as their text). Source
text inside it (leaf text and the text between child nodes) is written as the inside of a
JSON string: `"`, `\`, newline, carriage return and tab are escaped as `\"`, `\\`, `\n`,
`\r`, `\t`, and other control characters and DEL as `\u00XX`. Source bytes that are not
valid UTF-8 are fed to the hash raw and unescaped; in `normalized` they are shown as
U+FFFD. The language's grammar, its `language.toml` and `tags.scm`, and the
engine decide the normalised text; any change to them that changes a hash comes with a new
`normalization_version`.

## Options

Every command takes these, before or after its name:

- `--ignore-file PATH`: leave out the files whose paths, from the root of the repository,
  match the patterns in `PATH`, in gitignore syntax (`!` negates, a leading `/` anchors
  to the root, a trailing `/` matches a directory and everything under it, `#` starts a
  comment). Without it, `.montjoie/ignore` at the root of the working tree is read when it
  exists; a bare repository has none. A file that cannot be read, or holds a pattern that
  is not a valid glob, is an error: `montjoie: cannot read the ignore file PATH: REASON`.
- `--file-budget SECONDS`: how long one file may take to analyse; default `10`, and `0`
  is no limit. A file that takes longer fails the command (exit code 1) with
  `montjoie: PATH took longer than SECONDS s to analyse; add it to .montjoie/ignore, or raise --file-budget`,
  naming the first such file in path order among those analysed together. No file is
  ever skipped or partly analysed for lack of time, so the output of a run that succeeds
  does not depend on the machine.

## Exit codes

- 0: success.
- 1: an error: one line on stderr, prefixed `montjoie: `.
- 2: `show` matched no definition or several, or the arguments could not be parsed. The
  messages `show` writes for exit code 2 are not prefixed and may be several lines (the
  candidates, one per line); argument errors are clap's usual usage text.

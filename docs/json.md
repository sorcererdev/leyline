# JSON output

Every command takes `--json`. Output is one object, two-space indented, with a trailing
newline. Keys are written in the order shown here. Fields may be added in later versions;
none will be removed or reordered.

## `montjoie defs --json`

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
      "partial": false
    }
  ],
  "skipped": { "large": 0, "non_utf8_paths": 0 }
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
  - `shape`: SHA-256 hex of the definition's normalised text with identifiers kept.
  - `skeleton`: the same with identifiers renamed by first occurrence.
  - `partial`: some of the definition's source failed to parse.
- `skipped.large`: language files over the size limit, not indexed.
- `skipped.non_utf8_paths`: files whose paths are not UTF-8, not indexed.

## `montjoie show TARGET --json`

One object: the fields of a `defs` entry in the same order, then:

- `normalized`: the definition's normalised text with identifiers kept (the text `shape`
  hashes).

`TARGET` is tried as an exact address, then as a name (the full name or its last
`.`-separated segment), then as a hex prefix of six or more characters of a `shape` or
`skeleton`; the first tier that matches anything decides. Matching nothing or several
definitions exits with code 2 and writes nothing to stdout.

## Exit codes

0 success; 1 an error (one line on stderr, prefixed `montjoie: `); 2 `show` matched
nothing or several definitions.

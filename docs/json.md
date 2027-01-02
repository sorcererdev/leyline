# JSON output

Every command but `setup` takes `--json`. Output is one object, two-space indented, with
a trailing newline (one exception: the rows of `city`'s `lines` are each on one line; see
"Lines" under `city`). Keys are written in the order shown here. Fields may be added in
later versions; none will be removed or reordered.

## `leyline defs [PATH] [--at REV|WORKTREE] --json`

`PATH`, when given, keeps the definitions in that file or under that directory. It is
read like a path given to git: relative to the directory the command runs from (the
current directory, or `-C DIR`) when that directory is inside the repository's working
tree, and relative to the root in a bare repository. A leading `./` and a trailing `/` are
ignored, `.` is that directory and `..` its parent; an absolute path must be inside the
working tree. A `PATH` that resolves outside the repository is an error (exit code 1,
`leyline: path is outside the repository: PATH`). A `PATH` that matches no indexed file
exits 0 and writes one line to stderr, `leyline: no indexed file matches PATH`; with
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
    one file get `#2`, `#3`, in source order, also when written in different branches of
    an `if` or `try`. A definition may sit inside an `if`, `try` or `with` statement at
    module level or in a class body, and so may a module-level constant; a function inside a
    function is still no definition, and an assignment in a class body is never a constant.
  - `path`: the file's path as git stores it, `/`-separated.
  - `name`: the qualified name within the file; empty for the module. A name can hold
    spaces, `::`, `<`, `>`, `'` and `"`: a Rust `impl` block's name is its header
    (`impl fmt::Display for Foo`), and its methods' names begin with it.
  - `kind`: `module`, or the language's own kind (`function`, `class`, `constant`, ...).
  - `language`: the language's registered name.
  - `start_line`, `end_line`: 1-based, inclusive. A decorated definition starts at its
    decorator, and a definition with attributes (Rust) at its first attribute.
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

## `leyline show TARGET [--at REV|WORKTREE] [--deps] [--indexer-budget SECONDS] --json`

One object: the fields of a `defs` entry in the same order (so `tree` and `size` come
before `normalized`), then:

- `normalized`: the definition's normalised text with identifiers kept: the text `shape`
  hashes, except that bytes of the source that are not valid UTF-8 are shown as U+FFFD
  while the hash is computed from the raw bytes (see [Hash input](#hash-input)).
- `lineage`: the definition's lineage id, 32 hex digits, or `null` when the history
  reachable from the revision has not been indexed (`leyline index`, or `leyline
  lineage`). `show` does not index history itself.

Then what the dependency half of the definition's language at the revision says of it
(see `diff` below), each `null` when the half is not there:

- `covered`: present only when the half is there: `false` when the definition's file is
  one the indexer was not shown (see `files_not_covered` under `diff` below), and then
  `uses` and `used_by` are what was found and may be missing some; else `true`.
- `meaning`: its `meaning` hash, 64 hex digits.
- `uses`: the addresses of the definitions it refers to (a class is followed by its
  `__init__` and `__new__` when it has them), in byte order.
- `uses_outside`: the symbols outside the repository it refers to, as the indexer names
  them (package and descriptors), in byte order.
- `used_by`: the addresses of the definitions that refer to it, in byte order.
- `names`, `unresolved`: how many identifiers in it are not its own name and are
  outside its import statements, and how many of those the index says nothing about or
  points at definitions of another name only.
- `distrusted`: of `unresolved`, how many the index pointed at definitions of another
  name only (a reference by another name is not trusted, unless the two names are the
  two sides of one import alias of the same file (`from a import f as g`)).
- `recovered`: of `names`, how many the engine resolved itself where the index was
  wrong (see `recovered` under `diff` below). Such a name is in neither `unresolved` nor
  `distrusted`.
- `dependency_half`: always present: the language's entry, as an entry of `diff`'s
  `dependency_half.languages`, its `names`, `unresolved`, `distrusted` and `recovered`
  over every definition of the revision. Without `--deps` the indexer is not run, and a
  revision whose half is not stored is `unavailable` with the reason
  `not stored for this commit`, or with any other reason of `diff`'s list (the indexer
  not found, the dependency file unusable): without `--deps` the half is not needed, and
  the command succeeds. With `--deps` the half is needed: when it cannot be had, the
  command fails as `diff` does (below), with no JSON, its advice ending `leave out
  --deps`; when it is had and does not hold the definition, the entry is `unavailable`
  with the reason `the definition is not in the dependency half of its commit`, and the
  command succeeds.

```json
{
  "...": "the fields above",
  "lineage": null,
  "covered": true,
  "meaning": "<64 hex>",
  "uses": ["src/a.py:Box", "src/a.py:Box.__init__"],
  "uses_outside": ["python-stdlib builtins/print()."],
  "used_by": ["src/b.py:main"],
  "names": 5,
  "unresolved": 1,
  "distrusted": 0,
  "recovered": 0,
  "dependency_half": {
    "language": "python",
    "status": "ok",
    "reason": null,
    "indexer": "scip-python",
    "version": "0.6.8",
    "mode": "isolated",
    "names": 13,
    "unresolved": 6,
    "distrusted": 0,
    "recovered": 0,
    "files_not_covered": []
  }
}
```

The human output gives them after `flags`: `meaning`, then `uses` (definitions, then
outside symbols) and `used by`, one per line under the label, `-` when none, then
`names     5, 1 not resolved`, or `names     5, 2 not resolved (1 by another name)` when
`distrusted` is not 0; when `recovered` is not 0, `, 1 resolved by the engine` follows
(`names     5, 1 not resolved, 1 resolved by the engine`, or `names     5, 2 not
resolved (1 by another name), 1 resolved by the engine`), outside the brackets, which
qualify the unresolved count. For a definition in a file the indexer was not shown,
`uses` and `used by` each begin `incomplete: the file is not covered by the dependency
half` beside the label, with what was found, if anything, under it, and no `-`. When
the half is not there, one line instead:
`dependencies: not stored for this commit; run leyline show --deps, or leyline index
--deps REV`, or `dependencies: <reason>` for any other reason. The last line, after the
normalised text, is the language's `Dependencies:` line as `diff` writes it, whether the
half is there or not. When the half shown has files not covered, the first line,
before `address`, is
`Not covered by the dependency half at <revision as written>: <paths>. What their
definitions use is not known, and uses of them may be missing.`, the paths separated by
`, ` (text only; the JSON has `files_not_covered`). A definition the half of its commit does not have is
`unavailable` with the reason `the definition is not in the dependency half of its
commit`, its fields from `meaning` to `recovered` `null`; the command still succeeds.
`--indexer-budget SECONDS` is as for `diff`.

`TARGET` is tried as an exact address, then as a name (the full name or its last
`.`-separated segment, each also without a `#2`-style ordinal, so `top` finds `top` and
`top#2` while `top#2` finds only `top#2`), then as a hex prefix of six or more characters of a `shape` or
`skeleton`; the first tier that matches anything decides. Matching nothing or several
definitions exits with code 2 and writes nothing to stdout.

## `leyline index [REV...] [--deps [--retry]] [--indexer-budget SECONDS] --json`

Indexes the history reachable from the revisions (`HEAD` when none is given) and writes
one object; the same counts go to stderr as `indexed history: N commits (P processed, D
already done), E events`, followed by `; the history is shallow` when it is. Without
`--json` and without `--deps` stdout is empty.

```json
{
  "commits": 4,
  "processed": 4,
  "already_done": 0,
  "events": 11,
  "shallow": false
}
```

- `commits`: the commits reachable from the revisions.
- `processed`: of those, the commits this run wrote; `already_done`: those the store
  already had.
- `events`: the events written by this run, so `0` on a second run.
- `shallow`: some commit has a parent that is not in the repository (a shallow clone); the
  oldest commits then count as creating what they hold. Once the clone is deepened, the
  next run that indexes history clears what the store held and computes it again, and
  says so in one more line on stderr ([`store.md`](store.md)); `processed` then counts
  every commit.

With `--deps`, the dependency half (see `diff` below) is then asked of each revision
named, the revision itself and not its history, in the order given, a commit named twice
once; the indexer runs where nothing is stored. The half is needed: at the first
revision and language whose half cannot be had, the command fails as `diff` does, with
no JSON, its advice ending `leave out --deps`; the history it indexed stays. The object then has one more key, absent
without `--deps`:

```json
  "dependency_half": [
    {
      "commit": "<full commit id>",
      "languages": [
        {
          "language": "python",
          "status": "ok",
          "reason": null,
          "indexer": "scip-python",
          "version": "0.6.8",
          "mode": "isolated",
          "names": 14870,
          "unresolved": 1204,
          "distrusted": 31,
          "recovered": 0,
          "files_not_covered": [
            { "path": "tests/model_enums/tests.py", "why": "Error: Debug Failure. False expression." }
          ]
        }
      ]
    }
  ]
```

`languages` has one entry per language with a file at the commit, in name order, as in
`diff`, `names`, `unresolved`, `distrusted` and `recovered` over the definitions of that
commit. Without `--json`, stdout then has one line per revision and language, the
revision as given first:
`HEAD: Dependencies: python by scip-python 0.6.8, isolated; 1,204 of 14,870 names not
resolved, 31 of them because the index pointed at a definition of another name; 1 file
not covered.` (the end from `, 31 of them` only when `distrusted` is not 0; when
`recovered` is not 0, `; 712 resolved by the engine where the index was wrong`; then,
when there are files not covered, `; 1 file not covered` or `; 3 files not covered`,
before the full stop). A revision whose halves have files not covered has its lines
preceded by one line per language, `Not covered by the dependency half at HEAD:
tests/model_enums/tests.py. What their definitions use is not known, and uses of them
may be missing.` (text only). After a run of the indexer that failed or left a file out,
stderr says where its error output is kept: `The indexer's error output is in
errors-<tree id>.txt beside the dependency file.`

`--retry`, which needs `--deps` (exit code 2 without it), first forgets the failures
remembered for the tree of each revision named (see `diff` below), in each language
with an indexer, whatever was left out, so that the indexer runs again.

## `leyline lineage TARGET [--at REV|WORKTREE] [--all] --json`

`TARGET` is resolved among the definitions at `REV` (default `HEAD`) as for `show`
(exit code 2 for none or several), after indexing the history reachable from `REV`. The
events are those of the definition's lineage at `REV` and its ancestors, in the order
the history is walked: every commit after its parents, so oldest first along any one
line of history; commits on two branches are not ordered by their dates. An edit on a
branch not merged into `REV` is not among them. `--all` has no effect on
JSON, which always carries every event.

```json
{
  "lineage": "<32 hex>",
  "address": "src/billing/commands.py:cancel_invoice",
  "commit": "<full id of REV>",
  "events": [
    {
      "commit": "<full id>",
      "time": "2026-03-02T09:14:00Z",
      "kind": "created",
      "address": "src/invoices/service.py:void_invoice",
      "from": null,
      "renaming": [],
      "copied_from": null,
      "guess": null
    }
  ]
}
```

- `lineage`: the lineage id; `address`: where the definition is at `REV`.
- `events[].commit`: the commit that caused the event; `time`: its author time in UTC,
  `YYYY-MM-DDTHH:MM:SSZ`.
- `kind`: one of `created`, `body_changed`, `identifiers_changed`, `references_updated`,
  `members_changed`, `renamed`, `moved`, `moved_with_parent`, `reordered`, `deleted`.
  `members_changed`: a definition with members (a class, a module) whose two versions
  are equal once the members that were added or removed are left out, along with any
  statement that held nothing but such a member (a module constant's assignment). A
  member that moved to another container is removed from this one. Anything else that
  changed, a statement moved across a member for instance, is `body_changed`.
  `references_updated`: the text differs only by names renamed in the
  same commit; a rename the engine only guessed explains nothing.
- `address`: the definition's address after the event (before it, for `deleted`).
- `from`: its address before the event, for `renamed`, `moved` and `moved_with_parent`;
  otherwise `null`.
- `renaming`: `[old, new]` pairs of identifiers, for `identifiers_changed`; otherwise `[]`.
- `copied_from`: for `created`, the 32-hex lineage id of the definition it was copied
  from, or `null`.
- `guess`: the score (above 0, at most 1) when a guess linked the definition to its earlier self,
  else `null`.

A guess can rest on a low score, well under the 0.55 at which the matcher links by
likeness alone, when the definitions that used the old name use the new one: the
matcher's last pass links a definition renamed and rewritten in one commit on that
evidence, at a score of at least 0.25. A guess may also come from the name: a definition
deleted and one created in the same commit under the same name (a prefix the language
ignores aside, such as a leading underscore in Python), each the only one of that name
left unlinked on its side, of the same kind, neither a class nor any other container,
alike by at least a quarter, are linked with the score as the guess. When each of the two
is directly inside a container (a method of a class, say) and neither container was linked, the
containers must also have the same name, read the same way. A definition too small to score is
never linked either way: its rename shows as a deletion and a creation.

A `deleted` event in the list of a definition that exists at `REV` was made on a branch
whose deletion a later merge did not keep; the human output says so (`deleted on a
branch; a merge kept it`). A definition deleted on one branch, kept by a merge and
deleted again later has two `deleted` events.

A merge records only what no parent already says. One that takes one side's version of
a definition records nothing for it, so the last `moved` or `renamed` event before the
merge can name an address the definition has since left (the other side's): the
`address` at the top is where it is at `REV`.

A function that calls itself and is renamed has `renamed` and no content event of its
own: its text differs only by its own new name. (`diff` lists it under `moved` with
`references_updated: true`.)

Events of one commit come in the order they were recorded. The human output shows the
same events, leaving out `references_updated`, `members_changed` and `moved_with_parent`
unless `--all`; one of those that carries a `guess` is always shown.

## `leyline diff A [B|WORKTREE] [--all] [--no-deps] [--indexer-budget SECONDS] --json`

Compares revision `A` with revision `B` (default `HEAD`) after indexing the history
reachable from both. A revision that does not exist, or that names something other than
a commit, exits with code 1 (`leyline: unknown revision: REV`). `--all` has no effect on
JSON, which always lists every definition. Unless `--no-deps` is given, it then asks for
the dependency half of both ends (below); `--indexer-budget` is how long one run of an
indexer may take, a whole number of seconds of 1 or more (default 600; anything else
exits with code 2).

Between two commits, the half is needed, unless `--no-deps` is given, for every language
that has an indexer and a file at either end (to the working folder, see "From HEAD to
the working folder" below). When the half of an end cannot be had, for any reason of the
list under `reason` below but `no indexer for this language` and `--no-deps was given`,
the command fails at the first end that cannot, languages in name order and `A` before
`B`: it writes nothing on stdout, JSON or text, exits with code 1, and writes on stderr,
after the lines that say what was done:

```
leyline: the dependency half cannot be had for <language> at <revision as written>: <reason>.
<advice>
```

`<advice>` is one line: what would supply the half, then the way to go without it
(`pass --no-deps to compare without it`; `leave out --deps` for `show` and `index`):
``Run `leyline setup`, or …`` when the indexer is not installed; `Correct or unset
<PROGRAM_ENV>, or …` when its variable names something that cannot be run; `Install
<program> or set <PROGRAM_ENV>, or …` when a helper (or an indexer with no setup recipe)
is not found; `Raise --indexer-budget, or …` when the indexer ran past its budget, now
or when it last ran on the tree; `Add them to .leyline/ignore, or …` (`Add it to` for
one file) when the indexer could not analyse files that could not be left out, now or
when it last ran on the tree; ``Run `leyline index --deps --retry <revision as
written>` to run it again, or …`` when it failed otherwise when it last ran on the tree;
for any other reason, only the way to go
without, capitalised (`Pass --no-deps to compare without it.`). What was done before stays: the indexed history, and the half of an end
already kept. With `--no-deps` the JSON is as below with `skipped`; the text begins with
the line `Without the dependency half (--no-deps): changes through a dependency are not
looked for.`

```json
{
  "from": "<full id of A>",
  "to": "<full id of B>",
  "added": [
    "src/billing/refunds.py:refund_total"
  ],
  "removed": [
    "src/billing/legacy.py:old_total"
  ],
  "changed": [
    {
      "address": "src/billing/totals.py:net_total",
      "from": "src/invoices/totals.py:total",
      "kind": "body_changed",
      "renaming": [],
      "guess": 0.875
    }
  ],
  "reordered": [
    {
      "address": "src/billing/commands.py",
      "from": null,
      "guess": null
    }
  ],
  "moved": [
    {
      "from": "src/billing/util.py:fmt",
      "to": "src/billing/util.py:format_amount",
      "references_updated": false,
      "guess": null
    }
  ],
  "references_updated": [
    {
      "address": "src/billing/util.py:describe",
      "guess": null
    }
  ],
  "formatting_only_files": 1,
  "dependency_half": {
    "languages": [
      {
        "language": "haskell",
        "status": "none",
        "reason": "no indexer for this language",
        "indexer": null,
        "version": null,
        "mode": null,
        "names": null,
        "unresolved": null,
        "distrusted": null,
        "recovered": null
      },
      {
        "language": "python",
        "status": "ok",
        "reason": null,
        "indexer": "scip-python",
        "version": "0.6.8",
        "mode": "isolated",
        "names": 14870,
        "unresolved": 1204,
        "distrusted": 31,
        "recovered": 0,
        "files_not_covered": [],
        "files_not_covered_from": []
      }
    ]
  },
  "through_dependency": {
    "total": 3,
    "causes": [
      {
        "cause": "src/billing/totals.py:net_total",
        "affected": 2,
        "direct": 1,
        "definitions": [
          {
            "address": "src/billing/commands.py:cancel_invoice",
            "from": null,
            "direct": true,
            "guess": null
          },
          {
            "address": "src/billing/voids.py:void_invoice",
            "from": "src/invoices/service.py:void_invoice",
            "direct": false,
            "guess": null
          }
        ]
      }
    ],
    "unattributed": [
      {
        "address": "src/billing/util.py:describe",
        "from": null,
        "direct": false,
        "guess": null,
        "resolves_differently": true
      }
    ]
  }
}
```

Only the language files that differ between `A` and `B` take part. Definitions at `A`
and `B` that share a lineage are paired; the definitions left over are matched between
the two trees as one commit is matched against its parent. Each definition of either
end is in at most one list, chosen by the first rule that applies (so a container whose
content changed and whose members were reordered is listed once, under `changed`):

- `added`: addresses at `B` of the definitions nothing at `A` continues; `removed`:
  addresses at `A` of the definitions nothing at `B` continues.
- `changed`: definitions whose content changed. `address` is at `B`; `from` is the
  address at `A` when it differs, else `null`; `kind` is `body_changed`, or
  `identifiers_changed` when only identifiers differ, with `renaming` the `[old, new]`
  pairs that no rename explains (otherwise `[]`).
- `reordered`: containers whose continuing members are in a different order.
  `address` is at `B`; `from` is the address at `A` when it differs, else `null`.
- `moved`: definitions whose address changed by more than their container's (they moved,
  or their own name changed), and whose content is identical or differs only by names
  renamed between the two commits; `from` at `A`, `to` at `B`. `references_updated` is
  `true` when the text differs only by renamed names, the definition's own rename
  included (a recursive call that follows it): renames are matched by name, so whether a
  renamed name still means the same thing is not something the syntax shows. It is
  `false` when the two `shape` hashes are equal, and for a container that only gained or
  lost members.
- `references_updated`: definitions whose address is the same, or that went with their
  container under their own name, and that differ only by names renamed between the two
  commits. `address` is at `B`.

A definition that went with its container (a class or a module that moved or was
renamed) and kept its own name is not in `moved`, the container is; it is in `changed`
or `reordered` (with `from`) or `references_updated` when those apply, and in no list
otherwise. One whose own name changed as well (a method renamed in a file that moved, or
a second `f`, `f#2`, that is now the only `f`) is in `moved` itself, or in `changed` or
`reordered` with `from`. A container (a class,
a module) whose two versions are equal once the members that were added or removed are
left out (`members_changed` in its lineage) has no change of content: it is in no list,
or in `moved` when its address changed; the members are listed themselves. One whose
other text changed too, a statement moved across a member for instance, is in `changed`
with `body_changed`.

A rename explains a change only when the engine is sure of it: a pair of definitions
whose lineage was carried across by a guess supplies no rename, so a caller that follows
a guessed rename is in `changed` with `identifiers_changed`.

`guess`, in `changed`, `reordered`, `moved` and `references_updated`: when some link
between the two versions is a guess, the lowest score among those guesses (above 0, at most 1);
otherwise `null`. The links are those the history recorded between the two commits (in
the history of one and not the other) and, for definitions matched between the two
trees, that match. The human output lists the definitions under `references_updated`
only with `--all`, except those with a `guess`, which it always lists, with the score.

`formatting_only_files` counts the language files that differ between `A` and `B` and in
which no definition is in any list.

`dependency_half` says, for each language with a file at `A` or at `B` (in name order),
whether what each name refers to is known at both ends: what an indexer said about the
tree, run on an exported copy of its source files and kept beside the store (design
8.2, 8.6). Every key but `files_not_covered` and `files_not_covered_from` is always
present, `null` where it does not apply:

- `status`: `ok` when both ends have the dependency half; otherwise the status of the end
  that has not, `A` first: `none` (the language has no indexer) or `skipped`
  (`--no-deps`). A half that is needed and cannot be had fails the command (above), so
  `diff` between two commits never writes `unavailable`; `show` does (see `show`). An
  end with no file of the language is not asked: its half is empty, so a language added
  or removed by the diff is `ok` when the other end is, and the indexer runs on that end
  alone. From HEAD to the working folder a language is never `ok`: it is `head` when
  HEAD's half was had and the uses of HEAD were followed, and otherwise `none`,
  `unavailable` or `skipped` (see "From HEAD to the working folder" below).
- `reason`: `null` when `ok`; otherwise one line (the working folder adds three, given
  under "From HEAD to the working folder" below and in "The working folder": `the
  working folder is not indexed: the uses of HEAD are followed` for `head`, `no file of
  the language at HEAD`, and `looked for in the working folder only from HEAD`):
  `no indexer for this language`;
  `--no-deps was given`; `<PROGRAM_ENV> names a file that cannot be run` (the variable of
  the indexer or of a helper is set and names no program); `<program> is not installed`
  (the indexer, which `leyline setup` installs, is not found); `<program> was not
  found` (a helper, or an indexer with no setup recipe);
  `<indexer> failed: <the last line of its error output that holds a letter or a digit>`,
  passing over the lines the `skip` expression of the `[failure]` table of the
  language's `deps.toml` matches (for Python, the frames of a stack trace), each path in
  it that starts at the root given by its last part, cut to 200 characters;
  `<indexer> took longer than <n> s (--indexer-budget)`; `<indexer> could not analyse
  more than 5 files (<the six files>)`; `<indexer> could not analyse <what it named>,
  which is not a file of the export`; `<indexer> failed when it last ran on this tree:
  <the reason it gave>` or `<indexer> took longer than <n> s when it last ran on this
  tree (--indexer-budget)` (a failure is remembered, and the indexer is not run again on
  that tree until `index --deps --retry`, or, for one over its budget, a larger budget,
  or until its key changes: a new version of the indexer, another `deps.toml`, other
  files left out by request); when a file took longer than
  `--file-budget` to analyse, `<path> took longer than <n> s to analyse; add it to
  .leyline/ignore, or raise --file-budget`, or, when the file is not known, `the
  definitions took longer than <n> s to analyse; raise --file-budget`; `not stored for
  this commit` (`show` without `--deps` only); `the tree could not be exported: <why>`,
  among them `it holds more than 500,000 files` and `it holds more than 2 GiB`; `the
  dependency directory cannot be used: <why>` (its lock, or removing what a run
  leaves); or, when the dependency file cannot be opened, read or written (a database
  of another kind at its path, an entry that does not decode), `the dependency file
  cannot be used: <the error>`. A file a reason names is named by its name in the
  dependency file's directory (`export-<tree id>`, `store.deps.db`), never by an
  absolute path. Where the half is needed (`diff` between two commits without
  `--no-deps`, `index --deps`, `show --deps`), every reason but `no indexer for this
  language` and `--no-deps was given` fails the command, which then writes no JSON
  (above). `unavailable` can still appear in `show`: without `--deps`, which does not
  need the half, with one of these reasons; and with `--deps`, for a definition the half
  does not hold, with the reason `the definition is not in the dependency half of its
  commit`.
- `indexer`, `version`, `mode`: when `ok`, the indexer's name, the version it gives and
  how it was run (`isolated`); `null` otherwise, `head` included.
- `names`, `unresolved`, `distrusted`: when `ok` (`null` otherwise, `head` included),
  over the definitions of `B`: how many identifiers in them are not their own name and
  are outside their import statements (a name in an import is never unresolved); how
  many of those the index says nothing about, or points at definitions of another name
  only; and how many of the unresolved are the latter. A reference whose text is not the
  own name of the definition the index points at is not trusted, unless the definition
  is a module or the two names are the two sides of one import alias of the same file
  (`from a import f as g`): the index resolves names re-exported through a star import
  to the wrong definition.
- `recovered`: when `ok` (`null` otherwise, `head` included), over the definitions of
  `B`: how many names the engine resolved itself where the index was wrong. A name that
  follows a module (`pkg.beta`) and that the index left empty, or pointed only at
  definitions turned away by the rule above, is looked up by the engine in that module:
  its top-level definitions, its imports by name and its star imports, the last binding
  first. A bare name the index says is a module is looked up in the star imports of its
  own file, the last first, when no import of the file names it and the file's own top
  level neither defines nor writes it (an assignment, a loop, a use: any name of that
  text there not right after a `.`): the first star import that exports the name
  decides, and if it exports only modules the name is left as the index gave it. A name
  found this way refers to what was found and is counted here, in `names` and in neither
  `unresolved` nor `distrusted`
  ([`design/2026-11-17-star-reexports.md`](design/2026-11-17-star-reexports.md)).
- `files_not_covered`: present only when `ok`: the files the engine reads that the
  indexer was not shown, each `{"path", "why"}`, in the order found, `[]` when it was
  shown them all. When the indexer names, in its error output, a file it could not
  analyse, the engine leaves that file out and runs it again, at most five times for a
  tree, a line on stderr saying so before each further run (`scip-python could not
  analyse tests/model_enums/tests.py; running it again without that file…`); `why` is
  the line its error output gave, each path in it that starts at the root given by its
  last part. What the definitions of such a file use is not known,
  and uses of them may be missing. The entry describes `B`, so these are `B`'s.
- `files_not_covered_from`: present only when `ok`, or, from HEAD to the working folder,
  `head`, where it lists HEAD's files not covered (see "From HEAD to the working folder"
  below). When `ok`, the same as `files_not_covered` for `A`. The two ends leave
  out the same files: a file not covered at one end that the other holds and covers is
  left out of the other too, the indexer running once more for it (`running scip-python
  on <first 12 hex digits of the commit> again without <paths>, which is not covered at
  <the other revision as written>…` on stderr first), with the `why` `left out to match
  the other revision`. That run can itself name a file, so this is done again while
  some file is not even, each end being asked again at most twice, `A` then `B`, each
  as the two halves are when its turn comes. A file at one end only is never left out of
  the other, and files are compared by path. When a file is still not even and every end
  that has such files was already asked again twice, the command fails with `leyline:
  the dependency half cannot be had for <language> at <A as written> and <B as
  written>: the two revisions cannot be brought to leave out the same files (<the files
  not covered at either end, sorted, separated by ", ">).` and the advice `Add them to
  .leyline/ignore, or pass --no-deps to compare without it.`; when a run asked this way
  fails, likewise, the first line ending `(<files>): <that run's reason>.` (a failure of
  such a run is remembered like another, and the next `diff` gives it at once, `failed
  when it last ran on this tree`). A failure of the dependency file or the dependency
  directory in such a run is reported as for the first run, naming the end it was for.

`through_dependency` is `null` unless some language is `ok` (from HEAD to the working
folder, `head`: see "From HEAD to the working folder" below). Then it lists, in the
languages that are, the definitions **changed through a dependency**: a definition of
`B` that continues one of `A` (any pair the lists above make, and each definition of a
file with the same content at the same path at both ends), is not in `changed`, and
whose `meaning` differs between the two ends. `meaning` hashes a definition's `shape`
text with each name written by what it refers to, a definition of the repository by its
own `meaning` and a module by one fixed string, the same for every module (a change to
a module's top-level code is listed for the module, not for the definitions that
mention it, and a reference to a module writes nothing of it); a name the index says
nothing about is written as its text. A definition's members and its import statements
are left out of its `meaning`: a class's covers its shell, and an import line changes
nothing by itself, only what the uses of the names it binds refer to. When the commits
rename something, both ends are hashed again, a name written as text being written as
the smallest of the names the renames link it to (a chain or a swap is one group), so a
rename or a module move whose users follow it lists nothing. It is an overlay: no list above depends on it, and `--no-deps` leaves them the
same bytes.

- `total`: how many definitions changed through a dependency, each counted once.
- `causes`: the definitions in `changed` or `added` that caused them. From a definition
  changed through a dependency, what it refers to at `B` is followed breadth first: a
  definition in `changed` or `added` is a cause and the walk stops there; one changed
  through a dependency itself is walked through. `affected` is how many definitions are
  under the cause, `direct` how many of them refer to it themselves. A definition with
  several causes is under each. Sorted by `affected`, most first, then by `cause`.
- `definitions` (under each cause) and `unattributed` (the definitions for which no cause
  was found: what they used was removed, or a name in them now refers to something
  else): `address` at `B`; `from`, the address at `A` when it differs, else `null`;
  `direct`, always `false` in `unattributed`; `guess` as in the lists above. Sorted by
  `address`. An entry of `unattributed`, and only such an entry, also has
  `resolves_differently`: `true` when what the index made of its names differs in kind
  between the two ends (a name that is a reference at one end is unresolved, local or
  outside at the other), `false` otherwise.

The human output gives the same as a section after `Reordered`, printed when some
language is `ok` and `total` is above 0:

```
Changed through a dependency (3)
  because src/billing/totals.py:net_total changed: 2 definitions, 1 of them direct
  no changed definition found: 1 (1 of them have a name resolved differently at the two ends)
```

The part in brackets is there only when some entry of `unattributed` has
`resolves_differently`. With `--all`, each cause's definitions and the unattributed ones
are listed under it, indented four spaces, with `, was <from>` and the guess as
elsewhere, and an unattributed one that resolves differently followed by `  (a name
resolved differently)`. The last lines of
every diff are one per entry of `dependency_half`:

```
Dependencies: haskell: no indexer for this language.
Dependencies: python by scip-python 0.6.8, isolated; 1,204 of 14,870 names not resolved, 31 of them because the index pointed at a definition of another name.
```

The end from `, 31 of them` is there only when `distrusted` is not 0. When `recovered`
is not 0, `; <recovered> resolved by the engine where the index was wrong` comes before
the full stop, after the clause about another name when there is one:

```
Dependencies: python by scip-python 0.6.8, isolated; 4,998 of 24,750 names not resolved; 712 resolved by the engine where the index was wrong.
```

Then, when `B` has files not covered, `; 1 file not covered` or `; 3 files not covered`
(the count of `files_not_covered`, `B`'s), before the full stop. Where `--no-deps` would
put its line, the text begins with one line for each language and end that has files
not covered, languages in name order and, within each, `A`'s first: `Not covered by the dependency half at <revision as written>:
<paths>. What their definitions use is not known, and uses of them may be missing.`,
the paths separated by `, ` in the order of `files_not_covered_from` or
`files_not_covered`.

While an indexer runs, which can take tens of seconds, stderr says so first:
`running scip-python on <first 12 hex digits of the commit>…`. Nothing is printed when
what it said about the tree is already kept.

Every list is sorted by address in byte order: `removed` by the address at `A`, `moved`
by `to`, the others by the address at `B` (`address` for objects).

### From HEAD to the working folder

`diff HEAD WORKTREE` cannot compare `meaning` at its two ends: the working folder is not
indexed, and the indexer is never run on it. Unless `--no-deps` is given, what the
folder's edits reach is found instead by following the uses of HEAD back from the
definitions the folder edited. The lists before `dependency_half` are as for any `diff`
(see "The working folder" below).

For each language with a file at HEAD, HEAD's dependency half is asked as
`users --at WORKTREE` asks it, under the same keys: one stored by a question at HEAD
serves, and when none is stored the indexer runs on HEAD's tree, its line on stderr
naming HEAD's commit, and what it says is stored as HEAD's. A half that cannot be had
does not fail the command, as it would between two commits: the language's entry gives
the status and the reason of the list above (`none`, or `unavailable` with the reason).
A language with a file in the folder and none at HEAD is `skipped`, with the reason `no
file of the language at HEAD`. A language whose half was had is `head`, with the reason
`the working folder is not indexed: the uses of HEAD are followed`, `null` in `indexer`,
`version`, `mode`, `names`, `unresolved`, `distrusted` and `recovered`, no
`files_not_covered`, and in `files_not_covered_from` HEAD's files not covered, by path.
When no language is `head`, `through_dependency` is `null`.

The walk, in each language that is `head`:

- The causes are the definitions in `changed`, whose body or identifiers the folder
  edited. A definition the folder added is at no address of HEAD's table, so nothing is
  walked from it; a name it may take over is counted among those the answer cannot
  speak for (below). A definition the folder removed is no cause: the definitions that
  used it count as edited (below). One whose references alone were updated, or that
  only moved, starts nothing.
- From each cause, the uses of HEAD are followed backwards, breadth first: the
  definitions that use it, those that use them, and so on. A use is a name a definition
  writes that HEAD's table resolved to another definition of the repository; a name not
  resolved, outside the repository, turned away, or in an import line is no use. As in
  `meaning`, a module can be reached and listed, but nothing is followed from it, and a
  name belongs to the innermost definition that writes it, so a class is not reached
  through its methods' uses.
- The walk is followed in the same way from each definition the answer cannot speak for
  (below), the members of the last rule there included. What that reaches and no cause
  does is listed in `unattributed`.
- A cause, a definition the answer cannot speak for, and a definition the folder removed
  are never listed as reached and never walked through. A definition reached from
  several causes is under each.

`through_dependency` then has the keys of a commit's answer and two more:

```json
"through_dependency": {
  "total": 3,
  "causes": [
    {
      "cause": "src/billing/totals.py:net_total",
      "affected": 2,
      "direct": 1,
      "definitions": [
        {"address": "src/billing/commands.py:cancel_invoice", "from": null, "direct": true, "guess": null},
        {"address": "src/billing/voids.py:void_invoice", "from": null, "direct": false, "guess": null}
      ]
    }
  ],
  "unattributed": [
    {"address": "src/billing/report.py:summary", "from": null, "direct": false, "guess": null}
  ],
  "basis": "uses_at_head",
  "cannot_speak_for": ["src/billing/report.py:render"]
}
```

- `causes` and `definitions` are as in a commit's answer: `affected` is how many
  definitions are under the cause, `direct` how many of them use it themselves; an
  address is the one in the folder, and `from` the one at HEAD when it differs.
- `unattributed`: what is reached only through the definitions the answer cannot speak
  for, sorted by address. Its entries have no `resolves_differently`.
- `total`: how many definitions are listed under a cause or in `unattributed`, each
  counted once. The definitions of `cannot_speak_for` are not counted.
- `basis`: how the answer was made, always `uses_at_head`. A commit's answer has no
  `basis`; its absence says the answer compares `meaning` at two indexed ends.
- `cannot_speak_for`: the definitions of the folder, by address, sorted, whose names may
  be bound differently in the folder than at HEAD, so that their meaning may have
  changed though HEAD's uses do not show it. Leaving out every definition in `changed`
  or `added`, they are:
  - those that count as edited by the rule of "Dependency questions at the folder"
    below (a to e);
  - the added name: for each definition the folder added, each definition of HEAD that
    writes the added definition's own name, whatever HEAD's table settled that name on
    (another definition of the repository, a builtin or an installed package, nothing,
    or candidates all turned away), since the added definition may take that name over:
    an override added to a subclass takes the name its subclasses and their users
    wrote for the base's member, a definition added beside an import of the same name
    takes the imported one, and one added to a module that a star import reads takes
    the name the star import gave. A name that binds (the definition's own name, an
    import line) is left out. A local name is taken only when the definition that
    writes it is in the file of the added definition: the index scopes a local to one
    file, so no definition of another file can take it. Which names a member may take
    is one language's convention, so no name is left out for being written after a
    `.`: an added definition with a common name (`run`, `get`, `__init__`) makes a
    long list;
  - the members: a definition holds members when it is not a module and holds a
    definition of HEAD's table; it may hold members when it is not a module and, as
    the folder reads it, is of a kind its language gives as a container (`containers`
    of the language's configuration), whether or not it holds one. An inherited name
    written in a member of a class is settled on the base's member, so when a class's
    bases change, or may have changed, such names may refer to something else, in the
    class's own members and in the members of everything whose own text uses it, even
    when the class itself holds no member. Of the causes and the definitions of the two
    lists above, each that may hold members gives every definition inside it, at any
    depth; then the walk (above) is followed from those that may hold members, never
    through a cause, a definition the answer cannot speak for or a definition the folder
    removed, and each definition it reaches that holds members gives every definition
    inside it, at any depth. One round: what joins so gives no further members.
    A definition in `changed` or `added`, or that the folder removed, does not join.

  Only definitions in a file of a language that is `head` are listed. A definition is in
  one list only: one the answer cannot speak for is not listed as reached.

  A known limit: a name that a file gets through another file's import line is not
  followed. HEAD's table does not record which file a name was imported through, so
  when that import line is edited (changed or removed), what uses the name in other
  files is in neither list: when `pkg/__init__.py` changes `from .fast import solve` to
  `from .slow import solve`, a definition of `user.py` that calls the `solve` it imports
  from `pkg` is not listed, nor what uses it, though the commit the folder becomes
  lists them.

After `broken`, the key `inputs_changed` lists, as for `users --at WORKTREE`, the files
shown to the indexer that no language claims and that differ from HEAD's. It is there
in every answer from HEAD to the folder without `--no-deps`, and is `[]` when none
differs. The half of the commit the folder would become would resolve names through
them, which HEAD's half cannot say. A commit's answer has no `inputs_changed`.

In text, the first line is `Changes through a dependency are followed along the uses of
HEAD: the working folder is not indexed.` when some language is `head`, and `Changes
through a dependency are not looked for in the working folder.` when none is. In the
place of a commit's section comes:

```
Changed through a dependency (3)
  because src/billing/totals.py:net_total changed: 2 definitions, 1 of them direct
  through a definition this answer cannot speak for: 1
Definitions this answer cannot speak for: 1
```

When `total` is above 0, the section has the line `Changed through a dependency (N)`,
then one line `because ... changed` for each cause, in the order of `causes`, then the
line `through a definition this answer cannot speak for: N` when `unattributed` is not
empty. The last line, `Definitions this answer cannot speak for: N`, is there when
`cannot_speak_for` is not empty, whatever `total` is.
With `--all`, each cause's definitions and those of `unattributed` follow their line as a
commit's do, indented four spaces, and the addresses of `cannot_speak_for` follow the
last line, indented two spaces. After the line `Formatting, comments and docs only`,
when `inputs_changed` is not empty, comes `1 file shown to the indexer differs from
HEAD: <path>` or `<n> files shown to the indexer differ from HEAD: <paths>`, the paths
separated by `, `. A language that is `head` has the line `Dependencies: <language>: the
working folder is not indexed: the uses of HEAD are followed.`, with `; 1 file not
covered at HEAD` or `; <n> files not covered at HEAD` before the full stop when HEAD has
files not covered. The text does not begin with the notes of files not covered.

When a language's half at HEAD cannot be had for a reason with something to do about
it, the command still exits 0 and its output is as above, and on stderr, with or without
`--json`, come the two lines `users --at WORKTREE` would fail with: `leyline: the
dependency half cannot be had for <language> at HEAD: <reason>.` and the line of what to
do, such as ``Run `leyline setup`.`` or ``Run `leyline index --deps --retry HEAD` to run
it again.``

## `leyline doctor --json`

Says what leyline finds, and creates and changes nothing: it does not create the store,
the dependency file or their directory, and opens neither for writing. It exits 0
whenever the repository is found; outside one it fails as every command does.

```json
{
  "repository": "/home/me/shop/.git",
  "store": {
    "path": "/home/me/shop/.git/leyline/store.db",
    "state": "schema 6"
  },
  "dependency_file": {
    "path": "/home/me/shop/.git/leyline/store.deps.db",
    "state": "absent"
  },
  "languages": [
    {
      "language": "haskell",
      "indexer": null,
      "found": null,
      "found_by": null,
      "version": null,
      "pinned": null,
      "reason": "no indexer",
      "setup": null,
      "helpers": null,
      "grammar": {
        "state": "absent",
        "path": "/home/me/.cache/sorcerer/grammars/haskell-<key>.so",
        "why": null
      }
    },
    {
      "language": "python",
      "indexer": "scip-python",
      "found": "/usr/local/bin/scip-python",
      "found_by": "path",
      "version": "0.6.7",
      "pinned": "0.6.8",
      "reason": null,
      "setup": {
        "folder": "/home/me/.cache/leyline/indexers/python/scip-python-0.6.8",
        "installed": false
      },
      "helpers": [
        {
          "program": "node",
          "found": "/usr/bin/node"
        }
      ],
      "grammar": {
        "state": "there",
        "path": "/home/me/.cache/sorcerer/grammars/python-<key>.so",
        "why": null
      }
    }
  ]
}
```

- `repository`: the git directory shared by every worktree.
- `store`, `dependency_file`: the path (`--store`, or its place in the git directory;
  the dependency file beside it) and `state`: `absent`; `schema N`, a file of that kind
  at schema version `N` (an empty file is `schema 0`; a version other than the
  current one is rebuilt by the next command that opens it); or `not a Leyline store`:
  a database of another kind, a file that is not a database, a directory, or what
  cannot be read, which no command touches.
- `languages`: every language, in name order. `indexer` is `null` when the language has
  none, and then so are `found`, `found_by`, `version`, `pinned`, `setup` and
  `helpers`. Otherwise the indexer is looked for as the other commands look for it (its
  variable, then the copy `leyline setup` installed, then `PATH`; each helper by its
  variable, then `PATH`) and asked its version:
  - `found`: the path it was found at, and `found_by` the way: `variable` (the path its
    variable gives), `setup` (the copy `setup` installed) or `path`; both `null` when it
    was not found.
  - `version`: the version it gives; `null` unless found.
  - `pinned`: the version `setup` installs; `null` for a language `setup` installs
    nothing for. A `version` other than `pinned` is still used.
  - `reason`: `null` when found; else `unavailable: <why>`, where `<why>` is one of the
    reasons of `diff`'s `dependency_half` for a program not found (`<PROGRAM_ENV> names
    a file that cannot be run`, `<program> is not installed`, `<program> was not
    found`), naming whichever program is missing, the indexer or a helper; or `failed:
    <why>` when the version could not be had.
  - `setup`: the copy `setup` installs: its `folder`, and `installed`, whether a whole
    copy is there (its program is there and can be run). `null` for a language `setup`
    installs nothing for, or when no user's folder can be told: `LEYLINE_HOME` is unset,
    and the system's place for a user's caches is not given: on macOS and Linux, neither
    an absolute `XDG_CACHE_HOME` nor an absolute `HOME`; on Windows, no absolute
    `%LOCALAPPDATA%`. A value that is not UTF-8 counts as not given. The README says where
    the folder is on each system.
  - `helpers`: each program the indexer runs by name, in the order of the language's
    data: `program`, and `found`, its path, or `null` when it was not found or its
    variable names what cannot be run.
- `grammar`, the last key of every language: where the language's grammar library is,
  and whether it is there. Nothing is fetched to tell. It always has the three keys:
  - `state`: `there`, the library is on the disk; `absent`, it is not; or `unknown`,
    where it would be cannot be told.
  - `path`: the library's path, or where it would be: in the folder `LEYLINE_GRAMMARS`
    names when that is set and not empty, else in the user's cache (the README says
    where on each system). The file is `<language>-<key>.<so|dylib|dll>`, the key made
    from the grammar's revision, the grammar format, the system and the processor.
    `null` when `unknown`.
  - `why`: `null` unless `unknown`; then the reason, such as `there is no place for the
    grammar cache: neither XDG_CACHE_HOME nor HOME is set` (on Windows, `LOCALAPPDATA
    is not set`).

The human output has a line for each: `repository: PATH`, `store: STATE (PATH)`,
`dependency file: STATE (PATH)`, then for each language `LANGUAGE: no indexer`,
`LANGUAGE: INDEXER found at PATH (WAY), version V` or `LANGUAGE: INDEXER REASON`. `WAY`
is `by PROGRAM_ENV`, `installed by setup` or `on PATH`, and `(setup installs PINNED)`
ends the line when the version is not the pinned one. Under a language with an indexer,
indented by two spaces: `setup's copy: installed in FOLDER`, `setup's copy: not
installed, would be in FOLDER` or `setup's copy: no folder to look in; set
LEYLINE_HOME` (no line for a language `setup` installs nothing for); then a line for
each helper, `PROGRAM: found at PATH` or `PROGRAM: not found`. Every language ends
with its grammar's line, indented by two spaces: `grammar: there (PATH)`; `grammar: not
on this machine (fetched at first use)`; `grammar: not in FOLDER` when `LEYLINE_GRAMMARS`
names a folder, which nothing is ever fetched into; or `grammar: not known (WHY)`.

## `leyline setup`

Has no `--json`: it prints what it does, a line at a time, as it does it (see the
README). It exits 0 when every indexer ended installed, else 1, with the reason on
stderr.

## `leyline dupes [PATH] [--at REV|WORKTREE] [--level LEVEL] [--data] --json`

Indexes the history reachable from `REV` (default `HEAD`), parses the files at it, then
lists the families of copies at it, as the human report does (see the README): two or
more definitions of the same kind, none of them a module, the largest of a whole size of
at least 20 items, at the levels `identical`, `names` (the same but for names), `values`
(the same but for names and values) and `alike`. `--level` is the loosest level
reported, `alike` by default; it is applied before families are formed. Definitions of
data and prose languages (`data = true` in `language.toml`: JSON, TOML, Markdown) are left
out, before families are formed, unless `--data` is given. A file whose
parse does not give the definitions the store has for it, or that runs over the file
budget, is an error naming it, and nothing is written to stdout. For the README's
example, with two of its four families shown:

```json
{
  "commit": "<full commit id>",
  "code": {
    "families": [
      {
        "level": "alike",
        "likeness": 0.9105691056910569,
        "lines_repeated": 32,
        "definitions": [
          { "address": "importers/east.py:load_east", "lines": 32, "size": 240 },
          { "address": "importers/west.py:load_west", "lines": 35, "size": 261 }
        ]
      },
      {
        "level": "identical",
        "lines_repeated": 7,
        "definitions": [
          { "address": "src/east.py:merge_rows", "lines": 7, "size": 39 },
          { "address": "src/far.py:merge_rows", "lines": 7, "size": 39 }
        ]
      }
    ],
    "definitions": 8,
    "lines_repeated": 53
  },
  "tests": { "families": [], "definitions": 0, "lines_repeated": 0 }
}
```

- `code` holds the families with a member outside test code, `tests` those whose every
  member is test code: a file the language's `tests.toml` names. Both are always
  present. Each has its `families`, `definitions` (the members of its families) and
  `lines_repeated` (theirs, summed).
- A family's `level` is `identical`, `names`, `values` or `alike`. `likeness` is present
  for `alike` only: the lowest likeness between two of its members, from 0.8 to 1.
- A family around others says that the things inside its members, one in each, are
  copies, and nothing else. So the members of a family that count are those inside no
  member of another family and, for each other family around some of them, those inside
  the one member of it that holds the most of them (the first by address on a tie). A
  family is listed when at least two of its members count, and then lists them all.
  `lines_repeated` is the lines of the members that count less the longest of them.
- A definition is in one family at most. The human report prints a `likeness` of exactly
  1 as `alike, 100%`, and any other as `alike, P% or more`, `P` rounded down.
- `definitions` are in address order. `lines` is `end_line - start_line + 1`; `size` is
  the whole size in items: the definition's own `size` (as in `defs`) and that of every
  definition inside it, at any depth.
- In an `alike` family, a definition that is in an exact set with others of the family
  also has `"exact": { "set": 1, "level": "values" }`: `set` is the same number for the
  members of one set, numbered from 1 in the order of their first members, and `level` is
  the set's, `identical`, `names` or `values`. It is absent everywhere else.
- Families are ordered by `lines_repeated`, largest first, then by the first address.
  `PATH` is read as for `defs` and keeps the families with at least one definition under
  it, and the counts are of what is kept; a `PATH` that matches no indexed file writes
  the same line to stderr and gives empty `families`.

## `leyline users TARGET [PATH]`, `leyline uses TARGET`, `leyline reach A B`

Each also takes `[--at REV|WORKTREE] [--json] [--all] [--remainder] [--fresh]
[--indexer-budget SECONDS]` (for `WORKTREE`, see "Dependency questions at the folder"
under "The working folder"). The three questions answer from the table of every name of
the revision, each with its place and what it was resolved to, built from the dependency
half and kept beside it: `users` lists the definitions that use `TARGET`, `uses` those
`TARGET` uses, and `reach` says whether `A` reaches `B` through the definitions each
uses. An answer says `complete` only when nothing the engine reads is left unsettled;
otherwise it lists the places it could not settle.

The half is needed: the indexer runs when nothing is stored for the tree, as for
`diff`, and a half that cannot be had fails the command (exit code 1), as `diff` fails,
with no way to go without it. `--fresh` derives the table again instead of reading the
one kept; the indexer does not run again for it.

`TARGET`, `A` and `B` are each an address or a name, resolved as `show` resolves them
but never by a hex prefix, among the definitions of every language that has an indexer
and a file at `REV`. The target is every definition with that address, whatever its
ordinal (`#2`): two parts of one definition, such as a property and its setter, are one
target. A target that matches none or several exits with code 2 and `show`'s messages;
one in a language with no indexer exits with code 2 and `leyline: ADDRESS is in a
language with no indexer; this question needs the dependency half`. `users` answers for
a definition, not for a module: `leyline: ADDRESS is a module; users answers for a
definition, not for a module`, exit code 2. `uses` and `reach` take a module.

In `uses` and `reach` a target stands for everything inside it: its definitions and
every definition inside one of them (a class with its members, a module with everything
in it). `uses` reads the names of all of them and lists none of them; `reach` searches
from all of `A` and stops at the first definition of all of `B` it reaches. `users` is
by the target's own name.

`users` looks at every place that writes the target's name and, for a definition at the
top level of a module, every name an import alias gives it in any file, joined through
the aliases of all files (`f` imported as `g` in one file and `g` as `h` in another give
`h`), in every file. A place the index gave to the target but that was turned away, as
not one of that name, is looked at whatever it writes.

`PATH` keeps the places in that file or under that directory, read as for `defs`; a
`PATH` that matches no file read at `REV` exits with code 2 and `leyline: no file read
at REV matches PATH`. A `PATH` that is the root of the repository (`.` at the root) is
as no path.

Every answer has this shape, keys in this order:

```json
{
  "question": "users",
  "target": "httpx/_models.py:Response.read",
  "at": "<full commit id>",
  "answer": ["tests/models/test_responses.py:test_read", "..."],
  "complete": false,
  "remainder": {
    "count": 7,
    "files": 3,
    "by_directory": { "tests/models": 5, "tests/client": 2 },
    "items": [
      { "in": "tests/models/test_x.py:test_x", "line": 41, "text": "read", "why": "unresolved" }
    ]
  },
  "elsewhere": { "count": 21, "by": { "httpx/_models.py:Request.read": 19, "outside": 2 } },
  "implied": [],
  "within": null,
  "files_not_read": 0,
  "files_not_covered": [],
  "not_covered": [
    "names not written (getattr, a value bound to another name by assignment)",
    "calls that reach an override at run time"
  ],
  "notes": []
}
```

- Every address these commands write is the address with every `#<digits>` removed;
  each list is sorted and holds each address once.
- `question` is `users`, `uses` or `reach`. `target` is the target's address; for
  `reach`, `A -> B`. `at` is the full commit id.
- `answer`: for `users`, the definitions that write a name resolved to the target; for
  `uses`, the definitions the names of the target and of everything inside it are
  resolved to, none of those. For `reach`, an object: `answer` is `yes` or `no`; `chain`
  is a shortest chain from a definition of `A` (or inside it) to one of `B` (or inside
  it), consecutive equal addresses once, and empty for a `no`; `reached` is how many
  definitions were reached: beside a `no`, every one reached from `A`, those of `A`
  included; beside a `yes`, those reached when the chain was found, where the search
  stops.
- `complete` is true when no place is left unsettled, no file that counts was left
  unread or read with a syntax error, and, for `users` and `uses`, the target's own file
  is covered by the half. For `reach`, a `yes` is always complete, and a `no` is
  complete when no name of a definition reached was left unsettled and no file that
  holds a definition reached was read with a syntax error.
- `remainder`: the places not settled. `count` is all of them; `items` lists them, in
  path order then by place, at most 50 unless `--all` is given. Each item gives the
  definition the place is in (`in`), its `line` (from 1), the name as written (`text`)
  and `why` it was not settled, one of five strings:
  - `unresolved`: the index says nothing at that place;
  - `turned away`: every definition the index gave there was turned away, as not one of
    that name;
  - `no definition read`: the index names a symbol of the repository that is not a
    definition of the tree;
  - `on no name`: the index has an occurrence there that is on no name of a definition;
  - `file not covered`: the place is in a file the indexer was not shown.

  `files` is how many files the places listed are in, and `by_directory` how many
  places each directory holds, by the directory that holds the file only (`.` at the
  root): largest first, then by name, the fifty largest unless `--all` is given. For
  `users` and `uses` the places listed are all of them. For `reach`, `count` is every
  name not settled in the definitions reached, and `items` only those that might name
  `B` or a definition inside it.
- `elsewhere`: the places that were settled to something else. For `users`, places that
  write the target's name and resolved to another definition (by its address), to a
  local (`local`) or to a symbol outside the repository (`outside`); for `uses`, the
  target's names that are locals or outside the repository. `by` is largest first, then
  definitions by address, then `local`, then `outside`; `count` is their sum. Two parts
  of one definition are one key, their counts added. For `reach` it is always
  `{"count": 0, "by": {}}`.
- `implied`: for `users` of a member a class has without writing it in each call (for
  Python, `__init__` and `__new__`), the definitions that only write its container's
  name, which implies it; for `uses`, the members implied only by a mention of their
  container. None of `answer`. Empty otherwise.
- `within` is the `PATH` of `users`, from the root of the repository, or `null` (also
  for the root itself).
- `files_not_read` counts the files left unread and the files read with a syntax error
  (read as far as they go). For `users`, the language's files that were not read (over
  the size limit, ignored, with a path that is not UTF-8, or symbolic links) and those
  read with a syntax error, with a `PATH` those under it; for `uses`, the files read with
  a syntax error that hold the target or a definition inside it; for `reach`, beside a
  `no`, the files read with a syntax error that hold a definition reached, and 0 beside
  a `yes`. `files_not_covered` lists each file read that the indexer was not shown, with
  `path` and `why`, as `show` lists them.
- `not_covered` is always these two strings: what no answer covers.
- `notes`, in this order, each when it applies:
  - `implied lists the definitions that write the name of the target's container; which
    of them call it is not known` (`users` of an implied member);
  - `the target holds other definitions: what they use is listed too, and nothing inside
    the target is listed` (`uses` of a target with a definition inside it);
  - `implied lists the members a mention of their container implies; whether it is
    called is not known` (`uses` with `implied` not empty);
  - `the target's file is not covered by the dependency half`;
  - `only files under PATH` (`users` with a `PATH`, from the root);
  - `the two are in different languages: the dependency half follows no name from one
    to the other` (`reach` of `A` and `B` found in two languages: the answer is `no`
    and complete, `reached` is as the search from `A` gives it, and `remainder` is
    empty);
  - `a target that holds other definitions stands for all of them` (`reach` when `A` or
    `B` has a definition inside it).

The text output is the answer, one address a line (`-` alone when it is empty); then,
when `implied` is not empty, a line `implied:` and its addresses, two spaces in; for
`reach`, `yes` and on the next line the chain joined by ` -> `, or `no`. With
`--remainder`, the places follow, `IN:LINE  TEXT  WHY`, 50 of them and a line
`… N more (--all)` unless `--all` is given. The last line says whether the answer is
complete: `complete`, or, for `users` and `uses`, `N places not settled (--remainder
lists them)` (`1 place not settled (--remainder lists it)`), and for `reach`, `N names
not settled on the way, K of them might name the target (--remainder lists those)` or,
when none might, `N names not settled on the way, none of them a name of the target`
(`1 name not settled on the way, …`; `K` is all of them, however many are listed);
then, each after `; ` when not zero, `M resolved to other definitions of that name`
(`users`) or `M names are locals or outside the repository` (`uses`; `1 name is a local
or outside the repository`), `K files not read` (`1 file not read`), and `the target's
file is not covered by the dependency half`. After `complete` the first of these is in
parentheses: `complete (21 resolved to other definitions of that name)`. An answer that
is not complete with every place settled starts with the first of these instead.

## `leyline changed [A B|WORKTREE [PATH]]`, `leyline changes TARGET [--since REV] [--at REV|WORKTREE]`, `leyline origin TARGET [--at REV|WORKTREE]`, `leyline copies TARGET [--at REV|WORKTREE]`

`changes`, `origin` and `copies` also take `[--at REV|WORKTREE]`, and all four `[--json]`. `changed` with no revision is `changed HEAD WORKTREE`; with one it is an error (exit code 2). These
are the history questions: each writes the answer in the shape above, from what `diff`,
`lineage` and `defs` already compute, and none of them asks for the dependency half.
`changed` lists the definitions that changed between two revisions, and how each
changed; `changes`, the commits that changed one definition; `origin`, where and as what
it was first created, and each rename and move since; `copies`, the definitions with the
same code. Each indexes the history reachable from the revisions it reads, as `lineage`
does.

`TARGET` is resolved among the definitions at `REV` (default `HEAD`) as `lineage`
resolves it: an address, a name, or a hex prefix of a `shape` or `skeleton`; none or
several exit with code 2 and `show`'s messages. `PATH` keeps the definitions whose
address at either revision is in that file or under that directory, read as for `defs`;
a `PATH` that matches no file read at either revision exits with code 2 and `leyline:
no file read at A or B matches PATH`, `A` and `B` as written.

In all four, addresses are written as `diff` and `lineage` write them, ordinals kept.
`elsewhere` is `{"count": 0, "by": {}}`; `implied`, `files_not_covered` are `[]`;
`not_covered` is the two strings above; `remainder.files` is 0 and
`remainder.by_directory` is `{}`.

- `question` is `changed`, `changes`, `origin` or `copies`.
- `target`: for `changed`, the revisions as written, `A..B`, after `PATH` from the root
  of the repository and a space when one is given (`src A..B`), never as typed; for the
  others, the target's address at `REV`. `at` is the full id of `B` for `changed`, of
  `REV` for the others.
- `within` is the `PATH` of `changed`, from the root of the repository, or `null`. A
  `PATH` that is the root (`.` at the root) is as no path: `within` is `null` and
  `target` is `A..B`.
- `files_not_read`: for `changed`, the language files under `PATH` that were not read
  at either revision (over the size limit, ignored, with a path that is not UTF-8, or
  symbolic links), each path once; for `copies`, those of the whole tree at `REV` in the
  target's language (a copy is in the same language); 0 for `changes` and `origin`.
- `remainder`: for `changed` and `copies`, `count` is 0 and `items` is `[]`. For
  `changes` and `origin`, the steps that rest on a guess: `count` is how many, and
  `items` lists all of them, in the shape of the items below.
- `complete`: for `changed` and `copies`, when `files_not_read` is 0; a guess does not
  make `changed` incomplete. For `changes`, when no item rests on a guess and the
  history is not shallow, or, with `--since`, when no item rests on a guess and, on a
  shallow history, no listed commit holds a `created` event; for `origin`, when no event
  of the lineage rests on a guess and the history is not shallow.

`changed`: one item for each definition `diff` lists in `added`, `removed`, `changed`,
`reordered`, `moved` or `references_updated`, whose address at either revision is under
`PATH`, sorted by `address`:

```json
{"address": "src/billing/totals.py:net_total", "from": "src/invoices/totals.py:total",
 "kind": "function", "change": "body_changed", "guess": 0.875}
```

- `address`: at `B`; at `A` for a removal. `from`: the address at `A` when it differs,
  else `null`.
- `kind`: what the definition is, as `defs` says it at `B` (at `A` for a removal):
  `module`, or the language's own kind (`function`, `class`, ...).
- `change`: one of seven. `added`, `removed`, `body_changed` and `identifiers_changed`
  change its code; `references_updated`: it differs only by names renamed between the
  two revisions (one of `diff`'s `references_updated`, or one of its `moved` with
  `references_updated: true`); `reordered`: its members are in another order; `moved`:
  nothing but its address changed. An address that changed together with its content
  shows in `from`.
- `guess`: as `diff` gives it.

`changes`: one item for each commit with an event of the lineage at `REV`, in the order
`lineage` gives the events, the events of one commit joined; with `--since REV2`,
without the commits that have an event in the lineage at `REV2`:

```json
{"commit": "<full id>", "time": "2026-03-02T09:14:00Z", "kinds": ["renamed", "body_changed"],
 "address": "src/billing/totals.py:net_total", "from": "src/billing/totals.py:total",
 "guess": null}
```

- `kinds`: the kinds of the commit's events, as `lineage` names them, in the order
  recorded. `time`: the commit's author time, as for `lineage`.
- `address`: where the definition is after the commit; `from`: where it was before, when
  the commit renamed or moved it, else `null`.
- `guess`: the lowest score among the commit's events that rest on a guess, else `null`.

`origin`: `answer` is an object:

```json
{
  "address": "src/invoices/service.py:void_invoice",
  "commit": "<full id>",
  "time": "2026-03-02T09:14:00Z",
  "kind": "created",
  "copied_from": null,
  "moves": [
    {
      "commit": "<full id>",
      "time": "2026-03-04T10:00:00Z",
      "kind": "renamed",
      "address": "src/billing/commands.py:cancel_invoice",
      "from": "src/invoices/service.py:void_invoice",
      "guess": null
    }
  ]
}
```

- `address`, `commit`, `time`, `kind`: the first event of the lineage, as `lineage`
  gives it. `copied_from`: for a definition created as a copy, the address of the one it
  was copied from at that commit (what `lineage` writes after `copied from`), else
  `null`.
- `moves`: each `renamed`, `moved` and `moved_with_parent` event after the first, with
  its fields as in `lineage`. A commit that both moved and renamed the definition records
  both events, each from where it was before the commit to where it is after.
- The remainder lists every event of the lineage that rests on a guess, of whatever
  kind, in the shape of `moves`.

`copies`: `answer` is the sorted addresses of the other definitions at `REV` whose
`shape` equals the target's, whatever their size (`dupes` leaves out small ones).

`notes`, exactly, in this order:

- `changed`, always:
  - `added, removed, body_changed and identifiers_changed are changes to the
    definition's code; references_updated differs only by names renamed between the two
    revisions; moved changed nothing but its address; reordered has its members in
    another order`
  - `a module is listed when code at its top level, outside every definition, changed`
  - `a class or a module that only gained or lost members is not listed: its members
    are`
  - `formatting, comments and docstrings alone are not changes`
- `changes`, always:
  - `created, body_changed and identifiers_changed are changes to the definition's code;
    references_updated differs only by names renamed in that commit; the other kinds
    change its address, its members or their order`
  - `a commit that only formats, comments or documents is not listed`
- `origin`, and `changes` without `--since` or with a listed commit that holds a
  `created` event, when the history is shallow (a commit has a parent that is not in the
  repository): `the history is shallow: the definition may be older than its first
  event`
- `copies`, always: `the same apart from formatting, comments, docstrings and the
  definition's own name`

In text, the answer comes first, then the status line:

- `changed`: one line an item, `CHANGE  ADDRESS`, then ` (module)` for a module, then
  ` (was FROM)` when there is a `from`; `-` alone when there is no item.
- `changes`: one line a commit, `YYYY-MM-DD  HASH  KINDS`, the date as `lineage` writes
  it, the first 12 hex characters of the commit, and the kinds joined by `, `; `-` alone
  when there is none.
- `origin`: `YYYY-MM-DD  HASH  created at ADDRESS` (the first event's kind in place of
  `created` when it is another), then `, copied from SOURCE` for a copy; then one line a
  move, `YYYY-MM-DD  HASH  KIND to ADDRESS (was FROM)`.
- `copies`: one address a line, `-` alone when there is none.

A line whose step rests on a guess ends with `  (guess 0.73)`, as in `lineage`. The
status line is as above: `complete`, or, for `changes` and `origin`, `N steps are
guesses` (`1 step is a guess`); then, each after `; ` when it applies, `K files not
read` (`1 file not read`) and `the history is shallow`. An answer not complete with no
step guessed starts with the first of these.

## `leyline city [A B|WORKTREE [PATH]] [--deps] [--indexer-budget SECONDS] [--no-code | --code-limit BYTES] [--out DIR] [--json] [--watch [PATH]] [--port PORT]`

`city` draws what `changed` lists as a map, and writes two files: the page `city.html`,
which opens in a browser, and its description `city.json`. It computes no change of its
own: every item of the description is an item of `changed`, and every definition lit by
`--deps` is one `diff` lists. The command line is that of `changed`: `A B` are two
revisions, `WORKTREE` stands for the working folder, no revision is `HEAD WORKTREE`, one
revision is an error (exit code 2), and `PATH` keeps the definitions whose file, at either
revision, is that file or under that directory. A `PATH` that matches no file read at
either revision exits with code 2 and `leyline: no file read at A or B matches PATH`.
`WORKTREE` as `A` is refused as for `changed` (exit code 1). The history is indexed as
`changed` indexes it, with the line `indexed history: ...` on stderr.

- `--out DIR`: where the two files go, relative to the current directory. It cannot be
  given with `--json` (exit code 2, as for any arguments that cannot be parsed).
- `--json`: the description is written on stdout, and no file is written.
- `--deps`: also says what uses what changed; see "Reach" and "Lines" below.
  `--indexer-budget SECONDS` is as for `diff`: a whole number of 1 or more, default 600,
  and it matters only with `--deps`.
- `--no-code`: the code of the changes is left out: the description has no key `code`,
  and its last note says so (see "The notes" below). No file's text is read for it.
- `--code-limit BYTES`: the most bytes the code may hold, counted as the bytes of the
  text of every line of every entry of `code` (see "The code" below): a whole number of 1
  or more, default 2000000. It cannot be given with `--no-code` (exit code 2, as for any
  arguments that cannot be parsed). Code over the limit fails the command before
  anything is written, with `--json` too: exit code 1, `leyline: the code of this change
  is N bytes, over the limit of LIMIT: --code-limit BYTES allows more, --no-code leaves
  the code out`, `N` the bytes of the code and `LIMIT` the limit.
- `--watch [PATH]`: the command keeps running, follows the working folder against HEAD
  and serves the page on this machine, at the address it prints; `--port PORT` names the
  port. See "Watching" below.

Without `--json`, the command writes `city.html` and `city.json` in the directory `city`
beside the store file (in an ordinary repository, `.git/leyline/city/`), or in `DIR` when
`--out` is given; the directory is created when it is missing. Each run replaces the two
files: each is written under a temporary name beside it and renamed, so that a file is
never seen half written. Nothing is written in the working folder unless `--out` names a
place there. Stdout is two lines, `wrote PATH` for the page and then `wrote PATH` for the
description; with `--json` stdout is the description alone. A run
that fails writes nothing, and leaves the files of an earlier run as they were, but for a
failure to create `DIR` or to write one of the files: exit code 1, `leyline: cannot
create DIR: REASON` or `leyline: cannot write FILE: REASON`.

The same command line gives the same bytes, run twice and with one thread or many: the
two revisions as they were given are in the description, so the same two revisions given
by other names give other bytes. The bytes of `city.json` are those of `--json`.

The page carries the description as the text of the element `<script
type="application/json" id="city-description">`, with every `<` written as the escape
`\u003c`, so that no text of the description can close the element. It names no other
origin, fetches nothing, and draws the description in the browser from the file. It
places nothing of its own: the position of every rectangle is the description's.

`version` is 1. Keys may be added to the description; a reader ignores those it does not
know. Every coordinate and every count is a whole number.

```json
{
  "version": 1,
  "from": "<full id of A>",
  "to": "<full id of B>",
  "from_given": "HEAD~1",
  "to_given": "HEAD",
  "within": null,
  "complete": true,
  "files": 212,
  "files_not_read": 0,
  "sentences": ["9 definitions (functions, classes and the like) differ, in 4 of 212 files."],
  "notes": ["What this change reaches was not asked for (--deps)."],
  "counts": {
    "added": 3, "removed": 1, "body_changed": 4, "identifiers_changed": 0,
    "references_updated": 0, "reordered": 0, "moved": 1
  },
  "changes": [
    {"address": "src/a.py:f", "from": null, "kind": "function", "change": "body_changed", "guess": null}
  ],
  "code": [
    {"lines": [
      {"mark": "kept", "a": 4, "b": 4, "text": "def f(total):"},
      {"mark": "removed", "a": 5, "text": "    return total"},
      {"mark": "added", "b": 5, "text": "    return total + 1"}
    ], "folds": []}
  ],
  "size": [640, 480],
  "districts": [
    {"path": "", "at": [0, 0, 640, 480], "files": 212, "definitions": 3050, "changes": 9}
  ],
  "blocks": [
    {"path": "src/a.py", "address": "src/a.py", "drawn": "present", "now": null,
     "at": [2, 2, 14, 9], "language": "python", "shape": "<64 hex characters>",
     "change": null, "definitions": 12, "changes": 2, "loud": 1, "reach": null}
  ],
  "buildings": [
    {"address": "src/a.py:f", "drawn": "present", "now": null, "at": [3, 3, 2, 2],
     "lot": false, "kind": "function", "shape": "<64 hex characters>", "change": "body_changed"}
  ],
  "reach": null,
  "lines": null
}
```

The keys, in this order (the example is shortened: its counts, sentences and changes do
not add up):

- `version`: 1.
- `from`, `to`: the two revisions as an answer names them: the full id of the commit, or
  `WORKTREE`.
- `from_given`, `to_given`: the two revisions as the command was given them (`HEAD~1`, a
  branch, a tag, or `WORKTREE`), written as they were typed. With no revision given they
  are `HEAD` and `WORKTREE`.
- `within`: the `PATH`, from the root of the repository, or `null` when no `PATH` was given; a
  `PATH` that is the root is as none.
- `complete`: false when `files_not_read` is above 0 or, at the working folder, `held` or
  `broken` is not empty; else true. A guess does not make the description incomplete.
- `files`: how many files `changed` read under the path at either revision, each once,
  and one more for each file that holds an item's address and is not under the path
  (an item that crossed the edge of the path); a file whose path changed between the
  revisions is counted once: one for each old path of a file whose own definition is
  carried to its own definition at a new path (the old path is no file at `B`, the new
  path none at `A`) is taken off, and under a path only an old path under it.
- `files_not_read`: as in `changed`.
- `sentences`: see "The sentences" below.
- `notes`: see "The notes" below.
- `counts`: how many items there are of each of the seven kinds of `change`, always the
  seven, in the order shown.
- `changes`: the `answer` of `changed` for the same revisions and path, unchanged:
  the same items with the same keys, in the same order.
- `code`: the code of each item of `changes`, one entry for each, in the same order; see
  "The code" below. The key is absent from a description that carries no code: with
  `--no-code`.
- `size`: `[width, height]` of the whole map.
- `districts`: every directory that holds something drawn, the root (`""`) first, the
  others in the byte order of their paths. `path`; `at`, its rectangle; `files`, how
  many blocks drawn present or removed lie under it at any depth; `definitions` and
  `changes`, the sums of those two counts of the blocks there.
- `blocks`: one for each module drawn, by `path`, a present one before an outline at the
  same path. `path` and `address` are the module's address, which is its file's path.
  `drawn`, `now`, `at`, `change`: see below. `language`: the module's language, read at
  `B` for a present block and at `A` for the others (empty when neither end gives it).
  `shape`: the 64 hex characters of its shape, as in `defs`. `definitions`: how many
  things drawn in the block are present or removed, the module included (outlines of a
  place at `A` are not counted); `changes`: how many of them carry a `change`; `loud`:
  how many of them carry `added`, `removed`, `body_changed` or `identifiers_changed`.
  `reach`: `null` unless `--deps` was given; with it, for a present block, `known` or
  `not_known`, and `null` for an outline.
- `buildings`: one for each other definition drawn, by `address`, a present one before an
  outline at the same address. `kind`: as in `defs`, at the end it is drawn from.
  `shape`: as for a block. `lot`: true for a definition that holds another thing drawn
  (a class with members drawn inside it), false for one that holds nothing. `drawn`, `now`,
  `at`, `change`: see below.
- `reach`: `null` unless `--deps` was given; see "Reach" below.
- `lines`: `null` unless `--deps` was given; see "Lines" below.
- `base`, `held`, `broken`: only in a description of the working folder, after every other
  key, as in every answer about the folder (see "The working folder").

In a block and a building:

- `at` is `[x, y, width, height]`, in whole units from the top left of the map, counted
  from the map's own corner, not from the thing that holds it. Two rectangles that only
  share an edge do not overlap.
- `drawn` is one of four words. `present`: a definition of `B`. `removed`: a definition of
  `A` that nothing continues, drawn as an outline where it stood. `was`: the place at `A`
  of a definition listed with a `from`, drawn as an outline joined to where it is now.
  `carried`: the place at `A` of a definition that went with what holds it, drawn as an
  outline that holds another, with no join. A file or a class that moved is drawn once
  present, and once as `was` or `carried`.
- `now` is, for `was` and `carried`, the address at `B` of the definition it was, when it
  has one; else `null`.
- `change` is the `change` of the item of `changed` the thing is drawn for: a present
  thing carries the item at its address (the first, in the order of `changes`, when two
  items share an address, a removal not counting), a `removed` thing carries its removal
  (`removed`), and every other thing carries `null`. A thing drawn as `was` or `carried`
  carries no change. Every address of an item of `changes` is carried by one
  present thing, or by one `removed` thing for a removal, and nothing else carries a change;
  of several items at one address, only the first (a removal not counting) is carried.

### What is drawn

1. A definition of `A` at address `X` is continued in place when `X` is an address of
   `B`, no item removes or adds `X` (an item whose `from` differs from its `address` adds
   its `address`), and `X` is on neither side of a pair of definitions whose address
   differs between the ends, listed or not. Its address now is `X`; a definition of `A` on
   the first side of such a pair has the second side as its address now; any other has
   none.
2. Present: every definition of `B` in a file under the path (all of them when there is
   no path), and, whatever its file, every definition of `B` that an item names as its
   `address`, with every definition that holds it.
3. Removed: the definition of `A` at the address of each item whose `change` is `removed`.
4. Was: for each item whose `from` differs from its `address`, the definition of `A` at
   `from`, unless it went with what holds it: it is not a module, the definition that
   holds it at `A` has as its address now the address of the definition that holds the
   item's definition at `B`, and its own name within that holder is the same at both ends.
   Its `now` is the item's `address`.
5. An outline stands in the definition that holds it at `A`. When that one is continued in
   place, the outline stands in the present thing, which is then drawn whatever its file,
   with every definition that holds it. When that one is itself removed or a place at `A`,
   the outline stands in it. Otherwise that definition is drawn as `carried`, and the
   rule is asked again for it. A module stands in the directory of its path.
6. Two things may have one address, one present and one an outline; they are two things.

### Sizes and places

All arithmetic is in whole numbers; no floating point takes part.

1. A definition that holds nothing drawn is a square. Its side is the smallest whole number
   of 1 or more with `16 × side × side` at least its `size` (as in `defs`), and at most 12:
   a size of 1 to 16 has side 1, 17 to 64 side 2, 65 to 144 side 3, 145 to 256 side 4,
   and a size over 1,936 side 12. A module that holds nothing is that square with a border
   of 1 on every side.
2. Rectangles are packed in the order given. With `gap`, the target width is the larger of
   the widest rectangle and the ceiling of the square root of the sum of `(w + gap) ×
   (h + gap)`, the root found without floating point. Rectangles go left to right, `gap`
   apart; when the next would end past the target and its row is not empty, a new row
   starts under the tallest of the row before, `gap` lower. The result is the offset of
   each rectangle, the width of the widest row and the height of all rows.
3. A thing that holds others is the packing of them plus a border on every side: a lot,
   border 1 and gap 1; a block, border 1 and gap 1; a district, border 2 and gap 2; the
   root, border 0 and gap 2.
4. The order: in a district, its directories by name, then its files by name; in a block
   or a lot, by own name, ordinal kept. A present thing comes before an outline of the
   same name. Names compare by bytes.
5. An outline (`was` or `carried`) is at least as wide and as high as the definition at its
   `now` is when only present things are placed; a `was` that holds nothing is exactly
   that size. A `removed` thing that holds nothing is sized by rule 1 from its own `size` at `A`.

### The sentences

`sentences` says the change in plain words, in this order, each one only when it applies.
Every number in a sentence is a count of what is under it: `changes`, the two counts of
files, and `reach`. Where a count is 1 the wording in brackets is used. No sentence is
written by the page.

- `K files could not be read, so what changed in them is not shown.` (`1 file could not
  be read, so what changed in it is not shown.`), when `files_not_read` plus the paths in
  `broken` is `K` above 0.
- `H files have a syntax error and are shown as they were at the last commit.` (`1 file
  has a syntax error and is shown as it was at the last commit.`), when `held` has `H`
  paths above 0.
- With no item, `Nothing differs in the code.` and no sentence after it.
- `N definitions (functions, classes and the like) differ, in F of T files.` (`1 definition
  (a function, a class or the like) differs, in 1 of T files.`): `N` is the number of
  items, `F` the number of files that hold the item's addresses (the file of a removal
  is its file at `A`; a file whose path changed counts once, at its new path, as for
  `files`), `T` the description's `files`. When `T` is 1 the end is `in the only file.`
  (`1 definition (a function, a class or the like) differs, in the only file.`).
- One sentence of the clauses whose count is not 0, in this order, joined by `, ` and the
  last by ` and `: `A were added` (`1 was added`), `R were removed` (`1 was removed`),
  `C were changed` (`1 was changed`), where `C` is the number of `body_changed` and
  `identifiers_changed` together.
- Likewise: `M were moved or renamed with nothing else changed` (`1 was moved or renamed
  with nothing else changed`), `U only had names updated` (`1 only had names updated`),
  `O had their parts put in another order` (`1 had its parts put in another order`).
- By folder, the folder being the directory of an item's file, written as its path, and
  `the top folder` for the root; folders are in the order of their count, most first, then
  by path: in one, `All of it is in D.`; in two, `It is in two folders: D1 (n1) and D2
  (n2).`; in three or more, `The folders with the most are D1 (n1), D2 (n2) and D3
  (n3).`
- With `--deps` and at least one item, the sentences of the reach below.

### The code

`code` holds, for each item of `changes`, the lines of the definition it names, cut from
its file at the revision named. Each entry is `{"lines": [...], "folds": [...]}`;
`folds` names the lines the page shows folded (see below). A line is
`{"mark": ..., "a": ..., "b": ..., "text": ...}`, where `mark`, `a` and `b` are left out
when they have no value.

- A definition's text is the bytes of its file from where it begins to where it ends,
  read as UTF-8 (bytes that are not valid UTF-8 are written as the replacement
  character; a run of them may give a single one, not one for each byte). Its first line
  keeps its indentation: when only spaces and tabs stand before the definition on its
  first line, they are part of its text. Nothing else outside its bytes is.
- Its lines are that text cut at every line feed; a carriage return stays in its line,
  and a last line with no line feed is a line. A line feed that ends the text ends its
  last line and starts none: a definition whose text ends in a line feed has no empty
  line after it (one that ends in two has one empty last line). The lines joined by a
  line feed, with the final line feed put back when the text ends in one, are the text.
  The first line has the number of the definition's first line in its file, and each
  next one more. A final line feed at one end and not at the other marks no line.
- Its own lines are its lines less those of a definition it holds directly (one whose
  parent is it): of such a definition, every line after its first, up to its last, is left
  out, unless that line is the first line of another definition it holds directly. A
  class's entry shows the first line of each of its members, and not their bodies; the
  members' own entries show those.
- Which text: for `removed`, the definition at `address` at `A`. For `body_changed`,
  `identifiers_changed` and `references_updated`, the definition at `from` at `A` (at
  `address` when `from` is `null`) and the one at `address` at `B`, compared. For
  `added`, `moved`, `reordered` and any other change, the definition at `address` at `B`.
- One text: each own line in order, with `b` its number at `B` (`a` its number at `A`
  for `removed`), and no `mark`.
- Two texts: the own lines of the two ends compared, line by line, as a whole line
  compares. A line kept at both ends has `"mark": "kept"`, `a` and `b`; a removed line
  `"mark": "removed"` and `a`; an added line `"mark": "added"` and `b`. Where lines were
  replaced, the removed come before the added. The lines with `b` are the own lines at
  `B`, in order; the lines with `a`, those at `A`. The same two texts are always compared
  the same way. The comparison is bounded: the lines the two ends begin with in common
  are set aside, then those they end with in common among the lines left; when the lines
  left at the two ends are more than 20,000 together, they are not compared line by
  line: the lines in common at the head are kept, every line left at `A` is removed and
  every line left at `B` added, and the lines in common at the tail are kept.
- `folds`: the runs of `lines` the page shows as one line each, every other line shown
  as it is. A fold is `[first, after]`: the index in `lines` of its first line and the
  index after its last. The folds are in order and none touches another; `lines` still
  holds every line. An entry of 60 lines or fewer (removed and added lines counted
  together) has none. Of a longer one: of one text, the first 40 lines and the last 10
  stay and the lines between them are one fold. Of two texts, a kept line stays when it
  is one of the first 3 lines, or when a removed or added line is 3 lines or fewer from
  it in the order of `lines`; each run of 5 or more kept lines that do not stay is a
  fold, and a shorter run is shown. Two texts with no line removed or added are folded
  as one text is.

A method added, of one text:

```json
{"lines": [
  {"b": 4, "text": "    def open(self):"},
  {"b": 5, "text": "        return 1"}
], "folds": []}
```

Its body changed, of two texts:

```json
{"lines": [
  {"mark": "kept", "a": 4, "b": 4, "text": "    def open(self):"},
  {"mark": "removed", "a": 5, "text": "        return 1"},
  {"mark": "added", "b": 5, "text": "        return 7"}
], "folds": []}
```

### Reach

Without `--deps`, `reach` is `null`, no dependency half is asked and no indexer runs. With
it, what uses what changed is asked as `diff` asks it, from the same store and with the
same indexer; between two commits, `basis` is `meaning`, and from `HEAD` to the working
folder it is `uses_at_head` (see "From HEAD to the working folder" under `diff`). A half
that cannot be had fails the command, as it fails `diff`, before any file is written: exit
code 1, with `diff`'s message and the advice ending `leave out --deps` (a language with no
indexer does not fail it: its files are `not_known`). To the working folder from a commit
other than the one the folder is based on (HEAD's), `--deps` is refused before anything is
asked, exit code 1: `leyline: --deps at the working folder is answered only from HEAD`.

`reach` is an object with these keys, in this order:

```json
"reach": {
  "basis": "meaning",
  "total": 3,
  "elsewhere": 0,
  "causes": [
    {"cause": "src/a.py:f", "definitions": ["src/b.py:g", "src/c.py:h"],
     "direct": ["src/b.py:g"], "direct_elsewhere": 0,
     "through": ["src/a.py:f", "src/b.py:g"]}
  ],
  "unattributed": [],
  "cannot_speak_for": [],
  "not_known": [],
  "languages": [
    {"language": "python", "status": "ok", "reason": null, "names": 480, "unresolved": 12,
     "not_covered": []}
  ],
  "inputs_changed": []
}
```

- `basis`: `meaning` or `uses_at_head`.
- `total`: how many definitions are kept under a cause or in `unattributed`, each counted
  once. `elsewhere`: how many of the definitions reached are not kept, each once; it is
  always 0 without a `PATH`, where everything reached is drawn.
- `causes`: each cause of `diff`'s `through_dependency`, in its order, with the addresses
  under it, as `diff` gives them (at `B`), kept when a present thing is drawn at the
  address. `direct`: those of `definitions` that `diff` marks `direct` under the cause
  (they use it themselves, not only through others), in the same order.
  `direct_elsewhere`: how many of the definitions `diff` marks `direct` under the cause
  are not kept; always 0 without a `PATH`. `through`, the last key of a cause: one entry
  for each entry of `definitions`, in the same order, the address of the definition it
  was reached through (at `B`; at the working folder, the folder's address), or `null`
  where there is none or where that one is not drawn present (its chain leaves what is
  drawn). It is the definition before it in the walk that put it under the cause: that
  walk goes out from the cause one step at a time, and each definition first reached at a
  step has before it a definition of the step before that it uses and that the walk
  passes through, of several the one whose address is the smaller, by bytes (at the
  working folder, the addresses compared are HEAD's). So a `direct` one has the cause,
  and following `through` from any definition, while each is drawn, arrives at the cause
  through definitions listed under it. A module is never a step: it can be reached, but
  nothing is reached through it. A step between two parts of one definition is kept,
  such as a setter whose decorator names the getter: listed under the getter, the setter
  has `through` the getter. It is the one step that is no row of `lines` (see "Lines").
  The walk is the one that finds `definitions`, so the chain is a shortest one among
  them; it can be longer than the one `reach A B` gives, which has none of the walk's
  limits. A cause is listed when
  it keeps a definition or `direct_elsewhere` is above 0; a cause whose only users are
  not kept and use it only through others is left out. `unattributed`: likewise, those of
  `through_dependency.unattributed`. `cannot_speak_for`: likewise for what the answer
  cannot speak for at the working folder; `[]` between two commits.
- `not_known`: the paths, sorted, of the present blocks of which the engine cannot tell what
  uses them: a block whose language has no entry in `languages`, or an entry whose
  `status` is neither `ok` nor `head`, or whose `not_covered` holds its path. Each present
  block's `reach` says which kind it is.
- `languages`: one entry for each language of `diff`'s `dependency_half`, in its order:
  `language`, `status`, `reason`, `names` and `unresolved` as there; `not_covered` is the
  paths of its `files_not_covered` (`files_not_covered_from` at the working folder), `[]`
  when none is given.
- `inputs_changed`: as in `diff`'s answer from `HEAD` to the working folder; `[]` between
  two commits.

The sentences of the reach come after the others, only when some item is listed:

- `T other definitions use what changed, directly or through others.` (`1 other definition
  uses what changed, directly or through others.`), or, when `T` is 0, `The engine found no
  other definition that uses what changed.` `T` is `total`. This sentence, and the one of
  `elsewhere` that follows, are written only when the dependency half was had for at least
  one language, that is, when some entry of `languages` has a `status` of `ok` or `head`;
  when none has, the engine never looked for what uses what changed, and both are left
  out (the sentences of `not_known` and `cannot_speak_for` are written as below, and
  `total` and `elsewhere` are as they are).
- When `elsewhere` is `E` above 0: `E more are outside W.` (`1 more is outside W.`), `W` the
  `within`.
- When `not_known` has `K` paths above 0: `For K files the engine cannot tell what uses
  them.` (`For 1 file the engine cannot tell what uses it.`)
- When `cannot_speak_for` has `S` definitions above 0: `For S definitions edited here the
  engine cannot tell what they now use.` (`For 1 definition edited here the engine cannot
  tell what it now uses.`)

### Lines

Without `--deps`, `lines` is `null`, as `reach` is, and it is `null` only then: with
`--deps`, between two commits and at the working folder, it is an object. It says which
definitions use which, as the engine settled it: every line between two things drawn,
the sums of those lines between files and between areas, and what could not be
followed. The page draws what it is given. It adds no two numbers and works out no
line, sum or chain: every sum it shows is written here.

A line goes from one definition to another. It is there when a name written in the
first was settled to the second, and it counts those names by their kind. The
definition a name is written in is the innermost one that holds it, so code at the top
of a file is its module's, and its lines start at the block. Each name has one kind,
read from the syntax where it is written; the first of these that holds decides:

- `import`: the name is inside an import line (a node that binds names). It names what
  the index says there: a definition of the tree (not the members a class has
  unwritten, below), or the file of a module of the tree. A star import names its
  module and nothing more; the second name of `f as g` names nothing; in a file the
  indexer was not shown, an import line names nothing.
- `call`: the name is what a call calls, as the language's data says. For Python that is
  `calls.scm`: the name called, or the last name of a dotted one (`g` in `m.g()`).
- `inherits`: the name is the one a base of a class designates, as the `bases` query of
  the language's `deps.toml` gives it. In `class A(make())` the name `make` is a `call`,
  and `A` has no `inherits` line to it.
- `other`: settled to a definition of the tree, and none of the above.

A language whose data says nothing of calls and bases has only `import` and `other`.

- **`uses`** is `call` plus `inherits` plus `other`. An import is a line and not a use:
  it is never added to the others (a file that imports a name and calls it would be
  counted twice), and it is in no answer of `users`, `uses` or `reach`, and in no reach
  of a change.
- **`implied`**: a name that names a class is also settled to the members the class has
  without their being written where it is named (for Python, `__init__` and `__new__`).
  Such a name counts 1 as `implied` on the line to the member, and under no kind. So a
  line can carry only `implied`. `implied` is in no `uses` and in no sum.
- A name settled to several definitions gives a line to each.
- There is no line from a definition to itself, nor between two parts of one
  definition: two addresses that are the same once the ordinal (`#` and digits at the
  end) is taken off, such as a property and its setter. So a step of a chain between
  two parts of one definition (see `through` in "Reach") is no row; every other step of
  a chain is one.
- A name that was not followed gives no line. It is counted on its definition in
  `unfollowed`: a name the index says nothing at, one whose every definition was turned
  away, and one whose definition was not read. A name of something outside the
  repository is neither a line nor counted.
- So, taking each end's address with the ordinals off and leaving out the lines from
  the definition's own parts, the lines into a definition (into any of its parts) whose
  own `uses` is above 0 start at exactly the definitions of the `answer` of `users` for
  it, itself left out, and those whose own `uses` is 0 and whose `implied` is above 0 at
  exactly those of its `implied`.

Between two commits the lines are the later commit's: the lines of `B`'s table
of names (see [`store.md`](store.md)), as the reach is worked out at `B`. The table is
`B`'s own, with nothing left out by request, so a file that `diff` leaves out of `B`'s
half only to match `A` (see `diff`) keeps its rows: they are settled uses of `B`. Its
block may still be `not_known`, since the reach needs both ends. At the working folder,
HEAD's, as the reach is (`uses_at_head`): no indexer runs on the folder. Each end of a
line of HEAD is written at the definition's address in the folder, the new one when the
folder renamed or moved it, and a line with an end the folder removed is left out and
not counted in `left_out`. The
lines are worked out from the kept table at each answer; they are not stored.

`lines` is an object with these keys, in this order:

- `between`: a row `[from, to, uses, call, inherits, other, import, implied]` for each
  line both of whose ends are present things drawn, sorted by `from`, then `to`.
- `files`: a row `[from, to, uses, call, inherits, other, import]` for each pair of
  blocks, numbered as in `blocks`: the sum of the rows of `between` from a thing in the
  first to a thing in the second, column by column. No row for a block to itself, and
  none whose numbers are all 0. Sorted by `from`, then `to`.
- `areas`: a row `[from kind, from, to kind, to, uses, call, inherits, other, import]`.
  For a row of `between` whose ends are in two blocks, take the innermost district that
  holds both, and in it the two things directly inside it that hold the ends: each a
  district (kind 0, numbered as in `districts`) or a block (kind 1, numbered as in
  `blocks`). `areas` has the sum for each such pair where at least one is a district; a
  pair of two blocks is already in `files`. So two folders side by side in one folder
  have a sum; two folders that are not side by side have none of their own, and their
  parents' holds them. When the district on one side is not drawn, the pair has no row:
  the line is still in `between` and `files`, and `left_out` does not count it. No row
  whose numbers are all 0. Sorted by the four numbers.
- `left_out`: how many lines have an end that is not a present thing drawn. With a
  `PATH`, these are the lines that leave what is drawn.
- `unfollowed`: `[thing, count]` for each present thing drawn with names not followed,
  sorted by thing.
- `not_certain`: at the working folder, the things whose lines out are HEAD's and may
  have changed; `[]` between two commits. Sorted.
- `not_yet`: the things whose uses are not known, so that they have no lines out. Sorted.

A thing is named by its number: its place in `blocks` followed by `buildings`, from 0,
outlines counted (the number the page gives it). Only a present thing drawn is ever
named: an outline (`removed`, `was` or `carried`) has no lines, and a row, a count or a
mark of a thing that is not drawn present is not written. Every row of `files` and
`areas` is the sum of the rows of `between` under it, column by column, and in every row
`uses` is `call` plus `inherits` plus `other`.

`not_certain`, at the working folder: a definition that starts at least one row and that
the folder changed (the diff gives it as `body_changed` or `identifiers_changed`), or
that the reach lists in `cannot_speak_for`. So every definition of a file that does not
parse in the folder is there when it starts a row, since the reach cannot speak for any
of them, and so is one the folder did not touch that writes the name of a definition the
folder added, since the reach lists it in `cannot_speak_for`. The lines of a definition
named are drawn all the same: they are HEAD's. A changed definition that starts no row
is not named.

`not_yet` holds three kinds of thing. In each, what the thing uses is not known; it is
not a thing that uses nothing.

- At the working folder, a definition the folder added, in a language whose table of
  names was had at HEAD: it has no lines out until it is committed. An added definition
  of a language with no table is not there: its block is `not_known`, as every block of
  its language is.
- Between two commits and at the working folder, every present thing of a file the
  table did not cover (the indexer did not analyse it; its block is `not_known`). No
  row starts in such a file, and none of its things is in `unfollowed`.
- Between two commits, every present thing of a language whose table could not be had
  at `B`, though its half there was had. The command does not fail for it: the reach
  stands, and stderr has one line, `LANGUAGE` the language and `REV` the later revision
  as typed: `leyline: the lines between definitions cannot be worked out for LANGUAGE at
  REV: REASON. What its files use is not known; the rest is drawn.` A failure of the
  store or of the repository still fails the command. The live city writes no such
  line.

`unfollowed` at the working folder is HEAD's, at the folder's addresses, with the
definitions the folder removed left out: it is not worked out again from the folder's
text. A block whose language has no dependency half, or no indexer, is `not_known`, as
in `reach`; it has no rows and nothing in `not_yet`.

In the description as the commands write it (`--json`, `city.json` and the live city's
answer), a row, a list that is an item of a list inside `lines`, is written on one line,
its numbers separated by a comma and a space. Everything else is indented by two spaces,
as in every answer: so `not_certain` and `not_yet` have a number on each line. The page
carries the description without any indentation.

An example: a tree of two files, `a.py`:

```python
class Base:
    def __init__(self):
        pass

def f():
    return 1
```

and `b.py`:

```python
from a import Base, f

class Sub(Base):
    def run(self):
        f()
        return f

def make():
    g()
    return Base()
```

committed, then committed again with `return 2` added to `f`. The index settles the `a`
of line 1 to the module `a.py`, each `Base` and each `f` of `b.py` to the definition of
that name, and `g` to nothing; each `self` is a local. Its things are `a.py` 0, `b.py` 1,
`a.py:Base` 2, `a.py:Base.__init__` 3, `a.py:f` 4, `b.py:Sub` 5, `b.py:Sub.run` 6 and
`b.py:make` 7. `leyline city HEAD~1 HEAD --deps --json` writes:

```json
"lines": {
  "between": [
    [1, 0, 0, 0, 0, 0, 1, 0],
    [1, 2, 0, 0, 0, 0, 1, 0],
    [1, 4, 0, 0, 0, 0, 1, 0],
    [5, 2, 1, 0, 1, 0, 0, 0],
    [5, 3, 0, 0, 0, 0, 0, 1],
    [6, 4, 2, 1, 0, 1, 0, 0],
    [7, 2, 1, 1, 0, 0, 0, 0],
    [7, 3, 0, 0, 0, 0, 0, 1]
  ],
  "files": [
    [1, 0, 4, 2, 1, 1, 3]
  ],
  "areas": [],
  "left_out": 0,
  "unfollowed": [
    [7, 1]
  ],
  "not_certain": [],
  "not_yet": []
}
```

- The import line of `b.py` is its module's: one `import` each to the module `a.py`, to
  `Base` and to `f` (the first three rows).
- `Sub` inherits `Base` (1 `inherits`), and the same name reaches its `__init__` (1
  `implied`).
- `Sub.run` calls `f` and names it once more in `return f`: 1 `call`, 1 `other`, 2
  `uses`.
- `make` calls `Base` (1 `call`), and the same name reaches its `__init__` (1
  `implied`); the `g` it calls is not followed, and counts 1 in `unfollowed`.
- `files` is the sum of the eight rows, all from `b.py` to `a.py`: 4 `uses`, 2 `call`, 1
  `inherits`, 1 `other`, 3 `import`. The two files are in one folder, so `areas` is
  empty.

### The notes

`notes` says, in plain words, how far the sentences and the map can be trusted, in this
order, each one only when it applies. A count of 1 uses the wording in brackets.

1. With no reach (`reach` is `null`): `What this change reaches was not asked for
   (--deps).`, the only note about the reach.
2. For each entry of `reach.languages`, in its order, `L` its `language`:
   - `status` is `ok`, `names` is `N` and `unresolved` is `U` above 0: `L: U of N names could
     not be followed to a definition here. A use made through one of them is not counted.`
     With `U` of 0, or either number absent: no note.
   - `status` is `head`: `L: uses are followed as they stood at the last commit, not in the
     edited files.`
   - any other `status`: `L: what uses these files is not known (R).`, `R` the `reason`, or
     the `status` when there is no reason.
3. When `reach.inputs_changed` has `K` paths above 0: `K files the indexer reads were
   edited, so names it settles may have moved.` (`1 file the indexer reads was edited, so
   names it settles may have moved.`)
4. With `--no-code` (the description has no `code`), last, whatever came before: `The
   code was left out (--no-code).`

A reason is written as it is. No note is written by the page.

### Watching

`leyline city --watch [PATH]` keeps running: it follows the working folder against HEAD
and serves, on this machine, a page and the description that `leyline city --json` would
print for the folder as it stands (`HEAD WORKTREE`, with `PATH` when one is given). It
takes no revision: a lone argument after `--watch` is the `PATH`. Revisions, a `PATH` of
its own, `--out` and `--json` are refused with `--watch`, and `--port` without it (exit
code 2, as for any arguments that cannot be parsed). `--deps`, `--indexer-budget`,
`--no-code` and `--code-limit` are as for `city`, and so are the options every command
takes. A repository that cannot be opened, or an option refused, fails as `city` fails,
before anything is printed on stdout; so does a working folder that cannot be watched,
exit code 1, `leyline: cannot watch the working folder: REASON`, and a port that cannot be
listened on, exit code 1, `leyline: cannot listen on 127.0.0.1:PORT: REASON`. A `PATH`
that matches no file, or that lies outside the repository, is not refused when the command
starts: the address is printed, each answer fails with the message `city` gives for that
`PATH` (see below for a failed answer), the page says `the last answer could not be made:
` with that message, and an answer is made once a file under the `PATH` is read.

- `--port PORT`: the port to listen on; a free one when it is not given. The command
  listens on the loopback address `127.0.0.1` only; there is no option to listen
  elsewhere.

Stdout is one line, written and flushed before the first answer is begun, and nothing
after it: the address to open, `http://127.0.0.1:PORT/?t=TOKEN`. `TOKEN` is 32 lowercase
hexadecimal digits from the system's randomness, made for this run. Stderr has the
engine's message for each answer that could not be made, the line `leyline: cannot watch
PATH: REASON` once, for the first watch that could not be made, and with `--deps` the
indexer's two lines (below); nothing else, unless the command itself fails or ends on its
own (below). A failure inside the engine that is caught, said as `leyline: the engine
panicked: ...` when it happens while an answer is made (the command goes on) and as
`leyline: no longer following: the engine panicked: ...` when it happens outside one (the
command ends), also leaves Rust's own panic line there, before that message. The lines
the other commands write as they work (`indexed history: ...`, `working folder: ...`,
`running ... on ...`) are not written. The command writes no page and no description:
nothing is written in the working folder, unless `--store` puts the store there, and the
only files written are the store's and, with `--deps`, the dependency half's, as for
`city`.

What counts as a change is what a watch of these places hears: the directories the last
reading of the folder looked in, each without its subdirectories (those the engine's walk
entered, and those on the way to a file of HEAD that the reading read where the walk does
not go, such as a file committed under an ignored directory); and, whatever the walk
found, the root of the working tree and git's `info` directory, each without its
subdirectories, this worktree's `HEAD`, the shared `packed-refs`, everything under the
shared `refs`, and the engine's ignore file. So an edit to a file the engine reads, a file
added or removed beside one, an edit to an ignore file, a commit and a checkout are each a
change. Before the first reading, and after a reading that failed, every change under the
working tree counts. When a reading looks in a directory that was not watched, the folder
is read again without waiting for an event, since the directory may have changed between
the walk and its watch.

Not heard: a build that writes into an ignored directory that holds no committed file;
staging (the events of git's index do not count); the reading of a file, or its time of
access; the lock files git writes in its directories; git's global excludes file, which
lies outside the repository. The engine's own files are not heard: the store and the files
SQLite keeps beside it, the dependency file and those beside it, and what the dependency
half makes for a tree in its directory (the export and scratch directories of an indexer
run, the tree's lock and the file of its errors), so that a store kept in the working
folder gives no answer of its own. What the dependency half makes for a tree is not read
either: a reading passes over an entry of that directory with such a name that is not in
the base.

Where the system's backend watches a tree natively (FSEvents, on macOS; and the backend of
Windows, under which a directory cannot be renamed while a directory under it holds a
watch of its own), the working tree is watched once with its subdirectories and an event
counts only when a watch of the places above would have heard it; elsewhere each of those
directories is watched on its own. When the system's limit on watches refuses a directory
that a good reading looked in, a change there could not be heard, and the command ends:
it stops as at an interrupt (below), so that the streams end and the page says `no longer
following: the command has stopped`, writes `leyline: cannot watch the working folder: the
system's limit on watches was reached with N directories watched`, `N` about the number of
places it then watches, and exits with code 1. (Through kqueue the limit met is the
system's limit on open files.) A refusal of the watch of the whole working tree
after a reading that failed does not end it: the state, `failed`, already says the page
is not current; the next good reading that meets the limit ends it. The first watch that
cannot be made for another reason, or for the limit when the command starts or after a
reading that failed, is said on stderr, and the command goes on; a directory that is gone
is passed over without a word. Where directories are watched one by one through kqueue
(some BSDs; not Linux, macOS or Windows), an edit in place to a file that is already
there is not heard: a file saved by writing another and renaming it over the first is.

The first answer is begun at once. After that, an answer is made only when something that
counts is heard, after a reading has looked in a directory that was not watched, or, with
`--deps`, when the reach comes in or fails for HEAD's commit; never on a timer. After a
change the command waits until nothing more that counts has been heard for a quiet time of
200 milliseconds, or until 2 seconds have passed since the first thing heard, whichever
comes first, so that a file written without pause (a log, a database beside the code) does
not hold an answer back: while such writing goes on the folder is read every 2 seconds or
so, and the state is `working` for the length of each reading, though no answer is made
when nothing that counts has changed. Then it reads the repository and the folder
afresh, opens the store afresh, and makes one answer. What is heard while an answer is made asks for exactly
one more, made when that one is done, of the folder as it then stands: answers never pile
up behind a burst of saves. When the reading's HEAD, the folder's changes, the files held
and broken, the files not read (with why), the files cleared and the bytes of the engine's
ignore file are those of the last answer made, and that answer was made without the reach
and no answer has failed since, no answer is made, and the current one stays. An answer
whose bytes are those of the current one is that answer still: it keeps its number and its
time. The time from a save to its answer is the quiet time and the time the answer takes
to make: on httpx, in a release build, about 350 milliseconds on the one machine it was
measured on, and about 3 seconds on Django. On httpx, fifty new files written at once by
one loop gave one answer.

The server answers each request on a thread of its own, so a client that reads slowly
holds up no other. A request is refused, checked in this order: a `Host` that is not
exactly `127.0.0.1:PORT`, 403; an `Origin` that is not `http://127.0.0.1:PORT`, 403 (a
request without `Origin` passes this check); a method that is not `GET`, 405; a `t` in the
query that is missing or is not the token, 403; a path that is none of the four below,
404. A refusal has an empty body. Every response carries `Cache-Control: no-store`,
`Referrer-Policy: no-referrer` and `X-Content-Type-Options: nosniff`, and none carries a
header that lets another origin read it. The page, and no other response, also carries
`Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src
'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action
'none'`: it runs only its own script and style, connects only to its own origin, and may
not be framed.

- `GET /?t=TOKEN`: 200, `text/html; charset=utf-8`: the live page (below).
- `GET /answer?t=TOKEN`: 200, `application/json`: the current answer, the bytes that
  `leyline city --json` writes on stdout, with the header `Leyline-Answer: N`, `N` its
  number. 404 with an empty body while no answer has been made.
- `GET /state?t=TOKEN`: 200, `application/json`: the message (below) and a newline.
- `GET /events?t=TOKEN`: 200, `text/event-stream`, `Connection: close`: `data: MESSAGE`
  and an empty line, at once and again after the message changes, each flushed: the
  message as it then stands, so that changes made between two writes reach the client as
  one. When the message has not changed for 15 seconds a comment is written, a line
  holding a colon and an empty line, so that the command learns when a client has gone; a
  client ignores it. The stream ends when the client goes or the command stops.

The message is one line of JSON with these keys, in this order:

```json
{"state":"first","number":null,"made":null,"reach":null,"reason":null,"error":null}
```

- `state`: `first` while the first answer is being worked out; `following` when the
  current answer is the folder's; `working` while a newer answer is being worked out and
  the current one is shown; `failed` when the last answer could not be made.
- `number`: the current answer's, counted from 1; `null` while none has been made. It
  stays that of the answer before when one fails.
- `made`: when the current answer was made, in whole seconds since 1970; `null` while none
  has been made.
- `reach`: `null` without `--deps`. With it: `in` when the current answer was made with
  the reach; `failed` when the reach could not be had for the commit the current answer
  stands on; else `working`.
- `reason`: for a reach that `failed`, the first line of the engine's message, without
  `leyline: `; else `null`.
- `error`: for a `state` of `failed`, the engine's message, as the command would print it;
  else `null`.

When an answer cannot be made (a file over its budget, the code over `--code-limit`, the
store busy too long), the command goes on: the current answer, if there is one, stays, the
message says `failed` with the engine's message, and the next change is tried as any
other. A failure is not said while the command is stopping. When the folder can no longer
be followed (the watch of the working folder has ended, or the engine failed outside an
answer), the command ends as at the system's limit on watches (above), with the line
`leyline: no longer following: REASON` and exit code 1.

The page served at `/` is the page `city` writes with no description in it and one more
piece of script, which only the server adds. It opens the stream (`events`), and fetches
the answer (`answer`) each time a message names a number it does not hold, one fetch at a
time, and draws it in place of the one it holds, keeping what is chosen, by address. It
keeps its zoom once the reader has moved or zoomed the view; until then, and for the first
answer, each answer is fitted to the window. It asks only its own origin, by relative
address, with its own query. A line at the top of its panel says the state, by these fixed
labels:

- `first`: `working out the first answer`;
- `following`: `following the folder`;
- `working`: `a newer answer is being worked out`;
- `failed`: `the last answer could not be made: ` and the `error`;
- when the stream fails: `no longer following: the command has stopped`. The browser opens
  the stream again by itself, and its next message is said.

With `--deps` a second line says the reach: `in`, `what the edits reach is shown`;
`working`, `what the edits reach is being worked out`; `failed`, `what the edits reach
could not be had: ` and the `reason`.

The page never says it is current when it is not: while the last message names an answer
the page does not hold, a state of `following` or `working` is said as `a newer answer is
being worked out` (as `working out the first answer` while it holds none), and the reach's
line is left as it was. One case remains: a command that is suspended (stopped by the
shell, not ended) sends nothing, and the page goes on showing its last state until the
command goes on. After a fetch that fails, the page keeps what it shows, goes on
saying that a newer answer is being worked out, and fetches again only at a later message.
A browser opens about six connections to one host at a time, and each open tab holds one
for its stream: with many tabs open on the same address a tab's fetch can wait, so keep to
a few.

The page `city` writes to a file still needs no server and no network: the live part is
only in the page the server gives.

With `--deps`, the thread that makes the answers never runs the indexer. After the first
answer, another thread makes, for the commit the current answer stands on, an answer with
the reach, which runs the indexer when nothing is stored for that commit's tree. Until
that is in, the answers come without the reach, as `city` without `--deps` gives them,
with `reach` `working`; they go on coming for each edit while the indexer runs. Once the
reach is in for HEAD's commit, the answers carry it. Only that thread runs the indexer,
once for a commit: not again once the reach is in or has failed for it, and an edit does
not ask for another run, except after an answer that could not be made at all, with the
reach or without it, when the next reading asks for the reach again. A run is not cut
short because HEAD moved; the run for the new commit follows it. When the reach cannot be
had, `reach` is `failed` with the `reason`, the answers stay without it, and it is not
tried again for that commit: it is tried at the next commit. Each run writes two lines on
stderr: `indexer started: INDEXER on COMMIT` when it starts and `indexer ended: INDEXER on
COMMIT` when it has ended, `INDEXER` the indexer's name and `COMMIT` the first 12
hexadecimal digits of the commit.

On the first interrupt (`SIGINT`), and likewise on `SIGTERM` or `SIGHUP` (a terminal
closed), the command stops a run of the indexer, if one runs, lets the answer being made
finish, and ends with exit code 0, nothing more written on stdout. A second of these
signals ends it at once with exit code 130, and so does the first when the command is
already ending on its own. A hangup ends it also when it was started under `nohup`. On
Windows the same holds for the console's Ctrl-C and Ctrl-Break, which are its
interrupt; Windows has no `SIGTERM`, `SIGHUP` or `nohup`. A console that is closed, a
user who logs off and a system that shuts down are heard as an interrupt too, but
Windows itself ends the program as soon as it has been told, so the answer being made
may not finish.

## `leyline rename TARGET NEW [--dry-run] --json`

**This command writes in the working folder**, the one command that does. It renames
the definition `TARGET` to `NEW` and every reference to it that `HEAD`'s index settled,
or that the engine itself settled on it (a name brought by a star import, which the
index says nothing of), and lists what was not updated. `--dry-run` says what it would
do and writes nothing; `--json` writes the answer below in place of the text.

`TARGET` is an address or a name, found among `HEAD`'s definitions as `users` finds
its target (none or several exit with code 2 and `show`'s messages); every definition
with that address is one target. A function, a class, a constant or a method is
renamed; a method together with what it overrides and what overrides it. The edits are
taken from `HEAD`'s dependency half, which is needed as for `users`: the indexer runs
when nothing is stored, and the half is then stored in the dependency file. No history
is indexed and nothing is written into the lineage store.

The rename is refused (exit code 1, a message, nothing written) in the cases the
engine can name: among others, when a file to be edited differs from `HEAD` in the
working folder, is missing from it, or is a symbolic link or reached through one (a
working file whose bytes differ from `HEAD`'s only through a git filter or a
line-ending conversion differs from `HEAD`), when `NEW` is not an identifier or is
already the own name of another definition beside the target or bound where it is, or
when the family of a method cannot be worked out (a member implements a method outside
the repository, a class above a member names a base the engine cannot settle, or the
index relates a member to a symbol where the engine reads no definition, such as a
method of a class defined inside a function: each such symbol is named at its
`path:line`, or by its path alone in a file the engine does not read, one per line, up
to ten, then a line that says how many more there are).
Before anything is written, two checks run on `HEAD`'s files with the edits laid over
them: the edited text is read back by the engine's matcher, and the indexer runs on the
edited tree, whose index and graph must say what `HEAD`'s said, carried through the
edits. In the read back, each definition must continue the one at its own place, by a
sure link or a guess; a renamed definition must read as `renamed` and nothing more
than `references_updated` beside it, whichever way it was linked. A check that fails
exits with code 1, naming the places that failed, with nothing written. A rename that
passes both checks can still break the code: see "What the checks cannot see" below.

When both checks pass, and without `--dry-run`, each file that holds an edit is
written, all or none. Each is read again and must still be the bytes of `HEAD` the
edits were made from: a file changed since stops the write, naming it. Each new content
goes to a temporary file in the same directory, made readable and writable by its
owner alone and then given the file's mode; when all are written, every file is
compared with `HEAD`'s bytes once more, and only then is each moved into place. If a
move fails, the files already moved are put back, and the message says which file
failed and why, then `nothing written` when it was the first, or that the others were
put back, or which could not be. A path is never written through a symbolic link,
neither the file nor a directory on the way to it. A file with several hard links is
replaced by a new file under its name, and its other links keep the old content. No
temporary file is left. **It never touches** the index of git (nothing is staged),
commits, or any file that holds no edit. Since only files that were as committed are
written, `git restore` of those files undoes the rename.

```json
{
  "target": "billing/totals.py:net_total",
  "new": "total_due",
  "family": [],
  "edits": [
    { "address": "billing/report.py", "places": 1 },
    { "address": "billing/report.py:summary", "places": 1 },
    { "address": "billing/service.py:close_invoice", "places": 1 },
    { "address": "billing/totals.py:net_total", "places": 1 }
  ],
  "files": [
    { "path": "billing/report.py", "places": 2 },
    { "path": "billing/service.py", "places": 1 },
    { "path": "billing/totals.py", "places": 1 }
  ],
  "exports": [],
  "not_settled": [
    { "path": "billing/service.py", "line": 5, "definition": "billing/service.py:close_invoice",
      "text": "net_total", "reason": "unresolved" }
  ],
  "mentions": [ { "path": "docs/billing.md", "line": 3 } ],
  "files_not_read": [],
  "read_as_changed": ["billing/service.py:close_invoice"],
  "written": true
}
```

Every address is written without `#<digits>`. Every list is sorted by path, then by
line, and holds each item once; the same tree and the same request give the same bytes.

- `target`: the target's address. `new`: the new name.
- `family`: the address of each member of a method's family, sorted; `[]` when the
  target is no method.
- `edits`: one item for each definition that holds an edit, by `address`, with how many
  `places` it holds. An edit belongs to the innermost definition that holds it; one at
  a module's top level, to the module.
- `files`: one item for each file that holds an edit, by `path`, with its `places`.
- `exports`: each entry of an export list (for Python, `__all__`) that is an edit, with
  its `path` and `line` (from 1).
- `not_settled`, the first list of what was not updated: the places that write the old
  name, or, in uncommitted work, the old or the new name, and were not updated; a
  committed place that writes the new name is not listed, and neither is a place the
  command edited. Each item has `path`, `line`
  (from 1), `definition` (the address of the definition that holds the place), `text`
  (the name as written) and `reason`; a file listed whole has no `line` and no
  `definition`. `reason` is one of:
  - `unresolved`, `turned away`, `no definition read`, `on no name` or `file not
    covered`: a place `users` could not settle, with the reason `users` gives;
  - `the index gives the target here, under another text`: the index puts the target
    on a place whose text is not the old name, or on part of a longer name;
  - `the index gives the target here; the engine reads another definition`;
  - `a method of this name outside the family`: when the target is a method, each
    method of the files read whose own name is the old name and that is not in the
    family, at the line of its name, the method itself as `definition`. A call on a
    value that may be of either class is edited as the indexer attributes it, and the
    other class keeps the old name;
  - `not committed`: a name in a file of the language that holds no edit and differs
    from `HEAD`, or is new, in the working folder;
  - `not committed, and not parsed for a syntax error`: such a file, listed whole, that
    a syntax error keeps from being read and that holds the old or the new name.
- `mentions`, the second list: each line that holds the old name as a whole word that
  is no identifier: in strings and comments of the language's files, and anywhere in
  the other text files of `HEAD`'s tree (documents, configuration). Each item has
  `path` and `line`.
- `files_not_read`, the third list: the files that were not read, each with `path` and
  `reason`, one of:
  - `over the size limit of 1048576 bytes`;
  - `ignored`: a file of the language that the ignore file leaves out;
  - `a symbolic link, or a path that is not UTF-8`;
  - `the indexer did not analyse it: WHY`, with the indexer's reason;
  - `an occurrence of the target, in a file that is not read` (a stub, say).
- `read_as_changed`: the addresses, sorted, of the users the read-back reads as changed
  in their body because they also write a name of the old spelling that was not
  settled, or already wrote the new name. It is none of the three lists.
- `written`: `true` when the files were written; always `false` with `--dry-run`.

The text output gives the members of the family under `family:`, when there are any;
each definition that holds edits, `ADDRESS  N`; `files:` and each file, `PATH  N`;
`exports:` and each entry, `PATH:LINE`, when there are any; then each list headed by
its count: `not settled: N` with items `PATH:LINE  TEXT  DEFINITION  REASON`, `mentions:
N` with items `PATH:LINE`, `files not read: N` with items `PATH  REASON`; then `read as
changed: N` and its addresses, when there are any. Each item is two spaces in. The last
line is `renamed ADDRESS to NEW, N places in M files` after a write, and `dry run:
ADDRESS to NEW, N places in M files; nothing written` with `--dry-run`.

On stderr, beside the indexer's progress, one line gives the time of the checks that
ran, pass or fail: `checks: read back N s, indexed again N s`, or `checks: read back N
s` when the read-back failed and the indexer did not run. It is not in the answer, so
that one request gives the same bytes each time.

Exit codes:

- 0: written, and the three lists are empty.
- 3: written, and a list is not empty (`exports` and `read_as_changed` are not lists of
  what was not updated).
- 1: refused, a check failed or the write did not happen, with nothing written; and, as
  for `users`, the indexer is not installed or the half cannot be had. The one status 1
  after which files do hold new content is a move that failed whose put-back also
  failed: the message names each such file.
- 2: a target that is not one definition, one in a language with no indexer, or wrong
  usage.

`--dry-run` exits with the code the same run without it would give, 0 or 3, and writes
nothing.

### What the checks cannot see

Both checks compare what the engine and the indexer read as code. A rename that passes
them can still break the code in the three ways below. The lists name what the engine
can see of each, and no more: a rename that ends with every list empty, and exits with
0, can still break the code, so run the tests after it.

- A name used as text at run time is held by no index: a class's name compared with a
  string, a `repr`, a name looked up with `getattr(obj, "flush")`. The `mentions` list
  names each line that holds the old name as a word in text the engine does not read
  as code. A name that is only built while the program runs (two classes' names
  compared with each other, a name joined from parts) is on no line, and no list
  names it.
- A place `not_settled` names is not updated: the command says so, and the code there
  still writes the old name, as `invoice.net_total()` on a value the index could not
  settle.
- A call on a value that may be of several unrelated classes is attributed by the
  indexer to one of them: `field.render()`, where `field` is a `FileField` or a
  `DataField`, is edited with `FileField.render`, and `DataField.render` keeps its name;
  `not_settled` names each other method of the old name that is a definition in the
  files the engine reads, with the reason `a method of this name outside the family`.
  It does not name a class of a library, a class defined inside a function, or a
  method bound by an assignment in a class (`render = _impl`).

## The working folder

`WORKTREE`, written where a revision is written, names the working folder: the files as
they are on disk, read as the commit that would be made on top of HEAD if they were
committed now. That commit is never stored: nothing is written to git, to the folder or
to the store's file about it (definitions are cached by the hash of their file's
content, as for a commit). The staging area is not read. A file git does not track is
read unless git ignores it; a file that HEAD has is read whatever the ignore rules say.
The word is exactly `WORKTREE`; a branch or tag of that name is reached by its long name
(`refs/heads/WORKTREE`). A repository with no working folder (a bare one) and a
checkout with sparse checkout switched on are errors; a repository with no commits fails
as it does for `HEAD`.

Where it is accepted, and what the command does there:

- `--at WORKTREE` on `defs`, `dupes`, `show`, `lineage`, `changes`, `origin` and `copies`;
  and as the second revision of `changed` and `diff`. `changed` with no revision is
  `changed HEAD WORKTREE`, and its `target` is `HEAD..WORKTREE`.
- `defs` reads the folder's definitions, and `show` gives the lineage when HEAD's
  history is stored under the options in force (`null` when it is not, or when it is
  stored under others): it never indexes history, clears a stored lineage or changes
  what is stored. `dupes`,
  `lineage`, `changes`, `origin`, `copies`, `changed` and `diff` index HEAD's history as
  they do for a commit, then run for the folder the step that processes a commit with
  one parent (HEAD), in memory.
- `show` gives no uses and no users at the folder: its `dependency_half` entry has the
  status `unavailable` and the reason `not asked for the working folder: ask users and
  uses`, and `--deps` is refused (exit code 1, `leyline: --deps cannot be asked of
  WORKTREE`).
- `diff A WORKTREE` gives the lists `diff` gives on a commit of the same content with
  `--no-deps`. What changed through a dependency is found only from HEAD, and without
  indexing the folder: `diff HEAD WORKTREE` follows the uses of HEAD back from the
  definitions the folder edited, each language whose half at HEAD was had having the
  status `head` (see "From HEAD to the working folder" under `diff`). Its text begins
  with the line `Changes through a dependency are followed along the uses of HEAD: the
  working folder is not indexed.`, or, when no language's half at HEAD was had, with
  `Changes through a dependency are not looked for in the working folder.`, each
  language's line then giving why. From another revision than HEAD, changes through a
  dependency are not looked for: the text begins with `Changes through a dependency are
  looked for in the working folder only from HEAD.`, and each language's entry has the
  status `skipped` and the reason `looked for in the working folder only from HEAD`.
  With `--no-deps`, from any revision, no dependency half is asked: the text begins with
  `Changes through a dependency are not looked for in the working folder.`, each
  language's reason is `--no-deps was given`, and the JSON has no `inputs_changed`.
- The line `indexed history: N commits (...)` on stderr counts the commits of the
  repository only: the folder's step is neither counted nor stored.
- It is refused, exit code 1, with `leyline: WORKTREE can be read with --at, or as the
  second revision of changed and diff`, as the first revision of `changed` and `diff`,
  as `--since` of `changes`, and by `index`.
- `--at WORKTREE` on `users`, `uses` and `reach`: see "Dependency questions at the
  folder" below.

In every answer about the folder:

- the revision's id, wherever an answer gives one (`commit`, `at`, `from`, `to`, and the
  `commit` of an event or step), is the word `WORKTREE`;
- three keys are added after every key the answer has: `base`, HEAD's full id; `held`,
  the paths of files with a syntax error that HEAD has at the same path, whose
  definitions are given as HEAD has them and which count as not changed; `broken`, the
  paths of files with a syntax error that HEAD does not have, which are not read. Both
  lists are sorted. An answer about a commit has none of the three, and is what it was
  without the folder;
- an answer that has `complete` is not complete when `held` or `broken` is not empty;
  its status line adds, after the parts it has, `N file(s) of the working folder held at
  HEAD's reading` (`1 file of the working folder held at HEAD's reading`, `3 files of ...`)
  and `N file(s) of the working folder not read`, each once, held first;
- in `lineage`, `changes` and `origin`, what the folder did to the definition is the
  last step: its `commit` is `WORKTREE` and its `time` is `null`. In text, `not
  committed` stands where the commit and the date stand.

What is read, and how:

- Bytes are read as they are on disk: no line-ending conversion and no filter is applied.
  On a checkout that converts line endings (as Git for Windows does by default, with
  `core.autocrlf`), every converted file differs from HEAD's in bytes and counts as
  changed (in formatting only, when nothing else differs).
- What a commit's listing leaves out is left out the same way: a link is not followed or
  read, a directory that is another repository is not entered, a file over the size
  limit counts as absent, a path that is not UTF-8 is not read, and the engine's ignore
  file applies. `skipped` of `defs` and `files_not_read` (of `changed`, `copies` and
  `users`) at the folder are those the commit the folder becomes would give: a file the
  folder grew past the limit, a file replaced by a link, a new link or a new file the
  ignore file leaves out is counted and named as that commit would count and name it,
  never reported as removed and nothing more. A path of HEAD's tree with a part that
  could lead the read out of the folder (`..`, `.`, `.git` in any letter case, or empty)
  is not read: it counts as gone, is named among the files not read, and is counted under
  none of the kinds of `skipped`. Only the paths a language claims are looked at again;
  `skipped` keeps HEAD's counts for the others.
- Names and ignore rules are git's under the repository's own settings. With
  `core.precomposeUnicode` on, a name from the disk is taken in its composed form; with
  `core.ignoreCase` on, a name from the disk that is a path of HEAD but for letter case is
  that path, spelled as HEAD spells it, and the ignore rules match without regard to
  letter case. Letter case is folded for ASCII letters only, as git itself does: a rename
  of `Été.py` to `été.py` on disk shows a second path, at the folder as in `git status`.
  The excludes file is
  `core.excludesFile` of the repository's resolved configuration (its own, an included
  file, the user's or the system's), else git's default place (`git/ignore` under
  `$XDG_CONFIG_HOME`, else under `.config` in the home folder: `$HOME`, or on Windows
  `%USERPROFILE%` when `HOME` is not set; the same on Windows as elsewhere, not
  `%APPDATA%`). Where the file system folds letter
  case, a rename that changes only letter case is not seen at the folder (the staging
  area, which would say, is not read). With `core.ignoreCase` on, a path the excludes
  file matches by letter case alone is left out, even where a `.gitignore` would take it
  back.
- Each file is read once; the answer is about what was read.

About files with a syntax error:

- A held file hides every edit in it, the good ones too, until it parses.
- A file that already has a syntax error at HEAD is held on every edit that leaves one in
  it, until it is committed.
- A file renamed and broken in one step has nothing at its new path to hold: it is in
  `broken`, and the definitions of its old path are reported removed.
- Wherever the folder is read, one line on stderr is written for each of the two lists
  that is not empty, naming its paths, so that text output does not hide them:
  `working folder: held at HEAD's reading (a syntax error): b.py, c.py` and `working
  folder: not read (a syntax error, and not in HEAD): d.py`. stdout is unchanged.

A definition that is new in the folder has the lineage id `LineageId::derive` makes from
the folder's made-up id, which is a function of HEAD's id alone, and its address: the same
from one command to the next while HEAD stands. It is not the id the definition will have
once committed, because that one is made from the commit's id. A definition that
continues one of HEAD's has that one's lineage. The same folder gives the same bytes.

### Dependency questions at the folder

`users`, `uses` and `reach` with `--at WORKTREE` are answered from the dependency half of
HEAD; the indexer is never run on the folder. HEAD's half is had as for `--at HEAD`,
under the same keys: one stored by a question at HEAD serves a question at the folder,
and the other way round, and when none is stored the indexer runs on HEAD's tree (its
line on stderr names HEAD's commit) and what it says is stored as HEAD's. A failure to
have it names `HEAD`. Like the history questions, they index HEAD's history and run the
folder's step in memory first, to know which definition at HEAD each definition of the
folder continues (`changed HEAD WORKTREE` pairs them; a definition in a file that does
not differ continues the one at its address).

- A target is resolved among the folder's definitions, as at a commit; the question is
  asked of the definition at HEAD it continues. The `PATH` of `users` is a path of the
  folder, and the message of a path that matches nothing names `WORKTREE`.
- Every address of `answer`, `implied`, `chain`, `remainder` (`in`) and `elsewhere` is
  written as it is in the folder. A definition the folder removed is left out of every
  list, and the names written inside it count nowhere: a chain that passed through it
  is not found, and its places are neither in `remainder` nor in `elsewhere`; each
  definition that used it counts as edited (c below). The line
  of a place in `remainder` is its line at HEAD; its `files` and `by_directory` count
  the folder's paths. `files_not_covered` is HEAD's; `files_not_read` of `users` counts
  the files of the target's language the commit the folder becomes would not read (see
  "What is read, and how" above), under the `PATH` as they are in the folder.
- A definition of the folder **counts as edited** when any of these holds:
  - a. `changed HEAD WORKTREE` gives it as `added`, `body_changed` or
    `identifiers_changed`, or it is in a file listed in `held`. Having its references
    updated alone does not make it edited by this;
  - b. it is in another file than the definition at HEAD it continues, since its names
    are bound by the file it is in;
  - c. at HEAD it used a definition that the folder removed;
  - d. at HEAD it used a definition whose address differs in the folder (renamed or
    moved), unless that definition stayed in its file and the names it writes in the
    folder include that definition's new own name;
  - e. it is inside a definition that counts as edited by a, c or d, since the text of
    a container binds names for what it holds: the module for every definition of the
    file, a class for its methods, and so on down.

  "Used at HEAD" is what HEAD's table gives: a name the definition writes that resolved
  to the other one, or whose candidates were all turned away, which counts as a use of
  each of them. The names a definition writes in the folder are the name leaves the
  dependency half reads at a commit: those inside an interpolated string and those of an
  import statement included. Names that cannot be had for a definition count, for d, as
  not holding the new name.
- After `broken`, the key `edited` lists, sorted and without ordinals, the definitions
  the answer cannot speak for:
  - `users X`: those counting as edited that were users of `X` at HEAD (in `answer` or
    `implied`); those counting as edited whose names in the folder include `X`'s
    own name, as it is at HEAD or in the folder, or a text the commit's own question
    looks for (`X`'s own name, its container's when `X` is an implied member such as a
    constructor, and every text joined to them through an import alias of any file), or
    a name under which an occurrence of
    any file resolved to `X` at HEAD, with the names an import alias of any file pairs
    with those or with the own name, at any remove (a re-export under another name
    counts); and, when `X`'s own name in the
    folder differs from HEAD's, every definition, counting as edited or not, that was no
    user of `X` at HEAD and whose names include the new name, but for one whose
    references alone were updated (the diff gives it as `references_updated`, moved or
    not) and that wrote no name of that text at HEAD. Of a held file, every definition
    counts when the file's bytes on disk hold one of those names as a whole word (no
    character that, by Unicode's rule, continues an identifier just before or after it);
    a file whose bytes hold none of them as a whole word is not looked into, and
    names that cannot be had count as writing the name. With a `PATH`, only those
    under it.
  - `uses X`: `X` and the definitions inside it, those that count as edited.
  - `reach A B`: for a `yes`, those counting as edited on the chain, its ends included;
    for a `no`, those counting as edited among those reached from `A`, and `B` itself
    when its address in the folder differs from HEAD's. In both, each definition on the
    chain or reached, and `A`, stands with the folder's definitions inside it: one that
    counts as edited inside them is listed too, added ones included (a method added to
    a class, a function added to a module).
  - A target new in the folder, which has no definition at HEAD: the answer is empty
    (for `reach`, `no`, with `reached` as the search from `A` gives it when `A` is at
    HEAD, else 0), and the target is in `edited`.
- After `edited`, the key `inputs_changed` lists, sorted, the paths of the files the
  indexer would be shown (the `export` globs of the language's `deps.toml`, for each
  language with a table at HEAD) that no language claims, a stub beside a source file
  for one, whose file in the folder differs from HEAD's: changed, new or gone. They are
  read under the same rules as every other file of the folder and compared by the hash
  of their bytes; none is parsed. It is empty when none differs. The commit's half
  would resolve names through them, which HEAD's half cannot say.
- `complete` is false when `edited`, `inputs_changed`, `held` or `broken` is not empty,
  and otherwise is what HEAD's half gives. `notes` ends with `answered from the
  dependency half of HEAD`.
- In text, the status line adds, after the parts about `held` and `broken`, `N
  definition(s) of the working folder edited since HEAD` (`1 definition of the working
  folder edited since HEAD`, `2 definitions of ...`) when `edited` is not empty, then
  `N file(s) shown to the indexer differ from HEAD` (`1 file shown to the indexer
  differs from HEAD`, `2 files shown to the indexer differ from HEAD`) when
  `inputs_changed` is not empty.
- An answer about a commit has no `edited` and no `inputs_changed`, and the other
  commands' answers about the folder have neither.
- On a `yes`, the chain given is HEAD's: when the folder adds a definition under a name
  a member of the chain already wrote, the commit might choose another chain.
- A name that resolves differently after an edit while the text that writes it is
  unchanged (a definition of the same name added elsewhere) is not seen: the note says
  the answer is from HEAD's half.

## Hash input

`shape` and `skeleton` are each the BLAKE3 hash (256 bits) of these bytes, in order:

1. the ASCII bytes `montjoie`, then a `0x00` byte (these bytes keep the engine's first name,
   Montjoie, so that no hash moved when it was renamed Leyline);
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

- `--ignore-file PATH`: leave out the files whose paths, from the root of the
  repository, match the patterns in `PATH` (relative to the current directory, not to
  `-C DIR`), in gitignore syntax (`!` negates, a leading `/` anchors to the root, a
  trailing `/` matches a directory and everything under it, `#` starts a comment).
  Without it, `.leyline/ignore` at the root of the working tree is read when it exists;
  a bare repository has none. A file that cannot be read, or holds a pattern that is not
  a valid glob, is an error: `leyline: cannot read the ignore file PATH: REASON`. So is
  an ignore file larger than 1 MB (1,048,576 bytes), and a `.leyline/ignore` that is
  not a regular file: a symbolic link there is never followed (the file `PATH` names may
  be one). An ignored file is not shown to the indexer of the dependency half either:
  what it resolves through that file is lost, and changing the ignore file runs the
  indexer again for the trees where it changes what is exported, and only for those.
- `--file-budget SECONDS`: how long one file may take to analyse; default `10`, and `0`
  is no limit. A file that takes longer fails the command (exit code 1) with
  `leyline: PATH took longer than SECONDS s to analyse; add it to .leyline/ignore, or raise --file-budget`,
  naming the first such file in path order among those analysed together. No file is
  ever skipped or partly analysed for lack of time, so the output of a run that succeeds
  does not depend on the machine.

## Exit codes

- 0: success.
- 1: an error: one line on stderr, prefixed `leyline: `; a refusal of `rename` can be
  several such lines: one for each kind of file it names, one for each file that
  imports the new name, one for each symbol the engine reads no definition of. A check
  of `rename`
  that failed writes its places on the lines after, two spaces in. `rename` exits 1 with
  nothing written, but for one case: a move that failed and some files that could not
  be put back after it, each named in the message, which still hold the new content.
- 2: `show`, `lineage`, `users`, `uses`, `reach`, `changes`, `origin`, `copies` or
  `rename` matched no definition or several, or the arguments could not be parsed. The messages
  these commands write for no match or several are not prefixed and may be several lines
  (the candidates, one per line); argument errors are clap's usual usage text. `users`, `uses`, `reach` and `rename` also exit
  with code 2 for a target in a language with no indexer, `users` for a module and for a
  `PATH` that matches no file read, each with one line prefixed `leyline: `; so do
  `changed` and `city` for a `PATH` that matches no file read at either revision.
- 3: `rename` wrote the files, or with `--dry-run` would have, and one of its three
  lists of what was not updated (`not_settled`, `mentions`, `files_not_read`) is not
  empty. The answer is written on stdout as for 0.

A command other than `city --watch` (above) that is asked to stop from outside, by an
interrupt (Ctrl-C), `SIGTERM`, `SIGHUP` or `SIGQUIT`, first stops the indexer or installer
it runs with all that started, waiting 5 seconds at most, then ends by that same signal,
writing nothing more: a shell reads 130, 143, 129 or 131. A signal it was started with
ignored (as under `nohup`) stays ignored. On Windows, Ctrl-C or Ctrl-Break does the
same, and the command exits with code 130.

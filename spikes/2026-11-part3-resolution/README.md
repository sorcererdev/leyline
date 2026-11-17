# Spike: how much does the indexer resolve? (2026-11-17)

Throwaway measurement code for `docs/design/2026-11-17-engine-m1-part3-dependency-half.md`,
section 2. It reuses the tools of `spikes/2026-11-engine-m1` (the local `scip-python`,
`scip2json`, the empty-environment file) and that spike's exported httpx tags under
`target/spike/`.

A second project, a private 582-file Django project, was exported with `git archive HEAD`
into `target/spike/run-django/iso` and indexed the same isolated way (empty `uv venv`
first on PATH, `--environment` pointing at a file holding `[]`):

```bash
scip-python index --quiet --project-name proj --project-version 0 \
  --environment target/spike/empty-env.json --output target/spike/run-django/iso.scip
target/spike/scip2json-build/release/scip2json target/spike/run-django/iso.scip > target/spike/run-django/iso.json
```

Then, for each project (`python3 -I`, standard library only):

```bash
python3 -I cover.py  target/spike/run-0.28.1/iso.json  target/spike/run-0.28.1/iso
python3 -I bound.py  target/spike/run-0.28.1/iso.json  target/spike/run-0.28.1/iso
```

- `cover.py` tokenises every indexed file and, for each call site (`f(` and `x.f(`),
  says what the index has at the called name: a definition in the repository, a local,
  the standard library, another outside symbol, or nothing (unresolved).
- `bound.py` takes the unresolved method calls and counts those whose name is also the
  name of a method the repository defines: an upper bound on the edges inside the
  repository that the index lost.

A file counts as a test when its path contains `test`.

## Part 3 spike: isolation, columns and module references (2026-11-17)

Findings: `docs/spikes/2026-11-17-engine-m1-part3.md`. Everything generated goes to
`target/spike/part3/`. Nothing is installed; `scipdump/` builds offline from the crates
`scip2json` already uses.

```bash
cargo build --offline --release -q --manifest-path spikes/2026-11-part3-resolution/scipdump/Cargo.toml \
  --target-dir target/spike/scipdump-build
# Step 1: each candidate on the three tags, compared with the first spike's index
for c in baseline a b c d e f; do spikes/2026-11-part3-resolution/isolate.sh $c; done
spikes/2026-11-part3-resolution/fulldiff.sh target/spike/part3/baseline-0.28.1.scip target/spike/part3/f-0.28.1.scip
# Steps 2, 3, 5: index any tree with the recipe (candidate d)
spikes/2026-11-part3-resolution/index.sh <tree> <out.scip> [name] [version]
target/spike/scipdump-build/release/scipdump [--encodings] <out.scip>
# Step 4
python3 -I spikes/2026-11-part3-resolution/modrefs.py target/spike/part3/a-0.28.1.json target/spike/run-0.28.1/iso [--list] [--check] [--names]
# What an untrusted tree can make the indexer run, under the recipe
spikes/2026-11-part3-resolution/planted.sh
```

- `isolate.sh CANDIDATE [TAG...]`: runs the indexer with one candidate child environment
  (the list is at the top of the script) and compares with `scip_compare.py`.
- `fulldiff.sh A.scip B.scip`: diff of every field, counted by field name.
- `scipdump/`: prints an index in protobuf text format; `--encodings` prints each
  document's `position_encoding`, including the default value.
- `index.sh`: the recipe, for a single tree.
- `modrefs.py`: module-symbol occurrences, where they are, and the rule that matches
  them to files. `--check` also resolves each by Python's import rules and applies the
  position-only rule to references outside imports; `--names` lists the disagreements
  (public project only).
- `planted.sh`: planted interpreters and configuration files in small trees, indexed
  under the recipe (f), with positive controls; reports whether each planted file ran.

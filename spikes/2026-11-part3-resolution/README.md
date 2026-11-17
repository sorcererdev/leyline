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

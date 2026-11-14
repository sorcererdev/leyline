# Spike: engine M1 risks (2026-11-14)

Throwaway measurement code. Findings: `docs/spikes/2026-11-14-engine-m1.md`.
All clones, venvs and build output go under `target/spike/` (git-ignored).

## Part 1: scip-python isolation

```bash
cd spikes/2026-11-engine-m1
echo '{"private":true}' > node/package.json   # already committed with its lock
npm install --prefix node @sourcegraph/scip-python   # local, never global, never npx
git clone https://github.com/encode/httpx.git ../../target/spike/httpx
./run_scip.sh                                        # all three tags; TAGS=0.28.1 for one
```

`run_scip.sh` exports each tag with `git archive`, runs an isolated index twice (empty
`uv venv` on PATH plus `--environment` with `[]`), runs an installed index in a venv with
httpx's dependencies but not httpx, converts with `scip2json`, and runs `scip_compare.py`.
`scip2json/` is a small Rust program (the `scip` crate) standing in for `scip print --json`,
because the `scip` CLI binary was not downloaded.

## Part 2: tree-sitter-haskell on Olifant

```bash
git clone https://github.com/sorcererdev/olifant ../../target/spike/olifant
git -C ../../target/spike/olifant checkout ea15e113f825e8219918bd155ea30e1372ee0e2f
cargo run --release --manifest-path hs-partial/Cargo.toml \
  --target-dir ../../target/spike/hs-build -- ../../target/spike/olifant
```

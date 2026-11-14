#!/usr/bin/env bash
# Usage: run_scip.sh  -- runs the scip-python measurement for the three httpx tags.
# Everything lands under target/spike/. Requires target/spike/httpx (clone of encode/httpx).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
S="$ROOT/target/spike"
SCIP="$HERE/node/node_modules/.bin/scip-python"
TOJSON="$S/scip2json-build/release/scip2json"
cargo build --release -q --manifest-path "$HERE/scip2json/Cargo.toml" --target-dir "$S/scip2json-build"
echo '[]' > "$S/empty-env.json"
tm() { /usr/bin/time -p "$@" 2>&1 >/dev/null | awk '/^real/{print $2}'; }
for TAG in ${TAGS:-0.23.0 0.25.0 0.28.1}; do
  W="$S/run-$TAG"; rm -rf "$W"; mkdir -p "$W"
  for N in iso inst; do mkdir -p "$W/$N"; git -C "$S/httpx" archive "$TAG" | tar -x -C "$W/$N"; done
  # Isolated: empty venv + empty environment file
  uv venv -q "$W/venv-empty"
  # Two runs in the SAME directory (project_root is recorded in the index, so a different path would differ)
  for N in iso1 iso2; do
    T=$( cd "$W/iso" && PATH="$W/venv-empty/bin:$PATH" VIRTUAL_ENV="$W/venv-empty" /usr/bin/time -p "$SCIP" index --quiet --project-name httpx --project-version "$TAG" --environment "$S/empty-env.json" --output "$W/$N.scip" 2>&1 >/dev/null | awk '/^real/{print $2}')
    echo "$TAG $N wall_s=$T"
  done
  # Installed: venv with httpx deps but not httpx
  uv venv -q "$W/venv-deps"
  VIRTUAL_ENV="$W/venv-deps" uv pip install -q "httpx==$TAG" 2>&1 | tail -2 || true
  VIRTUAL_ENV="$W/venv-deps" uv pip uninstall -q httpx
  VIRTUAL_ENV="$W/venv-deps" uv pip list --format freeze > "$W/deps-freeze.txt"
  T=$( cd "$W/inst" && PATH="$W/venv-deps/bin:$PATH" VIRTUAL_ENV="$W/venv-deps" /usr/bin/time -p "$SCIP" index --quiet --project-name httpx --project-version "$TAG" --output "$W/inst.scip" 2>&1 >/dev/null | awk '/^real/{print $2}')
  echo "$TAG inst wall_s=$T"
  cmp "$W/iso1.scip" "$W/iso2.scip" && echo "$TAG isolated runs byte-identical: yes" || echo "$TAG isolated runs byte-identical: NO"
  "$TOJSON" "$W/iso1.scip" > "$W/iso.json"; "$TOJSON" "$W/inst.scip" > "$W/inst.json"
  python3 "$HERE/scip_compare.py" "$W/iso.json" "$W/inst.json" | sed "s/^/$TAG /"
done

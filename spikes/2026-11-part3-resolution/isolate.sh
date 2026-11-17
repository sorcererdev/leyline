#!/usr/bin/env bash
# Usage: isolate.sh CANDIDATE [TAG...]
#   CANDIDATE: baseline | a | b | c | d | e | f
#   TAG: httpx tags (default: 0.23.0 0.25.0 0.28.1)
# Runs scip-python on target/spike/run-<TAG>/iso with the candidate's child environment,
# converts the index with scip2json and compares its in-repository references with the
# first spike's isolated index (target/spike/run-<TAG>/iso.json) using scip_compare.py.
# Output: target/spike/part3/<CANDIDATE>-<TAG>.{scip,json,cmp.txt}
#
#   baseline  the first spike's recipe: the existing empty uv venv first on the full PATH,
#             VIRTUAL_ENV set, --environment pointing at a file holding [] (needs no uv now)
#   a         env -i; PATH = <dir of node>:<dir of scip-python>; nothing else; --environment
#   b         env -i; a hand-made environment dir (pyvenv.cfg + empty bin/) first on PATH,
#             VIRTUAL_ENV set to it; PATH otherwise as in (a); --environment
#   c         as (a) plus the directory of the user's python3 on PATH
#   d         env -i; node run by absolute path on the indexer's script (no #! lookup);
#             PATH = one empty directory; nothing else; --environment
#   e         as (d) but with no PATH variable at all
#   f         env -i; the scip-python launcher run as is (its #! line finds node on PATH);
#             PATH = one directory holding only a symlink `node` -> the node binary
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
S="$ROOT/target/spike"
OUT="$S/part3"; mkdir -p "$OUT"
SCIP="$ROOT/spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python"
SCIP_DIR="$(dirname "$SCIP")"
NODE="$(command -v node)"; NODE_DIR="$(dirname "$NODE")"
SCIP_JS="$(cd "$SCIP_DIR" && cd "$(dirname "$(readlink scip-python)")" && pwd)/index.js"
TOJSON="$S/scip2json-build/release/scip2json"
CMP="$ROOT/spikes/2026-11-engine-m1/scip_compare.py"
EMPTY="$OUT/empty-env.json"; printf '[]\n' > "$EMPTY"
CAND="$1"; shift
for TAG in ${*:-0.23.0 0.25.0 0.28.1}; do
  W="$S/run-$TAG"; F="$OUT/$CAND-$TAG"
  ARGS=(index --quiet --project-name httpx --project-version "$TAG" --environment "$EMPTY" --output "$F.scip")
  CMD=("$SCIP")
  case "$CAND" in
    baseline) ENVV=(PATH="$W/venv-empty/bin:$PATH" VIRTUAL_ENV="$W/venv-empty" HOME="$HOME") ; RUN=(env "${ENVV[@]}") ;;
    a) RUN=(env -i PATH="$NODE_DIR:$SCIP_DIR") ;;
    b) H="$OUT/handenv"; rm -rf "$H"; mkdir -p "$H/bin"
       printf 'home = %s\ninclude-system-site-packages = false\nversion = 3.13.3\n' "$OUT/nonexistent" > "$H/pyvenv.cfg"
       RUN=(env -i PATH="$H/bin:$NODE_DIR:$SCIP_DIR" VIRTUAL_ENV="$H") ;;
    c) # the real interpreter's directory, not a pyenv shim (a shim is a bash script that
       # cannot run under this PATH)
       PY_DIR="$(dirname "$(python3 -c 'import os,sys;print(os.path.realpath(sys.executable))')")"
       RUN=(env -i PATH="$NODE_DIR:$SCIP_DIR:$PY_DIR") ;;
    d) E="$OUT/emptybin"; rm -rf "$E"; mkdir -p "$E"
       RUN=(env -i PATH="$E"); CMD=("$NODE" "$SCIP_JS") ;;
    e) RUN=(env -i); CMD=("$NODE" "$SCIP_JS") ;;
    f) N="$OUT/nodeonly"; rm -rf "$N"; mkdir -p "$N"; ln -s "$NODE" "$N/node"
       RUN=(env -i PATH="$N") ;;
    *) echo "unknown candidate $CAND" >&2; exit 2 ;;
  esac
  rm -f "$F.scip"
  set +e
  ( cd "$W/iso" && /usr/bin/time -p "${RUN[@]}" "${CMD[@]}" "${ARGS[@]}" ) > "$F.log" 2>&1
  RC=$?
  echo "$CAND $TAG wall_s=$(awk '/^real/{print $2}' "$F.log")"
  set -e
  echo "$CAND $TAG exit=$RC"
  if [ ! -s "$F.scip" ]; then echo "$CAND $TAG: no index written"; cat "$F.log"; continue; fi
  "$TOJSON" "$F.scip" > "$F.json"
  # candidate first: 'recall' = |cand & baseline| / |baseline|, 'isolated-only' = extra in candidate
  python3 -I "$CMP" "$F.json" "$W/iso.json" | tee "$F.cmp.txt" | sed "s/^/$CAND $TAG /"
  cmp -s "$F.scip" "$W/iso1.scip" && echo "$CAND $TAG byte-identical to first spike's iso1.scip: yes" || echo "$CAND $TAG byte-identical to first spike's iso1.scip: no"
done

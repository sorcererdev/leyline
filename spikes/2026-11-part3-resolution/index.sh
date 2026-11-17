#!/usr/bin/env bash
# Usage: index.sh TREE OUTPUT.scip [PROJECT_NAME] [PROJECT_VERSION]
# Runs scip-python on TREE with the recipe step 1 settled on (isolate.sh candidate d):
# node run by absolute path on the indexer's index.js, a child environment holding only
# PATH=<an empty directory>, and --environment pointing at a file holding [].
# Prints the exit code; stdout+stderr go to OUTPUT.log.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUTDIR="$ROOT/target/spike/part3"; mkdir -p "$OUTDIR"
SCIP="$ROOT/spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python"
NODE="$(command -v node)"
SCIP_JS="$(cd "$(dirname "$SCIP")" && cd "$(dirname "$(readlink scip-python)")" && pwd)/index.js"
EMPTYBIN="$OUTDIR/emptybin"; mkdir -p "$EMPTYBIN"
EMPTY="$OUTDIR/empty-env.json"; printf '[]\n' > "$EMPTY"
TREE="$(cd "$1" && pwd)"; OUT="$2"; case "$OUT" in /*) ;; *) OUT="$PWD/$OUT";; esac
NAME="${3:-proj}"; VER="${4:-0}"
rm -f "$OUT"
( cd "$TREE" && env -i PATH="$EMPTYBIN" "$NODE" "$SCIP_JS" index --quiet \
    --project-name "$NAME" --project-version "$VER" --environment "$EMPTY" --output "$OUT" ) \
  > "$OUT.log" 2>&1
RC=$?
echo "exit=$RC index_written=$([ -s "$OUT" ] && echo yes || echo no)"
exit 0

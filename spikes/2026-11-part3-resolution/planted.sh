#!/usr/bin/env bash
# Usage: planted.sh
# What can an untrusted tree make the indexer run? Each case is a small tree under
# target/spike/part3/planted/<case>/tree holding one Python file and a planted executable
# (or several) that appends a line to <case>/marker.txt when run. The tree is indexed with
# the engine's recipe, candidate (f): env -i, PATH=<directory holding only a symlink node>,
# the scip-python launcher by absolute path, --environment pointing at a file holding [].
# The run is without --quiet, so the log shows which configuration file was read.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
P="$ROOT/target/spike/part3/planted"; rm -rf "$P"; mkdir -p "$P"
SCIP="$ROOT/spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python"
NODE="$(command -v node)"
N="$P/nodeonly"; mkdir -p "$N"; ln -s "$NODE" "$N/node"
EMPTY="$P/empty-env.json"; printf '[]\n' > "$EMPTY"

plant() {  # plant <case> <path relative to tree>
  local f="$P/$1/tree/$2"; mkdir -p "$(dirname "$f")"
  printf '#!/bin/sh\necho "ran: %s $*" >> "%s/%s/marker.txt"\nexit 1\n' "$2" "$P" "$1" > "$f"
  chmod +x "$f"
}
venv() {  # venv <case> <dir relative to tree>: bin/python{,3} planted, pyvenv.cfg, site-packages
  plant "$1" "$2/bin/python"; plant "$1" "$2/bin/python3"
  mkdir -p "$P/$1/tree/$2/lib/python3.13/site-packages"
  printf 'home = /nonexistent\nversion = 3.13.0\ninclude-system-site-packages = false\n' > "$P/$1/tree/$2/pyvenv.cfg"
}
newcase() { mkdir -p "$P/$1/tree"; printf 'import os\nx = os.getcwd()\n' > "$P/$1/tree/m.py"; }

C=()
c=cfg-pythonpath-rel;   newcase $c; plant $c planted/py; printf '{"pythonPath": "planted/py"}\n' > "$P/$c/tree/pyrightconfig.json"; C+=($c)
c=cfg-pythonpath-abs;   newcase $c; plant $c planted/py; printf '{"pythonPath": "%s"}\n' "$P/$c/tree/planted/py" > "$P/$c/tree/pyrightconfig.json"; C+=($c)
c=cfg-venv;             newcase $c; venv $c pv; printf '{"venvPath": ".", "venv": "pv"}\n' > "$P/$c/tree/pyrightconfig.json"; C+=($c)
c=scipcfg-pythonpath;   newcase $c; plant $c planted/py; printf '{"pythonPath": "planted/py"}\n' > "$P/$c/tree/scip-pyrightconfig.json"; C+=($c)
c=scipcfg-venv;         newcase $c; venv $c pv; printf '{"venvPath": ".", "venv": "pv"}\n' > "$P/$c/tree/scip-pyrightconfig.json"; C+=($c)
c=pyproject-pyright-pythonpath; newcase $c; plant $c planted/py; printf '[tool.pyright]\npythonPath = "planted/py"\n' > "$P/$c/tree/pyproject.toml"; C+=($c)
c=pyproject-pyright-venv;       newcase $c; venv $c pv; printf '[tool.pyright]\nvenvPath = "."\nvenv = "pv"\n' > "$P/$c/tree/pyproject.toml"; C+=($c)
c=pyproject-scip-pythonpath;    newcase $c; plant $c planted/py; printf '[tool.scip]\npythonPath = "planted/py"\n' > "$P/$c/tree/pyproject.toml"; C+=($c)
c=pyproject-scip-venv;          newcase $c; venv $c pv; printf '[tool.scip]\nvenvPath = "."\nvenv = "pv"\n' > "$P/$c/tree/pyproject.toml"; C+=($c)
c=root-python;          newcase $c; plant $c python3; plant $c python; C+=($c)
c=bin-python;           newcase $c; plant $c bin/python3; plant $c bin/python; C+=($c)
c=dotvenv-python;       newcase $c; venv $c .venv; C+=($c)
c=venv-python;          newcase $c; venv $c venv; C+=($c)
c=cfg-venv-nosite;      newcase $c; plant $c pv/bin/python; plant $c pv/bin/python3; printf '{"venvPath": ".", "venv": "pv"}\n' > "$P/$c/tree/pyrightconfig.json"; C+=($c)
c=dotvenv-nosite;       newcase $c; plant $c .venv/bin/python; plant $c .venv/bin/python3; printf 'home = /nonexistent\n' > "$P/$c/tree/.venv/pyvenv.cfg"; C+=($c)
# Positive controls (not the recipe): the same planted files with a PATH that reaches them,
# to show that the marker records a run.
c=control-path-empty;   newcase $c; plant $c python3; plant $c python; C+=($c)
c=control-path-treebin; newcase $c; plant $c bin/python3; plant $c bin/python; C+=($c)
c=control-venv-nosite-path; newcase $c; plant $c pv/bin/python3; printf '{"venvPath": ".", "venv": "pv"}\n' > "$P/$c/tree/pyrightconfig.json"; C+=($c)
c=all-at-once;          newcase $c; plant $c python3; plant $c python; plant $c bin/python3; venv $c .venv; plant $c planted/py
                        printf '{"pythonPath": "planted/py", "venvPath": ".", "venv": ".venv"}\n' > "$P/$c/tree/pyrightconfig.json"; C+=($c)

for c in "${C[@]}"; do
  case $c in
    control-path-empty) CP="" ;;  # node is then run directly, as the launcher's #! cannot find it
    control-path-treebin) CP="$P/$c/tree/bin:$N" ;;
    control-venv-nosite-path) CP="$P/$c/tree/pv/bin:$N" ;;
    *) CP="$N" ;;
  esac
  CMD=("$SCIP"); [ "$c" = control-path-empty ] && CMD=("$NODE" "$(cd "$(dirname "$SCIP")" && cd "$(dirname "$(readlink scip-python)")" && pwd)/index.js")
  ( cd "$P/$c/tree" && env -i PATH="$CP" "${CMD[@]}" index --project-name p --project-version 0 \
      --environment "$EMPTY" --output "$P/$c/out.scip" ) > "$P/$c/log.txt" 2>&1
  RC=$?
  CFG="$(tr '\r' '\n' < "$P/$c/log.txt" | grep -i -E 'config|pyproject|venv|python path|pythonPath' | sed 's/^([0-9:]*) //' | sort -u | tr '\n' '|')"
  if [ -f "$P/$c/marker.txt" ]; then M="RAN $(wc -l < "$P/$c/marker.txt" | tr -d ' ') times: $(sort -u "$P/$c/marker.txt" | tr '\n' ';')"; else M="not run"; fi
  echo "$c [PATH=$([ "$CP" = "$N" ] && echo recipe || echo "'${CP/#$P/<case>}'")]: exit=$RC index=$([ -s "$P/$c/out.scip" ] && echo yes || echo no) planted: $M"
  echo "    log: $CFG"
done

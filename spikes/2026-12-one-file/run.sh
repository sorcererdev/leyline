#!/bin/sh
# Runs the indexer on a tree the way the engine does (empty environment, PATH holding
# only node, the engine's configuration file at the root), with a configuration text
# of the caller's choosing. Usage: run.sh TREE OUT_DIR CONFIG_JSON
# MONTJOIE_SCIP_PYTHON and MONTJOIE_NODE name the two programs.
set -u
tree=$1; out=$2; config=$3
mkdir -p "$out/bin"
ln -sf "$MONTJOIE_NODE" "$out/bin/node"
printf '[]' > "$out/empty-list.json"
printf '%s' "$config" > "$tree/scip-pyrightconfig.json"
rm -f "$out/index.scip"
start=$(date +%s)
(cd "$tree" && env -i PATH="$out/bin" "$MONTJOIE_SCIP_PYTHON" index --quiet \
  --project-name repo --project-version 0 \
  --environment "$out/empty-list.json" --output "$out/index.scip" \
  >/dev/null 2>"$out/errors")
status=$?
end=$(date +%s)
echo "exit $status, $((end - start)) s, index $(wc -c < "$out/index.scip" 2>/dev/null || echo none) bytes, errors $(wc -l < "$out/errors") lines"
grep -o "currentFilepath: '[^']*'" "$out/errors" | sort -u

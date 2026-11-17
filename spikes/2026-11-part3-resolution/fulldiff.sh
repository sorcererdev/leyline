#!/usr/bin/env bash
# Usage: fulldiff.sh A.scip B.scip -- diffs two indexes field by field (protobuf text
# format via scipdump) and counts differing lines by field name.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
D="$HERE/../../target/spike/scipdump-build/release/scipdump"
[ -x "$D" ] || cargo build --offline --release -q --manifest-path "$HERE/scipdump/Cargo.toml" --target-dir "$HERE/../../target/spike/scipdump-build"
OUT="$(diff <("$D" "$1") <("$D" "$2") || true)"
if [ -z "$OUT" ]; then echo "identical (all fields)"; else
  printf '%s\n' "$OUT" | grep '^[<>]' | sed -E 's/^([<>]) *([a-z_]+).*/\1 \2/' | sort | uniq -c; fi

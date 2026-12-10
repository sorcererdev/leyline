#!/usr/bin/env bash
# Fails if any source file under crates/*/src names a language, other than the one
# file allowed to: crates/montjoie-lang/src/registry.rs. Tests directories are not
# checked. A name that is also an ordinary word, rust, counts only as a whole word
# (any case), so `trust` and `rustc_hash` pass; the others count anywhere.
set -euo pipefail
cd "$(dirname "$0")/.."
status=0
found=$(grep -rniE 'python|haskell|(^|[^[:alnum:]_])rust([^[:alnum:]_]|$)' crates/*/src) || status=$?
if [ "$status" -ge 2 ]; then
  echo "check-language-neutral: grep failed (status $status)" >&2
  exit "$status"
fi
matches=$(printf '%s\n' "$found" | grep -v '^crates/montjoie-lang/src/registry\.rs:' | grep -v '^$' || true)
if [ -n "$matches" ]; then
  echo "language names found outside crates/montjoie-lang/src/registry.rs:" >&2
  echo "$matches" >&2
  exit 1
fi
echo "language-neutral: ok"

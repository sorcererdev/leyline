#!/usr/bin/env bash
# Fails if any source file under crates/*/src names a language, other than the one
# file allowed to: crates/montjoie-lang/src/registry.rs. Tests directories are not
# checked.
set -euo pipefail
cd "$(dirname "$0")/.."
status=0
found=$(grep -rniE 'python|haskell' crates/*/src) || status=$?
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

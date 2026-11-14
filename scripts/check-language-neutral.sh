#!/usr/bin/env bash
# Fails if any source file under crates/*/src names a language, other than the one
# file allowed to: crates/montjoie-lang/src/registry.rs. Tests directories are not
# checked.
set -euo pipefail
cd "$(dirname "$0")/.."
matches=$(grep -rniE 'python|haskell' crates/*/src \
  | grep -v '^crates/montjoie-lang/src/registry\.rs:' || true)
if [ -n "$matches" ]; then
  echo "language names found outside crates/montjoie-lang/src/registry.rs:" >&2
  echo "$matches" >&2
  exit 1
fi
echo "language-neutral: ok"

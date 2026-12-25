#!/usr/bin/env bash
# Fails if any source file under crates/*/src names a language, other than the one
# file allowed to: crates/leyline-lang/src/domain/registry.rs. Tests directories are not
# checked. A name that is also part of ordinary words, rust, counts only between
# characters that are not letters or digits (any case), so `is_rust`, `RUST_X` and
# `Rust` are refused and `trust`, `rustc` and `rustfmt` pass; tsx counts the same way;
# the others count anywhere. json and toml are not checked: they are also the formats
# Leyline reads and writes (`--json`, `language.toml`).
set -euo pipefail
cd "$(dirname "$0")/.."
status=0
found=$(grep -rniE 'python|haskell|typescript|javascript|markdown|(^|[^[:alnum:]])(rust|tsx)([^[:alnum:]]|$)' crates/*/src) || status=$?
if [ "$status" -ge 2 ]; then
  echo "check-language-neutral: grep failed (status $status)" >&2
  exit "$status"
fi
matches=$(printf '%s\n' "$found" | grep -v '^crates/leyline-lang/src/domain/registry\.rs:' | grep -v '^$' || true)
if [ -n "$matches" ]; then
  echo "language names found outside crates/leyline-lang/src/domain/registry.rs:" >&2
  echo "$matches" >&2
  exit 1
fi
echo "language-neutral: ok"

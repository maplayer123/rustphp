#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
shopt -s nullglob
parts=(wiki-bundle.tar.gz.part*)
if (( ${#parts[@]} == 0 )); then
  echo "Missing wiki bundle parts in $PWD" >&2
  exit 1
fi
tmp=".wiki-bundle.tar.gz.tmp"
cat "${parts[@]}" > "$tmp"
expected="148e011940361518b77b6cd0d50b341a226f5450cdc0eff28b39e085271654f3"
actual="$(sha256sum "$tmp" | awk '{print $1}')"
if [[ "$actual" != "$expected" ]]; then
  echo "Bundle checksum mismatch: $actual" >&2
  rm -f "$tmp"
  exit 1
fi
tar -xzf "$tmp" -C .
rm -f "$tmp"
echo "Restored RustPHP encyclopedia example."

#!/bin/sh
# SPDX-FileCopyrightText: 2026 Paul Bunch
# SPDX-License-Identifier: Apache-2.0
#
# Soft file-size report for first-party Rust sources.
# Prints only outliers: SMALL (<40), WARN (>=800), ERROR (>=1500).
# Lines are total file lines, tests included. If tests dominate a file,
# extract them to a sibling tests.rs before splitting production code.
# Medium files stay silent; vendor/ and target/ are excluded.
# Informational only: file-size violations do not change the exit code.
#
# Thresholds can be overridden per run:
#   VVV_FILE_SMALL_MAX=40 VVV_FILE_WARN=800 VVV_FILE_ERROR=1500 \
#     scripts/check-file-sizes.sh

set -u

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)

SMALL_MAX=${VVV_FILE_SMALL_MAX:-40}
WARN_LINES=${VVV_FILE_WARN:-800}
ERROR_LINES=${VVV_FILE_ERROR:-1500}

if [ ! -d "$REPO_ROOT/crates" ]; then
  echo "error: crates/ not found at $REPO_ROOT" >&2
  exit 1
fi

cd "$REPO_ROOT" || exit 1

printf 'File-size report (informational; medium files stay silent)\n'
printf 'Thresholds: SMALL < %s, WARN >= %s, ERROR >= %s\n\n' \
  "$SMALL_MAX" "$WARN_LINES" "$ERROR_LINES"

find crates -type f -name '*.rs' ! -path '*/target/*' |
while IFS= read -r file; do
  lines=$(wc -l < "$file" | tr -d ' ')
  base=$(basename "$file")
  small_ok=1
  case "$base" in
    mod.rs | lib.rs | main.rs | tests.rs | build.rs) small_ok=0 ;;
  esac
  case "$file" in
    */tests/*) small_ok=0 ;;
  esac
  if [ "$lines" -ge "$ERROR_LINES" ]; then
    printf 'ERROR %6s  %s\n' "$lines" "$file"
  elif [ "$lines" -ge "$WARN_LINES" ]; then
    printf 'WARN  %6s  %s\n' "$lines" "$file"
  elif [ "$lines" -lt "$SMALL_MAX" ] && [ "$small_ok" -eq 1 ]; then
    printf 'SMALL %6s  %s\n' "$lines" "$file"
  fi
done | sort -k2 -nr

printf '\n'
total=$(find crates -type f -name '*.rs' ! -path '*/target/*' | wc -l | tr -d ' ')
printf 'Scanned %s Rust files under crates/ (vendor/ and target/ excluded)\n' "$total"
for dir in crates/*/; do
  [ -d "$dir" ] || continue
  count=$(find "$dir" -type f -name '*.rs' ! -path '*/target/*' | wc -l | tr -d ' ')
  printf '  %-12s %s\n' "$(basename "${dir%/}")" "$count"
done

exit 0

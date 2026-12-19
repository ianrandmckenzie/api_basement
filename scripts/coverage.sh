#!/usr/bin/env bash

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

REPORT_DIR="$ROOT_DIR/target/coverage"
LCOV_DIR="$REPORT_DIR/lcov"
HTML_DIR="$REPORT_DIR/html"
ROOT_THRESHOLD="${COVERAGE_ROOT_SOFT_THRESHOLD:-75}"

mkdir -p "$LCOV_DIR" "$HTML_DIR/root" "$HTML_DIR/desktop"

cargo llvm-cov --workspace --lcov --output-path "$LCOV_DIR/root.info"
cargo llvm-cov --manifest-path src-tauri/Cargo.toml --lcov --output-path "$LCOV_DIR/desktop.info"

cargo llvm-cov --workspace --html --no-run --output-dir "$HTML_DIR/root"
cargo llvm-cov --manifest-path src-tauri/Cargo.toml --html --no-run --output-dir "$HTML_DIR/desktop"

root_summary="$(cargo llvm-cov --workspace --summary-only --no-run 2>&1)"
desktop_summary="$(cargo llvm-cov --manifest-path src-tauri/Cargo.toml --summary-only --no-run 2>&1)"

root_line="$(printf '%s\n' "$root_summary" | awk '$1 == "TOTAL" { gsub(/%/, "", $10); print $10; exit }')"
root_functions="$(printf '%s\n' "$root_summary" | awk '$1 == "TOTAL" { gsub(/%/, "", $7); print $7; exit }')"
desktop_line="$(printf '%s\n' "$desktop_summary" | awk '$1 == "TOTAL" { gsub(/%/, "", $10); print $10; exit }')"
desktop_functions="$(printf '%s\n' "$desktop_summary" | awk '$1 == "TOTAL" { gsub(/%/, "", $7); print $7; exit }')"

if [[ -z "$root_line" || -z "$root_functions" || -z "$desktop_line" || -z "$desktop_functions" ]]; then
  echo "Unable to parse coverage totals." >&2
  exit 1
fi

if awk -v value="$root_line" -v threshold="$ROOT_THRESHOLD" 'BEGIN { exit (value + 0 < threshold + 0) ? 0 : 1 }'; then
  threshold_status=":warning: Below the soft ${ROOT_THRESHOLD}% root line threshold"
  threshold_marker="warning"
else
  threshold_status=":white_check_mark: Meets the soft ${ROOT_THRESHOLD}% root line threshold"
  threshold_marker="passed"
fi

summary_file="$REPORT_DIR/coverage-summary.md"
cat >"$summary_file" <<EOF
<!-- coverage-summary -->
# Rust coverage summary

| Package | Line coverage | Function coverage |
| --- | ---: | ---: |
| Root application | ${root_line}% | ${root_functions}% |
| Desktop/Tauri | ${desktop_line}% | ${desktop_functions}% |

**Phase 2 status:** ${threshold_status}

LCOV: \`target/coverage/lcov/root.info\`, \`target/coverage/lcov/desktop.info\`
EOF

cat "$summary_file"

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  cat "$summary_file" >>"$GITHUB_STEP_SUMMARY"
fi

printf '\nSoft threshold marker: %s\n' "$threshold_marker"

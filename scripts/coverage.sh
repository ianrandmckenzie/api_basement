#!/usr/bin/env bash

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

REPORT_DIR="$ROOT_DIR/target/coverage"
LCOV_DIR="$REPORT_DIR/lcov"
HTML_DIR="$REPORT_DIR/html"
ROOT_THRESHOLD="${COVERAGE_ROOT_THRESHOLD:-75}"
DESKTOP_LINE_THRESHOLD="${COVERAGE_DESKTOP_LINE_THRESHOLD:-90}"
DESKTOP_FUNCTION_THRESHOLD="${COVERAGE_DESKTOP_FUNCTION_THRESHOLD:-60}"
FRONTEND_CRITICAL_THRESHOLD="${COVERAGE_FRONTEND_CRITICAL_THRESHOLD:-90}"
COMBINED_LINE_THRESHOLD="${COVERAGE_COMBINED_LINE_THRESHOLD:-85}"
COMBINED_FUNCTION_THRESHOLD="${COVERAGE_COMBINED_FUNCTION_THRESHOLD:-65}"
COMBINED_BRANCH_THRESHOLD="${COVERAGE_COMBINED_BRANCH_THRESHOLD:-25}"
THRESHOLD_TOLERANCE="${COVERAGE_THRESHOLD_TOLERANCE:-0.5}"
rust_branch_coverage=false
if rustc --version | grep -q nightly; then
  rust_branch_coverage=true
fi

run_llvm_cov() {
  if [[ "$rust_branch_coverage" == "true" ]]; then
    cargo llvm-cov --branch "$@"
  else
    cargo llvm-cov "$@"
  fi
}

rm -f "$LCOV_DIR/root.info" "$LCOV_DIR/desktop.info" "$LCOV_DIR/frontend.info"
mkdir -p "$LCOV_DIR" "$HTML_DIR/root" "$HTML_DIR/desktop"

# --all-targets includes the CLI binary unit tests in root coverage.
run_llvm_cov --workspace --all-targets \
  --lcov --output-path "$LCOV_DIR/root.info"
run_llvm_cov --workspace --all-targets --html --no-run \
  --output-dir "$HTML_DIR/root"

run_llvm_cov --manifest-path src-tauri/Cargo.toml \
  --ignore-filename-regex 'src-tauri/src/main\.rs$' \
  --lcov --output-path "$LCOV_DIR/desktop.info"
run_llvm_cov --manifest-path src-tauri/Cargo.toml \
  --ignore-filename-regex 'src-tauri/src/main\.rs$' \
  --html --no-run --output-dir "$HTML_DIR/desktop"

FRONTEND_COVERAGE_DIR="$REPORT_DIR" npm run test:frontend:coverage

lcov_metric() {
  local file="$1"
  local metric="$2"
  awk -v metric="$metric" '
    $0 ~ "^" metric ":" {
      split($0, value, ":")
      sum += value[2]
    }
    END { print sum + 0 }
  ' "$file"
}

coverage_percentage() {
  local covered="$1"
  local total="$2"
  if [[ "$total" == "0" ]]; then
    echo "0.00"
  else
    awk -v covered="$covered" -v total="$total" \
      'BEGIN { printf "%.2f", (covered / total) * 100 }'
  fi
}

root_line="$(coverage_percentage "$(lcov_metric "$LCOV_DIR/root.info" LH)" "$(lcov_metric "$LCOV_DIR/root.info" LF)")"
root_functions="$(coverage_percentage "$(lcov_metric "$LCOV_DIR/root.info" FNH)" "$(lcov_metric "$LCOV_DIR/root.info" FNF)")"
root_branches="$(coverage_percentage "$(lcov_metric "$LCOV_DIR/root.info" BRH)" "$(lcov_metric "$LCOV_DIR/root.info" BRF)")"
desktop_lines_covered="$(lcov_metric "$LCOV_DIR/desktop.info" LH)"
desktop_lines_total="$(lcov_metric "$LCOV_DIR/desktop.info" LF)"
desktop_line="$(coverage_percentage "$desktop_lines_covered" "$desktop_lines_total")"
desktop_functions="$(coverage_percentage "$(lcov_metric "$LCOV_DIR/desktop.info" FNH)" "$(lcov_metric "$LCOV_DIR/desktop.info" FNF)")"
desktop_branches="$(coverage_percentage "$(lcov_metric "$LCOV_DIR/desktop.info" BRH)" "$(lcov_metric "$LCOV_DIR/desktop.info" BRF)")"

frontend_covered_lines="$(node -e "console.log(require('$REPORT_DIR/summary.json').coveredLines)")"
frontend_total_lines="$(node -e "console.log(require('$REPORT_DIR/summary.json').totalLines)")"
frontend_line="$(node -e "console.log(require('$REPORT_DIR/summary.json').lineCoverage.toFixed(2))")"
frontend_critical="$(node -e "console.log(require('$REPORT_DIR/summary.json').criticalLineCoverage.toFixed(2))")"
frontend_functions="$(node -e "console.log(require('$REPORT_DIR/summary.json').functionCoverage.toFixed(2))")"
frontend_branches="$(node -e "console.log(require('$REPORT_DIR/summary.json').branchCoverage.toFixed(2))")"
desktop_functions_covered="$(lcov_metric "$LCOV_DIR/desktop.info" FNH)"
desktop_functions_total="$(lcov_metric "$LCOV_DIR/desktop.info" FNF)"
desktop_branches_covered="$(lcov_metric "$LCOV_DIR/desktop.info" BRH)"
desktop_branches_total="$(lcov_metric "$LCOV_DIR/desktop.info" BRF)"
frontend_functions_covered="$(node -e "console.log(require('$REPORT_DIR/summary.json').coveredFunctions)")"
frontend_functions_total="$(node -e "console.log(require('$REPORT_DIR/summary.json').totalFunctions)")"
frontend_branches_covered="$(node -e "console.log(require('$REPORT_DIR/summary.json').coveredBranches)")"
frontend_branches_total="$(node -e "console.log(require('$REPORT_DIR/summary.json').totalBranches)")"

combined_line="$(awk \
  -v desktop_covered="$desktop_lines_covered" \
  -v desktop_total="$desktop_lines_total" \
  -v frontend_covered="$frontend_covered_lines" \
  -v frontend_total="$frontend_total_lines" \
  'BEGIN { printf "%.2f", ((desktop_covered + frontend_covered) / (desktop_total + frontend_total)) * 100 }')"
combined_functions="$(coverage_percentage \
  "$((desktop_functions_covered + frontend_functions_covered))" \
  "$((desktop_functions_total + frontend_functions_total))")"
combined_branches="$(coverage_percentage \
  "$((desktop_branches_covered + frontend_branches_covered))" \
  "$((desktop_branches_total + frontend_branches_total))")"

threshold_result() {
  local value="$1"
  local threshold="$2"
  awk -v value="$value" -v threshold="$threshold" -v tolerance="$THRESHOLD_TOLERANCE" \
    'BEGIN { exit (value + tolerance >= threshold) ? 0 : 1 }'
}

failures=()
threshold_status() {
  local value="$1"
  local threshold="$2"
  local label="$3"
  if threshold_result "$value" "$threshold"; then
    echo ":white_check_mark: ${label}: ${value}% (threshold ${threshold}%, tolerance ${THRESHOLD_TOLERANCE}%)"
  else
    failures+=("${label}: ${value}% below ${threshold}%")
    echo ":x: ${label}: ${value}% (threshold ${threshold}%, tolerance ${THRESHOLD_TOLERANCE}%)"
  fi
}

summary_file="$REPORT_DIR/coverage-summary.md"
{
  echo "<!-- coverage-summary -->"
  echo "# Coverage summary"
  echo
  echo "| Scope | Lines | Functions | Branches |"
  echo "| --- | ---: | ---: | ---: |"
  echo "| Root application | ${root_line}% | ${root_functions}% | ${root_branches}% |"
  echo "| Desktop/Tauri* | ${desktop_line}% | ${desktop_functions}% | ${desktop_branches}% |"
  echo "| Frontend | ${frontend_line}% | ${frontend_functions}% | ${frontend_branches}% |"
  echo "| Combined desktop + frontend | ${combined_line}% | ${combined_functions}% | ${combined_branches}% |"
  echo
  echo "Frontend critical flows: **${frontend_critical}%**."
  echo
  threshold_status "$root_line" "$ROOT_THRESHOLD" "Root line coverage"
  threshold_status "$desktop_line" "$DESKTOP_LINE_THRESHOLD" "Desktop line coverage"
  threshold_status "$desktop_functions" "$DESKTOP_FUNCTION_THRESHOLD" "Desktop function coverage"
  threshold_status "$frontend_critical" "$FRONTEND_CRITICAL_THRESHOLD" "Frontend critical flow coverage"
  threshold_status "$combined_line" "$COMBINED_LINE_THRESHOLD" "Combined line coverage"
  threshold_status "$combined_functions" "$COMBINED_FUNCTION_THRESHOLD" "Combined function coverage"
  threshold_status "$combined_branches" "$COMBINED_BRANCH_THRESHOLD" "Combined branch coverage"
  echo
  echo '\* Tauri `src/main.rs` startup is excluded because it requires a live WebView runtime.'
  echo
  echo 'Reports: `target/coverage/lcov/{root,desktop,frontend}.info` and `target/coverage/html/`.'
} >"$summary_file"

cat "$summary_file"

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  cat "$summary_file" >>"$GITHUB_STEP_SUMMARY"
fi

if (( ${#failures[@]} > 0 )); then
  printf '\nMeaningful coverage regressions:\n' >&2
  printf ' - %s\n' "${failures[@]}" >&2
  exit 1
fi

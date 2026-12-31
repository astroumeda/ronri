#!/bin/bash
# Runs the test classes side by side. Usage: tests/run.sh
cd "$(dirname "$0")/.."; tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT; export RONRI_STATE="$tmp/state"; pids=()
for t in tests.test_ronri tests.test_studio tests.test_code.Values tests.test_code.Output_ $(sed -n '/^class Programs/,/^class Truths/s/.*def \(test_[a-z_]*\).*/tests.test_code.Programs.\1/p' tests/test_code.py) tests.test_code.Truths tests.test_hide tests.test_revise tests.test_logic tests.test_units tests.test_parts tests.test_stats tests.test_digits tests.test_whatif tests.test_story tests.test_levels tests.test_formula tests.test_adopt tests.test_github tests.test_tutorial tests.test_tex.Reading tests.test_tex.Tables tests.test_tex.Editing $(sed -n '/^class Running/,$s/.*def \(test_[a-z_]*\).*/tests.test_tex.Running.\1/p' tests/test_tex.py); do
  (python3 -W ignore -m unittest "$t" > "$tmp/$t" 2>&1; code=$?; [ $code = 0 ] || cat "$tmp/$t"; echo "$t: $(grep '^Ran' "$tmp/$t") $(tail -1 "$tmp/$t")"; exit $code) & pids+=($!)
done
bad=0; for p in "${pids[@]}"; do wait "$p" || bad=1; done; exit $bad

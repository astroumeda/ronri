#!/bin/bash
# Compares both versions on papers made at random: tools/fuzz.sh FOLDER SEED [FOLDER OF THE PYTHON VERSION]
cd "$(dirname "$0")/.."; py="$(cd "${3:-../ronri}" && pwd)"; export PYTHONDONTWRITEBYTECODE=1; mkdir -p "$1"
for k in tale:1000 logic:300 values:1000 text:1000 forms:1000 import:400 edges:600; do
  /usr/bin/python3 tools/fuzzcheck.py "$py" "$1/${k%:*}.jsonl" "${k#*:}" "$2" "${k%:*}" 2>&1 | tail -4 | cut -c1-1500 &
done; wait
cat "$1"/{tale,logic,values,text,forms,import,edges}.jsonl > "$1/all.jsonl"
RONRI_CHECKS="$1/all.jsonl" cargo test --offline --release --test parity more -- --nocapture 2>&1 | grep -v "Compiling\|Finished\|Running\|^running\|^test\|^$\|note:\|assertion\|left:\|right:\|failures:\|error: test"

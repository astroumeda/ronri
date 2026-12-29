#!/bin/bash
# Makes golden/ anew: runs the tests of the Python version and notes every paper they read and what came of it.
# Usage: tools/record.sh [FOLDER OF THE PYTHON VERSION]     nothing is written there
set -e
cd "$(dirname "$0")/.."; core="$PWD"; py="$(cd "${1:-../ronri}" && pwd)"; tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/rec" "$tmp/bin" golden
printf '#!/bin/bash\nexec /usr/bin/python3 "$@"\n' > "$tmp/bin/python3"; chmod +x "$tmp/bin/python3"
export PYTHONDONTWRITEBYTECODE=1
(cd "$py"; RONRI_TOOLS="$core/tools" RONRI_REC="$tmp/rec" PYTHONPATH="$core/tools/record:$py" PATH="$tmp/bin:$PATH" bash tests/run.sh > "$tmp/log" 2>&1) || { tail -20 "$tmp/log"; exit 1; }
/usr/bin/python3 tools/merge.py "$tmp" golden
PYTHONPATH="$py:$core/tools" /usr/bin/python3 tools/regex.py golden/papers.jsonl golden/regex.jsonl
PYTHONPATH="$py" /usr/bin/python3 tools/calls.py "$py" golden/calls.jsonl 40 7 golden/papers.jsonl

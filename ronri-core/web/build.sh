#!/bin/bash
# Builds the page. Usage: web/build.sh [output folder]     The result is a folder of plain files that any web server can hand out.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-../ronri-web}"; py=../ronri
grep -q "^The standard library of Rust $(rustc --version | cut -d' ' -f2)$" web/licences.txt || { echo "web/licences.txt is of another version of Rust. Run ../ronri-app/tools/licences.py" >&2; exit 1; }
cargo build --offline --profile web --target wasm32-unknown-unknown --lib
mkdir -p "$out/tutorial" "$out/examples/results/fall" "$out/examples/results/sleep"
cp target/wasm32-unknown-unknown/web/ronri_core.wasm "$out/ronri.wasm"
cp web/core.js "$py"/ronri/web/{app.js,editor.js,style.css} "$out/"
cp "$py"/ronri/tutorial/* "$out/tutorial/"
cp "$py"/examples/*.{tex,bib,pdf,py,csv} "$out/examples/"
for x in fall sleep; do cp "web/results/$x.json" "$out/examples/results/$x/code.json"; done
{
  echo '<!DOCTYPE html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Licences</title><style>:root{color-scheme:light dark}pre{font:12px/1.5 ui-monospace,Consolas,monospace;white-space:pre-wrap;overflow-wrap:anywhere;max-width:84ch;margin:24px auto;padding:0 20px}</style><pre>'
  sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' web/licences.txt; echo '</pre></html>'
} > "$out/licences.html"
# only its own files, and no connection to anywhere else
safe="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'"
sed -e "s|<meta charset=\"utf-8\">|&\n<meta http-equiv=\"Content-Security-Policy\" content=\"$safe\">|" -e 's|="/|="|g' -e 's|<script src="editor.js">|<script src="core.js"></script>\n&|' "$py/ronri/web/index.html" > "$out/index.html"
du -sh "$out"

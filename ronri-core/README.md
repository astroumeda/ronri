# ronri-core

The core of Ronri in Rust, for the Mac, Windows and the browser. It depends on no other library.
The Python version in `../ronri` remains the reference: both have to read every paper in the same way and say the same about it.

| Ported | Not yet |
|---|---|
| LaTeX and `.ronri`, logic lines, `def`, `class`, `import` of both and of statements | the check on GitHub (`.github/ronri.pyz`) |
| papers in several files, tables, units, conditions over values | the connection to the Claude app |
| the whole checker: logic, truth, values in the text, statistics, formulas | the command line, except for `check` |
| the map, every edit on it, versions, comparing, proposals, marking up a paper | |
| the editor in a browser, without a server that computes | |
| on a computer: running programs, LaTeX to PDF, commits, the `claude` command | |

```bash
cargo run --release -- check paper.tex
cargo test --release
bash tools/fuzz.sh /tmp/fuzz 1
```

## In the browser

`web/build.sh` makes `../ronri-web`: a folder of plain files that any web server can hand out. It needs the target `wasm32-unknown-unknown` of Rust and nothing else.

```bash
bash web/build.sh && python3 -m http.server 8765 --bind 127.0.0.1 --directory ../ronri-web
```

The papers stay in the browser (IndexedDB). The page connects to nothing but the folder it came from, and its security policy forbids anything else. A browser may clear its storage, so a paper can be downloaded as a zip file, with its pictures, data and saved results, and imported again. Versions are not in that file.

`node web/test.js [CALLS.jsonl …]` puts the recorded requests to `ronri.wasm` as it was built.

| | |
|---|---|
| `src/re.rs`, `py.rs`, `big.rs` | regular expressions, expressions and whole numbers as Python has them |
| `src/text.rs`, `map.rs`, `json.rs` | text, ordered dictionaries, JSON |
| `src/value.rs`, `eval.rs`, `output.rs`, `code.rs` | values, conditions, results of programs and whether they are current |
| `src/check.rs`, `truth.rs`, `stats.rs`, `formula.rs` | the checker |
| `src/view.rs`, `edit.rs`, `revise.rs`, `adopt.rs`, `claude.rs`, `convert.rs` | the map, editing, comparing two states, marking up, requests to Claude, templates |
| `src/app.rs`, `wasm.rs` | what the editor asks for, over files in memory, and the door to it from a page |
| `src/desk/` | the same over a real folder, for the app in `../ronri-app`: programs, LaTeX, git, the `claude` command |
| `tools/desk.py` | puts the same requests to both versions, each over its own copy of a folder, and compares the answers and the files left behind: `/usr/bin/python3 tools/desk.py ../ronri /tmp/desk` |
| `web/` | the page around it: storage, zip files, building, its test. The editor itself is `../ronri/ronri/web` |
| the others | as the files of the same name in the Python version |
| `tools/calls.py` | notes what the Python version answers to requests made at random; `RONRI_CALLS=file.jsonl cargo test --release more` puts them to this one |
| `golden/`, `tools/record.sh` | what the Python version makes of the papers in its tests, and how that is noted |
| `tools/fuzz.sh`, `fuzzcheck.py` | both versions on papers made at random; the first number is the seed |
| `tools/fuzz.py`, `corpus.py` | the same for reading alone, also for the documents of a TeX installation |

`RONRI_CORPUS=file.jsonl cargo test --release corpus` compares what is read, `RONRI_CHECKS=file.jsonl cargo test --release more` what is checked.

A formula nested more than about a thousand deep stops both versions. The page then says so, starts the checker again and keeps what was saved.

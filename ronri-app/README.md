# ronri-app

Ronri as one program for the Mac and for Windows, made with [Tauri](https://tauri.app). Python is not needed to use it, except for papers whose own programs are written in Python. LaTeX has to be installed to make a PDF.

| | Mac | Windows |
|---|---|---|
| State | built and tested on macOS 26, Apple silicon | built and operated by a script on a Windows computer of GitHub (x64, MiKTeX) at every push; no person has used it on a PC yet |
| Pages of the PDF | PDFKit | Windows.Data.Pdf |
| LaTeX | MacTeX | TeX Live or MiKTeX |

## Building

On a Mac, with Rust 1.94 or later. The result is `dist/Ronri.app`.

```bash
./build.sh
```

On Windows 11, or 10 with WebView2, with Rust and the C++ build tools of Visual Studio. The result is `target\release\Ronri.exe`. The folders `ronri`, `ronri-core` and `ronri-app` have to be next to each other.

```
cargo build --release
```

On a Mac, the code for Windows can be checked, but not built into a program:

```bash
cargo check --locked --target x86_64-pc-windows-msvc
```

GitHub does the same for Windows at every push: `../.github/workflows/windows.yml`. It also starts the app there, adds the examples, runs their programs, makes the PDF with MiKTeX in a folder with a space and Japanese in its name, saves, and closes. Then it compares what the core answers with what it answered on a Mac (`../ronri-core/tests/mac.json`).

If you are signed in to GitHub, you can download the app for Windows from the latest [run](https://github.com/astroumeda/ronri/actions/workflows/windows.yml?query=branch%3Amain+is%3Asuccess), under Artifacts, for 14 days. It is not signed.

What only a person at a Windows PC can tell:

1. The first start of a downloaded, unsigned program: Windows warns, and may need WebView2 on Windows 10.
2. Typing Japanese with the input method, the mouse, and choosing a folder in the dialog of the system.
3. The size and sharpness of the pages, on a screen with 150 % scaling too.
4. Ctrl+R and F5 run the paper and do not load the page anew.
5. TeX Live, whose options differ from those of MiKTeX.
6. The `claude` command: a `claude.exe` is used before a `claude.cmd`, which cannot be given text of several lines.

## What to know

- The app keeps its papers in `~/Ronri`, as the earlier app does, unless another folder is chosen. Which programs may run is shared with it too. The two should not have the same paper open at once; if they do, the second one to save is told that the file has changed.
- Not here yet: setting up the check on GitHub, and connecting to the Claude app. The `claude` command, if it is installed, can be asked directly.
- The page may not connect to anything on the internet. The app itself only starts the programs a person allowed, LaTeX, git, and the `claude` command when asked.
- Quitting saves first. Ending the app from the Dock, or logging out, ends it at once: what was typed in the last quarter of a second may be lost.
- `dist/Ronri.app` is signed only for the computer it was built on. Before it can be handed to others without a warning, it has to be signed and notarized with an Apple developer account; for Windows, a code signing certificate does the same.

- The Mac app is made of 231 Rust packages of others: five under MPL-2.0, the rest under permissive licences such as MIT, Apache, BSD, Zlib and Unicode, none under the GPL. Whoever distributes the app has to pass on their licence texts, which are in it (see below).

## Files

| | |
|---|---|
| `src/main.rs` | the window, saving before it closes, the folder |
| `src/menu.rs`, `src/pdf.rs` | the menus of the Mac, drawing pages on Windows |
| `src/desk.js` | lets the page ask the app instead of a server |
| `build.rs` | takes the page, the tutorial and the examples from `../ronri` |
| `tools/test.py` | starts the app in a folder of its own, operates it, and checks what is left behind |

Everything else is in `../ronri-core/src/desk`.

```bash
cargo build --release --features selftest && python3 tools/test.py /tmp/ronri-app-test
```

## Licences

The app contains packages of others. Their licence texts are in [`licences.txt`](licences.txt), which the app shows too: at the end of the tutorial, and on a Mac under Help. After a change of `Cargo.lock` or of the version of Rust, make it anew:

```bash
python3 tools/licences.py
```

GitHub does not build the app for Windows if the file does not name what the app is made of.

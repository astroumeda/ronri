# ronri-app

Ronri as one program for the Mac and for Windows, made with [Tauri](https://tauri.app). Python is not needed to use it, except for papers whose own programs are written in Python. LaTeX has to be installed to make a PDF.

| | Mac | Windows |
|---|---|---|
| State | built and tested on macOS 26, Apple silicon | the code passes the Rust compiler's check for Windows, but no program has been built or tried yet |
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

To try first on a Windows computer, because no check here can tell:

1. It starts, shows the examples, and saves (also with a folder whose name has spaces or Japanese in it).
2. Run: a Python program, stopping it, and one that starts another program.
3. The PDF with TeX Live and with MiKTeX, whose options differ; clicking a page to find its source; a LaTeX error at the right line.
4. The size and sharpness of the pages, on a screen with 150 % scaling too.
5. Ctrl+R and F5 run the paper and do not load the page anew; closing the window saves first.
6. The `claude` command: a `claude.exe` is used before a `claude.cmd`, which cannot be given text of several lines.

## What to know

- The app keeps its papers in `~/Ronri`, as the earlier app does, unless another folder is chosen. Which programs may run is shared with it too. The two should not have the same paper open at once; if they do, the second one to save is told that the file has changed.
- Not here yet: setting up the check on GitHub, and connecting to the Claude app. The `claude` command, if it is installed, can be asked directly.
- The page may not connect to anything on the internet. The app itself only starts the programs a person allowed, LaTeX, git, and the `claude` command when asked.
- Quitting saves first. Ending the app from the Dock, or logging out, ends it at once: what was typed in the last quarter of a second may be lost.
- `dist/Ronri.app` is signed only for the computer it was built on. Before it can be handed to others without a warning, it has to be signed and notarized with an Apple developer account; for Windows, a code signing certificate does the same.

- The Mac app is made of 231 Rust packages of others: five under MPL-2.0, the rest under permissive licences such as MIT, Apache, BSD, Zlib and Unicode, none under the GPL. Whoever distributes the app has to pass on their licence texts, which is not done yet.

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

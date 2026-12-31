"""Running a paper: check the argument, typeset it, and bring every error back to a line of the source."""
from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from typing import List, Optional, Tuple

from .model import Diag
from .parts import printable

STY = os.path.join(os.path.dirname(os.path.abspath(__file__)), "latex")
UNICODE = re.compile(r"luatexja|ltj[a-z]*article|fontspec|unicode-math|\\directlua|[ぁ-んァ-ヶ一-龥가-힣]")
PAGES_JS = """ObjC.import('PDFKit');ObjC.import('AppKit');
function run(a){const d=$.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(a[0])),k=Number(a[2]),first=Number(a[3]),last=Number(a[4]),out=[];
for(let i=first-1;i<Math.min(d.pageCount,last);i++){const p=d.pageAtIndex(i),b=p.boundsForBox(1),w=Math.round(b.size.width*k),h=Math.round(b.size.height*k);
const r=$.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(null,w,h,8,4,true,false,$.NSDeviceRGBColorSpace,0,0);
const c=$.NSGraphicsContext.graphicsContextWithBitmapImageRep(r);$.NSGraphicsContext.setCurrentContext(c);$.NSColor.whiteColor.set;$.NSRectFill($.NSMakeRect(0,0,w,h));
const t=$.NSAffineTransform.transform;t.scaleBy(k);t.concat;p.drawWithBoxToContext(1,c.CGContext);
r.representationUsingTypeProperties(4,$.NSDictionary.dictionary).writeToFileAtomically(a[1]+'-'+(i+1)+'.png',true);out.push([b.size.width,b.size.height]);}
return JSON.stringify(out)}"""


class RunError(Exception):
    pass


OLD_STYLES = {"5bfd076735aa12f12faca6b90adb8b34436a6bf601b0dd65e376b6231615fcfb", "acd7e9d5a4021d19a428bb966f48b0827dcfdde3d39769b32ba51ec5862b32ca"}  # what earlier versions put next to a paper


def place_style(folder: str) -> None:
    """Put ronri.sty next to the paper, so that it also typesets without the app. A copy that somebody changed stays."""
    to = os.path.join(folder, "ronri.sty")
    if os.path.exists(to):
        with open(to, "rb") as f:
            if hashlib.sha256(f.read()).hexdigest() not in OLD_STYLES:
                return
    shutil.copyfile(os.path.join(STY, "ronri.sty"), to)


def find_tex(name: str) -> Optional[str]:
    return shutil.which(name) or next((p for p in [f"/Library/TeX/texbin/{name}"] if os.access(p, os.X_OK)), None)


def engine_for(text: str) -> str:
    m = re.search(r"^%\s*!TEX\s+(?:TS-)?program\s*=\s*(\w+)", text, re.M | re.I)
    if m and m[1].lower() in ("pdflatex", "lualatex", "xelatex"):
        return m[1].lower()
    return "lualatex" if UNICODE.search(text) else "pdflatex"


def environment(folder: str) -> dict:
    env = dict(os.environ)
    env["PATH"] = env.get("PATH", "") + ":/Library/TeX/texbin"
    env["max_print_line"] = "10000"  # keep each message on one line
    for key in ("TEXINPUTS", "BIBINPUTS", "BSTINPUTS"):
        env[key] = os.pathsep.join([".", folder, STY, env.get(key, "")]) + os.pathsep
    return env


def compile(path: str, text: str, build: str, full: bool = False) -> Tuple[Optional[str], List[Diag]]:
    """Typeset text as if it were the content of path. Returns the PDF, if there is one, and what LaTeX complained about."""
    name = engine_for(text)
    engine, folder = find_tex(name), os.path.dirname(os.path.abspath(path))
    if not engine:
        raise RunError(f"{name} was not found. Install a TeX distribution such as MacTeX")
    os.makedirs(build, exist_ok=True)
    src, pdf = os.path.join(build, "paper.tex"), os.path.join(build, "paper.pdf")
    with open(src, "w", encoding="utf-8") as f:
        f.write(("\\PassOptionsToPackage{full}{ronri}" if full else "") + printable(text))  # on the first line, so that no line number changes
    if os.path.exists(pdf):
        os.remove(pdf)
    env, flags = environment(folder), ["-no-shell-escape", "-interaction=nonstopmode", "-file-line-error", "-synctex=1"]

    def step(cmd, cwd=folder):
        try:
            return subprocess.run(cmd, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=180)
        except subprocess.TimeoutExpired:
            raise RunError(f"{os.path.basename(cmd[0])} did not finish within three minutes")

    def aux() -> bytes:
        got = b""
        for ext in ("aux", "toc", "out", "bbl"):
            try:
                with open(os.path.join(build, "paper." + ext), "rb") as f:
                    got += f.read()
            except OSError:
                pass
        return got

    diags, tool = [], None
    for turn in range(4):
        before = aux()
        step([engine, *flags, f"-output-directory={build}", src])
        after = aux()
        if turn == 0:
            if os.path.exists(os.path.join(build, "paper.bcf")):
                tool = find_tex("biber")
            elif b"\\bibdata" in after:
                tool = find_tex("bibtex")
            if tool:
                out = step([tool, "paper"], cwd=build)
                for line in out.stdout.decode("utf-8", "replace").splitlines():
                    m = re.match(r"(?:WARN - |ERROR - |Warning--|I couldn't open|I didn't find)(.*)", line)
                    if m:
                        diags.append(Diag("error" if "couldn't" in line or line.startswith("ERROR") else "warning", "bibliography", line.replace("Warning--", "").replace("WARN - ", "").replace("ERROR - ", ""), where(text, line)))
                if aux() != before:
                    continue
        if aux() == before:
            break
    return (pdf if os.path.exists(pdf) else None), read_log(os.path.join(build, "paper.log"), text) + diags


def where(text: str, message: str) -> int:
    """The line that mentions the name quoted in a message."""
    for key in re.findall(r"[`\"“']([^'\"”]+)['\"”]", message) + re.findall(r'entry for "?([\w:.\-]+)', message):
        at = re.search(rf"\{{[^}}]*{re.escape(key)}[^}}]*\}}", text)
        if at:
            return text.count("\n", 0, at.start()) + 1
    return 0


def read_log(path: str, text: str) -> List[Diag]:
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            lines = f.read().splitlines()
    except OSError:
        return []
    out, seen = [], set()

    def add(level, code, msg, line, notes=()):
        if (code, msg, line) not in seen:
            seen.add((code, msg, line))
            out.append(Diag(level, code, msg, line, list(notes)))

    for i, x in enumerate(lines):
        m = re.match(r"(.*?paper\.tex):(\d+): (.*)", x) or re.match(r"()()! (.*)", x)
        if m and not m[3].startswith(" ==>"):
            msg = re.sub(r"^LaTeX Error: ", "", m[3]).rstrip(".")
            if re.match(r"Emergency stop|\s*==>", msg) and any(d.level == "error" for d in out):
                continue
            hint = next((y for y in lines[i + 1:i + 12] if re.match(r"l\.\d+ ", y)), "")
            at = int(m[2]) if m[2] else int(re.match(r"l\.(\d+)", hint)[1]) if hint else 0
            tail = re.sub(r"^l\.\d+ ", "", hint).strip()
            add("error", "latex", msg, at or where(text, msg), ["at: " + tail[-90:]] if tail else [])
            continue
        m = re.match(r"(?:LaTeX|Package \w+) Warning: ((?:Reference|Citation) .*?) (?:on page \d+ )?undefined(?: on input line (\d+))?", x)
        if m:
            add("warning", "latex", m[1] + " is undefined", int(m[2]) if m[2] else where(text, x))
            continue
        m = re.match(r"Overfull \\hbox \(([\d.]+)pt too wide\).*? at lines (\d+)", x)
        if m and float(m[1]) > 10:
            add("warning", "overfull", f"a line sticks out of the margin by {float(m[1]):.0f}pt", int(m[2]))
    return out


def pages(pdf: str, stem: str, scale: float = 2, first: int = 1, last: int = 80) -> List[Tuple[float, float]]:
    """Render the pages to stem-1.png, stem-2.png, ... and return their sizes in points."""
    if sys.platform == "darwin":
        got = subprocess.run(["/usr/bin/osascript", "-l", "JavaScript", "-e", PAGES_JS, pdf, stem, str(scale), str(first), str(last)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120)
        try:
            return [tuple(x) for x in json.loads(got.stdout.decode() or "null")]
        except (ValueError, TypeError):
            raise RunError("the PDF could not be drawn: " + got.stderr.decode("utf-8", "replace")[-200:])
    gs = shutil.which("gs")
    if not gs:
        raise RunError("showing pages needs Ghostscript")
    subprocess.run([gs, "-q", "-dSAFER", "-dBATCH", "-dNOPAUSE", "-sDEVICE=png16m", f"-dFirstPage={first}", f"-dLastPage={last}", f"-r{72 * scale}", "-dTextAlphaBits=4", "-dGraphicsAlphaBits=4", f"-sOutputFile={stem}-{first if first == last else '%d'}.png", pdf], timeout=180)
    out = []
    while len(out) <= last - first and os.path.exists(f"{stem}-{first + len(out)}.png"):
        with open(f"{stem}-{first + len(out)}.png", "rb") as f:
            head = f.read(24)
        out.append((int.from_bytes(head[16:20], "big") / scale, int.from_bytes(head[20:24], "big") / scale))
    return out


def synctex(args: List[str], build: str) -> List[dict]:
    tool = find_tex("synctex")
    if not tool:
        return []
    run = subprocess.run([tool, *args], cwd=build, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=20)
    out: List[dict] = []
    for line in run.stdout.decode("utf-8", "replace").splitlines():
        key, _, val = line.partition(":")
        if key == "Output":
            out.append({})
        elif out and key in ("Page", "x", "y", "h", "v", "W", "H", "Line", "Input"):
            out[-1][key] = val
    return out


def to_page(build: str, line: int) -> List[dict]:
    got = synctex(["view", "-i", f"{line}:0:{os.path.join(build, 'paper.tex')}", "-o", "paper.pdf"], build)
    return [dict(page=int(r["Page"]), x=float(r["h"]), y=float(r["v"]) - float(r["H"]), w=float(r["W"]), h=float(r["H"])) for r in got if "H" in r]


def to_line(build: str, page: int, x: float, y: float) -> int:
    got = synctex(["edit", "-o", f"{page}:{x}:{y}:paper.pdf"], build)
    return next((int(r["Line"]) for r in got if r.get("Input", "").endswith("paper.tex")), 0)

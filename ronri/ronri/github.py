"""Several authors and git: the history of a paper, and a check on GitHub at every push.

Nothing here commits or pushes. It reads what git knows, and writes two files that the author can commit:

    .github/workflows/ronri.yml     what GitHub does
    .github/ronri.pyz               Ronri itself, in one file, so that nothing has to be installed there
"""
from __future__ import annotations

import io
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from typing import Dict, List, Optional

from . import __version__
from .check import Result, check
from .parser import parse
from .parts import join, segments
from .revise import Comparison

HOME = os.path.dirname(os.path.abspath(__file__))
FLOW, TOOL = ".github/workflows/ronri.yml", ".github/ronri.pyz"
HEAD = "# Written by Ronri. Checks the argument of the paper whenever it changes.\n"
START = '''"""Ronri in one file. Its own data files are opened by name, so it is unpacked first."""
import os, shutil, sys, tempfile, zipfile
folder = tempfile.mkdtemp(prefix="ronri-")
try:
    with zipfile.ZipFile(os.path.dirname(os.path.abspath(__file__))) as z:
        z.extractall(folder)
    sys.path.insert(0, folder)
    sys.dont_write_bytecode = True
    from ronri.cli import main
    code = main()
finally:
    shutil.rmtree(folder, ignore_errors=True)
sys.exit(code)
'''


class GitError(ValueError):
    pass


def root_of(path: str) -> str:
    """The git folder that holds a file, or ""."""
    at = os.path.dirname(os.path.realpath(path))
    while not os.path.exists(os.path.join(at, ".git")):
        up = os.path.dirname(at)
        if up == at:
            return ""
        at = up
    return at


def find_git() -> Optional[str]:
    """On a Mac without the developer tools, /usr/bin/git only opens a window that offers to install them."""
    found = shutil.which("git") or next((p for p in ("/opt/homebrew/bin/git", "/usr/local/bin/git", "/usr/bin/git") if os.access(p, os.X_OK)), None)
    if found == "/usr/bin/git" and sys.platform == "darwin":
        try:
            ok = subprocess.run(["/usr/bin/xcode-select", "-p"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10).returncode == 0
        except (OSError, subprocess.SubprocessError):
            ok = False
        return found if ok else None
    return found


def git(root: str, *args: str) -> Optional[bytes]:
    """Ask git something. It only reads, and runs no hook or helper that the repository names."""
    tool = find_git()
    if not tool:
        return None
    env = {**{k: v for k, v in os.environ.items() if not k.startswith("GIT_")}, "GIT_OPTIONAL_LOCKS": "0", "GIT_TERMINAL_PROMPT": "0", "GIT_NO_LAZY_FETCH": "1", "LC_ALL": "C"}
    try:
        got = subprocess.run([tool, "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "core.quotePath=false", "-c", "log.showSignature=false", "--no-pager", *args],
                             cwd=root, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return None
    return got.stdout if got.returncode == 0 else None


def inside(root: str, path: str) -> str:
    return os.path.relpath(os.path.realpath(path), root).replace(os.sep, "/")


def commits(path: str, most: int = 40) -> List[dict]:
    """The commits that changed the paper or one of its files, the latest first."""
    root = root_of(path)
    if not root or not os.path.isfile(path):
        return []
    near = os.path.dirname(path)
    files = [inside(root, path)] + [inside(root, os.path.join(near, f)) for f in {s[0] for s in segments(parse(path).text)} if f]
    out = git(root, "log", f"-{most}", "--no-ext-diff", "--no-textconv", "--format=%H%x00%cI%x00%an%x00%s", "--", *[":(top,literal)" + f for f in files])
    rows = [line.split("\0") for line in (out or b"").decode("utf-8", "replace").split("\n") if line.count("\0") == 3]
    return [dict(id="git:" + a, time=b[:19], who=c, label=d) for a, b, c, d in rows]


def at_commit(path: str, ref: str) -> Optional[str]:
    """The whole paper as it was in a commit, or None if it was not there yet."""
    root = root_of(path)
    if not root or not re.fullmatch(r"[\w./@{}~^-]+", ref) or ref.startswith("-"):
        return None
    sha = (git(root, "rev-parse", "--verify", "--quiet", "--end-of-options", ref + "^{commit}") or b"").decode().strip()
    if not re.fullmatch(r"[0-9a-f]{40,64}", sha):
        return None
    home = os.path.dirname(inside(root, path))
    read = lambda rel: git(root, "cat-file", "blob", f"{sha}:{home + '/' if home else ''}{rel}")
    data = read(os.path.basename(path))
    if data is None:
        return None
    return join(path, data.decode("utf-8-sig", "replace").replace("\r\n", "\n"), read)


# ---- the check on GitHub ----
def pack() -> bytes:
    """Ronri as one file that python can run. The same Ronri always gives the same bytes."""
    out = io.BytesIO()
    names = [f for f in sorted(os.listdir(HOME)) if f.endswith(".py") or f in ("std.ronri", "guide.md")] + ["latex/ronri.sty"]
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        put = lambda name, data: z.writestr(zipfile.ZipInfo(name, (2020, 1, 1, 0, 0, 0)), data, zipfile.ZIP_DEFLATED)
        put("__main__.py", START.encode())
        for name in names:
            with open(os.path.join(HOME, *name.split("/")), "rb") as f:
                put("ronri/" + name, f.read())
    return out.getvalue()


def workflow(papers: List[str]) -> str:
    steps = "".join(f"""      - name: Check the argument
        if: always()
        env:
          PAPER: {json.dumps(p, ensure_ascii=False)}
          BASE: ${{{{ github.event.pull_request.base.sha || github.event.before }}}}
        run: python3 {TOOL} ci "$PAPER" --base "$BASE"
""" for p in papers)
    return HEAD + f"""# A conclusion that got weaker is reported as a warning. Add --strict to the last line to make it an error.
# Programs of the paper are not run here. Their last results count, if .ronri/<paper>/code.json is committed.
name: Paper
on: [push, pull_request]
permissions:
  contents: read
jobs:
  argument:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
          persist-credentials: false
{steps}"""


def papers_in(text: str) -> List[str]:
    out = []
    for m in re.finditer(r"(?m)^          PAPER: (\".*\")$", text):
        try:
            out.append(json.loads(m[1]))
        except ValueError:
            pass
    return out


def status(path: str) -> dict:
    """Is the paper in a git folder, and is it checked on GitHub?"""
    root = root_of(path)
    if not root:
        return dict(root="", on=False, stale=False)
    try:
        with open(os.path.join(root, FLOW), encoding="utf-8") as f:
            on = inside(root, path) in papers_in(f.read())
        with open(os.path.join(root, TOOL), "rb") as f:
            stale = f.read() != pack()
    except (OSError, UnicodeDecodeError):
        on, stale = False, False
    return dict(root=root, on=on, stale=on and stale)


def setup(path: str) -> List[str]:
    """Write the two files. A workflow that somebody changed by hand is left alone."""
    root = root_of(path)
    if not root:
        raise GitError("this paper is not in a git repository. Make one of its folder first, for example with GitHub Desktop or git init")
    name, flow, tool = inside(root, path), os.path.join(root, *FLOW.split("/")), os.path.join(root, *TOOL.split("/"))
    if "${{" in name or "\n" in name:
        raise GitError("the name of this file cannot be used in a workflow")
    had: List[str] = []
    if os.path.lexists(flow):
        with open(flow, encoding="utf-8", errors="replace") as f:
            now = f.read()
        had = papers_in(now)
        if now != workflow(had):
            if name not in had:
                raise GitError(f"{FLOW} was changed by hand, so it was left alone. Add a step for {name} there yourself")
            had = []
    new: Dict[str, bytes] = {tool: pack()}
    if had or not os.path.lexists(flow):
        new[flow] = workflow([*had, *([] if name in had else [name])]).encode("utf-8")
    out = []
    for file, data in new.items():
        if os.path.islink(file) or not os.path.realpath(file).startswith(os.path.realpath(root) + os.sep):
            raise GitError(f"{os.path.relpath(file, root)} is a link, so nothing was written")
        os.makedirs(os.path.dirname(file), exist_ok=True)
        if os.path.exists(file):
            with open(file, "rb") as f:
                if f.read() == data:
                    continue
        with open(file, "wb") as f:
            f.write(data)
        out.append(os.path.relpath(file, root).replace(os.sep, "/"))
    return out


# ---- what runs there ----
def escape(text: str, inline: bool = False) -> str:
    text = text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    return text.replace(":", "%3A").replace(",", "%2C") if inline else text


def cell(text: str) -> str:
    return re.sub(r"([\\`*_{}\[\]<>|@#])", r"\\\1", " ".join(text.split()))


def ci(path: str, base: str = "", strict: bool = False, draft: bool = False) -> int:
    """Check a paper on GitHub: findings at their lines, a summary, and what became of the conclusions."""
    from .cli import UNFINISHED, finish
    new = check(parse(path))
    p, root = new.paper, root_of(path) or os.path.dirname(os.path.realpath(path))
    errors = finish(new, draft)
    there = os.environ.get("GITHUB_ACTIONS") == "true"

    def say(level: str, title: str, text: str, line: int = 0) -> None:
        if there:
            file, no = p.place(line) if line else (path, 0)
            print(f"::{level} file={escape(inside(root, file), True)}" + (f",line={no}" if no else "") + f",title={escape(title, True)}::{escape(text)}")
    for d in new.diags:
        say(d.level, f"Ronri: {d.code}", p.local("\n".join([d.msg, *d.notes])), d.line)
    old: Optional[Result] = None
    if base and base.strip("0"):
        text = at_commit(path, base)
        old = check(parse(path, text)) if text is not None else None
    c = Comparison(old, new) if old else None
    if c:
        print()
        for head, xs in (("Weaker than before", c.weaker), ("Check yourself", c.unsure), ("Stronger than before", c.stronger)):
            for x in xs:
                print(f"{head}: {p.local(x)}")
        if c.verdict:
            print(c.verdict + ".")
        for x in c.weaker:
            say("error" if strict else "warning", "A conclusion is weaker than before", p.local(x))
    elif base:
        print("\nThere is no earlier version to compare with.")
    page = os.environ.get("GITHUB_STEP_SUMMARY")
    if page:
        with open(page, "a", encoding="utf-8") as f:
            f.write(summary(new, c, inside(root, path), errors))
    return 1 if errors or strict and c and c.weaker else 0


def summary(r: Result, c: Optional[Comparison], name: str, errors: int) -> str:
    """The page GitHub shows for a run."""
    tell = r.paper.local
    out = [f"## {cell(name)}: " + (f"{errors} error{'s' * (errors != 1)} in the argument" if errors else "no errors in its form"), ""]
    ends = [n for n in r.nodes.values() if n.kind == "conclusion"]
    o = r.overview()
    tied = ", ".join(f"{x['id']} ({x['standing']})" for x in o["tied"]) or "nothing"
    out += [f"Not checked: {o['unchecked']}.", "", f"Title: {cell(o['title']) or '(none)'}" + (f", tied to {cell(tied)}" if r.paper.path.endswith(".tex") else ""), ""]
    if ends:
        out += ["| conclusion | | on what grounds | judged by |", "|---|---|---|---|"] + [f"| {cell(n.id)} | {cell(n.text)} | {cell(tell(r.rests(n.id))) if n.id in r.truth else ''} | {cell(r.judge(n.id))} |" for n in ends] + [""]
    if c:
        for head, xs in (("Weaker than before", c.weaker), ("To check yourself", c.unsure), ("Stronger than before", c.stronger)):
            if xs:
                out += [f"### {head}", ""] + [f"- {cell(tell(x))}" for x in xs] + [""]
        if c.verdict:
            out += [cell(c.verdict) + ".", ""]
    if r.diags:
        out += ["### Findings", ""]
        for d in r.diags[:60]:
            file, line = r.paper.place(d.line)
            out.append(f"- {d.level}, {cell(os.path.basename(file))} line {line}: {cell(tell(d.msg))}" if d.line else f"- {d.level}: {cell(tell(d.msg))}")
        out += [f"- and {len(r.diags) - 60} more"] * (len(r.diags) > 60) + [""]
    return "\n".join(out) + f"\nRonri {__version__}\n\n"

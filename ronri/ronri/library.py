"""The folder of papers: sources, versions, requests to Claude and proposals, all kept as files.

The app and the MCP server talk to each other only through this folder.
"""
from __future__ import annotations

import datetime
import hashlib
import json
import os
import re
import secrets
import shutil
from collections import Counter
from typing import List, Optional, Tuple

from .check import Result, check
from .code import command
from .truth import wording
from .edit import hunks
from .model import KINDS
from .parser import parse
from .parts import PartsError, join, segments, split
from .revise import Comparison
from .run import place_style
from .story import compared
from .tex import mask, opened


class LibraryError(Exception):
    pass


def digest(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()[:16]


def write_atomic(path: str, text: str) -> None:
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = f"{path}.{secrets.token_hex(4)}.tmp"
    with open(tmp, "w", encoding="utf-8", newline="") as f:
        f.write(text)
    os.replace(tmp, path)


class Library:
    def __init__(self, root: str):
        self.root = os.path.abspath(os.path.expanduser(root))
        os.makedirs(self.root, exist_ok=True)

    def path(self, name: str) -> str:
        """name is relative to the folder and may lie in a subfolder, but never outside or in a hidden one."""
        parts = name.split("/") if isinstance(name, str) else [""]
        if not re.search(r"\.(tex|ronri)$", parts[-1]) or any(not p or p.startswith(".") or re.search(r"[\\\0:]", p) for p in parts):
            raise LibraryError(f"this file name cannot be used: {name}")
        full = os.path.join(self.root, *parts)
        if os.path.commonpath([os.path.realpath(full), os.path.realpath(self.root)]) != os.path.realpath(self.root):
            raise LibraryError(f"{name} is outside the folder")
        return full

    def side(self, name: str, *parts: str) -> str:
        return os.path.join(self.root, ".ronri", os.path.splitext(os.path.relpath(self.path(name), self.root))[0], *parts)

    def names(self) -> List[dict]:
        out = []
        for folder, subs, files in os.walk(self.root):
            depth = os.path.relpath(folder, self.root).count(os.sep) + (folder != self.root)
            subs[:] = [d for d in subs if not d.startswith(".") and d != "node_modules"] if depth < 3 else []
            for f in files:
                p = os.path.join(folder, f)
                if f.startswith(".") or not f.endswith((".tex", ".ronri")) or not os.path.isfile(p):
                    continue
                if f.endswith(".tex"):
                    with open(p, encoding="utf-8", errors="replace") as h:
                        if "\\begin{document}" not in h.read(200_000):
                            continue
                out.append(dict(name=os.path.relpath(p, self.root), time=os.path.getmtime(p)))
        return sorted(out, key=lambda x: -x["time"])

    def read(self, name: str) -> str:
        path = self.path(name)
        if not os.path.isfile(path):
            raise LibraryError(f"there is no {name}")
        try:
            with open(path, encoding="utf-8-sig") as f:
                return self.whole(name, f.read())
        except UnicodeDecodeError:
            raise LibraryError(f"{name} is not UTF-8. Convert it to UTF-8 first")

    def whole(self, name: str, text: str) -> str:
        """The text with the files it reads by \\input in their places."""
        return join(self.path(name), text) if name.endswith(".tex") else text

    def write(self, name: str, text: str, base: Optional[str]) -> str:
        """base is the digest of what the writer last saw. If the file has changed since, it is not overwritten."""
        path = self.path(name)
        try:
            main, parts = split(text)
        except PartsError as e:
            raise LibraryError(f"line {e.line}: {e}")
        if os.path.exists(path):
            if base is None:
                raise LibraryError(f"{name} already exists")
            if base != "force" and digest(self.read(name)) != base:
                raise LibraryError("conflict")
        folder, open_now = os.path.dirname(path), {s[0] for s in segments(self.read(name))} if parts and os.path.exists(path) else set()
        todo = [(self.path(os.path.relpath(os.path.join(folder, f), self.root)), f, t) for f, t in parts.items()]
        for full, f, t in todo:
            if f not in open_now and os.path.exists(full) and self.on_disk(full)[0] not in (t, t[:-1]):
                raise LibraryError(f"{f} exists already with another content, so nothing was saved. Rename that file first")
        for full, f, t in [*todo, (path, "", main)]:
            was, windows = self.on_disk(full)
            if was is None or was != t and was + "\n" != t or not f and was != t:
                write_atomic(full, t.replace("\n", "\r\n") if windows else t)
        self.style(path)
        return digest(self.read(name)) if name.endswith(".tex") else digest(text)

    @staticmethod
    def on_disk(full: str) -> Tuple[Optional[str], bool]:
        """The text of a file, and whether its lines end as on Windows."""
        if not os.path.exists(full):
            return None, False
        with open(full, "rb") as f:
            raw = f.read()
        return raw.decode("utf-8-sig", "replace").replace("\r\n", "\n"), b"\r\n" in raw[:100_000]

    def style(self, path: str) -> None:
        """Put ronri.sty next to the paper, so that it also typesets without the app."""
        if path.endswith(".tex"):
            place_style(os.path.dirname(path))

    def check(self, name: str, text: Optional[str] = None) -> Result:
        return check(parse(self.path(name), self.read(name) if text is None else text))

    # ---- versions ----
    def save_version(self, name: str, text: str, label: str) -> str:
        now = datetime.datetime.now()
        vid = now.strftime("%Y%m%d-%H%M%S-") + secrets.token_hex(2)
        write_atomic(self.side(name, "versions", vid + ".json"), json.dumps(
            dict(id=vid, time=now.isoformat(timespec="seconds"), label=label, text=text), ensure_ascii=False))
        return vid

    def _load(self, folder: str) -> List[dict]:
        out = []
        for f in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
            if f.endswith(".json"):
                try:
                    with open(os.path.join(folder, f), encoding="utf-8") as h:
                        out.append(json.load(h))
                except ValueError:
                    continue
        return out

    def versions(self, name: str) -> List[dict]:
        return self._load(self.side(name, "versions"))[::-1]

    # ---- proposals ----
    def propose(self, name: str, text: str, summary: str, source: str) -> dict:
        if "\\begin{document}" not in text or "\\end{document}" not in text:
            raise LibraryError("this is not a whole LaTeX paper: \\begin{document} ... \\end{document} is missing")
        text = self.whole(name, text)
        try:
            split(text)
        except PartsError as e:
            raise LibraryError(f"line {e.line}: {e}. The lines that begin with %%% and mark a file have to stay as they are")
        pid = datetime.datetime.now().strftime("%Y%m%d-%H%M%S-") + secrets.token_hex(2)
        item = dict(id=pid, summary=summary, source=source, text=text, base=digest(self.read(name)))
        write_atomic(self.side(name, "proposals", pid + ".json"), json.dumps(item, ensure_ascii=False))
        return item

    def proposals(self, name: str) -> List[dict]:
        return self._load(self.side(name, "proposals"))

    def drop_proposal(self, name: str, pid: str) -> None:
        if not re.fullmatch(r"[0-9a-f\-]+", pid):
            raise LibraryError("no such proposal")
        path = self.side(name, "proposals", pid + ".json")
        if os.path.exists(path):
            os.remove(path)

    # ---- exports and requests ----
    def deliver(self, name: str, suffix: str, data: bytes) -> str:
        """Write a file next to the paper. One that somebody else made or changed is never overwritten."""
        side, stem = self.side(name, "exports.json"), os.path.splitext(self.path(name))[0]
        try:
            with open(side, encoding="utf-8") as f:
                ours = json.load(f)
        except (OSError, ValueError):
            ours = {}
        k = 1
        while True:
            path = stem + (f" {k}" if k > 1 else "") + suffix
            if not os.path.exists(path):
                break
            with open(path, "rb") as f:
                if hashlib.sha256(f.read()).hexdigest() == ours.get(os.path.basename(path)):
                    break
            k += 1
        with open(path, "wb") as f:
            f.write(data)
        ours[os.path.basename(path)] = hashlib.sha256(data).hexdigest()
        os.makedirs(os.path.dirname(side), exist_ok=True)
        write_atomic(side, json.dumps(ours, ensure_ascii=False))
        return path

    def set_request(self, name: str, item: Optional[dict]) -> None:
        path = self.side(name, "request.json")
        if item is None:
            if os.path.exists(path):
                os.remove(path)
        else:
            write_atomic(path, json.dumps(item, ensure_ascii=False))

    # ---- how an ordinary paper could be marked up ----
    def suggest(self, name: str, got: Optional[dict], source: str = "", what: str = "suggestion") -> None:
        """what is a suggestion for marking a paper up, or a story."""
        path = self.side(name, what + ".json")
        if got is not None:
            write_atomic(path, json.dumps(dict(got, source=source, id=secrets.token_hex(4)), ensure_ascii=False))
        elif os.path.exists(path):
            os.remove(path)

    def suggestion(self, name: str, what: str = "suggestion") -> Optional[dict]:
        try:
            with open(self.side(name, what + ".json"), encoding="utf-8") as f:
                return json.load(f)
        except (OSError, ValueError):
            return None

    def request(self, name: str) -> Optional[dict]:
        path = self.side(name, "request.json")
        if not os.path.exists(path):
            return None
        with open(path, encoding="utf-8") as f:
            return json.load(f)


def report(result: Result) -> str:
    """The findings as text, for people and for Claude."""
    if not result.diags:
        return "No problems found."
    out = [f"{len(result.errors)} errors, {len(result.diags) - len(result.errors)} warnings"]
    for d in result.diags:
        out.append(f"- {d.level}[{d.code}] {f'line {d.line}: ' if d.line else ''}{d.msg}" + "".join(f" ({n})" for n in d.notes))
    return "\n".join(out)


def cautions(path: str, old: str, new: str) -> List[str]:
    """Facts a revision brings in. The checker cannot know whether they are true, so the author has to look."""
    was, now = parse(path, old), parse(path, new)
    a, b = was.nodes, now.nodes
    out = [f"it runs a program on your computer: {command(p)}" for p in now.programs.values() if command(p) not in {command(q) for q in was.programs.values()}]
    for i, n in b.items():
        had = a[i].attrs if i in a else {}
        if n.attrs.get("judged") and any(n.attrs.get(k) != had.get(k) for k in ("judged", "by", "why", "on", "seen")):
            out.append(f"{i} is marked as judged {n.attrs['judged'][0]}" + (f" by {', '.join(n.attrs['by'])}" if n.attrs.get("by") else "") + ". Only that person can say so")
        elif n.attrs.get("judged") and i in a and wording(n) != wording(a[i]) and not n.attrs.get("seen"):
            out.append(f"the wording of {i} changes, though {', '.join(n.attrs.get('by', ['somebody']))} judged the old one")
        if n.hidden and i in a and not a[i].hidden:
            out.append(f"{i} is no longer printed: {n.text}")
        if had.get("test") and n.attrs.get("test") != had["test"]:
            out.append(f"the test of {i} was {had['test'][0]} and is now {n.attrs.get('test', ['gone'])[0]}")
    files = lambda t: {s[0] for s in segments(t)} - {""}
    out += [f"it adds the file {f}" for f in sorted(files(new) - files(old))]
    units = lambda p: {**{(m.name, *m.path): (m.text, str(m.unit)) for m in p.measures}, **{("$", k): (f"${k}$", str(u)) for k, u in p.symbols.items()}}
    said, says = units(was), units(now)
    out += [f"{says[k][0] if k in says else v[0]} was in {v[1]} and is now {'in ' + says[k][1] if k in says else 'without a unit'}" for k, v in said.items() if says.get(k, ("", ""))[1] != v[1]]
    out += [f"{v[0]} is now said to be in {v[1]}" for k, v in says.items() if k not in said]
    checks = lambda p: {e for _, e in p.asserts} | {r.when for r in p.rules if r.when and r.via != "test"}
    out += [f"this check is gone: {e}" for e in sorted(checks(was) - checks(now))]
    for i, n in b.items():
        before = a.get(i)
        if n.kind in ("evidence", "given", "figure", "table") and (before is None or before.kind != n.kind):
            out.append(f"{i} is new {KINDS[n.kind]}: {n.text}")
    for what, pick in (("{} is now said not to be a result of a computation", lambda p: [(v[2], "") for v in p.free if not v[1]]), ("{} is now said to come from {}", lambda p: [(v[2], v[1]) for v in p.free if v[1]]),
                       ("{} is now tied to {}", lambda p: [(v[2], v[1]) for v in p.values])):
        out += [("the number " + what).format(*x) for x in (Counter(pick(now)) - Counter(pick(was)))]
    out += compared(was, now)
    keys = lambda t: {k.strip() for m in re.findall(r"\\\w*cite\w*\*?(?:\[[^\]]*\])*\{([^}]*)\}", mask(t)) for k in m.split(",")}
    fresh = keys(new) - keys(old)
    if fresh:
        out.append(f"new citations: {', '.join(sorted(fresh))}")
    numbers = lambda p: set(re.findall(r"(?<![\w:.\-])\d+(?:\.\d+)?", opened(p)))
    fresh = numbers(now) - numbers(was)
    if fresh:
        out.append(f"numbers that were not in the paper: {', '.join(sorted(fresh))}")
    return out


def review(old: str, new: str, path: str) -> dict:
    a, b = check(parse(path, old)), check(parse(path, new))
    same = lambda d: (d.code, tuple(d.nodes) or d.msg)
    seen = {same(d) for d in a.errors}
    c = Comparison(a, b)
    return dict(changes=hunks(old, new), cautions=cautions(path, old, new), before=len(a.errors), after=len(b.errors),
                fresh=[f"{d.code}: {d.msg}" for d in b.errors if same(d) not in seen],
                weaker=c.weaker, unsure=c.unsure, stronger=c.stronger, verdict=c.verdict)

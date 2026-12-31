"""Programs a paper relies on: which ones, whether they may run, running them, and what they printed.

    code stats = run("recall.py", "--seed", 1, reads="recall.csv")

A program reports results by printing JSON, or lines such as  difference = 6.6, or by writing the file named in out=.
Results are kept beside the paper with a fingerprint of the script, its arguments and the files it reads, so that
results of an older version are never taken for current ones. Nothing here runs a program without permission.
"""
from __future__ import annotations

import csv
import glob
import hashlib
import json
import os
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from dataclasses import dataclass, field
from typing import Any, Callable, Dict, List, Optional, Tuple

from .model import Paper, Program
from .table import Output, Pending  # noqa: F401

RUNNERS = {".py": "python3", ".r": "Rscript", ".jl": "julia", ".sh": "bash", ".js": "node", ".lean": "lean", ".m": "octave"}
KEEP = 4_000_000   # bytes of output that are read
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class CodeError(Exception):
    pass


@dataclass
class State:
    """What is known about one program: fresh (results are current), failed, changed, never, missing or unknown."""
    status: str
    values: Any = None
    grid: Optional[List[List[str]]] = None
    note: str = ""
    record: Dict[str, Any] = field(default_factory=dict)


# ---- fingerprints ----
_seen: Dict[str, Tuple[Tuple[int, int], str]] = {}


def file_digest(path: str) -> str:
    st = os.stat(path)
    mark = (st.st_mtime_ns, st.st_size)
    if _seen.get(path, (None,))[0] != mark:
        h = hashlib.sha256()
        with open(path, "rb") as f:
            for part in iter(lambda: f.read(1 << 20), b""):
                h.update(part)
        _seen[path] = (mark, h.hexdigest())
    return _seen[path][1]


def reads(p: Program, folder: str) -> Tuple[List[str], List[str]]:
    """The files the program reads, and those that are missing."""
    found, missing = [], []
    for x in p.reads:
        hit = sorted(f for f in glob.glob(os.path.join(glob.escape(folder), x), recursive=True) if os.path.isfile(f))
        found += hit
        missing += [] if hit else [x]
    return found, missing


def fingerprint(p: Program, folder: str) -> str:
    parts = [p.file, *p.args, p.out, file_digest(os.path.join(folder, p.file))]
    parts += [f"{os.path.relpath(f, folder)}={file_digest(f)}" for f in reads(p, folder)[0]]
    return hashlib.sha256("\0".join(parts).encode()).hexdigest()[:24]


# ---- results kept beside the paper ----
def folder_of(path: str) -> str:
    return os.path.dirname(os.path.abspath(path))


def store(path: str) -> str:
    return os.path.join(folder_of(path), ".ronri", os.path.splitext(os.path.basename(path))[0], "code.json")


def load(path: str) -> Dict[str, dict]:
    try:
        with open(store(path), encoding="utf-8") as f:
            got = json.load(f)
        return got if isinstance(got, dict) else {}
    except (OSError, ValueError):
        return {}


def save(path: str, records: Dict[str, dict]) -> None:
    to = store(path)
    os.makedirs(os.path.dirname(to), exist_ok=True)
    tmp = f"{to}.{os.getpid()}-{threading.get_ident()}.tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(records, f, ensure_ascii=False, indent=1)
    os.replace(tmp, to)


def states(paper: Paper) -> Dict[str, State]:
    """The standing of every program in the paper, without running anything."""
    out: Dict[str, State] = {}
    if not paper.programs:
        return out
    records, folder = load(paper.path), folder_of(paper.path)
    for p in paper.programs.values():
        full, rec = os.path.join(folder, p.file), records.get(p.id, {})
        if not os.path.isfile(full):
            out[p.id] = State("missing", note=f"there is no file {p.file}")
            continue
        if not runner(p.file) and not os.access(full, os.X_OK):
            out[p.id] = State("unknown", note=f"{p.file} is not a kind of program that can be run ({', '.join(sorted(RUNNERS))}, or an executable file)")
            continue
        lost = reads(p, folder)[1]
        if lost:
            out[p.id] = State("missing", note=f"{p.id} reads {lost[0]}, which does not exist", record=rec)
        elif not rec:
            out[p.id] = State("never", note=f"{p.id} has not been run yet")
        elif rec.get("key") != fingerprint(p, folder):
            out[p.id] = State("changed", note=f"{p.id} has not been run since its code, arguments or data changed", record=rec)
        elif not rec.get("ok"):
            out[p.id] = State("failed", note=str(rec.get("error", "")), record=rec)
        else:
            out[p.id] = State("fresh", rec.get("values"), rec.get("grid"), record=rec)
    return out


# ---- permission ----
def runner(file: str) -> str:
    return RUNNERS.get(os.path.splitext(file)[1].lower(), "")


def command(p: Program) -> str:
    """How the program is described to the person who is asked to allow it."""
    return " ".join(shlex.quote(x) for x in [runner(p.file) or "", p.file, *p.args] if x)


def permissions() -> str:
    """Kept outside the folder of papers, so that a folder from somebody else cannot bring its own permission."""
    base = os.environ.get("RONRI_STATE") or os.path.expanduser("~/Library/Application Support/Ronri" if sys.platform == "darwin" else "~/.config/ronri")
    return os.path.join(base, "allowed-programs.json")


def _allowed() -> Dict[str, List[str]]:
    try:
        with open(permissions(), encoding="utf-8") as f:
            got = json.load(f)
        return got if isinstance(got, dict) else {}
    except (OSError, ValueError):
        return {}


def unapproved(paper: Paper) -> List[Program]:
    ok = _allowed().get(os.path.realpath(paper.path), [])
    return [p for p in paper.programs.values() if command(p) not in ok]


def approve(paper: Paper, commands: List[str]) -> None:
    """Allow exactly these commands, for this paper only."""
    now, key = _allowed(), os.path.realpath(paper.path)
    now[key] = sorted(set(now.get(key, [])) | set(commands))
    to = permissions()
    os.makedirs(os.path.dirname(to), exist_ok=True)
    tmp = f"{to}.{os.getpid()}.tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(now, f, ensure_ascii=False, indent=1)
    os.replace(tmp, to)


# ---- running ----
_path: Optional[str] = None
_asking = threading.Lock()


def user_path() -> str:
    """An app started from the Finder does not see the PATH of the person's terminal, where their Python or R lives."""
    global _path
    with _asking:
        if _path is None:
            _path = ask_path()
    return _path


def ask_path() -> str:
    found = os.environ.get("PATH", "")
    if os.environ.get("RONRI_STOP_WITH_PARENT"):
        try:
            got = subprocess.run([os.environ.get("SHELL") or "/bin/zsh", "-lic", "printf '\\n@@%s' \"$PATH\""], stdin=subprocess.DEVNULL,
                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=20, start_new_session=True).stdout.decode("utf-8", "replace")
            if "@@" in got:
                found = got.rsplit("@@", 1)[1].strip() or found
        except (OSError, subprocess.TimeoutExpired):
            pass
    return found


def argv(p: Program, folder: str) -> List[str]:
    tool, full = runner(p.file), os.path.join(folder, p.file)
    if not tool:
        return [os.path.abspath(full), *p.args]
    if tool == "python3":  # a virtual environment next to the script or the paper comes first
        at = os.path.dirname(os.path.abspath(full))
        for d in dict.fromkeys([at, os.path.dirname(at), folder]):
            for v in (".venv", "venv"):
                if os.access(os.path.join(d, v, "bin", "python"), os.X_OK):
                    return [os.path.join(d, v, "bin", "python"), p.file, *p.args]
    found = shutil.which(tool, path=user_path()) or (sys.executable if tool == "python3" else "")
    if not found:
        raise CodeError(f"{tool} was not found, so {p.file} cannot be run")
    return [found, p.file, *p.args]


def environment() -> Dict[str, str]:
    """The person's own environment, without anything that belongs to this app."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("RONRI_")}
    paths = [x for x in env.pop("PYTHONPATH", "").split(os.pathsep) if x and os.path.abspath(x) != ROOT]
    if paths:
        env["PYTHONPATH"] = os.pathsep.join(paths)
    if os.environ.get("RONRI_STOP_WITH_PARENT"):
        env.pop("PYTHONDONTWRITEBYTECODE", None)
    env.update(PATH=user_path(), PYTHONIOENCODING="utf-8")
    env.setdefault("MPLBACKEND", "Agg")  # no windows
    return env


def plain_value(text: str) -> Any:
    text = text.strip().strip("\"'")
    if text.lower() in ("true", "false"):
        return text.lower() == "true"
    try:
        return float(text.replace(",", "")) if re.search(r"[.eEn]", text) else int(text.replace(",", ""))
    except ValueError:
        return text


def read_output(text: str) -> Dict[str, Any]:
    """JSON if there is any; otherwise every line of the form  name = value  or  name: value."""
    for part in [text, *reversed(text.splitlines())]:
        if part.lstrip().startswith("{"):
            try:
                got = json.loads(part)
                if isinstance(got, dict):
                    return got
            except ValueError:
                continue
    out = {}
    for line in text.splitlines():
        m = re.match(r"\s*([^\W\d][\w .%()/\-]*?)\s*[=:]\s*(\S.*)$", line)
        if m:
            out[m[1]] = plain_value(m[2])
    return out


def read_file(path: str) -> Tuple[Any, Optional[List[List[str]]]]:
    """The file named in out=: JSON gives values, CSV gives a table."""
    with open(path, encoding="utf-8-sig", newline="") as f:
        if path.lower().endswith((".csv", ".tsv")):
            return None, [r for r in csv.reader(f, delimiter="\t" if path.lower().endswith(".tsv") else ",") if r]
        text = f.read(KEEP)
    try:
        return json.loads(text), None
    except ValueError:
        return read_output(text), None


def differences(a: Any, b: Any, at: str = "") -> List[str]:
    if isinstance(a, dict) and isinstance(b, dict):
        return [x for k in a if k in b for x in differences(a[k], b[k], f"{at}{k} ")]
    return [] if a == b or a != a and b != b or isinstance(a, list) and len(str(a)) > 200 else [f"{at}{b}, before {a}".strip()]


def remember(old: dict, new: dict) -> dict:
    """What was reported before stays beside the new results until the author has gone through the changes."""
    if not old.get("ok") and not old.get("before"):
        return new
    was = old.get("before") or {k: old.get(k) for k in ("values", "grid", "time")}
    return new if new.get("ok") and (was.get("values"), was.get("grid")) == (new.get("values"), new.get("grid")) else {**new, "before": was}


def forget(path: str) -> None:
    """The author has gone through what changed."""
    records = load(path)
    if any("before" in r for r in records.values()):
        save(path, {k: {x: v for x, v in r.items() if x != "before"} for k, r in records.items()})


class Session:
    """One pass over the programs of a paper. It can be stopped from another thread."""

    def __init__(self) -> None:
        self.stopped, self.now, self.since = False, "", 0.0
        self.proc: Optional[subprocess.Popen] = None
        self.lock = threading.Lock()

    def stop(self) -> None:
        with self.lock:
            self.stopped = True
            self.kill()

    def kill(self) -> None:
        if self.proc and self.proc.poll() is None:
            try:
                os.killpg(self.proc.pid, signal.SIGKILL)
            except OSError:
                pass

    def one(self, p: Program, folder: str, before: dict) -> dict:
        started = time.time()
        rec: Dict[str, Any] = dict(command=command(p), time=time.strftime("%Y-%m-%d %H:%M:%S"), ok=False, error="", log="", key=fingerprint(p, folder))
        done = lambda **k: {**rec, "seconds": round(time.time() - started, 2), **k}
        try:
            call = argv(p, folder)
        except CodeError as e:
            return done(error=str(e))
        rec["program"] = call[0]
        with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
            with self.lock:
                if self.stopped:
                    return done(error="stopped", key="")
                try:
                    self.proc = subprocess.Popen(call, cwd=folder, env=environment(), stdin=subprocess.DEVNULL, stdout=out, stderr=err, start_new_session=True)
                except OSError as e:
                    return done(error=f"could not be started: {e.strerror}")
            try:
                self.proc.wait(p.timeout)
                late = False
            except subprocess.TimeoutExpired:
                late = True
                self.kill()
                self.proc.wait()

            def tail(f, most: int) -> str:
                size = f.seek(0, 2)
                f.seek(max(0, size - most))
                return f.read().decode("utf-8", "replace")
            text, complaint = tail(out, KEEP), tail(err, 6000)
        rec["log"] = (complaint.strip() or text.strip())[-3000:]
        if self.stopped:
            return done(error="stopped", key="")
        if late:
            return done(error=f"did not finish within {p.timeout:g} seconds (set timeout= to allow more)")
        if self.proc.returncode:
            last = [x for x in complaint.strip().splitlines() if x.strip()]
            return done(error=f"ended with an error ({self.proc.returncode})" + (f": {last[-1].strip()[:200]}" if last else ""))
        for f in [*p.makes, *([p.out] if p.out else [])]:
            full = os.path.join(folder, f)
            if not os.path.isfile(full):
                return done(error=f"did not write {f}")
            if os.stat(full).st_mtime < started - 2:
                return done(error=f"left {f} as it was, so that file does not come from this run")
        values, cells = read_output(text), None
        if p.out:
            try:
                more, cells = read_file(os.path.join(folder, p.out))
            except (OSError, UnicodeDecodeError) as e:
                return done(error=f"{p.out} cannot be read: {e}")
            values = more if more is not None else values
        if len(json.dumps(values, ensure_ascii=False)) > 1_000_000 or sum(map(len, cells or [])) > 50_000:
            return done(error="reported too much; print only the results the paper uses")
        moved = differences(before.get("values"), values) if before.get("ok") and before.get("key") == rec["key"] else []
        return done(ok=True, values=values, grid=cells, unstable=moved[:5])

    def run(self, paper: Paper, stale_only: bool = False, tell: Optional[Callable[[Program], None]] = None) -> None:
        """Run the programs in the order in which the paper names them."""
        records, folder = load(paper.path), folder_of(paper.path)
        try:
            for p in paper.programs.values():
                state = states(paper)[p.id]
                if state.status in ("missing", "unknown") or state.status == "fresh" and (stale_only or p.keep):
                    continue
                if tell:
                    tell(p)
                self.now, self.since = p.id, time.time()
                got = self.one(p, folder, records.get(p.id, {}))
                if self.stopped:
                    break
                records[p.id] = remember(records.get(p.id, {}), got)
                save(paper.path, {k: v for k, v in records.items() if k in paper.programs})
        finally:
            self.now, self.proc = "", None

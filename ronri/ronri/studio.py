"""The server behind the editor. It listens on this computer only.

The page holds nothing but the source text; reading, checking, editing and typesetting all happen here.
"""
from __future__ import annotations

import atexit
import base64
import hmac
import json
import os
import pathlib
import re
import secrets
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Dict, List

from . import adopt, claude, code, digits, github, run, story, whatif
from .check import Result, check
from .cli import explain
from .convert import template, to_tex
from .edit import Editor, EditError, merge
from .graph import layout
from .levels import chart
from .library import Library, LibraryError, digest, review
from .model import ARROW_OF, KINDS, Diag, Rule
from .parser import STD, parse
from .parts import segments
from .table import ValueProblem, corrected, evaluate, in_text
from .units import Unit
from .tex import CONFLICT, OURS
from .truth import wording

WEB = os.path.join(os.path.dirname(__file__), "web")
PAGES = {"/": ("index.html", "text/html"), "/app.js": ("app.js", "text/javascript"), "/editor.js": ("editor.js", "text/javascript"),
         "/style.css": ("style.css", "text/css")}
LIMIT = 60_000_000
TUTORIAL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "tutorial", "index.html")


# ---- the paper as data for the page ----
def grade_json(g) -> dict:
    return dict(strength=g[0], assumptions=sorted(a for a in g[1] if a[0] != "?"), hole=any(a[0] == "?" for a in g[1]))


def best(result: Result, nid: str):
    return result.chosen.get(nid) or max(result.grades.get(nid) or [(3, frozenset())], key=lambda g: (g[0], -len(g[1])))


def working(result: Result, r: Rule) -> dict:
    """What one arrow computes: strength and assumptions of the inputs, and of the output."""
    rule, src = result.why.get((r.target, best(result, r.target)), (None, []))
    inputs = src if rule is r else [(p, best(result, p)) for p in r.premises]
    union = frozenset().union(*[g[1] for _, g in inputs]) if inputs else frozenset()
    extra = frozenset(f"¬{x}" for x in result.conceded.get(r.target, []))
    out = (min([r.strength] + [g[0] for _, g in inputs]), (union - set(r.discharge)) | extra)
    return dict(inputs=[dict(id=p, **grade_json(g)) for p, g in inputs], out=grade_json(out), conceded=sorted(extra),
                removed=[a for a in r.discharge if a in union])


def patterns(paper, std: bool) -> list:
    return [dict(name=p.name, std=std, params=[dict(name=q.name, kind=q.kind, question=q.question, default=q.default, unit=q.unit) for q in p.params]) for p in paper.patterns.values()]


def fixes(result: Result, d: Diag) -> List[dict]:
    """Repairs that can be applied with one click."""
    p, nid = result.paper, d.nodes[0] if d.nodes else ""
    n = p.nodes.get(nid)
    fix = lambda label, *ops: dict(label=label, ops=list(ops))
    ours = n is not None and n.env in OURS and n.start >= 0
    if d.code == "unsupported" and n and n.kind == "hypothesis":
        return [fix(f"Make {nid} an Assumption", dict(op="set_node", id=nid, kind="assume"))] if ours else []
    if d.code == "unsupported" and n:
        near = [x for x in dict.fromkeys(n.mentions) if x in p.nodes and x != nid and p.nodes[x].kind not in ("question", "rebuttal")]
        return ([fix(f"Infer It from {', '.join(near)}", dict(op="add_rule", premises=near, target=nid))] if near else []) + \
            ([fix(f"Make {nid} a Hypothesis", dict(op="set_node", id=nid, kind="hypothesis"))] if ours and n.kind == "claim" and any("hypothesis" in x for x in d.notes) else []) + \
            [fix("Mark the Support as Missing", dict(op="add_rule", premises=[], target=nid))]
    if d.code == "hidden-assumption" and ours:
        need = sorted({a.lstrip("¬") for a in result.chosen[nid][1] if a[0] != "?"})
        return [fix(f"Admit {', '.join(need)} in {nid}", dict(op="set_node", id=nid, attrs=dict(under=sorted(set(n.attrs.get("under", [])) | set(need)))))]
    if d.code == "overclaim" and ours:
        top = max(g[0] for g in result.grades[nid])
        return [fix(f"Declare {nid} as {['', 'Conjecture', 'Empirical', 'Strict'][top]}", dict(op="set_node", id=nid, strength=top))]
    if d.code == "aimless" and ours:
        return [fix(f"Answer {q.id}", dict(op="set_node", id=nid, attrs=dict(answers=[q.id]))) for q in p.nodes.values() if q.kind == "question"][:3]
    if d.code == "open-rebuttal" and ours:
        return [fix("Accept as a Limitation", dict(op="set_node", id=nid, attrs=dict(concede=["yes"])))]
    if d.code == "conflict":
        x = next((x for x in CONFLICT.finditer(p.text) if p.text.count("\n", 0, x.start()) + 1 == d.line), None)
        keep = lambda label, text: fix(label, dict(op="replace", start=x.start(), end=x.end(), text=text))
        return [keep(f"Keep {x[1] or 'the First'}", x[2]), keep(f"Keep {x[4] or 'the Second'}", x[3]), keep("Keep Both", x[2] + x[3])] if x else []
    if d.fix:
        return [fix(f"Write {d.fix[2]}", dict(op="replace", start=d.fix[0], end=d.fix[1], text=d.fix[2]))]
    if d.code == "value":
        out = []
        for line, expr, printed, a, b in p.values:
            if line == d.line and printed in d.msg:
                try:
                    good = corrected(in_text(evaluate(expr, result.env)[0], printed, p.text[b + 1:b + 200], p.units)[1], printed)
                except ValueProblem:
                    continue
                if good and good != printed:
                    out.append(fix(f"Write {good}", dict(op="replace", start=a, end=b, text=good)))
        return out[:1]
    if d.code == "unit":
        m = next((m for x in d.notes for m in [re.match(r"say it:  unit (.+): (\S.*?)   \(or 1", x)] if m), None)
        return [fix(f"It Is in {m[2]}", dict(op="add_unit", value=m[1], unit=m[2], line=d.line)), fix("It Has No Unit", dict(op="add_unit", value=m[1], unit="1", line=d.line))] if m else []
    if d.code == "hidden":
        return [fix(f"Show {x}", dict(op="hide", id=x, on=False)) for x in d.nodes if x in p.nodes and p.nodes[x].hidden == "self"]
    if d.code == "judgement" and n and "by=" not in " ".join(d.notes):
        return [fix("Clear the Judgement", dict(op="set_node", id=nid, attrs={k: [] for k in ("judged", "by", "on", "why", "seen")}))]
    if d.code == "story" and p.story:
        if " leaves out " in d.msg:
            return [fix(f"Add a Sentence for {nid}", dict(op="story_add", ties=[nid]))]
        if " is tied to nothing" in d.msg:
            k = next((k for k, b in enumerate(p.story.beats, 1) if b.line == d.line and d.msg.startswith(f"sentence {k} ")), 0)
            ends = [x.id for x in p.nodes.values() if x.kind in ("question", "claim", "conclusion")]
            return [fix(f"It tells {x}", dict(op="story_set", n=k, ties=[x])) for x in ends[:12]] if k else []
        return []
    if d.code == "abstract" and n:
        return [fix(f"State {nid} in the Abstract", dict(op="state", id=nid))]
    if d.code == "abstract" and not p.abstract:
        return [fix("Write an Abstract from the Conclusions", *[dict(op="state", id=k.id) for k in p.nodes.values() if k.kind == "conclusion"])]
    if d.code == "abstract":
        at = next((x for x in p.loose if x[0] == d.line and x[1] in d.msg), None)
        if at:
            ends = [k.id for k in p.nodes.values() if k.kind in ("conclusion", "claim", "question")]
            return [fix("Background only", dict(op="state", id="", start=at[2], end=at[3]))] + [fix(f"It states {k}", dict(op="state", id=k, start=at[2], end=at[3])) for k in ends]
    return []


def bib_keys(path: str, names: str) -> Dict[str, str]:
    """The sources that can be cited, with their titles."""
    out: Dict[str, str] = {}
    for name in names.split(","):
        full = os.path.join(os.path.dirname(path), name.strip() + ("" if name.strip().endswith(".bib") else ".bib"))
        if name.strip() and os.path.isfile(full):
            with open(full, encoding="utf-8", errors="replace") as f:
                for part in re.split(r"^\s*@(?=\w+\s*\{)", f.read(), flags=re.M):
                    m = re.match(r"(?!comment|string|preamble)\w+\s*\{\s*([^,\s]+)", part, re.I)
                    if m:
                        t = re.search(r"\btitle\s*=\s*[{\"](.+?)[}\"]\s*,?\s*$", part, re.M | re.I)
                        out[m[1]] = re.sub(r"[{}]", "", t[1]) if t else ""
    return out


def flat(name: str, value) -> List[dict]:
    """Every single number a program reported, with the expression that refers to it."""
    return [dict(expr=digits.refer(name, path), key=" / ".join(map(str, path)), value=digits.show(x), number=digits.is_number(x)) for path, x in digits.leaves(value)]


def program(result: Result, p) -> dict:
    s = result.states[p.id]
    rec = {k: s.record[k] for k in ("time", "seconds", "log", "program", "error") if k in s.record}
    values = flat(p.id, s.values) if s.values else flat(p.id, digits.as_dict(s.grid)) if s.grid else []
    values = [x for x in values if not x["key"].startswith("units / ")]
    for x in values:
        if x["number"]:
            try:
                got = getattr(evaluate(x["expr"], result.env)[0], "unit", None)
                x["unit"] = str(got) if isinstance(got, Unit) and got.atoms else ""
            except ValueProblem:
                x["unit"] = ""
    return dict(id=p.id, line=p.line, file=p.file, command=code.command(p), status=s.status, note=s.note, values=values[:200], reads=p.reads, makes=p.makes, **rec)


def view(path: str, text: str) -> dict:
    result = check(parse(path, text))
    paper = result.paper
    wide = [i for i, c in enumerate(text) if ord(c) > 0xFFFF]  # the page counts in UTF-16
    u16 = lambda i: i + sum(1 for k in wide if k < i) if wide else i
    tokens = {n: [a for a in sorted(best(result, n)[1]) if a[0] != "?"] for n in result.nodes if n in result.chosen}
    picture = {n.id for n in paper.nodes.values() if n.kind == "figure" and n.attrs.get("image")}
    pos, edges, width, height = layout(result, extra=lambda n: (26 if tokens.get(n) and result.nodes[n].kind in ("claim", "conclusion") else 0) + (92 if n in picture else 0), per_line=25)
    refuted = {a.dst for a in paper.attacks} - result.open_rebuttals
    nodes = {}
    for n in result.nodes.values():
        x, y, h = pos[n.id]
        status = ""
        if n.kind == "rebuttal":
            status = "conceded" if n.attrs.get("concede") else "open" if n.id in result.open_rebuttals else "refuted" if n.id in refuted or result.truth[n.id].value == "false" else ""
        if n.kind == "hypothesis":
            status = {"false": "excluded", "unknown": "undecided"}.get(result.truth[n.id].value, "")
        nodes[n.id] = dict(id=n.id, kind=n.kind, text=n.text, body=n.body, hidden=n.hidden, say=next((h.say for h in paper.hides if n.hidden and h.start <= n.start and n.end <= h.end), ""), attrs=n.attrs, declared=n.strength, line=n.line, section=n.section,
                           start=u16(n.start), end=u16(n.end), inner=[u16(i) for i in n.inner], editable=n.env in OURS and n.start >= 0,
                           imported=n.imported is not None, x=x, y=y, h=h, status=status, routes=result.routes(n.id),
                           grade=grade_json(best(result, n.id)) if n.kind not in ("question", "rebuttal") else None, why=explain(result, n.id),
                           truth=dict(value=t.value, basis=t.basis, note=t.note, text=result.rests(n.id)) if (t := result.truth.get(n.id)) else None, wording=wording(n),
                           table=paper.tables.get(n.id, [])[:9], abstract=any(s.id == n.id and s.abstract for s in paper.states))
    rules = [dict(line=r.line, premises=r.premises, target=r.target, strength=r.strength, arrow=ARROW_OF[r.strength], labels=r.labels, when=r.when,
                  discharge=r.discharge, via=r.via, hole=r.hole, silent=r.silent, fixed=r.fixed, calc=working(result, r)) for r in result.rules]
    names = {a for v in tokens.values() for a in v} | set(paper.extern)
    return dict(text=text, files=segments(text), bare=adopt.bare_paper(paper), title=paper.meta.get("title", ""), overview=result.overview(), nodes=nodes, rules=rules,
                outline=[dict(level=s.level, title=s.title, line=s.line, role=s.role, number=s.number) for s in paper.outline],
                abstract=paper.abstract[2] if paper.abstract else 0, bib=bib_keys(path, paper.meta.get("bibliography", "")),
                story=story.as_data(result, u16),
                states=[dict(id=s.id, text=s.text, line=s.line, abstract=s.abstract, title=s.title, start=u16(s.start), end=u16(s.end)) for s in paper.states],
                hides=[] if paper.full else [[u16(h.start), u16(h.end)] for h in paper.hides],
                loose=[dict(line=x[0], text=x[1], start=u16(x[2]), end=u16(x[3])) for x in paper.loose],
                programs=[program(result, p) for p in paper.programs.values()], changed=sum(len(c["items"]) for c in digits.changed(result)),
                attacks=[dict(src=a.src, dst=a.dst, line=a.line) for a in paper.attacks],
                patterns=patterns(paper, False) + [p for p in patterns(parse(STD), True) if p["name"] not in paper.patterns],
                objects=[dict(name=k, kind=v, fields=[f"{k}.{f.name}" for f in paper.classes[v].fields]) for k, v in paper.objects.items()],
                functions=[dict(name=k, params=[q.name for q in f.params]) for k, f in paper.functions.items()],
                classes=[dict(name=k, params=[q.name for q in c.fields]) for k, c in paper.classes.items()],
                meaning={a: result.describe(a) for a in names}, edges=edges, width=width, height=height,
                diags=[dict(level=d.level, code=d.code, msg=d.msg, line=d.line, notes=d.notes, nodes=d.nodes, fixes=fixes(result, d)) for d in result.diags],
                errors=len(result.errors), warnings=len(result.diags) - len(result.errors))


SCRIPT = '''"""Results for the paper. Whatever is printed here as JSON can be used in it by name."""
import json

result = {"difference": 6.6}
print(json.dumps(result))
'''
EXAMPLES = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "examples")


class App:
    """Every do_ method answers one request of the page."""

    def __init__(self, root: str, token: str):
        self.lib, self.token = Library(root), token
        self.jobs: Dict[str, claude.Job] = {}
        self.builds: Dict[str, str] = {}
        self.sessions: Dict[str, code.Session] = {}
        self.full: Dict[str, bool] = {}  # whether the last run also typeset what is hidden
        self.lock = threading.Lock()

    def build(self, name: str) -> str:
        if name not in self.builds:
            self.builds[name] = tempfile.mkdtemp(prefix="ronri-build-")
        return self.builds[name]

    def clean(self) -> None:
        for s in list(self.sessions.values()):
            s.stop()
        for d in self.builds.values():
            shutil.rmtree(d, ignore_errors=True)

    # ---- files ----
    def do_list(self) -> dict:
        files = self.lib.names()
        return dict(files=files, folder=self.lib.root, examples=os.path.isdir(EXAMPLES) and any(f.endswith(".tex") and not os.path.exists(os.path.join(self.lib.root, f)) for f in os.listdir(EXAMPLES)))

    def do_examples(self) -> dict:
        for name in sorted(os.listdir(EXAMPLES)):
            to = os.path.join(self.lib.root, name)
            if name.endswith((".tex", ".bib", ".pdf", ".png", ".py", ".csv")) and not os.path.exists(to):
                shutil.copyfile(os.path.join(EXAMPLES, name), to)
                if name.endswith(".tex"):
                    self.lib.style(to)
        return {}

    def do_tutorial(self) -> dict:
        if sys.platform == "darwin":
            subprocess.Popen(["open", TUTORIAL])
        else:
            webbrowser.open(pathlib.Path(TUTORIAL).as_uri())
        return {}

    def do_open(self, name: str) -> dict:
        text = self.lib.read(name)
        return dict(name=name, hash=digest(text), **view(self.lib.path(name), text))

    def do_new(self, name: str, title: str = "") -> dict:
        name = re.sub(r"\.tex$", "", name.strip()) + ".tex"
        self.lib.write(name, template(title or os.path.basename(name)[:-4]), None)
        return self.do_open(name)

    def do_convert(self, name: str) -> dict:
        made = name[:-6] + ".tex"
        self.lib.write(made, to_tex(parse(self.lib.path(name))), None)
        return self.do_open(made)

    def do_analyze(self, name: str, text: str) -> dict:
        return view(self.lib.path(name), text)

    def do_numbers(self, name: str, text: str) -> dict:
        """The numbers of the text that are tied to nothing, and what the last run changed."""
        return digits.listing(check(parse(self.lib.path(name), text)))

    def do_numbers_seen(self, name: str, text: str) -> dict:
        code.forget(self.lib.path(name))
        return view(self.lib.path(name), text)

    def do_aside(self, name: str, text: str, what: str) -> dict:
        """What the paper could still say if one statement or one source did not hold."""
        try:
            return whatif.aside(check(parse(self.lib.path(name), text)), what)
        except ValueError as e:
            raise LibraryError(str(e))

    def do_aside_all(self, name: str, text: str) -> dict:
        return dict(items=whatif.all_aside(check(parse(self.lib.path(name), text))))

    def do_level(self, name: str, text: str, level: int, open: list = ()) -> dict:
        """The map with less on it: 1 one sentence, 2 the story, 3 the claims. What is hidden is merged."""
        result = check(parse(self.lib.path(name), text))
        try:
            return chart(result, int(level), open, lambda i: 26 if i in result.chosen and result.nodes[i].kind in ("claim", "conclusion", "hypothesis") and any(a[0] != "?" for a in best(result, i)[1]) else 0)
        except ValueError as e:
            raise LibraryError(str(e))

    def do_op(self, name: str, text: str, ops: list) -> dict:
        path, focus = self.lib.path(name), None
        ed = Editor(path, text)
        for op in ops:
            focus = ed.apply(op) or focus
        return dict(focus=focus, **view(path, ed.text))

    def do_save(self, name: str, text: str, base: str) -> dict:
        now = self.lib.write(name, text, base)
        return dict(hash=now, opened=now != digest(text))  # an \\input was added, and its file is open from now on

    def do_poll(self, name: str) -> dict:
        paper = parse(self.lib.path(name))
        return dict(code={i: s.status for i, s in code.states(paper).items()}, hash=digest(self.lib.read(name)), proposals=[p["id"] for p in self.lib.proposals(name)], request=self.lib.request(name), suggestion=(self.lib.suggestion(name) or {}).get("id", ""), draft=(self.lib.suggestion(name, "story") or {}).get("id", ""))

    def do_add_file(self, name: str, file: str, data: str) -> dict:
        """A picture dropped on the editor goes next to the paper."""
        base = os.path.basename(file).replace(" ", "-")
        if not re.fullmatch(r"[\w][\w.\-]*\.(?:pdf|png|jpe?g|eps)", base, re.I):
            raise LibraryError("figures have to be PDF, PNG, JPEG or EPS files")
        folder, raw = os.path.dirname(self.lib.path(name)), base64.b64decode(data)
        stem, ext = os.path.splitext(base)
        k = 1
        while True:
            made = stem + (f"-{k}" if k > 1 else "") + ext
            full = os.path.join(folder, made)
            if not os.path.exists(full):
                with open(full, "wb") as f:
                    f.write(raw)
                break
            with open(full, "rb") as f:
                if f.read() == raw:
                    break
            k += 1
        return dict(file=made)

    def do_picture(self, name: str, image: str) -> dict:
        """The picture of a figure, for the map."""
        from .tex import TexReader, mask
        path = self.lib.path(name)
        reader = TexReader(path, self.lib.read(name))
        reader.m = mask(reader.p.text)
        full = reader.image(image)
        if not os.path.isfile(full) or os.path.getsize(full) > 12_000_000:
            return dict(data="")
        ext = os.path.splitext(full)[1].lower()
        if ext == ".pdf":
            stem = os.path.join(self.build(name), "picture-" + digest(full + str(os.path.getmtime(full))))
            if not os.path.exists(stem + "-1.png"):
                run.pages(full, stem, 1.5, 1, 1)
            full, ext = stem + "-1.png", ".png"
        kind = {".png": "png", ".jpg": "jpeg", ".jpeg": "jpeg"}.get(ext)
        if not kind:
            return dict(data="")
        with open(full, "rb") as f:
            return dict(data=f"data:image/{kind};base64," + base64.b64encode(f.read()).decode())

    # ---- running ----
    def do_run(self, name: str, text: str, draft: bool = False, programs: str = "ask", commands: list = (), full: bool = False) -> dict:
        """Run the programs, check the paper against what they report, then typeset it."""
        path, started = self.lib.path(name), time.time()
        paper = parse(path, text)
        if paper.programs and programs != "skip":
            if programs == "allow":
                known = {code.command(p) for p in paper.programs.values()}
                code.approve(paper, [c for c in commands if c in known])
            ask = code.unapproved(paper)
            if ask:
                return dict(stage="permission", programs=[dict(id=p.id, command=code.command(p), file=p.file) for p in ask])
            if name in self.sessions:
                raise LibraryError("the programs of this paper are still running")
            session = self.sessions[name] = code.Session()
            try:
                session.run(paper)
            finally:
                del self.sessions[name]
            if session.stopped:
                return dict(stage="stopped", ok=False, view=view(path, text))
        result = check(parse(path, text))
        fresh = dict(view=view(path, text)) if paper.programs else {}
        errors = [d for d in result.errors if not (full and d.code == "hidden")]  # everything is printed then
        if errors and not draft:
            return dict(stage="logic", ok=False, errors=len(errors), **fresh)
        with self.lock:
            build = self.build(name)
            pdf, diags = run.compile(self.lib.path(name), text, build, full)
            self.full[name] = full
            for f in os.listdir(build):
                if f.startswith("page-"):
                    os.remove(os.path.join(build, f))
            sizes = run.pages(pdf, os.path.join(build, "page")) if pdf else []
        return dict(**fresh, stage="typeset", ok=bool(pdf) and not any(d.level == "error" for d in diags), pages=sizes, full=full or paper.full, logic=len(errors), seconds=round(time.time() - started, 1),
                    diags=[dict(level=d.level, code=d.code, msg=d.msg, line=d.line, notes=d.notes, nodes=[], fixes=[]) for d in diags])

    def do_progress(self, name: str, stop: bool = False) -> dict:
        s = self.sessions.get(name)
        if s and stop:
            s.stop()
        return dict(running=s.now if s else "", seconds=round(time.time() - s.since) if s and s.now else 0)

    # ---- programs ----
    def do_scripts(self, name: str) -> dict:
        """Files next to the paper that can be run."""
        base, out = os.path.dirname(self.lib.path(name)), []
        for folder, subs, files in os.walk(base):
            depth = os.path.relpath(folder, base).count(os.sep) + (folder != base)
            subs[:] = sorted(d for d in subs if not d.startswith(".") and d not in ("node_modules", "venv", "__pycache__")) if depth < 3 else []
            out += [os.path.relpath(os.path.join(folder, f), base) for f in sorted(files) if code.runner(f) and not f.startswith(".")]
        return dict(files=out[:60])

    def script(self, name: str, file: str) -> str:
        base = os.path.dirname(self.lib.path(name))
        full = os.path.realpath(os.path.join(base, file))
        if not full.startswith(os.path.realpath(self.lib.root) + os.sep) or not code.runner(full):
            raise LibraryError(f"{file} is not a program in the folder of papers")
        return full

    def do_new_script(self, name: str, file: str) -> dict:
        file = file.strip() + ("" if os.path.splitext(file.strip())[1] else ".py")
        full = self.script(name, file)
        if os.path.exists(full):
            raise LibraryError(f"{file} already exists")
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w", encoding="utf-8") as f:
            f.write(SCRIPT if full.endswith(".py") else "")
        return dict(file=file)

    def do_open_script(self, name: str, file: str) -> dict:
        """In the person's text editor. Never by double click, which might run it."""
        full = self.script(name, file)
        if sys.platform == "darwin" and os.path.isfile(full):
            subprocess.Popen(["open", "-t", full])
        return {}

    def do_page(self, name: str, page: int, sharp: int = 0) -> dict:
        """The picture of a page. With sharp=4 or 6 one with more dots, for a page that is shown enlarged."""
        build, page = self.build(name), int(page)
        file = os.path.join(build, f"page-{page}.png")
        if sharp in (4, 6):
            stem = os.path.join(build, f"page-x{sharp}")
            with self.lock:
                if os.path.exists(file) and not os.path.exists(f"{stem}-{page}.png"):
                    run.pages(os.path.join(build, "paper.pdf"), stem, sharp, page, page)
            file = f"{stem}-{page}.png"
        try:
            with open(file, "rb") as f:
                return dict(data="data:image/png;base64," + base64.b64encode(f.read()).decode())
        except OSError:
            raise LibraryError("that page is not there any more. Run the paper again")

    def do_to_page(self, name: str, line: int) -> dict:
        return dict(boxes=run.to_page(self.build(name), int(line)))

    def do_to_line(self, name: str, page: int, x: float, y: float) -> dict:
        return dict(line=run.to_line(self.build(name), int(page), float(x), float(y)))

    def do_save_pdf(self, name: str) -> dict:
        try:
            with open(os.path.join(self.build(name), "paper.pdf"), "rb") as f:
                path = self.lib.deliver(name, "-full.pdf" if self.full.get(name) else ".pdf", f.read())
        except OSError:
            raise LibraryError("run the paper first")
        return dict(file=os.path.relpath(path, self.lib.root))

    def do_reveal(self, file: str) -> dict:
        path = os.path.realpath(os.path.join(self.lib.root, file))
        if sys.platform == "darwin" and os.path.exists(path) and path.startswith(os.path.realpath(self.lib.root) + os.sep):
            subprocess.Popen(["open", "-R", path])
        return {}

    def do_versions(self, name: str) -> dict:
        path = self.lib.path(name)
        return dict(versions=[dict(id=v["id"], time=v["time"], label=v["label"]) for v in self.lib.versions(name)], commits=github.commits(path), github=github.status(path))

    def do_github(self, name: str) -> dict:
        """Write the files for the check on GitHub. The author commits them."""
        return dict(files=github.setup(self.lib.path(name)))

    def do_save_version(self, name: str, text: str, label: str) -> dict:
        self.lib.save_version(name, text, label.strip() or "Unnamed version")
        return self.do_versions(name)

    def do_version(self, name: str, id: str, text: str) -> dict:
        """What changed from the chosen version to the present text."""
        path = self.lib.path(name)
        if id.startswith("git:"):
            was = github.at_commit(path, id[4:])
            v = dict(text=was, label=next((c["label"] for c in github.commits(path) if c["id"] == id), id[4:12])) if was is not None else None
        else:
            v = next((v for v in self.lib.versions(name) if v["id"] == id), None)
        if not v:
            raise LibraryError("there is no such version")
        return dict(text=v["text"], label=v["label"], **review(v["text"], text, self.lib.path(name)))

    def do_proposals(self, name: str, text: str) -> dict:
        now = digest(self.lib.read(name))
        return dict(proposals=[dict(id=p["id"], summary=p["summary"], source=p["source"], stale=p["base"] != now, **review(text, p["text"], self.lib.path(name)))
                               for p in self.lib.proposals(name)])

    def do_accept(self, name: str, id: str, text: str, picks: list) -> dict:
        p = next((p for p in self.lib.proposals(name) if p["id"] == id), None)
        if not p:
            raise LibraryError("that proposal is gone")
        self.lib.save_version(name, text, "Before accepting a proposal (automatic)")
        new = merge(text, p["text"], picks)
        self.lib.drop_proposal(name, id)
        return view(self.lib.path(name), new)

    def do_reject(self, name: str, id: str) -> dict:
        self.lib.drop_proposal(name, id)
        return {}

    def do_claude(self) -> dict:
        return dict(cli=bool(claude.find_cli()), connection=claude.connection(self.lib, sys.executable))

    def do_connect(self) -> dict:
        return claude.connect(self.lib, sys.executable)

    def do_ask(self, name: str, text: str, instruction: str, focus: list, how: str) -> dict:
        if not instruction.strip():
            raise LibraryError("write what you want Claude to do")
        prompt = claude.compose(self.lib, name, text, instruction, focus)
        if how == "copy":
            return dict(prompt=claude.standalone(prompt))
        if how == "app":
            self.lib.set_request(name, dict(instruction=instruction, focus=focus))
            return {}
        cli = claude.find_cli()
        if not cli:
            raise LibraryError("the claude command was not found")
        jid = secrets.token_hex(8)
        self.jobs[jid] = claude.Job(cli, prompt)
        return dict(job=jid)

    def do_adopt(self, name: str, text: str) -> dict:
        """Sentences of an ordinary paper that could be marked, from Claude or from the wording."""
        path, got = self.lib.path(name), self.lib.suggestion(name)
        found = adopt.settle(path, text, got or adopt.guess(path, text))
        return dict(source=got["source"] if got else "", id=got["id"] if got else "", **found)

    def do_adopt_ask(self, name: str, text: str, how: str) -> dict:
        prompt = adopt.request(name, text, parse(self.lib.path(name), text))
        if how == "copy":
            return dict(prompt=adopt.standalone(prompt))
        if how == "app":
            self.lib.set_request(name, dict(instruction="Say how the argument of this paper is built, so that its sentences can be marked", focus=[], markup=True))
            return {}
        cli = claude.find_cli()
        if not cli:
            raise LibraryError("the claude command was not found")
        jid = secrets.token_hex(8)
        self.jobs[jid] = claude.Job(cli, prompt, adopt.TASK, adopt.SCHEMA, "suggestion")
        return dict(job=jid)

    def do_adopt_paste(self, name: str, reply: str) -> dict:
        self.lib.suggest(name, adopt.read(reply), "a pasted reply")
        return {}

    def do_adopt_drop(self, name: str) -> dict:
        self.lib.suggest(name, None)
        return {}

    def do_adopt_apply(self, name: str, text: str, items: list, links: list, abstract: list) -> dict:
        path = self.lib.path(name)
        new = adopt.adopt(path, text, items, links, abstract)
        self.lib.save_version(name, text, "Before marking up (automatic)")
        return view(path, new)

    # ---- the story ----
    def do_story(self, name: str, text: str) -> dict:
        """A draft of the story, from an assistant or in the words of the paper."""
        result, got = check(parse(self.lib.path(name), text)), self.lib.suggestion(name, "story")
        found = story.settle(result, got) if got else dict(story.start(result), lost=0)
        return dict(source=got["source"] if got else "", id=got["id"] if got else "", **found)

    def do_story_ask(self, name: str, text: str, how: str) -> dict:
        prompt = story.request(name, check(parse(self.lib.path(name), text)))
        if how == "copy":
            return dict(prompt=story.standalone(prompt))
        if how == "app":
            self.lib.set_request(name, dict(instruction="Write a draft of the story of this paper", focus=[], story=True))
            return {}
        cli = claude.find_cli()
        if not cli:
            raise LibraryError("the claude command was not found")
        jid = secrets.token_hex(8)
        self.jobs[jid] = claude.Job(cli, prompt, story.TASK, story.SCHEMA, "story")
        return dict(job=jid)

    def do_story_paste(self, name: str, reply: str) -> dict:
        self.lib.suggest(name, story.reply(reply), "a pasted reply", "story")
        return {}

    def do_story_drop(self, name: str) -> dict:
        self.lib.suggest(name, None, what="story")
        return {}

    def do_job(self, name: str, id: str, stop: bool = False) -> dict:
        job = self.jobs.get(id)
        if not job:
            raise LibraryError("there is no such request")
        if stop:
            job.stop()
        if job.state == "done" and job.what:
            self.lib.suggest(name, job.reply, "Claude", job.what)
        elif job.state == "done":
            self.lib.propose(name, job.reply["text"], job.reply["summary"], "Claude")
        if job.state != "running":
            del self.jobs[id]
        return dict(state=job.state, error=job.error)

    def do_withdraw(self, name: str) -> dict:
        self.lib.set_request(name, None)
        return {}

    def do_paste(self, name: str, reply: str) -> dict:
        got = claude.read_reply(reply)
        self.lib.propose(name, got["text"], got["summary"], "Pasted")
        return {}


def handler(app: App):
    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *a):
            pass

        def reply(self, code: int, body: bytes, kind: str) -> None:
            self.send_response(code)
            self.send_header("Content-Type", f"{kind}; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
            self.end_headers()
            self.wfile.write(body)

        def local(self) -> bool:
            """Keep other web sites from calling this server."""
            return self.headers.get("Host", "").rsplit(":", 1)[0] in ("127.0.0.1", "localhost")

        def do_GET(self):
            page = PAGES.get(self.path.split("?")[0])
            if not self.local() or not page:
                return self.reply(404, b"", "text/plain")
            with open(os.path.join(WEB, page[0]), "rb") as f:
                self.reply(200, f.read(), page[1])

        def do_POST(self):
            size = int(self.headers.get("Content-Length") or 0)
            if size > LIMIT:
                self.close_connection = True
                return self.reply(413, b"{}", "application/json")
            raw = self.rfile.read(size)
            fn = getattr(app, "do_" + self.path[5:], None) if self.path.startswith("/api/") else None
            if not self.local() or not hmac.compare_digest(self.headers.get("X-Ronri-Token", "").encode(), app.token.encode()):
                return self.reply(403, json.dumps(dict(error="this window is out of date. Reopen the app")).encode(), "application/json")
            if not fn:
                return self.reply(404, b"{}", "application/json")
            try:
                status, out = 200, fn(**json.loads(raw or b"{}"))
            except (LibraryError, EditError, adopt.AdoptError, story.StoryError, github.GitError, run.RunError) as e:
                status, out = 400, dict(error=str(e))
            except Exception as e:
                print(f"{self.path}: {e!r}", file=sys.stderr)
                status, out = 500, dict(error=f"internal error: {e}")
            self.reply(status, json.dumps(out, ensure_ascii=False).encode("utf-8"), "application/json")

    return Handler


def serve(root: str, port: int = 0, show: bool = True, name: str = "") -> int:
    token = os.environ.get("RONRI_TOKEN") or secrets.token_urlsafe(24)
    app = App(root, token)
    atexit.register(app.clean)
    server = ThreadingHTTPServer(("127.0.0.1", port), handler(app))
    server.daemon_threads = True
    # the token stays behind the #, so it is neither sent nor logged
    url = f"http://127.0.0.1:{server.server_port}/#t={token}" + (f"&f={name}" if name else "")
    print(url, flush=True)
    if os.environ.get("RONRI_STOP_WITH_PARENT"):  # end together with the Mac app
        threading.Thread(target=lambda: (sys.stdin.read(), app.clean(), os._exit(0)), daemon=True).start()
        threading.Thread(target=code.user_path, daemon=True).start()  # may take seconds, so it is asked before the first run
    signal.signal(signal.SIGTERM, lambda *_: (app.clean(), os._exit(0)))  # a program must not outlive the app
    if show:
        threading.Timer(0.3, webbrowser.open, [url]).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        app.clean()
    return 0

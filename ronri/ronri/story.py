"""The story: one sentence, then five to seven that tell the paper in their order. It stands in the source and is not printed.

    \\begin{story}[one={\\states{K1}{Sleep loss lowers recall}}]
      \\beat{Q1}{Does a night without sleep matter for memory?}
      \\beat[why={The answer comes before the limits.}]{K1}{Sleep loss impairs consolidation.}
      \\aside{Methods}{Only how it was done.}
    \\end{story}

What can be compared is what the sentences are tied to, their order, and how strongly they are worded. Whether it is a
good story, and whether a sentence means what its statement says, is for a person: agreed= is that person's mark, and
seen= says which sentences it was given to. Without it, or after a change, the story is a draft.
"""
from __future__ import annotations

import hashlib
import json
import re
from typing import Dict, List, Optional, Set, Tuple

from .model import KINDS, STRENGTH_NAME, Aside, Beat, Story
from .parser import names, suggest
from .tex import mask, ours_story, plain
from .truth import VAL, wording

BLOCK = re.compile(r"\\begin\{(ronristory|story)\}")
MARK = re.compile(r"\\(beat|aside)(?![a-zA-Z])\s*")
TIED = re.compile(r"\\states\s*\{([^{}]*)\}\s*(?=\{)")
NUMBERED = re.compile(r"\\val\s*(?=\{)")
KEYS = ["one", "agreed", "on", "seen", "held"]
PLACELESS = ("figure", "table", "code")   # they float, or stand where the logic does
ENDS = ("question", "conclusion")
ASIDE = re.compile(r"acknowledg|reference|bibliograph|availab|contribution|conflict|competing|interest|funding|supplement|謝辞|参考文献|引用文献|利益相反|補足", re.I)
POSED = re.compile(r"\b(?:whether|explanations?|alternatives?|candidates?|propos\w+|suppos\w+|expect\w*|predict\w*|ask\w*|test\w*|examin\w+|compar\w+)\b|どちら|検討|比較|検証|仮に", re.I)
one_line = lambda t: t if len(t) <= 60 else t[:59].rstrip() + "…"
UNCHECKED = "whether it is a good story, and whether its sentences mean what the statements say"


# ---- reading it ----
def pieces(t: str) -> List[Tuple[str, str, int, int]]:
    """key=value pairs with the place of every value."""
    out, depth, start = [], 0, 0
    for i, c in enumerate(t + ","):
        depth += (c in "{[") - (c in "}]")
        if c != "," or depth:
            continue
        part = t[start:i]
        if part.strip():
            key, eq, val = part.partition("=")
            a = start + len(key) + len(eq) + len(val) - len(val.lstrip())
            b = a + len(val.strip())
            if t[a:a + 1] == "{" and t[b - 1:b] == "}" and b - a > 1:
                a, b = a + 1, b - 1
            out.append((key.strip(), t[a:b], a, b))
        start = i + 1
    return out


def tie(x: str) -> str:
    """not H2, however it is written."""
    x = " ".join(x.split())
    m = re.match(r"(?:not\s+|¬\s*)(\S+)$", x)
    return "not " + m[1] if m else x


def target(x: str) -> Tuple[bool, str]:
    return (True, x[4:]) if x.startswith("not ") else (False, x)


def read(r) -> None:
    """r is the reader of the paper. The story is masked there, so that nothing else takes it for the text."""
    t, masked = r.p.text, r.m
    for x in BLOCK.finditer(masked, 0, r.stop):
        close = "\\end{" + x[1] + "}"
        end = masked.find(close, x.end())
        if end < 0 or not ours_story(t, x[1], t[x.end():end]):
            continue
        line = r.at(x.start())
        if x.start() < r.head:
            r.error("latex", "the story has to stand after \\begin{document}", line)
        elif r.p.story:
            r.error("duplicate", f"the paper has a story already, on line {r.p.story.line}", line)
        else:
            r.m = masked[:x.end()] + mask(t[x.end():end]) + masked[end:]
            r.p.story = Story(x.start(), end + len(close), line, (x.end(), end), x[1])
            told(r, r.p.story)
            r.m = masked


def told(r, s: Story) -> None:
    t, (i, end) = r.p.text, s.inner
    a, b = r.arg(i, "[]")
    if a >= 0 and b < end:
        s.opts, i = (a, b), b + 1
        for key, val, c, d in pieces(r.m[a:b]):
            if key not in KEYS:
                r.error("syntax", f"story has no option \"{key}\"", r.at(a + c), suggest(key, KEYS))
            elif key == "one":
                ties = [tie(y) for z in TIED.finditer(val) for y in names(z[1])]
                s.one = Beat(ties, plain(val), r.at(a + c), a + c, a + d, (a + c, a + d), (a + c, a + c))
            else:
                setattr(s, key, " ".join(val.split()))
    while True:
        x = MARK.search(r.m, i, end)
        rest = r.m[i:x.start() if x else end].strip()
        if rest:
            r.error("latex", f"only \\beat and \\aside belong in a story, not \"{one_line(rest)}\"", r.at(i + len(r.m[i:end]) - len(r.m[i:end].lstrip())))
        if not x:
            break
        i = x.end()
        line, opts = r.at(x.start()), r.arg(i, "[]")
        a, b = r.arg(opts[1] + 1 if opts[0] >= 0 else i)
        c, d = r.arg(b + 1) if b >= 0 else (-1, -1)
        if c < 0 or d >= end:
            r.error("latex", "\\beat takes two arguments: \\beat{C1}{a sentence}" if x[1] == "beat" else "\\aside takes two arguments: \\aside{Methods}{the reason}", line)
            continue
        i = d + 1
        if x[1] == "aside":
            s.asides.append(Aside(" ".join(t[a:b].split()), plain(r.m[c:d]), line, x.start(), i, (a, b)))
            continue
        beat = Beat([tie(y) for y in names(r.m[a:b])], plain(r.m[c:d]), line, x.start(), i, (c, d), (a, b))
        for key, val, k, _ in pieces(r.m[opts[0]:opts[1]]) if opts[0] >= 0 else []:
            if key == "why":
                beat.why = plain(val)
            else:
                r.error("syntax", f"\\beat has no option \"{key}\"", line, suggest(key, ["why"]))
        if not beat.text:
            r.error("latex", "this sentence of the story is empty", line)
        s.beats.append(beat)
    for beat in [s.one] * bool(s.one) + s.beats:
        for x in NUMBERED.finditer(r.m, *beat.inner):
            r.value(x.start(), x.end())


# ---- the mark of agreement ----
def stamp(text: str) -> str:
    return hashlib.sha256(" ".join(text.split()).encode("utf-8")).hexdigest()[:6]


def sentence_stamp(text: str, b: Beat) -> str:
    """What a number is tied to is no word of the sentence."""
    return stamp(", ".join(b.ties) + "|" + VAL.sub(r"\1", text[b.inner[0]:b.inner[1]]) + "|" + b.why)


def seen(text: str, s: Story) -> str:
    """One mark for the one sentence, one for each of the others, one for what is set aside."""
    return " ".join([sentence_stamp(text, s.one) if s.one else "-", *(sentence_stamp(text, b) for b in s.beats),
                     stamp("|".join(f"{a.what}|{a.reason}" for a in s.asides)) if s.asides else "-"])


def standing(result, x: str) -> Tuple[str, str, str]:
    """How a statement stands now: strength, truth, and its wording."""
    _, i = target(x)
    n, t, g = result.nodes.get(i), result.truth.get(i), result.chosen.get(i)
    return ("-" if g is None else "0" if any(a[0] == "?" for a in g[1]) else str(g[0]), t.value[0] if t else "-", wording(n)[:6] if n else "-")


def held(result, s: Story) -> str:
    ties = dict.fromkeys(x for b in [s.one] * bool(s.one) + s.beats for x in b.ties if target(x)[1] in result.nodes)
    return " ".join(f"{'!' if x.startswith('not ') else ''}{target(x)[1]}/{a}{b}/{c}" for x in ties for a, b, c in [standing(result, x)])


def then(s: Story) -> Dict[str, Tuple[str, str, str]]:
    out = {}
    for x in s.held.split():
        m = re.fullmatch(r"(!?)(.+)/([-0-3])([-tfu])/(\S+)", x)
        if m:
            out[("not " if m[1] else "") + m[2]] = (m[3], m[4], m[5])
    return out


def moved(text: str, s: Story) -> Tuple[str, int]:
    """What changed since a person agreed, in words, and where. Empty if nothing did."""
    now, was = seen(text, s).split(), s.seen.split()
    if now == was:
        return "", 0
    if len(was) < 2:
        return "all of it", s.line
    fresh = [k for k, x in enumerate(now[1:-1]) if x not in was[1:-1]]
    parts = ["the one sentence"] * (now[0] != was[0])
    if fresh:
        parts.append(f"sentence{'s' * (len(fresh) > 1)} {', '.join(str(k + 1) for k in fresh)}")
    elif len(now) < len(was):
        parts.append("a sentence was taken out")
    elif now[1:-1] != was[1:-1]:
        parts.append("the order")
    if now[-1] != was[-1]:
        parts.append("what is set aside")
    return ", ".join(parts), s.beats[fresh[0]].line if fresh else s.line


def status(text: str, s: Story) -> str:
    """draft, changed (somebody agreed to an earlier wording) or agreed."""
    return "draft" if not s.agreed or not s.seen else "changed" if moved(text, s)[0] else "agreed"


# ---- comparing it with the paper ----
class Tale:
    """What was found, sentence by sentence. Number 0 is the one sentence."""

    def __init__(self, n: int):
        self.marks: List[List[str]] = [[] for _ in range(n + 1)]
        self.notes: List[List[str]] = [[] for _ in range(n + 1)]
        self.whole: List[str] = []       # belongs to no sentence
        self.settled: List[dict] = []    # differences for which a reason is given


def called(k: int) -> str:
    return f"sentence {k} of the story" if k else "the one sentence of the story"


def idle(result) -> Set[str]:
    """What is undecided only because a program has not run, or did not run through. That has been said already."""
    p = result.paper
    late = {i for i, s in result.states.items() if s.status != "fresh"}
    if not late:
        return set()
    pends = lambda e: bool(e) and any(x in late for x in p.words(e))
    todo = late | {n.id for n in result.nodes.values() for e in [p.matches.get(n.id, ""), *n.attrs.get("test", [])] if pends(e)}
    todo |= {r.target for r in result.rules if pends(r.when) or any(pends(e) for e in r.needs)}
    out: Set[str] = set()
    while todo - out:
        i = min(todo - out)
        out |= {i} | (result.reach(i) if i in result.nodes else set())
        todo |= {a.dst for a in p.attacks if a.src in out}
    return out


def kept(places: List[Tuple[int, int, bool]]) -> Set[int]:
    """The longest part of the story that is in the order of the text. What has a reason is left out first."""
    best: List[Tuple[int, int]] = []
    for j, (_, at, why) in enumerate(places):
        before = max((i for i in range(j) if places[i][1] <= at), key=lambda i: (best[i][0], -i), default=-1)
        best.append(((best[before][0] if before >= 0 else 0) + (1 if why else 1000), before))
    k, out = max(range(len(best)), key=lambda i: (best[i][0], -i), default=-1), set()
    while k >= 0:
        out.add(places[k][0])
        k = best[k][1]
    return out


def check(result) -> None:
    from .check import TONE
    p, s = result.paper, result.paper.story
    if s is None:
        return
    tale = result.tale = Tale(len(s.beats))
    lines = [p.text.count("\n", 0, s.one.start) + 1 if s.one else s.line] + [b.line for b in s.beats]
    beats = [s.one] + s.beats

    def warn(k: int, msg: str, notes=(), nodes=(), line: int = 0) -> None:
        (tale.marks[k] if k >= 0 else tale.whole).append(msg)
        result.warn("story", msg, line or lines[k], notes, nodes)

    ties: List[List[Tuple[str, bool, str]]] = []
    for k, b in enumerate(beats):
        ties.append([])
        for x in b.ties if b else []:
            neg, i = target(x)
            if i in result.nodes:
                ties[k].append((x, neg, i))
            elif i not in p.extern:
                result.error("undefined", f"{called(k)} is tied to {i}, which is not defined", lines[k], [suggest(i, result.nodes)])
    # 1. tied to nothing
    for k, b in enumerate(s.beats, 1):
        if not b.ties and b.why:
            tale.settled.append(dict(what=f"sentence {k} is tied to nothing", reason=b.why, line=b.line))
        elif not b.ties:
            warn(k, f"{called(k)} is tied to nothing: {one_line(b.text)}", ["say what it tells, as in \\beat{C1}{...}, or why it needs no tie: \\beat[why={...}]{}{...}"])
    # 2. a question or a conclusion that is left out; 3. a section that nothing in the story belongs to
    told = {i for x in ties[1:] for _, _, i in x}
    asides = {a.what.lower(): a for a in s.asides}
    used: Set[str] = set()

    def left_out(keys: List[str], what: str, name: str, line: int, nodes) -> None:
        a = next((asides[x.lower()] for x in keys if x.lower() in asides), None)
        if a and a.reason:
            tale.settled.append(dict(what=what, reason=a.reason, line=a.line))
        elif a:
            warn(-1, f"{name} is set aside without a reason", ["write it down:  \\aside{" + a.what + "}{the reason}"], nodes, a.line)
        else:
            warn(-1, what, ["tie a sentence to it" + ("" if nodes else "s statements") + ", or say why not:  \\aside{" + keys[0] + "}{the reason}"], nodes, line)
    for n in result.nodes.values():
        if n.kind in ENDS and n.imported is None:
            used.add(n.id.lower())
            if n.id not in told:
                left_out([n.id], f"the story leaves out {result.label(n.id)}", n.id, n.line, [n.id])
    stands = [result.nodes[i].start for i in told if result.nodes[i].start >= 0] + [x.start for x in p.states if x.id in told and not x.abstract and not x.title and not x.hidden]
    for k, sec in enumerate(p.outline):
        used |= {sec.title.lower(), sec.label.lower()}
        after = next((x for x in p.outline[k + 1:] if x.level <= 1), None)
        if sec.level > 1 or sec.level == 0 and after and after.level == 1 or ASIDE.search(sec.title):
            continue
        if not any(sec.start <= i < (after.start if after else len(p.text)) for i in stands):
            left_out([sec.title] + [sec.label] * bool(sec.label), f"no sentence of the story belongs to the section \"{sec.title}\"", f"the section \"{sec.title}\"", sec.line, [])
    for a in s.asides:
        if a.what.lower() not in used:
            known = [i for i, n in result.nodes.items() if n.kind in ENDS] + [x.title for x in p.outline]
            result.error("undefined", f"\\aside names \"{a.what}\", which is no section, question or conclusion of the paper" if a.what else "\\aside does not say what is set aside", a.line, [suggest(a.what, known)])
    # 4. the order
    places = []
    for k in range(1, len(beats)):
        at = [(result.nodes[i].start, i) for _, neg, i in ties[k] if not neg and result.nodes[i].start >= 0 and result.nodes[i].kind not in PLACELESS]
        if at:
            places.append((k, *min(at)))
    fine = kept([(k, at, bool(beats[k].why)) for k, at, _ in places])
    line_of = lambda i: result.nodes[i].line
    for j, (k, at, i) in enumerate(places):
        if k in fine:
            continue
        other = next((x for x in reversed(places[:j]) if x[0] in fine and x[1] > at), None)
        late = other is not None
        other = other or next(x for x in places[j + 1:] if x[0] in fine and x[1] < at)
        msg = f"{called(k)} comes {'after' if late else 'before'} sentence {other[0]}, but in the text {i} (line {line_of(i)}) comes {'before' if late else 'after'} {other[2]} (line {line_of(other[2])})"
        if beats[k].why:
            tale.settled.append(dict(what=msg, reason=beats[k].why, line=beats[k].line))
        else:
            warn(k, msg, ["change one of the two orders, or say why they differ:  \\beat[why={...}]{" + ", ".join(beats[k].ties) + "}{...}"], [i, other[2]])
    # 5. the wording; 6. what became of the statements
    was, waits = then(s), idle(result)
    who = s.agreed or "somebody"
    for k, b in enumerate(beats):
        if not b:
            continue
        strengths = [(min(result.nodes[i].strength or 3, result.chosen[i][0]), i) for _, neg, i in ties[k] if not neg and i in result.chosen]
        loud = next(((m[0], *min(strengths)) for need, pattern in TONE.items() for m in [pattern.search(b.text)] if m and min(strengths)[0] < need), None) if strengths else None
        if loud:
            warn(k, f"{called(k)} says \"{loud[0]}\", but {loud[2]} is {STRENGTH_NAME[loud[1]]}", nodes=[loud[2]])
        for x, neg, i in ties[k]:
            n, t, how = result.nodes[i], result.truth.get(i), ""
            if neg:
                if t is None or t.value != "false":
                    if i not in waits or t and t.value == "true":
                        warn(k, f"{called(k)} says that {i} does not hold, but {i} is {'true' if t and t.value == 'true' else 'not excluded'}", nodes=[i])
                continue
            if n.kind == "hypothesis" or n.kind in ("claim", "conclusion") and not loud:
                how = result.mere(i)
                if how and not (i in waits and how != "conjecture") and not result.hedged(b.text) and not (n.kind == "hypothesis" and POSED.search(b.text)):
                    warn(k, f"{called(k)} states {i} as a fact, but it is {how}", ["say so (may, suggests), or ask it" + (f"; if the sentence says that it is excluded, tie it to  not {i}" if how == "excluded" else "")], [i])
                    continue
            if n.kind in ("question", "rebuttal", "hypothesis") or t is None:
                continue
            if t.value == "false":
                warn(k, f"{called(k)} tells {i}, which is false: {t.note}", nodes=[i])
            elif t.value == "unknown":
                if i not in waits:
                    warn(k, f"{called(k)} tells {i}, which is undecided: {t.note}", nodes=[i])
            elif x in was and was[x][0].isdigit() and i in result.chosen and result.chosen[i][0] < int(was[x][0]):
                warn(k, f"{called(k)} tells {i}, which was {STRENGTH_NAME[int(was[x][0])]} when {who} agreed to the story and is now {STRENGTH_NAME[result.chosen[i][0]]}", nodes=[i])
        for x, neg, i in ties[k]:
            if x in was and was[x][2] != wording(result.nodes[i])[:6]:
                tale.notes[k].append(f"the wording of {i} has changed since {who} agreed")
    # the mark
    if s.agreed and not s.seen:
        warn(-1, f"{s.agreed} is named as having agreed to the story, but nothing says to which wording, so it counts as a draft", ["agree to it in the app, which writes the mark"], line=s.line)
    elif s.agreed:
        what, line = moved(p.text, s)
        if what:
            warn(-1, f"the story has changed since {s.agreed} agreed to it ({what}), so that no longer counts", ["read it again, and agree again"], line=line)


def as_data(result, u16=lambda i: i) -> Optional[dict]:
    """The story for the page and for the commands."""
    s, tale = result.paper.story, result.tale
    if s is None or tale is None:
        return None
    text = result.paper.text

    def beat(k: int, b: Beat) -> dict:
        return dict(n=k, text=b.text, raw=text[b.inner[0]:b.inner[1]], why=b.why, line=b.line, start=u16(b.start), end=u16(b.end), problems=tale.marks[k], notes=tale.notes[k],
                    ties=[dict(tie=x, id=i, neg=neg, known=i in result.nodes, text=result.nodes[i].text if i in result.nodes else "", standing=result.standing(i)) for x in b.ties for neg, i in [target(x)]])
    return dict(line=s.line, start=u16(s.start), end=u16(s.end), one=beat(0, s.one) if s.one else None, beats=[beat(k, b) for k, b in enumerate(s.beats, 1)],
                asides=[dict(what=a.what, reason=a.reason, line=a.line) for a in s.asides], status=status(text, s), agreed=s.agreed, on=s.on,
                seen=seen(text, s), held=held(result, s), problems=tale.whole, settled=tale.settled, unchecked=UNCHECKED)


def words(result) -> List[str]:
    """The same as lines of text."""
    d = as_data(result)
    if not d:
        return []
    out = [f"story  {dict(draft='draft, nobody has agreed to it', changed='changed since ' + d['agreed'] + ' agreed to it', agreed='agreed by ' + d['agreed'] + (' on ' + d['on'] if d['on'] else ''))[d['status']]}"]
    tell = lambda b, no: f"  {no}  {b['text']}  [{', '.join(x['tie'] for x in b['ties']) or 'tied to nothing'}]"
    out += [tell(d["one"], "=")] if d["one"] else []
    out += [tell(b, b["n"]) for b in d["beats"]]
    out += [f"  differs, with a reason: {x['what']} ({x['reason']})" for x in d["settled"]]
    found = d["problems"] or any(b["problems"] for b in [d["one"]] * bool(d["one"]) + d["beats"])
    return out + ([] if found else ["  no difference in ties, order and strength"]) + [f"  not looked at: {UNCHECKED}"]


# ---- writing it ----
def safe(text: str) -> str:
    """A sentence that can stand in the source: on one line, with every special character of LaTeX escaped."""
    parts = re.split(r"(?<!\\)(\$[^$]*\$)", " ".join(text.split()))
    return "".join(x if k % 2 else re.sub(r"(?<!\\)([%#&])", r"\\\1", x) for k, x in enumerate(parts))


def sound(text: str) -> bool:
    """Can this stand between braces, and is it nothing but a sentence?"""
    depth = 0
    for m in re.finditer(r"\\[\s\S]|[{}]", text):
        depth += (m[0] == "{") - (m[0] == "}")
        if depth < 0:
            return False
    return depth == 0 and not re.search(r"\\(?:begin|end|beat|aside|input|include|section|write|def|newcommand)(?![a-zA-Z])", text) and not re.search(r"(?<!\\)(?:\\\\)*\\$", text)


def head(now: Dict[str, str]) -> str:
    parts = [f"{k}={{{now[k]}}}" for k in KEYS if now.get(k)]
    return "[" + ",\n  ".join(([parts.pop(0)] if parts and now.get("one") else []) + ([", ".join(parts)] if parts else [])) + "]" if parts else ""


def written(one: Optional[dict], beats: List[dict], asides: List[dict], env: str = "story") -> str:
    """The whole block. A text that cannot stand in it is an error of the caller."""
    ties = lambda b: ", ".join(b.get("ties") or [])
    said = ("\\states{" + ties(one) + "}{" + safe(one["text"]) + "}" if one.get("ties") else safe(one["text"])) if one and one.get("text") else ""
    rows = ["\\beat" + (f"[why={{{safe(b['why'])}}}]" if b.get("why") else "") + "{" + ties(b) + "}{" + safe(b["text"]) + "}" for b in beats]
    rows += ["\\aside{" + a["what"] + "}{" + safe(a["reason"]) + "}" for a in asides]
    return "\n".join([f"\\begin{{{env}}}" + head(dict(one=said)), *("  " + x for x in rows), f"\\end{{{env}}}"])


def start(result) -> dict:
    """A first draft without anybody's help: the questions, what the conclusions rest on directly, and the conclusions, in the words of the paper."""
    nodes = result.nodes
    ends = [n.id for n in nodes.values() if n.kind == "conclusion" and n.imported is None]
    near = {x for r in result.rules if r.target in ends and not r.hole for x in r.premises if nodes[x].kind in ("claim", "hypothesis")}
    pick = [n for n in nodes.values() if n.start >= 0 and (n.kind in ENDS or n.id in near) and n.text]
    return dict(one=None, beats=[dict(ties=[n.id], text=n.text.rstrip(".。") + ("" if n.text[-1:] in "?？" else "。" if re.search(r"[ぁ-んァ-ヶ一-龠]", n.text) else ".")) for n in pick], asides=[])


# ---- a draft from an assistant ----
SCHEMA = {
    "type": "object", "additionalProperties": False, "required": ["one", "beats", "asides"],
    "properties": {
        "one": {"type": "object", "additionalProperties": False, "required": ["text", "ties"], "description": "The whole paper in one sentence", "properties": {
            "text": {"type": "string"}, "ties": {"type": "array", "items": {"type": "string"}, "description": "Usually the conclusion it states"}}},
        "beats": {"type": "array", "description": "Five to seven sentences, in the order in which the story is told", "items": {"type": "object", "additionalProperties": False, "required": ["text", "ties"], "properties": {
            "text": {"type": "string", "description": "One sentence, as LaTeX"},
            "ties": {"type": "array", "items": {"type": "string"}, "description": "Names of the statements it tells, such as C1; not H2 for a hypothesis that the paper excludes"}}}},
        "asides": {"type": "array", "description": "Sections, questions or conclusions that the story can do without", "items": {"type": "object", "additionalProperties": False, "required": ["what", "reason"], "properties": {
            "what": {"type": "string", "description": "The title of the section as it is written, or the name of the statement"}, "reason": {"type": "string"}}}},
    },
}
TASK = """You read a LaTeX paper whose statements have names, and tell its story: one sentence for the whole, then five to seven that a reader could remember. You change nothing in the paper. What you write is a draft; only the author can agree to it.

- Tell what the paper says, not what it could say. Bring in no fact, number or comparison that is not in it. Write in the language of the paper.
- Every sentence tells one or more statements of the list and names them in `ties`. If a sentence has no statement behind it, leave `ties` empty; the author has to see the gap. Do not tie it to something that says another thing.
- No sentence is stronger than the weakest statement it is tied to: no "proves" or "shows" for a conjecture, no fact for a hypothesis that is left open.
- Every question and every conclusion belongs in the story. If one does not, put it into `asides` with the reason.
- Follow the order of the text where you can. Do not bend the story to hide that the order, a gap or a contradiction is awkward: Ronri shows it to the author.
- Sections that only serve the others, such as methods or an appendix, go into `asides` with a short reason. Do not put a section there only because no sentence fits it.
"""
HOW = """
# How to reply

Reply with one JSON object in a single code block that starts with ```json, and nothing else. Its schema:

"""


class StoryError(ValueError):
    pass


def request(name: str, result) -> str:
    p = result.paper
    rows = "\n".join(f"- {n.id}: {KINDS[n.kind]}, {result.standing(n.id)}. {n.text}" for n in result.nodes.values() if n.kind != "formula")
    if not any(n.kind in ("claim", "conclusion") for n in result.nodes.values()):
        raise StoryError("the paper has no statements yet that a story could be tied to. Mark it up first")
    sections = "\n".join(f"- {x.title}" for x in p.outline if x.level <= 1) or "None."
    return f"# Statements\n\n{rows}\n\n# Sections\n\n{sections}\n\n# Paper ({name})\n\n<manuscript>\n{p.text}</manuscript>\n"


def standalone(prompt: str) -> str:
    return f"{TASK}\n{prompt}{HOW}{json.dumps(SCHEMA, ensure_ascii=False, indent=1)}\n"


def reply(got) -> dict:
    """The JSON of a reply, as an object or as pasted text."""
    if isinstance(got, str):
        found = re.search(r"```(?:json)?[^\n]*\n([\s\S]*?)\n```", got)
        raw = found[1] if found else got[got.find("{"):got.rfind("}") + 1]
        try:
            got = json.loads(raw)
        except ValueError:
            raise StoryError("this reply holds no story that can be read. It has to be the JSON that the request asks for")
    if not isinstance(got, dict) or not isinstance(got.get("beats"), list):
        raise StoryError("this reply holds no story that can be read: \"beats\" is missing")
    return got


def settle(result, got: dict) -> dict:
    """What of a draft fits this paper. Ties to statements that do not exist are taken out and counted."""
    lost = 0

    def one(b) -> Optional[dict]:
        nonlocal lost
        text = " ".join(b["text"].split()) if isinstance(b, dict) and isinstance(b.get("text"), str) else ""
        if not text or not sound(text):
            lost += bool(b)
            return None
        ties = [tie(x) for x in b.get("ties") or [] if isinstance(x, str)] if isinstance(b.get("ties"), list) else []
        good = [x for x in dict.fromkeys(ties) if target(x)[1] in result.nodes]
        lost += len(dict.fromkeys(ties)) - len(good)
        return dict(text=text, ties=good)
    known = {i.lower() for i, n in result.nodes.items() if n.kind in ENDS} | {x.title.lower() for x in result.paper.outline} | {x.label.lower() for x in result.paper.outline if x.label}
    asides = []
    for a in got.get("asides") if isinstance(got.get("asides"), list) else []:
        what, why = (" ".join(a[k].split()) if isinstance(a, dict) and isinstance(a.get(k), str) else "" for k in ("what", "reason"))
        if what.lower() in known and what and sound(why):
            asides.append(dict(what=what, reason=why))
        else:
            lost += 1
    first, beats = one(got.get("one")), [x for x in map(one, got["beats"]) if x]
    if not beats:
        raise StoryError("this reply holds no sentence that could stand in a story")
    return dict(one=first, beats=beats, asides=asides, lost=lost)


# ---- what a revision does to it ----
def compared(old, new) -> List[str]:
    """Told to the author, whether the summary of the revision says it or not."""
    a, b = old.story, new.story
    if a is None and b is None:
        return []
    if b is None:
        return ["the story is taken out"]
    if a is None:
        return [f"it adds a story of {len(b.beats)} sentence{'s' * (len(b.beats) != 1)}. It is a draft until you agree to it"] + ([f"the story is marked as agreed by {b.agreed}. Only that person can say so"] if b.agreed else [])
    out = []
    key = lambda p, x: " ".join(VAL.sub(r"\1", p.text[x.inner[0]:x.inner[1]]).split())
    if (a.one and key(old, a.one)) != (b.one and key(new, b.one)):
        out.append(f"the one sentence of the story was \"{a.one.text if a.one else ''}\" and is now \"{b.one.text if b.one else ''}\"")
    elif a.one and b.one and a.one.ties != b.one.ties:
        out.append(f"the one sentence of the story was tied to {', '.join(a.one.ties) or 'nothing'} and is now tied to {', '.join(b.one.ties) or 'nothing'}")
    was, now = {key(old, x): x for x in a.beats}, {key(new, x): x for x in b.beats}
    out += [f"the story no longer says: {x.text}" for k, x in was.items() if k not in now]
    out += [f"the story now says: {x.text}" + (f" (tied to {', '.join(x.ties)})" if x.ties else " (tied to nothing)") for k, x in now.items() if k not in was]
    both = [k for k in was if k in now]
    out += [f"\"{one_line(now[k].text)}\" in the story was tied to {', '.join(was[k].ties) or 'nothing'} and is now tied to {', '.join(now[k].ties) or 'nothing'}" for k in both if was[k].ties != now[k].ties]
    out += [f"\"{one_line(now[k].text)}\" in the story is now excused: {now[k].why}" for k in both if now[k].why and now[k].why != was[k].why]
    if both != [k for k in now if k in was]:
        out.append("the sentences of the story are in another order")
    left = {(x.what, x.reason) for x in a.asides}
    out += [f"the story now sets aside {x.what}" + (f": {x.reason}" if x.reason else "") for x in b.asides if (x.what, x.reason) not in left]
    if b.agreed and (b.agreed, b.on, b.seen, b.held) != (a.agreed, a.on, a.seen, a.held):
        out.append(f"the story is marked as agreed by {b.agreed}. Only that person can say so")
    return out

"""What if this did not hold?

Something the paper starts from is set aside, and the argument is worked out again without it. The text stays as it is.
Set aside means undecided, not false: what is shown is what the paper could still say if nobody knew.
A statement of the form "if A1, then ..." (lambda A1) does not need A1, so it is worked out in the world where A1 holds.
"""
from __future__ import annotations

import copy
from dataclasses import replace
from typing import Dict, FrozenSet, List, Optional

from .check import Result, grade_text
from .code import State
from .digits import CITE
from .model import KINDS, Node
from .table import Pending
from .truth import Truth, one

ROOTS = ("assume", "given", "evidence", "equation", "figure", "table", "code")
UNCHECKED = ("assumed", "given", "reported")


class World(Result):
    """The paper without some of its statements."""

    def __init__(self, base: Result, gone: FrozenSet[str], known: Dict[FrozenSet[str], Result]):
        paper = copy.copy(base.paper)
        paper.nodes, paper.tables = dict(base.first), dict(paper.tables)
        super().__init__(paper)
        self.gone, self.before, self.supposed = gone, base, {}
        rules = []
        for r in self.rules:
            if r.target in gone:
                continue
            if gone & set(r.discharge):
                other = world(base, gone - set(r.discharge), known)
                r = replace(r, premises=[self.suppose(p, other) for p in r.premises])
            rules.append(r)
        self.rules = rules
        for i in gone & set(paper.tables):
            paper.tables[i] = Pending(f"{i} is set aside")

    def suppose(self, p: str, other: Result) -> str:
        """A statement as it is where the assumption holds."""
        name = f"{p} if {', '.join(sorted(self.gone - getattr(other, 'gone', frozenset())))}"
        if name not in self.nodes:
            t = other.truth.get(p, Truth("unknown"))
            self.nodes[name] = replace(self.nodes[p], id=name, kind="given", body="", attrs={}, mentions=[], imported=list(other.grades.get(p, [])))
            self.supposed[name] = Truth(t.value, t.basis or "derived", t.note, t.grounds)
        return name

    def starts(self, n: Node) -> bool:
        return bool(n.imported) if n.id in self.supposed else n.id not in self.gone and super().starts(n)

    def put(self, nid, *more) -> bool:
        return nid not in self.gone and super().put(nid, *more)

    def check_attacks(self) -> None:
        """A reply that has fallen here answers nothing, so only gaps that were there before count as filled."""
        rules, old = self.rules, {r.target for r in self.before.rules if r.hole}
        self.rules = [r for r in rules if not r.hole or r.target in old]
        super().check_attacks()
        self.rules = rules

    def verdict(self, n: Node) -> Optional[Truth]:
        return self.supposed[n.id] if n.id in self.supposed else Truth("unknown", "aside", f"{n.id} is set aside") if n.id in self.gone else super().verdict(n)

    def outputs(self) -> dict:
        return {i: State("never", note=f"{i} is set aside") if i in self.gone else s for i, s in self.before.states.items()}

    def run(self) -> "World":
        self.argue()
        return self


def world(base: Result, gone: FrozenSet[str], known: Dict[FrozenSet[str], Result]) -> Result:
    if not gone:
        return base
    if gone not in known:
        known[gone] = World(base, gone, known).run()
    return known[gone]


def strength(r: Result, nid: str) -> int:
    """How firmly a statement is held up; 0 if it is not."""
    t = r.truth.get(nid)
    fine = [g for g in ([r.chosen[nid]] if nid in r.chosen else r.grades.get(nid, [])) if not any(a[0] == "?" for a in g[1])]
    return max(g[0] for g in fine) if t and t.value == "true" and fine else 0


def leans(r: Result) -> Dict[str, List[str]]:
    """The sources, and the statements that start from each."""
    out: Dict[str, List[str]] = {}
    for n in r.nodes.values():
        if n.kind in ROOTS and not r.user_rules(n.id):
            keys = n.attrs.get("cite", []) + [y.strip() for x in CITE.finditer(n.body) for y in x[1].split(",")]
            for k in dict.fromkeys(x for x in keys if x):
                out.setdefault(k, []).append(n.id)
    return out


def can(r: Result, n: Node) -> bool:
    return n.kind in ROOTS + ("claim", "hypothesis")


def way(base: Result, then: Result, gone: FrozenSet[str], end: str, moved: Dict[str, str]) -> List[str]:
    """The shortest way from what is set aside to a conclusion, by what changes in between."""
    came, todo = {i: "" for i in base.nodes if i in gone}, [i for i in base.nodes if i in gone]
    for at in todo:
        steps = [r.target for r in base.rules if at in r.premises or at in base.paper.words(r.when)] + [a.dst for a in base.paper.attacks if a.src == at]
        steps += [n.id for n in base.nodes.values() if at in base.paper.words(" ".join(n.attrs.get("test", []) + [base.paper.matches.get(n.id, "")]))]
        for x in steps:
            if x not in came and (x in moved or x == end):
                came[x] = at
                todo.append(x)
    out = []
    while came.get(end):
        end = came[end]
        out.append(end)
    return out[::-1]


def compare(base: Result, gone: FrozenSet[str], known: Dict[FrozenSet[str], Result]) -> dict:
    """What becomes of the paper without these statements."""
    then = world(base, gone, known)
    nodes = {i: "aside" for i in base.nodes if i in gone}
    for n in base.nodes.values():
        if n.id in gone or n.kind == "question":
            continue
        if n.kind == "rebuttal":
            if n.id in then.open_rebuttals and n.id not in base.open_rebuttals or then.waiting(n.id) and not base.waiting(n.id):
                nodes[n.id] = "stands"
            continue
        a, b = strength(base, n.id), strength(then, n.id)
        if b < a:
            nodes[n.id] = "weaker" if b else "undecided"
        elif base.truth[n.id].value == "false" and then.truth[n.id].value != "false":
            nodes[n.id] = "undecided"
    ends = []
    for k in base.nodes.values():
        if k.kind != "conclusion":
            continue
        a, b = strength(base, k.id), strength(then, k.id)
        more = sorted(x for x in then.chosen[k.id][1] - base.chosen[k.id][1]) if a and b else []
        change = "open" if not a else "undecided" if not b else "weaker" if b < a else "assumes" if more else "same"
        via = way(base, then, gone, k.id, nodes) if change in ("undecided", "weaker") else []
        ends.append(dict(id=k.id, text=k.text, change=change, before=base.standing(k.id), after=then.standing(k.id) if b else "undecided", more=more if change == "assumes" else [], way=via))
    return dict(nodes=nodes, ends=ends)


def basis(r: Result, n: Node) -> str:
    t = r.truth.get(n.id)
    return t.basis if t else ""


def aside(base: Result, what: str) -> dict:
    """One statement, or every statement that starts from one source, is set aside."""
    n = base.nodes.get(what)
    if n and can(base, n):
        return dict(what=what, source=False, ids=[what], also={}, **compare(base, frozenset([what]), {}))
    keys = leans(base)
    if what not in keys:
        raise ValueError(f"{what} is nothing that can be set aside: it is no statement that the argument starts from and no source")
    also = {i: [k for k in keys if k != what and i in keys[k]] for i in keys[what]}
    return dict(what=what, source=True, ids=keys[what], also={i: k for i, k in also.items() if k}, **compare(base, frozenset(keys[what]), {}))


def all_aside(base: Result) -> List[dict]:
    """Everything the argument starts from, one by one. First what nothing has checked and a conclusion falls without."""
    known: Dict[FrozenSet[str], Result] = {}
    out = []
    for n in base.nodes.values():
        if n.kind in ROOTS and not base.user_rules(n.id):
            why = basis(base, n)
            out.append((dict(what=n.id, source=False, kind=KINDS[n.kind], text=n.text, ids=[n.id], checked=why not in UNCHECKED, basis=base.truth[n.id].note), frozenset([n.id])))
    for k, ids in leans(base).items():
        out.append((dict(what=k, source=True, kind="source", text="", ids=ids, checked=True, basis="cited"), frozenset(ids)))
    items = []
    for x, gone in out:
        ends = [dict(id=e["id"], change=e["change"], before=e["before"], after=e["after"], more=e["more"], way=e["way"]) for e in compare(base, gone, known)["ends"] if e["change"] not in ("same", "open")]
        items.append(dict(x, ends=ends))
    rank = {"undecided": 0, "weaker": 1, "assumes": 2}
    return sorted(items, key=lambda x: (min((rank[e["change"]] for e in x["ends"]), default=3), x["checked"], -len(x["ends"])))

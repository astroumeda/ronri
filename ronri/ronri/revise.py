"""Does a revision keep the argument?

Read a paper as a category: statements are objects, arguments are arrows, and an arrow carries its strength and the
assumptions it needs. A revision keeps the argument if it maps the old paper into the new one, that is, if whatever
could be argued before can still be argued, at least as strongly and with no further assumptions. What fails to map
is reported here. None of it has to be an error of the new paper, so the checker alone would not mention it.

Statements are matched by their wording, then by their name. Whether a changed wording still means the same is not known.
"""
from __future__ import annotations

import re
from collections import Counter
from typing import Dict, FrozenSet, List, Optional, Set, Tuple

from .check import MAX_ROUTES, Result
from .model import ARROW_OF, KINDS, STRENGTH_NAME, Grade, Node


def words(n: Node) -> str:
    return " ".join((n.body or n.text).split())


def match(old: Result, new: Result) -> Dict[str, str]:
    """Old name -> new name. No two statements are sent to the same one."""
    out = {i: i for i, n in old.nodes.items() if i in new.nodes and words(n) == words(new.nodes[i])}
    free = [i for i in new.nodes if i not in out]
    was, now = (Counter((n.kind, words(n)) for n in r.nodes.values()) for r in (old, new))
    found = {(new.nodes[i].kind, words(new.nodes[i])): i for i in free}
    for i, n in old.nodes.items():
        key = (n.kind, words(n))
        if i not in out and key[1] and key in found and was[key] == now[key] == 1:  # renamed
            out[i] = found[key]
    taken = set(out.values())
    out.update({i: i for i in old.nodes if i not in out and i in new.nodes and i not in taken})
    return out


def full(result: Result, nid: str) -> List[Grade]:
    """The ways a statement can be argued for without a gap."""
    return [g for g in result.grades.get(nid, []) if not any(a[0] == "?" for a in g[1])]


def within(g: Grade, others: List[Grade]) -> bool:
    return any(s >= g[0] and h <= g[1] for s, h in others)


def entry(result: Result, nid: str, a: str) -> str:
    """Where in the argument for a statement something is first taken for granted."""
    todo, seen = [(nid, result.chosen[nid])], set()
    while todo:
        at = todo.pop(0)
        if at in seen or at not in result.why:
            continue
        seen.add(at)
        rule, src = result.why[at]
        if a[0] == "¬" and a[1:] in result.conceded.get(at[0], []):
            return f"{a[1:]} is conceded against {at[0]}"
        if rule and a in rule.premises:
            return f"line {rule.line},  {', '.join(rule.premises)} {ARROW_OF[rule.strength]} {rule.target}"
        todo += [x for x in src if a in x[1][1]]
    return ""


class Comparison:
    def __init__(self, old: Result, new: Result):
        self.old, self.new, self.to = old, new, match(old, new)
        self.weaker: List[str] = []
        self.stronger: List[str] = []
        self.unsure: List[str] = []   # may be weaker; only the author, or the next run, can tell
        self.kept = 0   # conclusions that stand as they did, or better
        reported: Set[str] = set()
        chief = [n for n in old.nodes.values() if n.kind == "conclusion"]
        for n in chief:
            bad = self.lost(n)
            if bad:
                self.weaker.append(bad)
                reported.add(n.id)
            elif full(old, n.id):
                doubt = self.doubtful(n)
                self.unsure += [doubt] if doubt else []
                self.kept += not doubt
            better = self.gained(n)
            if better:
                self.stronger.append(better)
        for n in old.nodes.values():  # a claim that weakens a conclusion has been named there
            if n.kind == "claim" and n.id in self.to and not old.reach(n.id) & reported:
                bad = self.lost(n)
                if bad:
                    self.weaker.append(bad)

    # ---- names ----
    def token(self, a: str) -> str:
        mark, name = (a[0], a[1:]) if a[0] in "¬?" else ("", a)
        return mark + self.to.get(name, name if name in self.old.paper.extern else "\0" + name)

    def carried(self, h: FrozenSet[str]) -> FrozenSet[str]:
        """Old assumptions under their new names. Admitting a rebuttal that stood unanswered is no loss."""
        return frozenset(self.token(a) for a in h) | {self.token("¬" + r) for r in self.old.open_rebuttals}

    def name(self, n: Node) -> str:
        now = self.to.get(n.id, n.id)
        return self.old.label(n.id) if now == n.id else f"{self.old.label(n.id)}, now called {now},"

    def tell(self, result: Result, a: str) -> str:
        return f"the limitation {a[1:]} ({result.short(a[1:])})" if a[0] == "¬" and a[1:] in result.nodes else f"{a} ({result.describe(a)})"

    # ---- what does not carry over ----
    def lost(self, n: Node) -> str:
        routes = [(s, self.carried(h)) for s, h in full(self.old, n.id)]
        if not routes:
            return ""  # there was no complete argument that could have been lost
        i, name, new = self.to.get(n.id), self.name(n), self.new
        if i is None:
            return f"{name} is gone" if n.kind == "conclusion" else ""
        if n.kind == "conclusion" and new.nodes[i].kind != n.kind:
            return f"{name} is no longer a conclusion but {KINDS[new.nodes[i].kind]}"
        now = full(new, i)
        if not now:
            gaps = sorted({a[1:] for _, h in new.grades.get(i, []) for a in h if a[0] == "?"})
            return f"{name} has lost its support" + (f": nothing complete leads to {', '.join(gaps)}" if gaps else "")
        gone = [g for g in routes if not within(g, now)]
        doubt = " (not every route could be examined)" if gone and len(new.grades[i]) >= MAX_ROUTES else ""
        first = self.old.chosen[n.id]
        was = (first[0], self.carried(first[1]))
        if was in gone and new.chosen.get(i) in now:
            s, h = new.chosen[i]
            parts = []
            if s < was[0]:
                parts.append(f"is now {STRENGTH_NAME[s]}, no longer {STRENGTH_NAME[was[0]]}" + self.because(new.weakest(i, was[0])))
            for a in sorted(h - was[1]):
                parts.append(f"now also {'admits' if a[0] == '¬' else 'assumes'} {self.tell(new, a)}" + self.because(entry(new, i, a)))
            if parts:
                return f"{name} " + "; it ".join(parts) + doubt
        if gone:
            s, h = max(gone, key=lambda g: (g[0], -len(g[1])))
            real = sorted(a.replace("\0", "") for a in h if a in {self.token(x) for g in full(self.old, n.id) for x in g[1]})
            return f"{name} has lost a way to reach it: {STRENGTH_NAME[s]}, " + (f"assuming only {', '.join(real)}" if real else "without any assumption") + doubt
        facing = self.facing(new, i) - {self.to.get(r) for r in self.facing(self.old, n.id)}
        if facing:
            return f"{name} now faces {', '.join(new.label(r) for r in sorted(facing))} without an answer"
        a, b = self.old.truth.get(n.id), new.truth.get(i)
        if a and b and a.value == "true" and b.value != "true" and not self.waiting():
            return f"{name} was established and is now {'false' if b.value == 'false' else 'undecided'}: {b.note}"
        return ""

    def facing(self, result: Result, nid: str) -> Set[str]:
        """Unanswered rebuttals of a statement, or of anything it relies on."""
        return {a.src for a in result.paper.attacks if a.src in result.open_rebuttals and nid in result.reach(a.dst)}

    def waiting(self) -> bool:
        return any(s.status != "fresh" for s in self.new.states.values())

    def doubtful(self, n: Node) -> str:
        i, name, new = self.to[n.id], self.name(n), self.new
        reworded = [a for a in sorted(new.chosen[i][1]) for b in [a.lstrip("¬")] for x in [self.source(b)]
                    if x and words(self.old.nodes[x]) != words(new.nodes[b])] if i in new.chosen else []
        if reworded:
            return f"{name} relies on {', '.join(reworded)}, whose wording has changed. Check that it does not ask for more than before"
        a, b = self.old.truth.get(n.id), new.truth.get(i)
        return f"{name} was established and is undecided until the programs have run: {b.note}" if a and b and a.value == "true" and b.value == "unknown" else ""

    def source(self, name: str) -> Optional[str]:
        return next((x for x, y in self.to.items() if y == name), None)

    def because(self, text: str) -> str:
        text = re.sub(r"  \((\w+)\)$", "", text.replace("weak spot: ", ""))
        return " (" + re.sub(r"\s+", " ", text) + ")" if text else ""

    # ---- what is better than before ----
    def gained(self, n: Node) -> str:
        i, new = self.to.get(n.id), self.new
        if i is None or new.chosen.get(i) not in full(new, i):
            return ""
        s, h = new.chosen[i]
        first: Optional[Tuple[int, FrozenSet[str]]] = self.old.chosen.get(n.id)
        if first is None or first not in full(self.old, n.id):
            return f"{self.name(n)} now has complete support: {STRENGTH_NAME[s]}" + (f", assuming {', '.join(sorted(h))}" if h else "")
        parts = []
        if s > first[0]:
            parts.append(f"is now {STRENGTH_NAME[s]}, no longer {STRENGTH_NAME[first[0]]}")
        for a in sorted(first[1]):
            if self.token(a) not in h and not (a[0] == "¬" and self.to.get(a[1:]) in new.open_rebuttals):
                t = new.nodes.get(self.to.get(a.lstrip("¬"), ""))
                parts.append(f"no longer {'has to admit' if a[0] == '¬' else 'assumes'} {self.tell(self.old, a)}" + (f", which is now {KINDS[t.kind]}" if t and a[0] != "¬" and t.kind != "assume" else ""))
        return f"{self.name(n)} " + "; it ".join(parts) if parts else ""

    @property
    def verdict(self) -> str:
        """Said when nothing got weaker. Empty if there was nothing to keep."""
        if self.weaker or self.unsure or not self.kept:
            return ""
        return "The conclusion stands as strongly as before, on no new assumptions" if self.kept == 1 else "All conclusions stand as strongly as before, on no new assumptions"


def lines(c: Comparison) -> str:
    """The comparison as text, for people and for Claude."""
    out = [f"{head}:\n" + "\n".join("- " + x for x in xs) for head, xs in (("Weaker than before", c.weaker), ("Check yourself", c.unsure), ("Stronger than before", c.stronger)) if xs]
    return "\n".join(out + ([c.verdict + "."] if c.verdict else []))

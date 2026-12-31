"""Is it true, and on whose word?

A statement can be known to be true or false in several ways, and they are never mixed up:

    computed    a program or a table decides it:  test={stats["p"] < 0.05}
    literature  a source the paper cites says so:  cite=key
    judged      a named person decided:  judged=true, by={N. Umeda}
    derived     it follows, by the arrows of the paper, from statements that are true
    assumed, given, reported    taken for granted, stated as known, observed by the author: nothing here has checked them

The value is true, false or unknown. If the support of a claim is false, the claim is not false but unknown.
"""
from __future__ import annotations

import hashlib
import re
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Set

from .code import Output, Pending, states
from .model import Node, Rule
from .parser import suggest
from .table import BRACKET, Env, NotRun, ValueProblem, bare, evaluate
from .units import UnitProblem

ORDER = ["computed", "literature", "judged", "imported", "assumed", "given", "reported"]
PHRASE = {"computed": "computed by", "literature": "cited:", "judged": "judged by a person:", "imported": "from other papers:",
          "assumed": "assuming", "given": "taken as given:", "reported": "on the author's word:"}


@dataclass
class Truth:
    value: str                     # true / false / unknown
    basis: str = ""                # computed, literature, judged, derived, assumed, given, reported, imported
    note: str = ""
    grounds: Dict[str, Set[str]] = field(default_factory=dict)  # what it finally rests on


VAL = re.compile(r"\\val\s*\{[^{}]*\}\s*\{([^{}]*)\}")


def wording(n: Node) -> str:
    """A judgement is about these words. If they change, it no longer counts. What a number is tied to is no word of it."""
    return digest(VAL.sub(r"\1", n.body or n.text))


def digest(text: str) -> str:
    return hashlib.sha256(" ".join(text.split()).encode("utf-8")).hexdigest()[:8]


def unchanged(n: Node, seen: str) -> bool:
    return seen in (wording(n), digest(n.body or n.text))  # older marks took the text as it is written


def one(n: Node, key: str) -> str:
    return bare(", ".join(n.attrs.get(key, []))).strip()


class Verdicts:
    """Mixed into the checker. Direct verdicts come first, since a refuted rebuttal no longer attacks."""

    def stuck(self, e: ValueProblem, what: str, line: int, notes=(), nodes=()) -> None:
        """An expression without a value. Mixed units are an error of their own."""
        if isinstance(e, UnitProblem):
            self.error("unit", f"{what} mixes units: {e}" if "cannot be" in str(e) else f"{what}: {e}", line, [e.hint, *notes], nodes)
        else:
            self.error("value", f"{what} cannot be evaluated: {e}", line, notes, nodes)

    def unitless(self, line: int, nodes=()) -> None:
        """Once a paper states units, a value without one is worth a word when it meets one that has it."""
        for number, unit in self.env.calc.guess.items() if self.env.calc else ():
            if (line, number) not in self.guessed:
                self.guessed.add((line, number))
                self.warn("unit", f"{number} is read as {number} {unit}, the unit that the calculation gives", line, [f"write the unit you mean, for example  {number}[{unit}]"], nodes)
        if not self.env.calc or not (self.paper.measures or self.paper.units.own):
            return
        for source, unit in self.env.calc.vague.items():
            if source not in self.vague:
                self.vague[source] = unit
                self.warn("unit", f"{source} has no unit, but stands next to {unit}", line, [f"say it:  unit {source}: {unit}   (or 1, if it is a plain number)"], nodes)

    def outputs(self) -> dict:
        return states(self.paper)

    def look(self) -> None:
        p = self.paper
        self.states = self.outputs()
        self.env = Env(p.tables)
        self.env.paper = p
        for i, s in self.states.items():
            if s.status != "fresh":
                self.env[i] = Pending(s.note if s.status != "failed" else f"{i} {s.note}")
            elif s.grid is not None and not s.values:
                self.env[i] = s.grid
            else:
                self.env[i] = Output(i, s.values)
        self.vague: Dict[str, str] = {}
        self.guessed = set()
        self.check_units()
        self.direct: Dict[str, Truth] = {}
        self.truth: Dict[str, Truth] = {}
        for i, s in self.states.items():
            line, ask = p.programs[i].line, [self.impact(i)]
            if s.status == "missing":
                self.error("missing-file", s.note, line, ask, [i])
            elif s.status == "unknown":
                self.error("code", s.note, line, ask, [i])
            elif s.status == "failed":
                log = [x for x in s.record.get("log", "").splitlines() if x.strip()]
                self.error("code", f"{i} {s.note}", line, log[-4:-1] + ask, [i])
            elif s.status in ("never", "changed"):
                self.warn("not-run", s.note, line, ["Run executes it; until then, what depends on it is undecided"], [i])
            for x in s.record.get("unstable", []) if s.status == "fresh" else []:
                self.warn("unstable", f"{i} gave another result from the same code and data: {x}", line, ["fix its random seed, or report fewer digits"], [i])
        for n in self.nodes.values():
            got = self.verdict(n)
            if got:
                self.direct[n.id] = got

    def check_units(self) -> None:
        """Do the declared units fit what the tables and programs say themselves?"""
        for m in self.paper.measures:
            got = self.env.get(m.name)
            if isinstance(got, Pending) or got is None:
                continue
            table = isinstance(got, list)
            if table:
                labels = [x for row in got[:1] for x in row] + [row[0] for row in got if row]
            else:
                labels, todo = [], [got.values]
                while todo:
                    x = todo.pop()
                    labels += [str(k) for k in x if k != "units"] if isinstance(x, dict) else []
                    todo += [v for k, v in x.items() if k != "units"] if isinstance(x, dict) else x if isinstance(x, list) else []
            plain = lambda x: BRACKET.sub("", x).strip().lower()
            for k in m.path:
                hits = [x for x in labels if k.lower() in (x.lower(), plain(x))]
                if not hits and not k.isdigit():
                    self.error("unit", f"{m.name} has no row or column \"{k}\"" if table else f"{m.name} did not report \"{k}\"", m.line, [suggest(k, labels)], [m.name])
                    break
            else:
                told = got.values.get("units") if not table and isinstance(got.values, dict) else None
                own = next((u for x in reversed(m.path) for u in [self.paper.units.try_read(told[x]) if isinstance(told, dict) and isinstance(told.get(x), str) else None] if u), None)
                own = own or next((u for x in labels for u in [self.paper.units.of_label(x)] if u and m.path and m.path[-1].lower() in (x.lower(), plain(x))), None)
                if own and not own.same(m.unit):
                    self.error("unit", f"{m.text} is said to be in {m.unit}, but {m.name} itself says {own}", m.line, nodes=[m.name])

    def verdict(self, n: Node) -> Optional[Truth]:
        """What is known about a statement without looking at the argument."""
        test, computed = one(n, "test") or self.paper.matches.get(n.id, ""), None
        if test:
            used = [x for x in self.paper.words(test) if x in self.env]
            if not used and n.id not in self.paper.matches:
                self.error("value", f"the test of {n.id} refers to no table and no program", n.line, [test], [n.id])
                return Truth("unknown", "computed", "its test refers to nothing")
            try:
                value, shown = evaluate(test, self.env)
                self.unitless(n.line, [n.id])
                computed = Truth("true" if value else "false", "computed", f"{test} is {shown}" if shown in ("True", "False") else shown, {"computed": {x for x in used if x in self.states}, "reported": {x for x in used if x not in self.states and x not in self.paper.matches}})
            except NotRun as e:
                computed = Truth("unknown", "computed", str(e))
            except ValueProblem as e:
                if n.id not in self.paper.matches:
                    self.stuck(e, f"the test of {n.id}", n.line, [test], [n.id])
                computed = Truth("unknown", "computed", str(e))
        judged = self.judgement(n)
        if computed:
            if judged and {computed.value, judged.value} == {"true", "false"}:
                self.error("conflict", f"{n.id} was {judged.note}, but the computation says {computed.value}: {computed.note}", n.line, ["the computation counts"], [n.id])
            return computed
        if judged:
            return judged
        if n.kind == "code":
            s = self.states[n.id]
            return Truth("true", "computed", "it ran without an error", {"computed": {n.id}}) if s.status == "fresh" else Truth("unknown", "computed", s.note)
        maker = next((r.premises[0] for r in self.paper.rules if r.target == n.id and r.via == "makes"), "")
        if maker:
            s = self.states[maker]
            return Truth("true", "computed", f"made by {maker}", {"computed": {maker}}) if s.status == "fresh" else Truth("unknown", "computed", s.note)
        if n.imported is not None:
            return Truth("true", "imported", f"from {one(n, 'source')}", {"imported": {n.id}})
        if n.kind == "assume":
            return Truth("true", "assumed", "taken for granted", {"assumed": {n.id}})
        if n.kind in ("question", "rebuttal") or self.rules_to(n.id):
            return None
        if n.attrs.get("cite") or n.kind in ("given", "evidence") and "\\cite" in n.body:
            return Truth("true", "literature", f"cited: {one(n, 'cite')}" if n.attrs.get("cite") else "cited in its text", {"literature": {n.id}})
        if n.kind in ("given", "equation"):
            return Truth("true", "given", "stated as known; no source, test or judgement", {"given": {n.id}})
        if n.kind in ("evidence", "figure", "table"):
            return Truth("true", "reported", "the author's own observation; nothing here has checked it", {"reported": {n.id}})
        return None

    def judgement(self, n: Node) -> Optional[Truth]:
        said = one(n, "judged").lower()
        if not said:
            return None
        if said not in ("true", "false", "unsure"):
            self.error("syntax", f"judged= takes true, false or unsure, not \"{said}\"", n.line, nodes=[n.id])
            return None
        who, seen = one(n, "by"), one(n, "seen")
        if not who:
            self.warn("judgement", f"nobody is named for the judgement on {n.id}", n.line, ["add by={name}"], [n.id])
        if seen and not unchanged(n, seen):
            self.warn("judgement", f"the wording of {n.id} has changed since {who or 'somebody'} judged it, so the judgement no longer counts", n.line, ["judge it again"], [n.id])
            return Truth("unknown", "judged", "judged before its wording changed")
        note = f"judged {said}" + (f" by {who}" if who else "") + (f" on {one(n, 'on')}" if one(n, "on") else "") + (f": {one(n, 'why')}" if one(n, "why") else "")
        return Truth({"unsure": "unknown"}.get(said, said), "judged", note, {"judged": {n.id}})

    def judge(self, nid: str) -> str:
        """The person who judged a statement, for the reader of the result."""
        n = self.nodes[nid]
        said, who = one(n, "judged").lower(), one(n, "by") or "somebody"
        if said not in ("true", "false", "unsure"):
            return "nobody"
        if one(n, "seen") and not unchanged(n, one(n, "seen")):
            return f"{who}, before its wording changed"
        return who if said == "true" else f"{who}, as {said}"

    # ---- through the argument ----
    def holds(self, r: Rule) -> str:
        """"" if the condition of an arrow holds, otherwise why not."""
        if r.via == "test":
            return ""
        try:
            for need in r.needs:
                value, shown = evaluate(need, self.env)
                if not value:
                    return f"{r.via.split('.')[0]} does not meet its own standard: {shown}"
            if not r.when:
                return ""
            value, shown = evaluate(r.when, self.env)
            return "" if value else f"its condition is false: {shown}"
        except ValueProblem as e:
            return str(e)

    def decide(self) -> None:
        self.truth = {k: v for k, v in self.direct.items()}
        contested = {a.dst: a.src for a in self.paper.attacks if a.src in self.open_rebuttals or self.waiting(a.src)}
        fine = {id(r): self.holds(r) for r in self.rules}
        # the route that the strength was taken from comes first
        first = {id(self.why[(n, g)][0]) for n, g in self.chosen.items() if (n, g) in self.why}
        rules = sorted((r for r in self.rules if r.via not in ("test", "judged", "makes") and not r.hole), key=lambda r: id(r) not in first)
        # a statement that is computed or judged true, and argued for as well, also rests on what its argument rests on
        both = {r.target for r in rules if r.target in self.direct and self.direct[r.target].value == "true" and self.direct[r.target].basis in ("computed", "judged") and r.target not in self.paper.matches}
        changed = True
        while changed or both:
            if not changed:
                both = set()
            changed = False
            for r in rules:
                if r.target in self.truth and r.target not in both or r.target in contested or fine[id(r)]:
                    continue
                if all(x not in both and x not in contested and self.truth.get(x, Truth("unknown")).value == "true" for x in r.premises):
                    grounds: Dict[str, Set[str]] = {}
                    for x in r.premises:
                        for k, v in self.truth[x].grounds.items():
                            grounds[k] = grounds.get(k, set()) | v
                    grounds["assumed"] = grounds.get("assumed", set()) - set(r.discharge)
                    if r.target in both:
                        both.discard(r.target)
                        t = self.direct[r.target]
                        for k, v in t.grounds.items():
                            grounds[k] = grounds.get(k, set()) | v
                        self.truth[r.target] = Truth("true", t.basis, t.note, {k: v for k, v in grounds.items() if v})
                    else:
                        self.truth[r.target] = Truth("true", "derived", f"follows from {', '.join(r.premises)}" if r.premises else f"declared on line {r.line}", {k: v for k, v in grounds.items() if v})
                    changed = True
        for n in self.nodes.values():  # what excludes a statement also says why it is false
            other = self.opposite(n.id) if n.id not in self.truth and n.kind != "question" else None
            t = self.truth.get(other) if other else None
            if t and t.value == "true":
                self.truth[n.id] = Truth("false", "derived", self.excluded(other, t), t.grounds)
        for n in self.nodes.values():
            if n.id in self.truth or n.kind == "question":
                continue
            self.truth[n.id] = Truth("unknown", "", self.reason(n, contested, fine))
        self.report_false()

    def excluded(self, other: str, t: Truth) -> str:
        """Why the opposite holds, in the words of the rule that gave it."""
        rule = self.why[(other, g)][0] if (g := next(iter(self.grades.get(other, [])), None)) and (other, g) in self.why else None
        if not rule or not rule.made:
            return t.note
        by = " and ".join(x for x in rule.premises if self.nodes[x].kind != "formula") or ", ".join(rule.premises)
        return {"refutation": f"it predicts something that did not happen (line {rule.line}): {', '.join(rule.premises)}", "exclusion": f"{by} excludes it (line {rule.line})"}.get(rule.via, t.note)

    def waiting(self, nid: str) -> bool:
        """An objection whose test depends on a program that has not been run."""
        t = self.direct.get(nid)
        return self.nodes[nid].kind == "rebuttal" and t is not None and t.basis == "computed" and t.value == "unknown"

    def reason(self, n: Node, contested: Dict[str, str], fine: Dict[int, str]) -> str:
        if n.kind == "rebuttal":
            return "accepted as a limitation" if n.attrs.get("concede") else "an objection; nothing decides it"
        if n.kind == "hypothesis" and not self.user_rules(n.id):
            return self.direct[n.id].note if n.id in self.direct else "left open: neither supported nor excluded"
        if n.id in contested:
            return f"{contested[n.id]} stands against it" + (", and is undecided: " + self.direct[contested[n.id]].note if self.waiting(contested[n.id]) else "")
        rules = [r for r in self.rules_to(n.id) if r.via not in ("test", "judged")]
        for r in rules:
            if r.hole:
                continue
            for x in r.premises:
                t = self.truth.get(x)
                if x in contested:
                    return f"it rests on {x}, and {contested[x]} stands against that"
                if t and t.value == "false":
                    return f"it rests on {x}, which is false"
                if t and t.value == "unknown" and t.basis:
                    return f"it rests on {x}, which is undecided: {t.note}"
            if fine.get(id(r)):
                return fine[id(r)]
            if r.premises:
                return f"it rests on {', '.join(r.premises)}, not all of which are established"
        return "its support is missing"

    def report_false(self) -> None:
        for n in self.nodes.values():
            t = self.truth.get(n.id)
            if not t or t.value != "false" or n.kind in ("rebuttal", "hypothesis", "formula") or t.basis == "derived" or n.id in self.paper.matches:
                continue
            if n.kind == "assume" and not any(n.id in g[1] for k, g in self.chosen.items() if self.nodes[k].kind == "conclusion"):
                continue  # only used inside an "if", which is no less true for it
            self.error("false", f"{self.label(n.id)} is {'false: ' + t.note if t.basis == 'computed' else t.note}", n.line,
                       [one(n, "test") if t.basis == "computed" else "", self.impact(n.id)], [n.id])
        for a, b in ((n.id, x) for n in self.nodes.values() for x in n.attrs.get("negates", [])):
            if a in self.direct and b in self.direct and self.direct[a].value == self.direct[b].value == "true":
                self.error("conflict", f"{a} and {b} exclude each other, but both are held to be true", self.nodes[a].line, nodes=[a, b])

    def rests(self, nid: str) -> str:
        """In words: true, false or unknown, and on what grounds."""
        t = self.truth.get(nid)
        if not t:
            return ""
        if t.value != "true":
            return f"{t.value}: {t.note}"
        parts = [f"{PHRASE[k]} {', '.join(sorted(t.grounds[k]))}" for k in ORDER if t.grounds.get(k)]
        return "true; " + "; ".join(parts) if t.basis == "derived" else f"true: {t.note}"

"""The checker.

- Derivability: least fixpoint of the rules, as in Datalog. A claim held up only by a circle is not derivable.
- Strength and assumptions: every claim gets a set of (strength, assumptions). In series: minimum and union.
  In parallel: whatever is not dominated is kept. lambda discharges an assumption; proving it removes it.
- Rebuttals: well-founded semantics. A reply that itself does not stand cannot defeat a rebuttal.
- The paper: does the abstract say what the body concludes, are things introduced before they are used,
  do conditions over table values hold.
"""
from __future__ import annotations

import re
from collections import deque
from typing import Dict, FrozenSet, Iterable, List, Optional, Set, Tuple

from . import digits, formula, story
from .model import (ARROW_OF, EMPIRICAL, KINDS, STRENGTH_NAME, STRICT, Diag, Grade, Node,
                    Paper, Rule)
from .logic import Formulas, atoms
from .table import NotRun, ValueProblem, evaluate, in_text
from .units import UnitProblem
from .stats import of_paper
from .truth import Verdicts

MAX_ROUTES = 64  # how many (strength, assumptions) pairs are kept per claim
TONE = {  # wording that is only allowed at this strength or above
    3: re.compile(r"\b(?:prov(?:e|es|ed|en)|establish(?:es|ed)?|guarantees?)\b|証明した|証明された|証明できた|証明される", re.I),
    2: re.compile(r"\b(?:shows?|showed|shown|demonstrates?|demonstrated|confirms?|confirmed|reveals?|revealed)\b|示した|示された|実証した|実証された|明らかにした|明らかになった", re.I),
}


HEDGE = re.compile(r"[?？]|\b(?:may|might|could|possibl[ey]|possibility|potentially|perhaps|probably|likely|suggests?|hypothes[ie]s|conjectures?|towards?|speculat\w+)\b|かもしれ|可能性|仮説|予想|推測|示唆|だろう|か$", re.I)
UNCHECKED = "whether the arrows are sound, whether the title and the conclusions are what the paper should say, whether anything is missing"


def grade_text(grade: Grade) -> str:
    s, hyp = grade
    if any(a[0] == "?" for a in hyp):
        return "incomplete"
    return STRENGTH_NAME[s] + (f", assuming {', '.join(sorted(hyp))}" if hyp else "")


def add_grade(grades: List[Grade], new: Grade) -> bool:
    """Keep only undominated pairs: at least as strong with fewer assumptions wins."""
    s, h = new
    if any(s2 >= s and h2 <= h for s2, h2 in grades):
        return False
    grades[:] = [(s2, h2) for s2, h2 in grades if not (s >= s2 and h <= h2)]
    grades.append(new)
    return True


class Result(Verdicts, Formulas):
    def __init__(self, paper: Paper):
        self.paper = paper
        self.nodes = paper.nodes
        self.first = dict(paper.nodes)  # before formulas that turn out to be of no use are taken away
        self.diags: List[Diag] = list(paper.diags)
        self.rules: List[Rule] = list(paper.rules)
        self.grades: Dict[str, List[Grade]] = {}
        self.why: Dict[Tuple[str, Grade], Tuple[Optional[Rule], List[Tuple[str, Grade]]]] = {}
        self.chosen: Dict[str, Grade] = {}
        self.cycles: List[List[str]] = []
        self.open_rebuttals: Set[str] = set()
        self.conceded: Dict[str, List[str]] = {}
        self.changed: Optional[List[dict]] = None  # what the last run changed; see digits.py
        self.tale = None  # how the story differs from the paper; see story.py

    # ---- helpers ----
    def error(self, code, msg, line=0, notes=(), nodes=()):
        self.diags.append(Diag("error", code, msg, line, [n for n in notes if n], list(nodes)))

    def warn(self, code, msg, line=0, notes=(), nodes=()):
        self.diags.append(Diag("warning", code, msg, line, [n for n in notes if n], list(nodes)))

    @property
    def errors(self) -> List[Diag]:
        return [d for d in self.diags if d.level == "error"]

    def label(self, nid: str) -> str:
        return nid if self.nodes[nid].kind == "formula" else f"{nid} ({self.short(nid)})"

    def short(self, nid: str) -> str:
        t = self.nodes[nid].text
        return t if len(t) <= 60 else t[:59].rstrip() + "…"

    def describe(self, a: str) -> str:
        if a in self.paper.extern:
            return self.paper.extern[a]
        name = a.lstrip("¬?")
        text = self.nodes[name].text if name in self.nodes else name
        return f"not: {text}" if a[0] == "¬" else text

    def rules_to(self, nid: str) -> List[Rule]:
        return [r for r in self.rules if r.target == nid]

    def routes(self, nid: str) -> int:
        return sum(not r.hole and all(p in self.grades for p in r.premises) for r in self.rules_to(nid))

    def reach(self, start: str) -> Set[str]:
        """Everything that relies on start, directly or not."""
        seen, todo = {start}, [start]
        while todo:
            cur = todo.pop()
            for r in self.rules:
                if cur in r.premises and r.target not in seen:
                    seen.add(r.target)
                    todo.append(r.target)
        return seen

    def impact(self, nid: str) -> str:
        hit = [n for n in self.nodes if n in self.reach(nid) and n != nid and self.nodes[n].kind == "conclusion"]
        return f"affects {', '.join(hit)}" if hit else ""

    # ---- derivability ----
    def starts(self, n: Node) -> bool:
        """Can an argument start here? Evidence and equations can, unless they are themselves inferred."""
        return n.kind in ("given", "assume", "rebuttal", "code") or n.kind in ("evidence", "equation", "figure", "table") and not self.rules_to(n.id)

    def derivable(self, blocked: Iterable[str] = ()) -> Set[str]:
        blocked = set(blocked)
        done = {n.id for n in self.nodes.values() if self.starts(n) and n.id not in blocked}
        changed = True
        while changed:
            changed = False
            for r in self.rules:
                if r.target not in done and r.target not in blocked and all(p in done for p in r.premises):
                    done.add(r.target)
                    changed = True
        return done

    def patch(self, nid: str) -> None:
        """Fill a reported gap provisionally so that one cause is reported once."""
        self.rules.append(Rule([], nid, STRICT, self.nodes[nid].line, hole=True, silent=True))

    def check_support(self, late: bool = False) -> None:
        """The second time, claims are named that only a formula could have given, but did not."""
        for r in self.rules:
            if r.hole and not r.silent and not late:
                self.error("hole", f"the support for {self.label(r.target)} is still ...", r.line, [self.impact(r.target)], [r.target])
        for n in list(self.nodes.values()):
            if n.kind in ("claim", "conclusion") and not self.rules_to(n.id) or late and n.kind in ("claim", "conclusion") and n.id not in self.derivable():
                if n.id in self.direct:  # somebody decided it is false, or cannot tell
                    self.patch(n.id)
                    continue
                self.error("unsupported", f"nothing supports {self.label(n.id)}", n.line,
                           [self.impact(n.id), f"its text refers to {', '.join(m)}: perhaps  {', '.join(m)} -> {n.id}" if (m := [x for x in dict.fromkeys(n.mentions) if x in self.nodes and x != n.id and self.nodes[x].kind not in ("question", "rebuttal")]) else
                            f"if you are still thinking, write  ... -> {n.id}", "if the paper only considers it, make it a hypothesis" if any(n.id in atoms(f) for f in self.paper.formulas.values()) else ""], [n.id])
                self.patch(n.id)

    def components(self) -> List[List[str]]:
        """Strongly connected components of the support relation, premises first (Tarjan)."""
        succ: Dict[str, List[str]] = {n: [] for n in self.nodes}
        for r in (r for r in self.rules if not self.loose(r)):
            for p in r.premises:
                succ[p].append(r.target)
        index: Dict[str, int] = {}
        low: Dict[str, int] = {}
        stack: List[str] = []
        out: List[List[str]] = []
        for root in self.nodes:
            if root in index:
                continue
            index[root] = low[root] = len(index)
            stack.append(root)
            work = [(root, iter(succ[root]))]
            while work:
                v, it = work[-1]
                for w in it:
                    if w not in index:
                        index[w] = low[w] = len(index)
                        stack.append(w)
                        work.append((w, iter(succ[w])))
                        break
                    if w in stack:
                        low[v] = min(low[v], index[w])
                else:
                    work.pop()
                    if work:
                        low[work[-1][0]] = min(low[work[-1][0]], low[v])
                    if low[v] == index[v]:
                        comp = []
                        while True:
                            w = stack.pop()
                            comp.append(w)
                            if w == v:
                                break
                        out.append(comp)
        return out[::-1]

    def loop_path(self, comp: Set[str]) -> List[str]:
        start = min((n for n in self.nodes if n in comp), key=lambda n: self.nodes[n].line)
        prev: Dict[str, str] = {}
        todo = deque([start])
        while todo:
            cur = todo.popleft()
            for r in self.rules:
                if cur in r.premises and r.target in comp and not self.loose(r):
                    if r.target == start:
                        path = [cur]
                        while path[-1] != start:
                            path.append(prev[path[-1]])
                        return path[::-1]
                    if r.target not in prev:
                        prev[r.target] = cur
                        todo.append(r.target)
        return [start]

    def check_cycles(self) -> None:
        for comp in self.components():
            if len(comp) == 1 and not any(comp[0] in r.premises for r in self.rules_to(comp[0])):
                continue
            if all(self.nodes[n].kind in ("formula", "hypothesis") for n in comp):
                continue
            path = self.loop_path(set(comp))
            if set(comp) <= self.derivable() and any(r.made and r.target in comp and set(r.premises) & set(comp) for r in self.rules):
                continue  # equivalent statements may well follow from each other
            self.cycles.append(path)
            shown = " -> ".join(path + path[:1])
            line = next(r.line for r in self.rules if path[-1] in r.premises and r.target == path[0])
            done = self.derivable()
            stuck = [n for n in comp if n not in done]
            if stuck:
                self.error("circular", f"the argument is circular: {shown}", line,
                           ["nothing outside the circle supports it", self.impact(path[0])], comp)
                for n in stuck:
                    self.patch(n)
            else:
                self.warn("loop", f"these claims support each other: {shown}", line,
                          ["there is outside support, so they stand, but the arrow that closes the circle adds nothing"], comp)

    # ---- rebuttals ----
    def check_attacks(self) -> None:
        attacks = []
        for a in self.paper.attacks:
            if a.src in self.direct and self.direct[a.src].value == "false" or self.waiting(a.src):
                continue  # refuted by a computation or a judgement, or not decided yet
            if self.nodes[a.src].attrs.get("concede"):
                self.conceded.setdefault(a.dst, []).append(a.src)
            else:
                attacks.append(a)

        def survive(active: Set[str]) -> Set[str]:
            return self.derivable(a.dst for a in attacks if a.src in active)

        accepted: Set[str] = set()
        while True:
            possible = survive(accepted)
            nxt = survive(possible)
            if nxt == accepted:
                break
            accepted = nxt
        for a in attacks:
            if a.src not in possible or self.nodes[a.dst].kind == "rebuttal":
                continue
            self.open_rebuttals.add(a.src)
            replies = [b for b in attacks if b.dst == a.src]
            if a.src not in accepted:
                code, note = "standoff", "the rebuttal and the reply cancel each other out; neither stands"
            elif replies:
                code = "open-rebuttal"
                note = f"the reply {', '.join(b.src for b in replies)} does not stand itself, so it cannot defeat the rebuttal"
            else:
                code = "open-rebuttal"
                note = f"answer it with  C -x {a.src}  or accept it as a limitation with concede on {a.src}"
            if self.nodes[a.src].kind != "rebuttal":
                code, note = "self-attack", "two of the paper's own claims undercut each other"
            self.error(code, f"{self.label(a.src)} still stands against {a.dst}", a.line,
                       [note, self.impact(a.dst)], [a.src, a.dst])

    # ---- strength and assumptions ----
    def put(self, nid: str, grade: Grade, rule: Optional[Rule], src: List[Tuple[str, Grade]]) -> bool:
        grade = (grade[0], grade[1] | {f"¬{r}" for r in self.conceded.get(nid, [])})
        cur = self.grades.setdefault(nid, [])
        if len(cur) >= MAX_ROUTES or not add_grade(cur, grade):
            return False
        self.why.setdefault((nid, grade), (rule, src))
        return True

    def compute_grades(self) -> None:
        for n in self.nodes.values():
            if n.imported is not None:
                for g in n.imported:
                    self.put(n.id, g, None, [])
            elif n.kind == "given" or n.kind == "equation" and self.starts(n):
                self.put(n.id, (n.strength or STRICT, frozenset()), None, [])
            elif n.kind in ("figure", "table", "evidence", "code") and self.starts(n):
                self.put(n.id, (n.strength or EMPIRICAL, frozenset()), None, [])
            elif n.kind == "assume":
                self.put(n.id, (STRICT, frozenset({n.id})), None, [])
        changed = True
        while changed:
            changed = False
            for r in self.rules:
                routes: List[Tuple[Grade, List[Tuple[str, Grade]]]] = [
                    ((r.strength, frozenset({f"?{r.target}"}) if r.hole else frozenset()), [])]
                for p in r.premises:
                    kept: List[Grade] = []
                    nxt = []
                    for (s, h), src in routes:
                        for g in self.grades.get(p, []):
                            new = (min(s, g[0]), h | g[1])
                            if len(kept) < MAX_ROUTES and add_grade(kept, new):
                                nxt.append((new, src + [(p, g)]))
                    routes = [x for x in nxt if x[0] in kept]
                for (s, h), src in routes:
                    changed |= self.put(r.target, (s, h - set(r.discharge)), r, src)
        for nid, g in self.grades.items():
            if len(g) >= MAX_ROUTES:
                self.warn("too-many-routes", f"{nid} is reached in more than {MAX_ROUTES} ways; the rest were not examined", self.nodes[nid].line)

    def refs(self, n: Node) -> Set[str]:
        return set(n.mentions)

    def disclosed(self, n: Node) -> Set[str]:
        said = set(n.attrs.get("under", [])) | self.refs(n)
        return said | {f"¬{x}" for x in said}

    def weakest(self, nid: str, want: int) -> str:
        """Follow the support back to the arrow that keeps the claim below the wanted strength."""
        seen: Set[str] = set()
        while nid not in seen:
            seen.add(nid)
            rules = [r for r in self.rules_to(nid) if not r.made or all(p in self.grades for p in r.premises)]
            if not rules and not self.grades.get(nid):
                return f"weak spot: nothing supports {self.label(nid)} on line {self.nodes[nid].line}"
            if not rules:
                return f"weak spot: {self.label(nid)} on line {self.nodes[nid].line} is at most {STRENGTH_NAME[max(g[0] for g in self.grades[nid])]}"
            best = max(rules, key=lambda r: r.strength)
            if best.strength < want:
                return f"weak spot: line {best.line},  {', '.join(best.premises)} {ARROW_OF[best.strength]} {nid}  ({STRENGTH_NAME[best.strength]})"
            weak = [p for p in best.premises if max((g[0] for g in self.grades.get(p, [])), default=0) < want]
            if not weak:
                return ""
            nid = weak[0]
        return ""

    def check_tone(self, nid: str, text: str, line: int, where: str) -> bool:
        """Is the wording stronger than the statement?"""
        if nid not in self.chosen:
            return False
        level = min(self.nodes[nid].strength or 3, self.chosen[nid][0])
        for need, pattern in TONE.items():
            m = pattern.search(text)
            if m and level < need:
                self.warn("tone", f"{nid} is {STRENGTH_NAME[level]}, but {where} says \"{m[0]}\"", line, nodes=[nid])
                return True
        return False

    def mere(self, nid: str) -> str:
        """conjecture, left open or excluded, if a statement is no more than that."""
        n = self.nodes[nid]
        how = self.standing(nid) if nid not in self.chosen or n.kind == "hypothesis" and self.truth[nid].value == "false" else "conjecture" if min(n.strength or 3, self.chosen[nid][0]) == 1 else ""
        return how if how in ("conjecture", "left open", "excluded") else ""

    @staticmethod
    def hedged(text: str) -> bool:
        return HEDGE.search(text.strip()) is not None

    def check_title(self, nid: str, line: int) -> None:
        """A title that states a mere possibility has to say so. Which statement it stands for is up to the author."""
        if self.nodes[nid].kind in ("claim", "conclusion", "hypothesis") and not self.hedged(self.paper.meta.get("title", "")):
            how = self.mere(nid)
            if how:
                self.warn("title", f"the title states {nid} as a fact, but it is {how}", line,
                          ["say so (may, suggests), make it a question, or let the title state what the paper concludes; a title that only names the topic needs no \\states"], [nid])

    def check_strength(self) -> None:
        for n in self.nodes.values():
            grades = self.grades.get(n.id)
            if not grades or n.kind not in ("claim", "conclusion", "hypothesis"):
                continue
            said = self.disclosed(n)
            pool = [g for g in grades if g[0] >= (n.strength or 0)]
            best = min(pool or grades, key=lambda g: (
                sum(a[0] == "?" for a in g[1]),
                # only conclusions have to disclose; adding weak support never weakens an intermediate claim
                len(g[1] - said) if n.kind == "conclusion" else 0, -g[0], len(g[1]), sorted(g[1])))
            self.chosen[n.id] = best
            top = max(g[0] for g in grades)
            if not pool:
                self.error("overclaim", f"{n.id} is declared {STRENGTH_NAME[n.strength]}, but the argument only reaches {STRENGTH_NAME[top]}",
                           n.line, [self.weakest(n.id, n.strength)], [n.id])
            if n.kind == "conclusion":
                for a in sorted(a for a in best[1] - said if a[0] != "?"):
                    name = a.lstrip("¬")
                    self.error("hidden-assumption", f"{n.id} depends on {a} ({self.describe(a)}) without saying so", n.line,
                               [f"add under={name} to {n.id}, or mention it in the text with \\states{{{name}}}{{...}}"], [n.id])
            self.check_tone(n.id, n.body, n.line, "its text")

    # ---- the shape of the paper ----
    def check_shape(self) -> None:
        tex = self.paper.path.endswith(".tex")
        kinds = {k: [n for n in self.nodes.values() if n.kind == k] for k in KINDS}
        if not kinds["question"]:
            self.error("no-question", "the paper asks no question", notes=["\\begin{question}{Q1} ... \\end{question}" if tex else "question Q1: ..."])
        if not kinds["conclusion"]:
            self.error("no-conclusion", "the paper has no conclusion", notes=["\\begin{conclusion}[answers=Q1]{K1} ... \\end{conclusion}" if tex else "conclusion K1: ..."])
        answered = {q for k in kinds["conclusion"] for q in k.attrs.get("answers", [])}
        for k in kinds["conclusion"]:
            if not k.attrs.get("answers") and kinds["question"]:
                self.error("aimless", f"{self.label(k.id)} answers no question", k.line, [f"add answers={kinds['question'][0].id} to {k.id}"], [k.id])
        for q in kinds["question"]:
            if q.id not in answered and kinds["conclusion"]:
                self.error("unanswered", f"no conclusion answers {self.label(q.id)}", q.line, nodes=[q.id])
        for e in kinds["evidence"]:
            if e.imported is None and not e.attrs.get("source") and not e.attrs.get("cite") and not e.attrs.get("judged") and self.starts(e) and "\\cite" not in e.body and not any(
                    x in self.nodes and self.nodes[x].kind in ("figure", "table") for x in e.mentions):
                self.warn("no-source", f"{self.label(e.id)} names no source", e.line, ["add source=fig:... or cite=key"], [e.id])
        for n in self.nodes.values():
            for x in dict.fromkeys(n.mentions):
                if x not in self.nodes and x not in self.paper.extern and not tex:
                    self.error("undefined", f"{n.id} mentions {x}, which is not defined", n.line, nodes=[n.id])
        for r in self.rules:
            if r.hole:
                continue
            used = {a for p in r.premises for g in self.grades.get(p, []) for a in g[1]}
            for a in r.discharge:
                if a not in used:
                    self.warn("vacuous", f"lambda {a} discharges an assumption that is not used", r.line, nodes=[r.target])
        if kinds["conclusion"]:
            live = {k.id for k in kinds["conclusion"]}
            exprs = [r.when for r in self.rules if r.when] + [e for _, e in self.paper.asserts] + [v[1] for v in self.paper.values]
            live |= {x for e in exprs for x in self.paper.words(e) if x in self.paper.programs}
            changed = True
            while changed:
                size = len(live)
                live |= {p for r in self.rules if r.target in live for p in r.premises + r.discharge}
                live |= {a.src for a in self.paper.attacks if a.dst in live}
                live |= {x for i in list(live) for e in self.nodes[i].attrs.get("test", []) for x in self.paper.words(e) if x in self.nodes}
                live |= {r.target for r in self.rules if self.nodes[r.target].kind == "hypothesis" and any(x in live and self.nodes[x].kind == "hypothesis" for x in r.premises)}  # what a hypothesis predicts
                for i, f in self.paper.formulas.items():  # the alternatives belong to the argument, also those that were excluded
                    if i in live or live & set(atoms(f)) and any(r.via == "declared" and r.target == i for r in self.paper.rules):
                        live |= set(atoms(f)) | {i} & set(self.nodes)
                changed = len(live) > size
            for n in self.nodes.values():
                shown = any(r.target == n.id and r.via in ("makes", "matches") and set(r.premises) & live for r in self.rules)  # displays what a program in use computed
                if not shown and n.id not in live | self.paper.mentioned and n.kind not in ("question", "equation", "formula"):
                    self.warn("orphan", f"{self.label(n.id)} leads to no conclusion", n.line, ["connect it, or cut it"], [n.id])

    def check_values(self) -> None:
        seen = set()
        for r in self.rules:
            if r.when and r.via != "test" and not r.made and (r.line, r.when) not in seen:
                seen.add((r.line, r.when))
                self.condition(r.when, r.line, f"the condition for {r.target}", [r.target], r.why)
        for line, expr in self.paper.asserts:
            self.condition(expr, line, "the assertion", [], self.paper.reasons.get((line, expr)) or self.paper.reasons.get(line, ""))
        cited = digits.cited(self.paper) if any(key for _, key, *_ in self.paper.free) else set()
        for line, key, printed, *_ in self.paper.free:
            for k in [x.strip() for x in key.split(",") if x.strip() and x.strip() not in cited]:
                self.warn("source", f"{printed} is said to come from {k}, but the paper does not cite {k}", line)
        for line, expr, printed, _, end in self.paper.values:
            try:
                value, shown = evaluate(expr, self.env)
                self.unitless(line)
                fine, value, behind, unit = in_text(value, printed, self.paper.text[end + 1:end + 200], self.paper.units)
            except NotRun:
                continue
            except UnitProblem as e:
                self.error("unit", f"{expr}: {e}", line, [e.hint])
                continue
            except ValueProblem as e:
                self.error("value", f"{expr}: {e}", line)
                continue
            if not fine:
                self.error("value", f"the text says {printed}{behind}, but {expr} is {value:g}{unit}" if isinstance(value, float) else f"the text says {printed}, but {expr} is {value}", line, [shown] if shown != expr else [])

    def condition(self, expr: str, line: int, what: str, nodes: List[str], why: str = "") -> None:
        try:
            value, shown = evaluate(expr, self.env)
            self.unitless(line, nodes)
        except NotRun:
            return
        except ValueProblem as e:
            self.stuck(e, what, line, [expr], nodes)
            return
        if not value:
            self.error("condition", f"{what} is false: {shown}", line, [why, expr], nodes)

    def check_layout(self) -> None:
        """Section by section: is everything where a reader expects it, and does the abstract match the body?"""
        p = self.paper
        role = lambda i: p.outline[i].role if i is not None else ""
        name = lambda i: p.outline[i].title if i is not None else "the text before the first section"
        roles = [s.role for s in p.outline]
        for n in self.nodes.values():
            if n.imported is not None or n.start < 0:
                continue
            here = role(n.section)
            if n.kind == "question" and "introduction" in roles and here not in ("introduction", "") and roles.index("introduction") < n.section:
                self.warn("placement", f"{n.id} is first asked in \"{name(n.section)}\", not in the introduction", n.line, nodes=[n.id])
            if n.kind == "conclusion" and here in ("introduction", "related", "methods"):
                self.warn("placement", f"{n.id} is concluded in \"{name(n.section)}\"", n.line,
                          [f"conclude it later, and refer to it here with \\states{{{n.id}}}{{...}}"], [n.id])
            if n.kind in ("evidence", "figure", "table") and here == "conclusion":
                self.warn("placement", f"{n.id} is new {KINDS[n.kind]} in the conclusion", n.line, nodes=[n.id])
        for r in self.rules:
            t = self.nodes[r.target]
            for x in r.premises:
                a = self.nodes[x]
                if not p.full and (a.hidden or t.hidden):  # the reader meets at most one of them
                    continue
                if a.start > t.start >= 0 and a.kind not in ("figure", "table", "code") and not r.hole and t.kind != "equation" and not any(x in c and t.id in c for c in self.cycles):
                    self.warn("order", f"{t.id} relies on {x}, which the reader only meets later, on line {a.line}", t.line, nodes=[t.id, x])
        for s in p.states:
            if not s.id:
                continue
            if s.id not in self.nodes and s.id not in p.extern:
                self.error("undefined", f"\\states refers to {s.id}, which is not defined", s.line)
                continue
            if not self.check_tone(s.id, s.text, s.line, "the abstract" if s.abstract else "the title" if s.title else "this sentence") and s.title and s.id in self.nodes:
                self.check_title(s.id, s.line)
        ends = [n for n in self.nodes.values() if n.kind == "conclusion"]
        said = {s.id for s in p.states if s.abstract and (p.full or not s.hidden)}
        if p.abstract:
            for k in ends:
                if k.id not in said:
                    self.warn("abstract", f"the abstract does not state {self.label(k.id)}", p.abstract[2],
                              [f"\\states{{{k.id}}}{{the sentence that says it}}"], [k.id])
            for line, text, _, _ in p.loose:
                self.warn("abstract", f"this sentence of the abstract is tied to nothing: {text}", line,
                          ["wrap it in \\states{C1}{...}, or in \\states{}{...} if it is only background"])
        elif ends and p.outline:
            self.warn("abstract", "the paper has no abstract", ends[0].line)
        if ends and "conclusion" in roles:
            inside = lambda i: i is not None and role(i) in ("conclusion", "discussion")
            if not any(inside(k.section) for k in ends) and not any(inside(s.section) and s.id in {k.id for k in ends} for s in p.states):
                at = p.outline[roles.index("conclusion")]
                self.warn("placement", f"the section \"{at.title}\" states no conclusion", at.line)

    def check_statistics(self) -> None:
        """Do the numbers of a reported test, interval or percentage agree with each other?"""
        for f in of_paper(self.paper.text):
            line = self.paper.text.count("\n", 0, f.start) + 1
            self.warn("statistics", f.msg, line, f.notes, [])
            self.diags[-1].fix = f.fix

    def check_formulas(self) -> None:
        """Is every symbol explained, and do both sides of a formula have the same unit?"""
        p = self.paper
        for f in formula.of_paper(p.text, p.units, p.symbols):
            near = next((n.id for n in self.nodes.values() if n.kind == "equation" and n.start <= f.start < n.end), None)
            self.warn(f.code, f.msg, p.text.count("\n", 0, f.start) + 1, [f.note], [near] if near else [])

    def check_hidden(self) -> None:
        """What is left out of the printed paper must not leave the reader misled, or a reference pointing nowhere."""
        p = self.paper
        if not p.hides or p.full:
            return
        for line, name in p.lost:
            self.error("hidden", f"the paper refers to {name}, which is not printed", line, ["show it, or hide the reference too"], [name] if name in self.nodes else [])
        told = {s.id for s in p.states if not s.hidden}
        unseen = {n.id for n in self.nodes.values() if n.hidden and n.id not in told
                  and not any(h.say and h.start <= n.start and n.end <= h.end for h in p.hides)}
        shown = sorted((n for n in self.nodes.values() if n.id in self.chosen and not n.hidden), key=lambda n: n.kind != "conclusion")
        for n in self.nodes.values():
            if n.id not in unseen:
                continue
            rest = [k.id for k in shown if self.chosen[k.id][1] & {n.id, "¬" + n.id}]
            if rest:
                self.warn("hidden", f"{rest[0]} depends on {self.label(n.id)}, which the reader never sees", n.line, [f"show it, or mention it in the text with \\states{{{n.id}}}{{...}}"], [n.id, rest[0]])
            elif n.kind == "conclusion":
                self.warn("hidden", f"{self.label(n.id)} is a conclusion, but the reader never sees it", n.line, nodes=[n.id])
        for n in shown:
            rule = self.why.get((n.id, self.chosen[n.id]), (None, []))[0]
            steps = [x for x in rule.premises if self.nodes[x].kind not in ("assume", "code")] if rule else []
            if steps and all(x in unseen for x in steps):
                self.warn("hidden", f"nothing that is printed supports {self.label(n.id)}: {', '.join(steps)} {'are' if len(steps) > 1 else 'is'} hidden", n.line,
                          ["say that something is left out, for example with hide={The proof is in the supplement.}"], [n.id, *steps])

    # ---- the result ----
    def standing(self, nid: str) -> str:
        """In a few words, how firmly the paper holds a statement."""
        n = self.nodes.get(nid)
        if not n:
            return "in a file that is not open"
        if n.kind == "hypothesis" and self.truth[nid].value == "false":
            return "excluded"
        if n.kind in ("claim", "conclusion", "hypothesis"):
            return grade_text(self.chosen[nid]) if nid in self.chosen else "left open" if n.kind == "hypothesis" else "no support"
        return KINDS[n.kind]

    def overview(self) -> dict:
        """What the paper says, side by side, for a person to judge. Nothing in it is a verdict."""
        p = self.paper
        ends = [n for n in self.nodes.values() if n.kind == "conclusion"]
        tied = dict.fromkeys(s.id for s in p.states if s.title and (s.id in self.nodes or s.id in p.extern))
        return dict(title=p.meta.get("title", ""), unchecked=UNCHECKED,
                    tied=[dict(id=i, text=self.nodes[i].text if i in self.nodes else "", standing=self.standing(i)) for i in tied],
                    questions=[dict(id=q.id, text=q.text, ends=[k.id for k in ends if q.id in k.attrs.get("answers", [])]) for q in self.nodes.values() if q.kind == "question"],
                    ends=[dict(id=k.id, text=k.text, standing=self.standing(k.id), judged=self.judge(k.id)) for k in ends])

    def argue(self) -> None:
        """The argument alone: what holds, how firmly, and on what."""
        self.look()
        self.choose_cases()
        self.settle()
        self.check_declared()
        self.check_support()
        self.check_open(roots=True)
        self.check_cycles()
        self.check_open(roots=False)
        self.check_support(late=True)
        self.check_attacks()
        self.compute_grades()
        self.check_strength()
        self.decide()

    def run(self) -> "Result":
        self.argue()
        self.check_contradictions()
        self.check_hypotheses()
        self.check_values()
        self.tidy()
        self.check_shape()
        if self.paper.path.endswith(".tex"):
            self.check_layout()
            story.check(self)
            self.check_hidden()
            self.check_statistics()
            self.check_formulas()
            digits.warn(self)
        self.diags.sort(key=lambda d: (d.level != "error", d.line or 10 ** 9))
        return self


def check(paper: Paper) -> Result:
    return Result(paper).run()

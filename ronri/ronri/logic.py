"""Statements joined by and, or, not, xor, nor, nand and <=>.

    E1, C1 or C2 -> K            a formula can stand wherever a statement can
    P1 => not H1                 and can be concluded
    C1 <=> C2                    on a line of its own it is declared to hold
    exclusive(H1, H2, H3)        at most one of them holds
    one_of(H1, H2, H3)           exactly one of them holds

A formula is an object of the paper like any other: it has a strength and carries assumptions. What follows from it is
spelled out as ordinary inferences (`expand`), so that the checker needs to know nothing about connectives:

    gate           C1 gives  C1 or C2
    elimination    C1 or C2, and not C1, give  C2
    exclusion      exclusive(C1, C2) and C1 give  not C2
    equivalence    C1 <=> C2 and C1 give  C2
    refutation     H, A => P  and not P give  not H, as far as A holds (only for strict arrows)
    cases          C1 or C2, where K follows from either, gives  K

`not C1` is never concluded from a lack of support for C1. That a paper does not show something is no evidence against it.
"""
from __future__ import annotations

import itertools
import re
from typing import Dict, FrozenSet, Iterator, List, Optional, Set, Tuple, Union

from .define import together
from .model import STRICT, Node, Paper, Rule
from .table import NotRun, ValueProblem, evaluate

Form = Union[str, tuple]  # "C1", ("not", f), ("and" | "or" | "iff" | "one" | "most", f, g, ...)
TOKEN = re.compile(r"\s*(<=>|[(),]|[^\W\d](?:[\w:.\-]*\w)?)")
LEVELS = [("<=>", "iff"), ("xor",), ("or", "nor"), ("and", "nand")]  # loosest first
CALLS = {"one_of": "one", "exclusive": "most", "equivalent": "iff"}
WORDS = {"and", "or", "not", "xor", "nor", "nand", "iff"}
LOOSE = {"exclusion", "elimination", "refutation", "cases", "part"}  # a circle through one of these is no circular argument
MANY = 24  # ways to reach a statement from one case


class FormulaError(Exception):
    pass


def neg(f: Form) -> Form:
    """The opposite, with not only in front of single statements (De Morgan)."""
    if isinstance(f, str):
        return ("not", f)
    op, parts = f[0], f[1:]
    if op == "not":
        return parts[0]
    if op in ("and", "or"):
        return join("or" if op == "and" else "and", [neg(x) for x in parts])
    if op == "iff":
        return ("one",) + parts
    if len(parts) == 2:
        return ("iff",) + parts if op == "one" else join("and", list(parts))
    raise FormulaError(f"the opposite of {show(f)} has no simple form; write out what you mean with and, or, not")


def join(op: str, parts: List[Form]) -> Form:
    out: List[Form] = []
    for x in parts:
        for y in x[1:] if isinstance(x, tuple) and x[0] == op else [x]:
            if key(y) not in map(key, out):
                out.append(y)
    return out[0] if len(out) == 1 else (op, *out)


def key(f: Form) -> str:
    """The same for formulas that differ only in order."""
    return f if isinstance(f, str) else f"{f[0]}({','.join(sorted(map(key, f[1:])))})"


def show(f: Form) -> str:
    if isinstance(f, str):
        return f
    op, parts = f[0], f[1:]
    inside = lambda x: show(x) if isinstance(x, str) or x[0] == "not" or x[0] in ("one", "most") and len(x) > 3 else f"({show(x)})"
    if op == "not":
        return f"not {inside(parts[0])}"
    if op == "most" or op == "one" and len(parts) > 2:
        return f"{'exclusive' if op == 'most' else 'one_of'}({', '.join(map(show, parts))})"
    return {"and": " and ", "or": " or ", "iff": " <=> ", "one": " xor "}[op].join(map(inside, parts))


def atoms(f: Form) -> List[str]:
    return [f] if isinstance(f, str) else list(dict.fromkeys(a for x in f[1:] for a in atoms(x)))


def read(text: str) -> Form:
    tokens, at = [], 0
    text = text.rstrip()
    while at < len(text):
        m = TOKEN.match(text, at)
        if not m:
            raise FormulaError(f"cannot read \"{text[at:].strip()}\"")
        tokens.append(m[1])
        at = m.end()
    tokens.append("")
    i = 0

    def take(want: str = "") -> str:
        nonlocal i
        got = tokens[i]
        if want and got != want:
            raise FormulaError(f"\"{want}\" is missing" + (f" before \"{got}\"" if got else ""))
        i += 1
        return got

    def level(k: int) -> Form:
        if k == len(LEVELS):
            return single()
        parts, ops = [level(k + 1)], []
        while tokens[i] in LEVELS[k]:
            ops.append(take())
            parts.append(level(k + 1))
        if not ops:
            return parts[0]
        if len(set(ops)) > 1:
            raise FormulaError(f"{ops[0]} and {next(o for o in ops if o != ops[0])} are mixed here; add parentheses")
        op = ops[0]
        if op == "xor":
            if len(parts) > 2:
                raise FormulaError(f"a chain of xor is true for any odd number; for exactly one write one_of({', '.join(map(show, parts))})")
            return distinct("one", parts)
        if op in ("<=>", "iff"):
            return pairs(parts)
        if op == "nand" and len(parts) > 2:
            raise FormulaError("nand joins two statements; add parentheses")
        return join(op, parts) if op in ("and", "or") else neg(join(op[1:], parts))

    def distinct(op: str, parts: List[Form]) -> Form:
        if len({key(x) for x in parts}) < len(parts):
            raise FormulaError("the same statement stands here twice")
        if len(parts) < 2:
            raise FormulaError("this needs at least two statements")
        return (op, *parts)

    def pairs(parts: List[Form]) -> Form:
        distinct("iff", parts)
        return join("and", [("iff", a, b) for a, b in zip(parts, parts[1:])])

    def single() -> Form:
        t = take()
        if t == "not":
            return neg(single())
        if t == "(":
            f = level(0)
            take(")")
            return f
        if t in CALLS and tokens[i] == "(":
            take()
            parts = [level(0)]
            while tokens[i] == ",":
                take()
                parts.append(level(0))
            take(")")
            return pairs(parts) if t == "equivalent" else distinct(CALLS[t], parts)
        if not t or t in WORDS or not re.match(r"[^\W\d]", t):
            raise FormulaError(f"a statement is missing before \"{t}\"" if t else "a statement is missing at the end")
        return t

    f = level(0)
    if tokens[i]:
        raise FormulaError(f"\"{tokens[i]}\" is unexpected here")
    return f


def is_formula(text: str) -> bool:
    return bool(re.search(r"<=>|(?<![\w:.\-])(?:and|or|not|xor|nor|nand|iff)(?![\w:.\-])|(?<![\w:.\-])(?:one_of|exclusive|equivalent)\s*\(|^\(", text))


def meaning(f: Form, short) -> str:
    """In words, for explanations."""
    op, parts = f[0], f[1:]
    if op == "not" and isinstance(parts[0], str):
        return f"not: {short(parts[0])}"
    each = ", ".join(map(show, parts))
    if op == "and" and all(isinstance(x, tuple) and x[0] == "not" for x in parts):
        return f"none of {', '.join(show(x[1]) for x in parts)} holds"
    return {"and": f"{each} all hold", "or": f"at least one of {each} holds", "one": f"exactly one of {each} holds",
            "most": f"at most one of {each} holds", "iff": f"{each} hold together or not at all", "not": f"not: {each}"}[op]


def value(f: Form, v: Dict[str, bool]) -> bool:
    if isinstance(f, str):
        return v[f]
    xs = [value(x, v) for x in f[1:]]
    return {"not": lambda: not xs[0], "and": lambda: all(xs), "or": lambda: any(xs), "iff": lambda: xs[0] == xs[1],
            "one": lambda: sum(xs) == 1, "most": lambda: sum(xs) <= 1}[f[0]]()


def possible(forms: List[Form]) -> bool:
    """Can they all hold at once? Decided by trying, one connected group at a time; groups too large to try count as possible."""
    todo = [(f, set(atoms(f))) for f in forms]
    while todo:
        group, names = [todo[0][0]], set(todo[0][1])
        rest = todo[1:]
        grown = True
        while grown:
            grown = False
            for x in list(rest):
                if x[1] & names:
                    group.append(x[0])
                    names |= x[1]
                    rest.remove(x)
                    grown = True
        todo, order = rest, sorted(names)
        if len(order) <= 14 and not any(all(value(f, dict(zip(order, bits))) for f in group) for bits in itertools.product((True, False), repeat=len(order))):
            return False
    return True


# ---- what follows from the formulas of a paper ----
class Table:
    """The formulas of a paper by name. Formulas that differ only in order are one object."""

    def __init__(self, paper: Paper):
        self.forms = paper.formulas
        self.known = {key(f): i for i, f in self.forms.items()}

    def add(self, f: Form) -> str:
        if isinstance(f, str):
            return f
        k = key(f)
        if k not in self.known:
            self.known[k] = show(f)
            self.forms[show(f)] = f
        return self.known[k]

    def parts(self) -> Iterator[Form]:
        todo, seen = list(self.forms.values()), set()
        while todo:
            f = todo.pop(0)
            if isinstance(f, str) or key(f) in seen:
                continue
            seen.add(key(f))
            yield f
            todo += f[1:]


def opposite(paper: Paper, name: str) -> Optional[str]:
    """The name of the opposite, if the paper has any use for it."""
    f = paper.formulas.get(name, name)
    try:
        g = neg(f)
    except FormulaError:
        return None
    if isinstance(g, str):
        return g
    return next((i for i, h in paper.formulas.items() if key(h) == key(g)), None)


def expand(paper: Paper) -> None:
    """Adds an object for every formula, for its parts and for their opposites, and the inferences that hold by their meaning."""
    excluded = [(n.id, x, n.line) for n in paper.nodes.values() for x in n.attrs.get("negates", []) if x in paper.nodes]
    if not paper.formulas and not any(n.kind == "hypothesis" for n in paper.nodes.values()):
        return
    table, first = Table(paper), {}
    for r in paper.rules:
        for x in [*r.premises, r.target]:
            if x in paper.formulas:
                first.setdefault(x, r.line)
    for f in list(table.parts()):
        table.add(f)
        for x in f[1:]:
            table.add(x)
    for name in [*paper.formulas, *(n.id for n in paper.nodes.values() if n.kind == "hypothesis")]:
        try:
            g = neg(paper.formulas.get(name, name))
        except FormulaError:
            continue
        for x in list(Table(Paper("", [], formulas={"": g})).parts()) if not isinstance(g, str) else []:
            table.add(x)
    line = lambda name: first.get(name) or next((first[k] for k, f in paper.formulas.items() if k in first and set(atoms(paper.formulas[name])) & set(atoms(f))), 0)
    short = lambda i: paper.nodes[i].text if i in paper.nodes else i
    given = [r for r in paper.rules if not r.hole]
    new: List[Rule] = []

    def follow(premises: List[Optional[str]], target: Optional[str], via: str, at: int, strength: int = STRICT, when: str = "") -> None:
        if target is not None and None not in premises and target not in premises:
            new.append(Rule(list(dict.fromkeys(premises)), target, strength, at, via=via, when=when, fixed=True, made=True))

    no = lambda i: opposite(paper, i)
    for name, f in list(paper.formulas.items()):
        op, at = f[0], line(name)
        ps = [table.add(x) for x in f[1:]]
        ns = [no(p) for p in ps]
        rest = lambda xs, i: xs[:i] + xs[i + 1:]
        if op == "and":
            follow(ps, name, "gate", at)
            for p in ps:
                follow([name], p, "part", at)
        for i, p in enumerate(ps):
            if op == "or":
                follow([p], name, "gate", at)
            if op in ("or", "one"):
                follow([name] + rest(ns, i), p, "elimination", at)
            if op == "one":
                follow([p] + rest(ns, i), name, "gate", at)
            if op == "most":
                follow(rest(ns, i), name, "gate", at)
            if op in ("one", "most"):
                for other in rest(ns, i):
                    follow([name, p], other, "exclusion", at)
        if op == "iff":
            (a, b), (na, nb) = ps, ns
            follow([a, b], name, "gate", at)
            follow([na, nb], name, "gate", at)
            for x, y in ((a, b), (b, a), (na, nb), (nb, na)):
                follow([name, x], y, "equivalence", at)
    for a, b, at in excluded:
        follow([a], no(b), "exclusion", at)
        follow([b], no(a), "exclusion", at)
    for r in given:
        if r.strength == STRICT and not r.discharge and not r.fixed:
            for i, p in enumerate(r.premises):
                if p in paper.formulas or p in paper.nodes and paper.nodes[p].kind in ("hypothesis", "claim", "conclusion", "assume"):
                    follow([no(r.target)] + r.premises[:i] + r.premises[i + 1:], no(p), "refutation", r.line, when=r.when)
    gates = [r for r in new if r.via == "gate"]
    for name, f in list(paper.formulas.items()):
        if f[0] in ("or", "one"):
            ways = [reached(table.add(x), given + gates) for x in f[1:]]
            for target in ways[0]:
                if target in paper.formulas or not all(target in w for w in ways) or target in f[1:]:
                    continue
                for mix in itertools.islice(itertools.product(*(w[target] for w in ways)), MANY):
                    sides = sorted(set().union(*(m[1] for m in mix)))
                    if name not in sides:
                        whens = sorted(set().union(*(m[2] for m in mix)))
                        follow([name] + sides, target, "cases", line(name), min(m[0] for m in mix), together(whens) if whens else "")
    for name, f in paper.formulas.items():
        paper.nodes[name] = Node(name, "formula", meaning(f, short), line(name))
    paper.rules += new


Way = Tuple[int, FrozenSet[str], FrozenSet[str]]  # strength, what else is needed, conditions


def reached(start: str, rules: List[Rule]) -> Dict[str, List[Way]]:
    """What follows if start holds, and what else each way there needs."""
    ways: Dict[str, List[Way]] = {start: [(STRICT, frozenset(), frozenset())]}
    changed = True
    while changed:
        changed = False
        for r in rules:
            if r.discharge or r.target == start or not any(p in ways for p in r.premises):
                continue
            for mix in itertools.islice(itertools.product(*([(STRICT, frozenset({p}), frozenset()), *ways.get(p, [])] for p in r.premises)), 256):
                sides = frozenset().union(*(m[1] for m in mix))
                if sides >= set(r.premises) or r.target in sides:
                    continue  # start is not used
                way = (min([r.strength] + [m[0] for m in mix]), sides, frozenset().union(*(m[2] for m in mix)) | ({r.when} if r.when else set()))
                have = ways.setdefault(r.target, [])
                if len(have) < MANY and not any(w[0] >= way[0] and w[1] <= way[1] for w in have):
                    have[:] = [w for w in have if not (way[0] >= w[0] and way[1] <= w[1])] + [way]
                    changed = True
    return {k: v for k, v in ways.items() if k != start and v}


# ---- checks ----
class Formulas:
    """Mixed into the checker."""

    def opposite(self, name: str) -> Optional[str]:
        got = opposite(self.paper, name)
        return got if got in self.nodes else None

    def name(self, f: Form) -> str:
        return f if isinstance(f, str) else next((i for i, g in self.paper.formulas.items() if key(g) == key(f)), show(f))

    def loose(self, r: Rule) -> bool:
        """Is this an inference that an author would not count as a step of a circular argument?"""
        op = lambda x: self.paper.formulas.get(x, "x")[0]
        return r.via in LOOSE or r.via == "gate" and op(r.target) in ("iff", "one", "most") or r.via == "equivalence" and not self.user_rules(r.premises[0])

    def user_rules(self, nid: str) -> List[Rule]:
        return [r for r in self.rules_to(nid) if not r.made]

    def choose_cases(self) -> None:
        """The results decide which case of a def applies. Until they are there, the first one stands in, undecided."""
        calls: Dict[str, List[Rule]] = {}
        for r in self.rules:
            if r.call:
                calls.setdefault(r.call, []).append(r)
        for rules in calls.values():
            cases = [r for r in rules if r.guard]
            gone, waits, shown = [], False, ""
            for r in cases:
                try:
                    value, text = evaluate(r.guard, self.env)
                    if not value:
                        gone.append(r)
                        shown = shown or text
                except NotRun:
                    waits = True
                except ValueProblem as e:
                    self.stuck(e, f"the choice between the cases of {r.via}", r.line, [r.guard], [r.target])
                    gone = list(cases)
                    break
            if waits:
                gone = [r for r in cases if r.guard != cases[0].guard]
                for x in {r.target for r in gone} - {cases[0].target}:
                    self.patch(x)
            self.rules = [r for r in self.rules if not any(r is g for g in gone)]
            if not waits:
                self.rules = [r for r in self.rules if not (r.via == "open" and r.call == rules[0].call)]
            if cases and len(gone) == len(rules):
                r = cases[0]
                if not any(d.line == r.line and d.code == "value" for d in self.diags):
                    self.error("condition", f"no case of {r.via} applies: {shown}", r.line, ["add an else to the def, or draw no conclusion here"], [r.target])
                self.patch(r.target)

    def settle(self) -> None:
        """Hypotheses are decided by their tests; a test that has not been run leaves both ways open."""
        for n in list(self.nodes.values()):
            got = self.direct.get(n.id)
            if n.kind != "hypothesis" or not got:
                continue
            tests = [r for r in self.rules if r.target == n.id and r.via in ("test", "judged")]
            other = self.opposite(n.id)
            if got.value != "true":
                self.rules = [r for r in self.rules if not any(r is t for t in tests)]
            if got.value == "false" and other:
                used = sorted(x for v in got.grounds.values() for x in v if x in self.nodes and x != n.id)
                self.rules.append(Rule(used, other, STRICT if got.basis == "computed" else 1, n.line, via="test" if got.basis == "computed" else "judged", fixed=True))
                self.direct[other] = type(got)("true", got.basis, f"{n.id} is false: {got.note}", got.grounds)
            if got.value == "unknown" and got.basis == "computed":
                for x in (n.id, other):
                    if x:
                        self.patch(x)

    def check_declared(self) -> None:
        said = [(r.line, self.paper.formulas[r.target]) for r in self.rules if r.via == "declared" and not r.premises and r.target in self.paper.formulas]
        if said and not possible([f for _, f in said]):
            core = list(said)
            for x in said:
                less = [y for y in core if y is not x]
                if less and not possible([f for _, f in less]):
                    core = less
            self.error("inconsistent", "these can never hold together: " + "; ".join(show(f) for _, f in core), core[-1][0],
                       [f"declared on line{'s' if len(core) > 1 else ''} {', '.join(str(x[0]) for x in core)}"], [a for _, f in core for a in atoms(f)])
        for at, f in said:
            if f[0] == "or" or f[0] == "one":
                self.warn("exhaustive", f"nothing says why there is no other possibility than {', '.join(map(show, f[1:]))}", at,
                          [f"let it rest on an assumption or a given:  A => {show(f)}"], atoms(f))

    def check_open(self, roots: bool) -> None:
        """A formula or a hypothesis that is relied on needs support, too."""
        while True:
            done, light = self.derivable(), ("hypothesis", "formula")
            # what somebody relies on: a hypothesis may rest on another one without harm
            todo = [n.id for n in self.nodes.values() if n.id not in done and n.kind not in light + ("question",)]
            wanted: Dict[str, Rule] = {}
            while todo:
                at = todo.pop(0)
                for r in self.user_rules(at) or ([] if roots else [r for r in self.rules_to(at) if r.via == "gate"]):
                    for p in r.premises:
                        if p not in done and p not in wanted and self.nodes[p].kind in light:
                            wanted[p] = r
                            todo.append(p)
            deeper = lambda p: any(x in wanted for r in self.user_rules(p) for x in r.premises)
            missing = [p for p in wanted if self.nodes[p].kind == "hypothesis" and not self.user_rules(p)] if roots else sorted(wanted, key=deeper)
            if not missing:
                return
            p, r = missing[0], wanted[missing[0]]
            f = self.paper.formulas.get(p)
            if self.opposite(p) in done:
                self.error("unsupported", f"{r.target} rests on {self.label(p)}, which the paper itself excludes", r.line, [self.impact(p)], [r.target if f else p])
                self.patch(p)
                continue
            notes = [f"that nothing supports {show(f[1])} is no evidence against it", f"infer it:  E -> {p}, or exclude it by another statement, by a prediction that fails, or by its test"] if f and f[0] == "not" else \
                ["it is only a hypothesis so far; support it, test it, or make it an assumption"] if not f else []
            self.error("unsupported", f"{r.target} rests on {self.label(p)}, and nothing in the paper shows that", r.line, notes + [self.impact(p)], [r.target if f else p])
            self.patch(p)

    def ancestors(self, nid: str) -> Set[str]:
        seen, todo = set(), [(nid, g) for g in self.grades.get(nid, [])]
        while todo:
            at = todo.pop()
            if at not in seen:
                seen.add(at)
                todo += self.why[at][1] if at in self.why else []
        return {n for n, _ in seen}

    def check_contradictions(self) -> None:
        """Two statements that exclude each other, or a statement and its opposite, must not both be shown."""
        accepted = [g[1] for k, g in self.chosen.items() if self.nodes[k].kind == "conclusion"]
        items = [(n.id, x, n.line, False) for n in self.nodes.values() for x in n.attrs.get("negates", [])]
        for i, f in self.paper.formulas.items():
            if f[0] in ("one", "most") and self.grades.get(i) and self.user_rules(i):
                items += [(self.name(a), self.name(b), self.nodes[i].line, True) for a, b in itertools.combinations(f[1:], 2)]
        both = [(i, self.opposite(i), n.line, True) for i, n in self.nodes.items() if n.kind != "formula" and self.opposite(i)]
        items += sorted(both, key=lambda x: not (self.user_rules(x[0]) and self.user_rules(x[1])))
        named: Set[str] = set()
        for a, b, at, soft in items:
            clash = None
            for s1, h1 in self.grades.get(a, []):
                for s2, h2 in self.grades.get(b, []):
                    h = h1 | h2
                    if not any(x[0] == "?" for x in h) and (not h or any(h <= g for g in accepted)) and (clash is None or min(s1, s2) > clash[0]):
                        clash = (min(s1, s2), h)
            if clash is None or (self.ancestors(a) | self.ancestors(b)) & named:
                continue
            named |= {x for i in (a, b) for x in (i, self.opposite(i)) if x}
            real = sorted(clash[1])
            told = self.warn if soft and clash[0] == 1 else self.error  # a conjecture may point the other way
            told("contradiction", f"both {self.label(a)} and {self.label(b)} can be derived", at, [f"these cannot be assumed together: {', '.join(real)}" if real else "without any assumption"], [a, b])

    def check_hypotheses(self) -> None:
        for n in self.nodes.values():
            if n.kind == "hypothesis" and n.id not in self.paper.mentioned and self.truth[n.id].value == "unknown" and not self.grades.get(n.id) and not self.grades.get(self.opposite(n.id) or ""):
                self.warn("open-hypothesis", f"{self.label(n.id)} is left open: the paper neither supports nor excludes it", n.line, ["test it, support it, exclude it, or say that it stays open"], [n.id])

    def tidy(self) -> None:
        """Keep what the author wrote and what the argument uses; drop everything else that would follow."""
        if not self.paper.formulas:
            return
        keep = {x for r in self.rules if not r.made for x in [*r.premises, r.target]}
        todo = [(i, g) for i in self.nodes if i in keep or self.nodes[i].kind != "formula" for g in ([self.chosen[i]] if i in self.chosen else self.grades.get(i, []))]
        for n in self.nodes.values():  # what excluded a hypothesis is worth seeing
            other = self.opposite(n.id) if n.kind == "hypothesis" and not self.grades.get(n.id) else None
            if other and self.grades.get(other):
                todo.append((other, max(self.grades[other], key=lambda g: (g[0], -len(g[1])))))
        seen, used = set(), set()
        while todo:
            at = todo.pop()
            if at in seen or at not in self.why:
                continue
            seen.add(at)
            keep.add(at[0])
            rule, src = self.why[at]
            used.add(id(rule))
            todo += src
        self.rules = [r for r in self.rules if (not r.made or id(r) in used) and all(x in keep or self.nodes[x].kind != "formula" for x in [*r.premises, r.target])]
        for i in [i for i, n in self.nodes.items() if n.kind == "formula" and i not in keep]:
            del self.nodes[i]
            self.truth.pop(i, None)

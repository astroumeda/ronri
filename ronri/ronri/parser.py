"""The logic language, and the plain-text .ronri notation built on it.

Logic lines are the same wherever they appear: in a LaTeX `logic` environment or in a .ronri file.
Parsing never stops at an error; everything that is wrong is reported.
"""
from __future__ import annotations

import ast
import difflib
import os
import re
from typing import Dict, List, Optional, Tuple

from .define import MEASURE, VALUES, DefineError, Definer, an, bind, fits, replace, said, split, together
from .logic import CALLS, FormulaError, Table, atoms, expand, is_formula, read
from .logic import WORDS as CONNECTIVES
from .model import (ARROW, KIND_WORD, KINDS, STRENGTH_WORD, Attack, Class, Diag, Function, Measure, Node, Paper,
                    Pattern, Program, Rule, Section)
from .table import FUNCS, bare, words
from .units import UnitProblem

ID = r"[^\W\d](?:[\w:.\-]*\w)?"  # C1, fig:recall-rate, prior.A1
WORD = r"[^\W\d]\w*"
RULE = re.compile(r"^(?:lambda\s+(.+?)\s*:\s+)?(\.\.\.|.+?)\s*(?<!<)(=>|->|~>)\s*(?:\[([^\]]*)\])?\s*(.+?)(?:\s+when\s+(.+))?$")
SAME = re.compile(r"(<=>|<->|<~>)\s*(?:\[([^\]]*)\])?")
ATTACK = re.compile(rf"^({ID})\s+-x\s+({ID})$")
CALL = re.compile(rf"^({ID})\s*=\s*({ID})\s*\((.*)\)$")
ASSERT = re.compile(r"^assert\s+(.+)$")
IMPORT = re.compile(r'^from\s+(?:"([^"]+)"|(std))\s+import\s+(.+)$')
CODE = re.compile(rf"^code\s+({ID})\s*=\s*run\s*\((.*)\)$")
MATCH = re.compile(rf"^({ID})\s*==\s*({ID})\s*(?:\[.*\])?$|^({ID})\s*(?:\[[^=]*\])?\s*==\s*({ID})$")
BASIS = re.compile(rf"^basis\s+({ID})\s*:\s+(.+)$")
OWN_UNIT = re.compile(rf"^unit\s+([^\W\d]\w*(?:\s*,\s*[^\W\d]\w*)*)(?:\s*=\s*(.+))?$")  # unit words;  unit session = 45 min
ATTRS = {"source", "cite", "answers", "under", "negates", "concede"}
GROUNDS = {"cite", "test", "judged", "by", "on", "why", "seen"}  # what makes a statement true or false
WHOLE = {"test", "by", "on", "why"}                              # one value, commas and all
STD = os.path.join(os.path.dirname(__file__), "std.ronri")

DECL = re.compile(rf"^({'|'.join(KIND_WORD)})\s+({ID})\s*(?:\[\s*(\w+)\s*\])?\s*[:：]\s*(.*)$")
META = re.compile(r"^(title|section|bibliography)\s*[:：]\s*(.*)$")
ATTR = re.compile(r"^([a-z]+)[:：]\s*(\S.*)$")
LOOKS_SPECIAL = re.compile(rf"^\\*(?:#|(?:{'|'.join(sorted(ATTRS))})[:：])")  # a prose line that looks like an attribute starts with \


def names(text: str) -> List[str]:
    return split(text)


def strip_comment(line: str) -> str:
    """Comments start with # or, in LaTeX, with %."""
    return re.sub(r"(?:^|\s+)(?:#|%).*$", "", line).rstrip()


def suggest(word: str, options) -> str:
    hit = difflib.get_close_matches(word, list(options), n=1, cutoff=0.5)
    return f"did you mean {hit[0]}?" if hit else ""


class Reader:
    """Reads logic lines into a paper, then resolves the names they use."""

    def __init__(self, path: str, text: str, stack: Tuple[str, ...] = ()):
        self.path = os.path.abspath(path)
        self.stack = stack + (self.path,)
        self.p = Paper(path=path, source=text.split("\n"), text=text)
        self.calls: List[Tuple[int, str, str, str]] = []
        self.bases: List[Tuple[int, str, str]] = []
        self.said: List[Tuple[int, str, str]] = []  # values and their units
        self.broken: set = set()  # definitions with an error, which is reported once

    def error(self, code: str, msg: str, line: int, *notes: str) -> None:
        self.p.diags.append(Diag("error", code, msg, line, [n for n in notes if n]))

    def warn(self, code: str, msg: str, line: int, *notes: str) -> None:
        self.p.diags.append(Diag("warning", code, msg, line, [n for n in notes if n]))

    # ---- logic lines ----
    def logic(self, lines: List[Tuple[int, str]], more=()) -> None:
        i = 0
        while i < len(lines):
            no, raw = lines[i]
            i += 1
            line = strip_comment(raw.strip())
            if not line:
                continue
            if re.match(r"(?:def|class)\s", line):
                while line.count("(") > line.count(")") and i < len(lines):
                    line += " " + strip_comment(lines[i][1].strip())
                    i += 1
                body, indent = [], len(raw) - len(raw.lstrip())
                while i < len(lines) and (not lines[i][1].strip() or len(lines[i][1]) - len(lines[i][1].lstrip()) > indent):
                    text = strip_comment(lines[i][1])
                    if text.strip():
                        body.append((lines[i][0], len(text.expandtabs(4)) - len(text.expandtabs(4).lstrip()), text.strip()))
                    i += 1
                self.define(line, body, no)
            elif not self.statement(line, no):
                self.error("syntax", f"cannot read this line: {line}", no,
                           suggest(line.split()[0], ["lambda", "def", "class", "from", "assert", "code", "basis", "unit", *more]) or "expected something like  E1, E2 -> C1")

    def statement(self, line: str, no: int) -> bool:
        m = IMPORT.match(line)
        if m:
            self.do_import(m[1], names(m[3]), no)
            return True
        m = ASSERT.match(line)
        if m:
            expr, why = said(m[1])
            self.p.asserts.append((no, expr))
            if why:
                self.p.reasons[no] = why
            return True
        m = CODE.match(line)
        if m:
            self.program(m[1], m[2], no)
            return True
        m = BASIS.match(line)
        if m:
            self.bases.append((no, m[1], m[2]))
            return True
        if re.match(r"unit\s", line):
            self.unit(line, no)
            return True
        m = ATTACK.match(line)
        if m:
            self.p.attacks.append(Attack(m[1], m[2], no))
            return True
        m = CALL.match(line)
        if m:
            self.calls.append((no, m[1], m[2], m[3]))
            return True
        try:
            rules = self.rules_of(line, no, self.p) or self.declared(line, no)
        except FormulaError as e:
            self.error("syntax", str(e), no)
            return True
        self.p.rules += rules or []
        return rules is not None

    def unit(self, line: str, no: int) -> None:
        """unit stats["speed"], stats["low"]: m/s   or a unit of the paper's own:  unit words   unit session = 45 min"""
        m, own = MEASURE.match(line), OWN_UNIT.match(line)
        if m:
            self.said += [(no, x, m[2]) for x in names(m[1])]
            return
        if not own or own[2] and "," in own[1]:
            self.error("syntax", f"cannot read this line: {line}", no, "write a percentage as \\% or percent, since % begins a comment" if re.search(r"[:：]\s*$", line) else "examples:  unit stats[\"speed\"]: m/s    unit words    unit session = 45 min")
            return
        for name in names(own[1]):
            try:
                self.p.units.add(name, own[2] or "")
            except UnitProblem as e:
                self.error("unit", str(e), no, e.hint)

    def measure(self) -> None:
        for no, value, unit in self.said:
            if re.fullmatch(r"\$[^$]+\$", value):  # a symbol of the formulas
                from .formula import canon
                try:
                    self.p.symbols[canon(value[1:-1])] = self.p.units.read(unit)
                except UnitProblem as e:
                    self.error("unit", str(e), no, e.hint)
                continue
            m = re.match(rf"^({ID})\s*(?:\[(.*)\])?$", bare(value))
            try:
                path = [str(x) for x in ast.literal_eval(f"[{m[2] or ''}]")] if m else None
            except (ValueError, SyntaxError):
                path = None
            if path is None:
                self.error("syntax", f"cannot read which value this is: {value}", no, 'example:  unit stats["speed"]: m/s')
                continue
            name = self.p.values_of.get(m[1], m[1])
            if name not in self.p.programs and name not in self.p.tables:
                if name.split(".")[0] not in self.broken:
                    self.error("undefined", f"{name} is not a table or a program in this paper", no, suggest(name, [*self.p.programs, *self.p.tables]))
                continue
            try:
                made = Measure(no, name, path, self.p.units.read(unit), value)
            except UnitProblem as e:
                self.error("unit", str(e), no, e.hint)
                continue
            other = next((x for x in self.p.measures if x.name == name and [k.lower() for k in x.path] == [k.lower() for k in path]), None)
            if other and not other.unit.same(made.unit):
                self.error("unit", f"{value} is said to be in {made.unit}, but line {other.line} says {other.unit}", no)
            elif not other:
                self.p.measures.append(made)

    def program(self, name: str, args: str, no: int) -> None:
        """code stats = run("recall.py", "--seed", 1, reads="recall.csv", makes="plot.pdf", out="results.json", timeout=60, keep=true)"""
        many = lambda v: [str(x) for x in (v if isinstance(v, (list, tuple)) else [v])]
        example = 'example: code stats = run("recall.py", reads="recall.csv")'
        try:
            call = ast.parse(f"run({args})", mode="eval").body
            value = lambda v: {"true": True, "false": False}.get(v.id) if isinstance(v, ast.Name) and v.id in ("true", "false") else ast.literal_eval(v)
            plain, more = [value(x) for x in call.args], {k.arg: value(k.value) for k in call.keywords}
        except (SyntaxError, ValueError, AttributeError):
            self.error("syntax", f"cannot read how {name} is run", no, example)
            return
        bad = next((k for k in more if k not in ("reads", "makes", "out", "timeout", "keep", "strength")), None)
        if bad or not plain or not isinstance(plain[0], str) or not plain[0].strip():
            self.error("syntax", f"run() has no option \"{bad}\"" if bad else "run() needs the file of the program first", no, suggest(bad or "", ["reads", "makes", "out", "timeout", "keep", "strength"]) or example)
            return
        if name in self.p.nodes or name in self.p.programs:
            self.error("duplicate", f"{name} is already defined", no)
            return
        limit = more.get("timeout", 600)
        if isinstance(limit, bool) or not isinstance(limit, (int, float)) or limit <= 0:
            self.error("syntax", "timeout= takes a number of seconds", no)
            limit = 600
        strength = STRENGTH_WORD.get(str(more.get("strength", "empirical")))
        if strength is None:
            self.error("syntax", f"there is no strength \"{more['strength']}\"", no, "use strict, empirical or conjecture")
        prog = Program(name, plain[0], no, many(plain[1:]), many(more.get("reads", [])), many(more.get("makes", [])), str(more.get("out", "")), limit, bool(more.get("keep")))
        self.p.programs[name] = prog
        self.p.nodes[name] = Node(name, "code", " ".join([prog.file, *prog.args]), no, strength=strength, env="code")

    def grounds(self, node: Node, key: str, val: str) -> None:
        node.attrs[key] = [val.strip()] if key in WHOLE else names(val)

    @staticmethod
    def rules_of(line: str, no: int, paper: Paper) -> Optional[List[Rule]]:
        """A line with an arrow. Formulas on either side become objects of the paper."""
        m = RULE.match(line)
        if not m:
            return None
        table = Table(paper)

        def objects(text: str) -> Optional[List[str]]:
            """A and B are simply two statements; every other formula is one object."""
            if re.fullmatch(ID, text) and text not in CONNECTIVES:
                return [text]
            if not is_formula(text):
                return None
            f = read(text)
            return [table.add(x) for x in (f[1:] if f[0] == "and" else [f])]

        hole, under = m[2] == "...", names(m[4] or "")
        left = [] if hole else [objects(x) for x in names(m[2])]
        right = objects(m[5])
        if None in left or right is None or not hole and not left:
            return None
        premises = list(dict.fromkeys([x for xs in left for x in xs] + under))
        return [Rule(list(premises), t, ARROW[m[3]], no, names(m[1] or ""), hole=hole, when=m[6] or "", labels=list(under)) for t in right]

    def declared(self, line: str, no: int) -> Optional[List[Rule]]:
        """C1 <=> C2, exclusive(H1, H2), one_of(...), C1 or C2: what a line of its own says to hold."""
        body, _, when = (x.strip() for x in re.split(r"(\s+when\s+)", line, maxsplit=1)) if re.search(r"\s+when\s+", line) else (line, "", "")
        marks = SAME.findall(body)
        text = SAME.sub(" <=> ", body)
        if not is_formula(text):
            return None
        f, under = read(text), names(marks[0][1]) if marks else []
        table = Table(self.p)
        parts = list(f[1:]) if not isinstance(f, str) and f[0] == "and" else [f]
        if any(isinstance(x, str) or x[0] in ("not", "and") for x in parts):
            raise FormulaError(f"{body} is concluded from nothing; infer it:  E1 -> {body}")
        strength = {"<->": 2, "<~>": 1}.get(marks[0][0], 3) if marks else 3
        return [Rule(list(under), table.add(x), strength, no, when=when, labels=list(under), via="declared", fixed=True) for x in parts]

    def define(self, head: str, body, no: int) -> None:
        scratch = Paper(self.path, [])
        definer = Definer(self.p, lambda text, line: self.rules_of(text, line, scratch), suggest, FUNCS)
        try:
            made = definer.define_class(head, body, no) if head.startswith("class") else definer.define(head, body, no)
        except (DefineError, FormulaError) as e:
            self.error(getattr(e, "code", "syntax"), str(e), getattr(e, "line", 0) or no, *getattr(e, "notes", ()))
            m = re.match(r"\w+\s+(\w+)", head)
            self.broken.add(m[1] if m else "")
            return
        if made.name in self.p.functions or made.name in self.p.patterns or made.name in self.p.classes:
            self.error("duplicate", f"{made.name} is already defined", no)
            return
        (self.p.classes if isinstance(made, Class) else self.p.functions if isinstance(made, Function) else self.p.patterns)[made.name] = made

    def do_import(self, path: Optional[str], items: List[str], no: int) -> None:
        full = STD if path is None else os.path.join(os.path.dirname(self.path), path)
        full = os.path.abspath(full)
        if full in self.stack:
            self.error("import-cycle", "papers rely on each other in a circle", no,
                       " -> ".join(os.path.basename(s) for s in self.stack[self.stack.index(full):] + (full,)))
            return
        if not os.path.exists(full):
            self.error("import", f"no such file: {path}", no)
            return
        from .check import check  # avoids a circular import
        sub = parse(full, stack=self.stack)
        result = check(sub)
        stem = os.path.splitext(os.path.basename(full))[0]
        loops = [d for d in sub.diags if d.code == "import-cycle"]
        if loops:
            self.error("import-cycle", f"papers rely on each other in a circle, through {path}", no, *loops[0].notes)
            return
        for item in items:
            m = re.fullmatch(rf"({ID})(?:\s+as\s+({ID}))?", item)
            if not m:
                self.error("syntax", f"cannot read this import: {item}", no)
                continue
            name, alias = m[1], m[2] or m[1]
            shelf = next((x for x in ("patterns", "functions", "classes") if name in getattr(sub, x)), "")
            if shelf:
                getattr(self.p, shelf)[alias] = getattr(sub, shelf)[name]
                self.p.units.adopt(sub.units)
                if shelf == "classes":  # what it inherits from has to be known by name
                    for b in sub.classes[name].bases:
                        self.p.classes.setdefault(b, sub.classes[b])
                continue
            node = sub.nodes.get(name)
            if node is None:
                self.error("import", f"{path or 'std'} has no {name}", no, suggest(name, [*sub.nodes, *sub.patterns, *sub.functions, *sub.classes]))
                continue
            if alias in self.p.nodes:
                self.error("duplicate", f"{alias} is already in use", no, f"give it another name:  import {name} as P_{name}")
                continue
            if path is not None and any(d.level == "error" for d in result.diags):
                self.error("import", f"{path} has errors, so {name} cannot be relied on", no, f"fix {path} first")
            rename = lambda a: a[0] + f"{stem}.{a[1:]}" if a[0] in "¬?" else f"{stem}.{a}"
            grades = [(s, frozenset(rename(a) for a in hyp)) for s, hyp in result.grades.get(name, [])]
            for _, hyp in result.grades.get(name, []):
                for a in hyp:
                    self.p.extern[rename(a)] = result.describe(a)
            self.p.nodes[alias] = Node(alias, "given", node.text, no, body=node.text,
                                       attrs={"source": [stem]}, imported=grades or [(1, frozenset({f"?{alias}"}))])

    def matched(self, name: str, params, args: str, no: int) -> Optional[Dict[str, str]]:
        """Checked like a function call: arguments, count and kinds."""
        bound, wrong = bind(name, params, names(args))
        for msg, notes in wrong:
            self.error("type", msg, no, *notes)
        for q in params:
            if q.name not in bound or q.kind in VALUES:
                continue
            got = self.p.values_of.get(bound[q.name], bound[q.name])
            bound[q.name], node, of = got, self.p.nodes.get(got), self.p.objects.get(got)
            ask = f"critical question: {q.question}" if q.question else ""
            what = an(of) if of else an(KINDS[node.kind]) if node else ""
            if q.kind in self.p.classes and not of or of and q.kind not in self.p.classes or (node or of) and not fits(node.kind if node else "", q.kind, self.p.classes, of):
                self.error("type", f"\"{q.name}\" of {name} must be {KINDS.get(q.kind) or an(q.kind)}, but {got} is {what or 'not'}", no, ask)
                wrong.append(("", []))
        return None if wrong else bound

    def build(self, no: int, name: str, kind: str, args: str) -> None:
        """exp1 = Experiment(stats, fair=A1)"""
        c = self.p.classes[kind]
        if name in self.p.nodes or name in self.p.objects:
            self.error("duplicate", f"{name} is already in use", no)
            return
        bound = self.matched(kind, c.fields, args, no)
        self.p.mentioned.update(re.findall(ID, args))
        if bound is None:
            self.broken.add(name)
            return
        self.p.objects[name] = kind
        for f in c.fields:
            self.p.values_of[f"{name}.{f.name}"] = bound[f.name]
        self.said += [(no, replace(value, bound), unit) for _, value, unit in c.units]
        needs = [replace(cond, bound) for cond, _, _ in c.asserts]
        for cond, (_, why, _) in zip(needs, c.asserts):
            self.p.asserts.append((no, cond))
            self.p.reasons[no, cond] = f"every {kind} has to satisfy this" + (f": {why}" if why else "")
        for k, m in c.methods.items():
            if isinstance(m, Function):
                self.p.functions[f"{name}.{k}"] = Function(f"{name}.{k}", m.params, replace(m.body, {f: v for f, v in bound.items() if f not in {q.name for q in m.params}}), m.line)
            else:
                self.p.patterns[f"{name}.{k}"] = Pattern(f"{name}.{k}", m.params, m.steps, m.line, needs, bound)

    def apply(self, no: int, target: str, fname: str, argtext: str) -> None:
        pat = self.p.patterns.get(fname)
        poison = Rule([], target, 3, no, hole=True, silent=True)
        bound = None
        if pat:
            bound = self.matched(fname, pat.params, argtext, no)
        elif fname.split(".")[0] not in self.broken:
            owner = self.p.classes.get(self.p.objects.get(fname.split(".")[0], ""))
            if fname in self.p.functions:
                self.error("type", f"{fname} returns a value, so nothing can be inferred by it alone", no, f"use it as a condition:  E -> {target} when {fname}({argtext})")
            elif owner:
                self.error("undefined", f"{owner.name} has no {fname.split('.', 1)[1]}", no, suggest(fname.split(".", 1)[1], owner.methods))
            else:
                self.error("undefined", f"there is no argument pattern called {fname}", no, suggest(fname, [*self.p.patterns, *self.p.classes]),
                           "standard ones are imported with  from std import controlled_experiment")
        if bound is None:
            self.p.mentioned.update(re.findall(ID, argtext))
            self.p.rules.append(poison)
            return
        try:
            self.perform(pat, bound, target, no, fname, [], [], [], f"{no} {target}")
        except FormulaError as e:
            self.error("type", f"{fname} cannot be used here: {e}", no)
            self.p.rules.append(poison)

    def perform(self, pat: Pattern, bound: Dict[str, str], target: str, no: int, via: str, guard: List[str], tests: List[Tuple[str, str]], needs: List[str], call: str) -> None:
        """The steps of a pattern, with what was passed to it, as inferences of the paper."""
        table = Table(self.p)

        def put(text: str, scope: Dict[str, str]) -> List[str]:
            """The objects that a side of an arrow stands for once the parameters are filled in."""
            def one(m):
                head, _, rest = m[0].partition(".")
                got = target if m[0] == "return" else scope[head] + ("." + rest if rest else "") if head in scope else m[0]
                got = self.p.values_of.get(got, got)
                return got if re.fullmatch(ID, got) else f"({got})"
            text = re.sub(ID, one, text)
            f = read(text) if is_formula(text) else text
            return [table.add(x) for x in (f[1:] if not isinstance(f, str) and f[0] == "and" else [f])]

        def go(steps, scope, guard, tests):
            for s in steps:
                if s[0] == "let":
                    scope[s[1]] = replace(s[2], scope)
                elif s[0] == "assert":
                    tests = tests + [(replace(s[1], scope), s[2])]
                elif s[0] == "if":
                    before: List[str] = []
                    for cond, inner in s[1]:
                        cond = replace(cond, scope) if cond else ""
                        go(inner, dict(scope), guard + [f"not ({c})" for c in before] + ([cond] if cond else []), tests)
                        before.append(cond)
                elif s[0] == "open":  # this case leaves the matter open
                    self.p.rules.append(Rule([], target, 3, no, hole=True, silent=True, via="open", guard=together(guard) if guard else "", call=call))
                elif s[0] == "call":
                    args = ", ".join(replace(x, scope) for x in names(s[2]))
                    other = s[1] if isinstance(s[1], Pattern) else self.p.patterns[replace(s[1], scope)]
                    got = self.matched(other.name, other.params, args, no)
                    if got is None:
                        self.p.rules.append(Rule([], target, 3, no, hole=True, silent=True))
                        continue
                    own = other.scope or {k: v for k, v in scope.items() if k in pat.scope}
                    self.perform(Pattern(other.name, other.params, other.steps, other.line, other.needs, own), got, target, no, via, guard, tests, needs + pat.needs, call)
                else:
                    for r in s[1]:
                        conds = guard + [t for t, _ in tests] + ([replace(r.when, scope)] if r.when else [])
                        when = together(conds) if conds else ""
                        labels = [x for y in r.labels for x in put(y, scope)]
                        premises = list(dict.fromkeys(x for y in r.premises for x in put(y, scope)))
                        for t in put(r.target, scope):
                            self.p.rules.append(Rule(premises, t, r.strength, no, [x for y in r.discharge for x in put(y, scope)], via=via, labels=labels, when=when,
                                                     guard=together(guard) if guard else "", needs=needs + pat.needs, why="; ".join(q for _, q in tests if q), call=call))
        go(pat.steps, {**pat.scope, **bound}, guard, tests)

    # ---- names ----
    def resolve(self) -> None:
        for no, name, kind, args in self.calls:  # objects first, whatever the order of the lines
            if kind in self.p.classes:
                self.build(no, name, kind, args)
        self.calls = [c for c in self.calls if c[2] not in self.p.classes]
        self.measure()
        self.rename()
        for call in self.calls:
            self.apply(*call)
        nodes = self.p.nodes

        def known(name: str, line: int) -> bool:
            if name in nodes:
                return True
            if name in self.p.formulas:
                return all([known(a, line) for a in atoms(self.p.formulas[name])])
            if name.split(".")[0] in self.broken:
                return False
            if name in self.p.objects:
                self.error("type", f"{name} is {an(self.p.objects[name])}, not a statement", line, f"name one of its fields, such as {name}.{self.p.classes[self.p.objects[name]].fields[0].name}")
                return False
            self.error("undefined", f"{name} is not defined", line, suggest(name, [*nodes, *self.p.values_of]))
            return False

        for line, name, text in self.bases:
            if known(name, line):
                from .tex import options
                for key, val in options(text):
                    if key in GROUNDS and nodes[name].kind != "question":
                        self.grounds(nodes[name], key, val)
                    else:
                        self.error("syntax", f"{key} says nothing about the truth of {name}", line, suggest(key, GROUNDS))
        root = os.path.dirname(self.path)
        same = lambda a, b: os.path.splitext(os.path.normpath(os.path.join(root, a)))[0] == os.path.splitext(os.path.normpath(os.path.join(root, b)))[0]
        for prog in self.p.programs.values():
            for n in nodes.values():
                if n.kind == "figure" and any(same(m, x) for m in prog.makes for x in n.attrs.get("image", [])):
                    self.p.rules.append(Rule([prog.id], n.id, 3, n.line, via="makes", fixed=True))
        for no, expr in self.p.asserts:  # assert tab:x == stats says where the numbers of the table come from
            m = MATCH.match(expr)
            pair = [x for x in (m.groups() if m else ()) if x]
            tab = next((x for x in pair if x in self.p.tables), "")
            prog = next((x for x in pair if x in self.p.programs), "")
            if tab and prog and tab not in self.p.matches:
                self.p.matches[tab] = expr
                self.p.rules.append(Rule([prog], tab, 3, no, via="matches", fixed=True))
        argued = {r.target for r in self.p.rules} | {c[1] for c in self.calls}
        for n in list(nodes.values()):
            if n.kind not in ("claim", "conclusion", "hypothesis", "evidence", "equation") or n.imported is not None or n.id in argued or n.attrs.get("source"):
                continue  # a test beside an argument is one more check, not a way around its assumptions
            for expr in n.attrs.get("test", []):
                used = [x for x in self.p.words(expr) if x != n.id and x in nodes and nodes[x].kind in ("code", "table")]
                if used:
                    self.p.rules.append(Rule(used, n.id, 3, n.line, via="test", when=expr, fixed=True))
            if n.kind in ("claim", "conclusion", "hypothesis") and n.attrs.get("judged") == ["true"] and not any(r.target == n.id for r in self.p.rules):
                self.p.rules.append(Rule([], n.id, 1, n.line, via="judged", fixed=True))  # an opinion alone carries no more than a conjecture
        for n in list(nodes.values()):  # source=fig:x says that the evidence is read off that figure
            if n.kind == "evidence" and n.imported is None:
                shown = [s for s in n.attrs.get("source", []) if s in nodes and nodes[s].kind in ("figure", "table", "equation", "evidence", "code") and s != n.id]
                if shown:
                    self.p.rules.append(Rule(shown, n.id, n.strength or 2, n.line, via="source", fixed=True))
        kind_of = lambda x: nodes[x].kind if x in nodes else "formula"
        for name, f in list(self.p.formulas.items()):
            line = next((r.line for r in self.p.rules if name in r.premises or name == r.target), 0)
            bad = next((a for a in atoms(f) if a in nodes and nodes[a].kind in ("question", "rebuttal", "figure", "table", "code")), None)
            if bad:
                kind = nodes[bad].kind
                self.error("type", f"{bad} is a {KINDS[kind]}, so it cannot stand in a formula", line, f"answer it with  C -x {bad}" if kind == "rebuttal" else "write one line for each alternative" if kind != "question" else "")
                self.p.rules = [r for r in self.p.rules if name not in r.premises and name != r.target]
                self.p.mentioned.update(atoms(f))
        rules = []
        for r in self.p.rules:
            ok = known(r.target, r.line)
            links = all([known(x, r.line) for x in r.premises + r.discharge])
            if not ok or not links:
                self.p.mentioned.update(r.premises + r.discharge)
            if not links and ok:  # reported; assume it holds so that later checks can go on
                r.premises, r.discharge, r.hole, r.silent = [], [], True, True
            if not ok:
                continue
            if kind_of(r.target) in ("question", "rebuttal", "given", "figure", "table", "code") and not r.fixed:
                kind = nodes[r.target].kind
                self.error("type", f"{r.target} is a {KINDS[kind]}, so nothing can be inferred to it", r.line,
                           "figures, tables and programs are where arguments start; use them on the left of an arrow" if kind in ("figure", "table", "code") else "")
                continue
            bad = [x for x in r.premises if kind_of(x) in ("question", "rebuttal")]
            if bad:
                self.error("type", f"{bad[0]} is a {KINDS[nodes[bad[0]].kind]}, so it cannot support anything", r.line)
                r.premises = [x for x in r.premises if x not in bad]
            for x in [x for x in r.labels + r.discharge if x in nodes and nodes[x].kind != "assume"]:
                self.error("type", f"{x} is not an assumption, so it cannot stand in [ ] or lambda", r.line)
            rules.append(r)
        self.p.rules = rules
        attacks = []
        for a in self.p.attacks:
            if all([known(a.src, a.line), known(a.dst, a.line)]):
                if "question" in (nodes[a.src].kind, nodes[a.dst].kind):
                    self.error("type", "a question can neither attack nor be attacked", a.line)
                else:
                    attacks.append(a)
        self.p.attacks = attacks
        for n in nodes.values():
            for key in ("answers", "negates"):
                good = [x for x in n.attrs.get(key, []) if known(x, n.line)]
                for x in list(good):
                    kind = nodes[x].kind if x in nodes else "formula"
                    if key == "answers" and kind != "question":
                        self.error("type", f"answers= takes a question, but {x} is {KINDS[kind]}", n.line)
                        good.remove(x)
                if key in n.attrs:
                    n.attrs[key] = good
        used = {x for r in self.p.rules for x in [*r.premises, r.target]}
        for name in [i for i in self.p.formulas if i not in used]:
            del self.p.formulas[name]
        expand(self.p)

    def rename(self) -> None:
        """exp1.fair in a line of logic is the assumption that was passed for it."""
        real = self.p.values_of
        if not real:
            return
        table = Table(self.p)

        def one(name: str) -> str:
            f = self.p.formulas.get(name)
            if f is None:
                return real.get(name, name)
            swap = lambda g: real.get(g, g) if isinstance(g, str) else (g[0], *map(swap, g[1:]))
            return table.add(swap(f))
        for r in self.p.rules:
            r.premises, r.target, r.labels, r.discharge = [one(x) for x in r.premises], one(r.target), [one(x) for x in r.labels], [one(x) for x in r.discharge]


class PlainReader(Reader):
    """The .ronri notation: `claim C1: summary`, indented attributes and prose, logic lines at the margin."""

    def read(self) -> Paper:
        lines, i, section = self.p.source, 0, None
        logic: List[Tuple[int, str]] = []

        def block(i: int) -> Tuple[List[Tuple[int, str]], int]:
            out = []
            while i < len(lines) and (not lines[i].strip() or lines[i][0].isspace()):
                if not lines[i].lstrip().startswith("#"):
                    out.append((i + 1, lines[i].strip()))
                i += 1
            return out, i

        while i < len(lines):
            raw, no = lines[i], i + 1
            i += 1
            if not raw.strip() or raw.lstrip().startswith("#"):
                continue
            m = DECL.match(raw)
            if m:
                body, i = block(i)
                self.declare(m, body, no, section)
                continue
            m = META.match(raw.rstrip())
            if m and m[1] == "section":
                section = len(self.p.outline)
                self.p.outline.append(Section(1, m[2].strip(), no, -1))
                continue
            if m:
                self.p.meta[m[1]] = m[2].strip()
                continue
            if raw[0].isspace() and not logic:
                self.error("syntax", "this indented line belongs to nothing", no)
                continue
            logic.append((no, raw))
            if raw.startswith(("def ", "class ")):
                while i < len(lines) and (not lines[i].strip() or lines[i][0].isspace() or sum(x.count("(") - x.count(")") for _, x in logic) > 0):
                    logic.append((i + 1, lines[i]))
                    i += 1
        self.logic(logic, KIND_WORD)
        self.resolve()
        return self.p

    def declare(self, m, body, no: int, section: Optional[int]) -> None:
        kind, nid = KIND_WORD[m[1]], m[2]
        node = Node(nid, kind, m[4].strip().rstrip("。").strip(), no, section=section)
        if m[3]:
            node.strength = STRENGTH_WORD.get(m[3])
            if node.strength is None:
                self.error("syntax", f"there is no strength \"{m[3]}\"", no, "use strict, empirical or conjecture")
        if nid in self.p.nodes:
            self.error("duplicate", f"{nid} is already defined on line {self.p.nodes[nid].line}", no)
            return
        if not node.text:
            self.error("syntax", f"{nid} has no summary", no)
        prose = []
        for ln, text in body:
            a = ATTR.match(text)
            if a and a[1] in ATTRS:
                node.attrs.setdefault(a[1], []).extend(names(a[2]))
                continue
            if a and a[1] in ("test", "judged"):
                self.grounds(node, a[1], a[2])
                continue
            if a and difflib.get_close_matches(a[1], ATTRS, n=1, cutoff=0.7):
                self.warn("attribute", f"\"{a[1]}:\" is not an attribute, so it is read as prose", ln, suggest(a[1], ATTRS))
            prose.append(text[1:] if text.startswith("\\") and LOOKS_SPECIAL.match(text) else text)
        node.body = "\n".join(prose).strip()
        node.mentions = re.findall(r"@\{([\w:.\-]+)\}", node.body + node.text)
        self.p.nodes[nid] = node


def parse(path: str, text: Optional[str] = None, stack: Tuple[str, ...] = ()) -> Paper:
    """Give text to parse an unsaved buffer as if it were the content of path."""
    if text is None:
        with open(path, encoding="utf-8-sig") as f:
            text = f.read()
        if path.endswith(".tex"):
            from .parts import join
            text = join(path, text)
    if path.endswith(".tex"):
        from .tex import TexReader
        return TexReader(path, text, stack).read()
    return PlainReader(path, text, stack).read()

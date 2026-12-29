"""def and class: arguments and calculations that can be used again.

    def significant(data, key, alpha=0.05):              a value, for conditions and \\val
        return data["p", key] < alpha

    def difference(data: program, key, fair: assumption "Were the groups alike?") -> claim:
        assert data["n"] >= 20, "Is the sample large enough?"
        if significant(data, key):                       the result decides what follows
            data ->[fair] return
        else:
            data -> not return

    class Experiment:                                    data, assumptions and standards that belong together
        data: program
        fair: assumption "Were the groups alike?"
        assert data["n"] >= 20
        def lowers(key) -> claim: ...

A def sees its parameters and nothing else, and has to stand above its first use, so it cannot call itself.
Everything is replaced by its content when it is used: what the checker sees are ordinary inferences and expressions.
"""
from __future__ import annotations

import ast
import re
from typing import Dict, List, Optional, Tuple

from .units import UnitProblem, spell
from .model import IS_A, KIND_WORD, KINDS, Class, Function, Param, Pattern

NAME = re.compile(r"\"[^\"]*\"|'[^']*'|(?<![\w.:])([^\W\d]\w*(?:\.\w+)*)")          # inside a def
LONG = re.compile(r"\"[^\"]*\"|'[^']*'|(?<![\w.])([^\W\d](?:[\w:.\-]*\w)?)")         # in the paper, where names may contain : . and -
PARAM = re.compile(r'^([^\W\d]\w*)\s*(?:[:：]\s*(\w+)\s*(?:\[([^\[\]]*)\])?)?\s*(?:"([^"]*)")?\s*(?:=\s*(.+?))?\s*(?:"([^"]*)")?$')
PLAIN = re.compile(r"^(?:[^\W\d](?:[\w:.\-]*\w)?(?:\[[^\[\]()]*\])?|\"[^\"]*\"|'[^']*'|\d+(?:\.\d+)?|to\([^()]*\))$")
MEASURE = re.compile(r"^unit\s+(\S(?:.*\S)?)\s*[:：]\s*(\S.*)$")     # unit stats["speed"]: m/s
VALUES = {"value", "number", "text"}
SYNTAX = {"and", "or", "not", "if", "else", "for", "in", "True", "False", "true", "false"}


class DefineError(Exception):
    def __init__(self, code: str, msg: str, line: int = 0, *notes: str):
        super().__init__(msg)
        self.code, self.msg, self.line, self.notes = code, msg, line, notes


def split(text: str, at: str = ",、") -> List[str]:
    """Split at commas that stand outside of brackets and quotes."""
    out, depth, quote, start = [], 0, "", 0
    for i, c in enumerate(text):
        if quote:
            quote = "" if c == quote else quote
        elif c in "\"'" and (c == '"' or not text[i - 1:i].isalnum()):
            quote = c
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c in at and depth <= 0:
            out.append(text[start:i])
            start = i + 1
    return [x for x in (s.strip() for s in out + [text[start:]]) if x]


def closing(text: str, i: int) -> int:
    """Position of the bracket that closes the one at i, or -1."""
    depth, quote = 0, ""
    for k in range(i, len(text)):
        c = text[k]
        if quote:
            quote = "" if c == quote else quote
        elif c in "\"'":
            quote = c
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                return k
    return -1


def wrap(value: str) -> str:
    return value if PLAIN.match(value) else f"({value})"


def together(conditions: List[str]) -> str:
    """All of them, with no more parentheses than needed."""
    if len(conditions) == 1:
        return conditions[0]
    loose = lambda c: re.search(r"\b(?:or|if|not|for)\b", re.sub(r"\"[^\"]*\"|'[^']*'", "", c))
    return " and ".join(wrap(c) if loose(c) else c for c in conditions)


def an(word: str) -> str:
    return ("an " if word[:1].lower() in "aeiou" else "a ") + word


def replace(expr: str, scope: Dict[str, str]) -> str:
    """Parameters replaced by what was passed for them. The name in f(name=...) stays."""
    def one(m):
        if not m[1]:
            return m[0]
        head, _, rest = m[1].partition(".")
        if head not in scope or not rest and re.match(r"\s*=(?!=)", expr[m.end():]):
            return m[0]
        return wrap(scope[head]) + ("." + rest if rest else "")
    return NAME.sub(one, expr)


def unfold(expr: str, functions: Dict[str, Function], values: Dict[str, str], pattern=LONG) -> str:
    """Every call of a def, and every field of an object, replaced by its content."""
    out, i = "", 0
    while True:
        m = next((m for m in pattern.finditer(expr, i) if m[1] and (m[1] in values or m[1] in functions and expr[m.end():].lstrip()[:1] == "(")), None)
        if not m:
            return out + expr[i:]
        out += expr[i:m.start()]
        if m[1] in values:
            out, i = out + wrap(values[m[1]]), m.end()
            continue
        a = expr.index("(", m.end())
        b = closing(expr, a)
        if b < 0:
            raise DefineError("syntax", f"a bracket of {m[1]}( is not closed")
        f = functions[m[1]]
        bound, wrong = bind(f.name, f.params, [unfold(x, functions, values, pattern) for x in split(expr[a + 1:b])])
        if wrong:
            raise DefineError("type", wrong[0][0], 0, *wrong[0][1])
        body = replace(f.body, bound)
        out, i = out + (body if not out.strip() and not expr[b + 1:].strip() else wrap(body)), b + 1


def bind(name: str, params: List[Param], args: List[str]) -> Tuple[Dict[str, str], List[Tuple[str, List[str]]]]:
    """Arguments by parameter, and everything that is wrong with them."""
    from .parser import suggest
    bound: Dict[str, str] = {}
    wrong: List[Tuple[str, List[str]]] = []
    known, free = [q.name for q in params], [q.name for q in params]
    for arg in args:
        m = re.match(r"([^\W\d]\w*)\s*=(?!=)\s*(.*)$", arg, re.S)
        if m:
            key, val = m[1], m[2].strip()
            if key not in known:
                wrong.append((f"{name} has no parameter \"{key}\"", [suggest(key, known)]))
                continue
        elif free:
            key, val = free[0], arg
        else:
            wrong.append((f"too many arguments for {name}: {arg}", []))
            continue
        if key in bound:
            wrong.append((f"{name} got \"{key}\" twice", []))
            continue
        bound[key] = val
        free.remove(key)
    for q in params:
        ask = [f"critical question: {q.question}"] if q.question else []
        if q.name not in bound:
            if q.default is None:
                wrong.append((f"{name} needs \"{q.name}\" ({KINDS.get(q.kind, q.kind)})", ask))
            else:
                bound[q.name] = q.default
        elif q.kind in ("number", "text"):
            try:
                got = ast.literal_eval(bound[q.name])
            except (ValueError, SyntaxError):
                got = None
            if got is not None and isinstance(got, str) != (q.kind == "text"):
                wrong.append((f"\"{q.name}\" of {name} must be a {q.kind}, but {bound[q.name]} was given", ask))
        if q.unit and q.name in bound:
            bound[q.name] = f'to({bound[q.name]}, "{q.unit}")'
    return bound, wrong


Lines = List[Tuple[int, int, str]]  # line number, indentation, text


class Definer:
    """Reads one def or class. `rules` turns a line of logic into inferences and says what is wrong with it."""

    def __init__(self, paper, rules, suggest, builtin):
        self.p, self.rules, self.suggest, self.builtin = paper, rules, suggest, builtin
        self.functions: Dict[str, Function] = dict(paper.functions)
        self.patterns: Dict[str, Pattern] = dict(paper.patterns)

    # ---- the head ----
    def params(self, text: str, line: int, plain: str) -> List[Param]:
        out: List[Param] = []
        for part in split(text):
            m = PARAM.match(part)
            if not m:
                raise DefineError("syntax", f"cannot read the parameter {part}", line, 'example: fair: assumption "Were the groups alike?"')
            kind = m[2] or plain
            if kind not in KIND_WORD and kind not in VALUES | {"any"} and kind not in self.p.classes:
                raise DefineError("type", f"there is no kind called \"{kind}\"", line, self.suggest(kind, [*KIND_WORD, *VALUES, *self.p.classes, "any"]))
            if m[1] in [q.name for q in out]:
                raise DefineError("duplicate", f"{m[1]} is a parameter twice", line)
            if m[3] is not None:
                if kind not in ("number", "value"):
                    raise DefineError("type", f"only a number has a unit, and {m[1]} is {an(kind)}", line)
                try:
                    self.p.units.read(m[3])
                except UnitProblem as e:
                    raise DefineError("unit", str(e), line, e.hint)
            out.append(Param(m[1], KIND_WORD.get(kind, kind), m[4] or m[6] or "", spell(m[5]) if m[5] else m[5], m[3] or ""))
        return out

    def define(self, head: str, body: Lines, line: int, fields: Tuple[Param, ...] = (), label: str = ""):
        m = re.match(r"^def\s+([^\W\d]\w*)\s*\(", head)
        end = closing(head, m.end() - 1) if m else -1
        rest = re.match(r"\s*(?:->\s*\w+\s*)?[:：]\s*(.*)$", head[end + 1:], re.S) if end > 0 else None
        if not rest:
            raise DefineError("syntax", "this def is not well formed", line, "example: def name(data: evidence, fair: assumption) -> claim:")
        name, body = m[1], ([(line, 0, rest[1])] if rest[1] else []) + body
        if name in self.builtin:
            raise DefineError("duplicate", f"{name} is built in", line)
        params = self.params(head[m.end():end], line, "value")
        clash = next((q.name for q in params if q.name in {f.name for f in fields} | {"return"}), None)
        if clash:
            raise DefineError("duplicate", f"{clash} is already a field here", line)
        self.name, self.kinds = name, {q.name: q.kind for q in [*fields, *params]}
        for q in params:
            if q.default is not None:
                self.names(q.default, {}, line)
        steps = self.block(body, dict(self.kinds)) if body else []
        shown = label + name
        if not steps:
            raise DefineError("syntax", f"{name} has no body", line)
        if self.has(steps, "value"):
            if self.has(steps, "open") or self.has(steps, "rule") or self.has(steps, "call") or self.has(steps, "assert"):
                raise DefineError("syntax", f"{name} returns a value, so it cannot also draw inferences", line, "make two defs, and use the value as a condition")
            return Function(shown, params, self.compile(steps, {}, line), line)
        if not self.has(steps, "rule") and not self.has(steps, "call"):
            raise DefineError("syntax", f"{name} never says what it returns", line, "end it with  return data[\"p\"] < 0.05  or with  data -> return")
        return Pattern(shown, params, steps, line)

    # ---- the body ----
    def has(self, steps: List[tuple], what: str) -> bool:
        return any(s[0] == what or s[0] == "if" and any(self.has(x, what) for _, x in s[1]) for s in steps)

    def names(self, expr: str, scope: Dict[str, str], line: int) -> str:
        """Checks the names in an expression and puts in the content of other defs."""
        expr = spell(expr)
        bound = set(re.findall(r"\bfor\s+([^\W\d]\w*)\s+in\b", expr))
        for m in NAME.finditer(expr):
            if not m[1] or m[1] in SYNTAX or m[1] in bound or re.match(r"\s*=(?!=)", expr[m.end():]):
                continue
            called = expr[m.end():].lstrip()[:1] == "("
            head, _, rest = m[1].partition(".")
            if rest and scope.get(head) in self.p.classes:
                c = self.p.classes[scope[head]]
                if rest not in [f.name for f in c.fields] + list(c.methods):
                    raise DefineError("undefined", f"{c.name} has no {rest}", line, self.suggest(rest, [f.name for f in c.fields] + list(c.methods)))
            elif called and m[1] not in self.functions and m[1] not in self.builtin:
                raise DefineError("undefined", f"there is no function called {m[1]} above this line", line, self.suggest(m[1], [*self.functions, *self.builtin]))
            elif not called and m[1] not in scope:
                raise DefineError("undefined", f"{m[1]} is not a parameter of {self.name}", line, self.suggest(m[1], scope) or "a def sees only its parameters; pass it in")
        for v in bound:
            expr = replace(expr, {v: f"{v}_{self.name}"})
        try:
            expr = unfold(expr, self.functions, {}, NAME)
            ast.parse(NAME.sub(lambda m: m[0].replace(".", "_") if m[1] else m[0], expr).strip(), mode="eval")
        except SyntaxError:
            raise DefineError("syntax", f"this is not a valid expression: {expr}", line)
        except DefineError as e:
            raise DefineError(e.code, e.msg, line, *e.notes)
        return expr

    def block(self, lines: Lines, scope: Dict[str, str]) -> List[tuple]:
        steps: List[tuple] = []
        i, base = 0, lines[0][1] if lines else 0
        while i < len(lines):
            no, indent, text = lines[i]
            i += 1
            if indent > base and steps:
                raise DefineError("syntax", f"this line is indented without a reason: {text}", no)
            m = re.match(r"^(if|elif|else)\b\s*(.*)$", text)
            if m:
                cut = next((k for k in range(len(m[2])) if m[2][k] in ":：" and (k + 1 == len(m[2]) or m[2][k + 1].isspace()) and m[2][:k].count('"') % 2 == 0), -1)
                if cut < 0 or (m[1] == "else") != (not m[2][:cut].strip()):
                    raise DefineError("syntax", f"this {m[1]} is not well formed", no, "example:  if data[\"p\"] < 0.05:")
                inner: Lines = [(no, 0, m[2][cut + 1:].strip())] if m[2][cut + 1:].strip() else []
                while i < len(lines) and lines[i][1] > indent:
                    inner.append(lines[i])
                    i += 1
                if not inner:
                    raise DefineError("syntax", f"nothing follows this {m[1]}", no)
                cond = self.names(m[2][:cut].strip(), scope, no) if m[1] != "else" else ""
                case = (cond, self.block(inner, dict(scope)))
                if m[1] == "if":
                    steps.append(("if", [case], no))
                elif not steps or steps[-1][0] != "if" or not steps[-1][1][-1][0]:
                    raise DefineError("syntax", f"this {m[1]} belongs to no if", no)
                else:
                    steps[-1][1].append(case)
                continue
            steps.append(self.step(text, scope, no))
        return steps

    def step(self, text: str, scope: Dict[str, str], no: int) -> tuple:
        m = re.match(r"^assert\s+(.+)$", text)
        if m:
            cond, message = said(m[1])
            return ("assert", self.names(cond, scope, no), message, no)
        m = re.match(r"^return\s*=\s*([^\W\d]\w*(?:\.\w+)?)\s*\((.*)\)$", text)
        if m:
            head, _, rest = m[1].partition(".")
            other = self.patterns.get(m[1])
            if not other and not (rest and scope.get(head) in self.p.classes and isinstance(self.p.classes[scope[head]].methods.get(rest), Pattern)):
                raise DefineError("undefined", f"there is no argument pattern called {m[1]} above this line", no, self.suggest(m[1], self.patterns))
            for x in split(m[2]):
                self.names(re.sub(r"^[^\W\d]\w*\s*=(?!=)", "", x), scope, no)
            return ("call", other or m[1], m[2], no)
        if text == "pass":
            return ("open", no)
        m = re.match(r"^return\s+(?![=\-~]>)(.+)$", text)
        if m:
            return ("value", self.names(m[1], scope, no), no)
        m = re.match(r"^([^\W\d]\w*)\s*=(?![=>])\s*(.+)$", text)
        if m:
            if m[1] in self.kinds or m[1] in SYNTAX | {"return"}:
                raise DefineError("duplicate", f"{m[1]} is already a parameter here", no)
            expr = self.names(m[2], scope, no)
            scope[m[1]] = "value"
            return ("let", m[1], expr, no)
        found = self.rules(text, no)
        if not found or any(set(self.p_atoms(r.target)) != {"return"} for r in found):
            raise DefineError("syntax", "a def may only contain lines of the form  premises -> return", no, "or  x = ...,  assert ...,  if ...:,  return ...")
        for r in found:
            for x in [a for y in r.premises + r.discharge for a in self.p_atoms(y)]:
                head, _, rest = x.partition(".")
                kind = scope.get(head)
                if rest and kind in self.p.classes:
                    kind = next((f.kind for f in self.p.classes[kind].fields if f.name == rest), None)
                    if kind is None:
                        raise DefineError("undefined", f"{scope[head]} has no {rest}", no, self.suggest(rest, [f.name for f in self.p.classes[scope[head]].fields]))
                if kind is None:
                    raise DefineError("undefined", f"{x} is not a parameter of {self.name}", no, self.suggest(x, scope))
                if kind in VALUES or kind in self.p.classes:
                    raise DefineError("type", f"{x} is a {'value' if kind in VALUES else kind}, so it cannot support anything", no,
                                      f"declare it as a statement, for example  {x}: evidence" if kind in VALUES else "name one of its fields")
            if r.when:
                r.when = self.names(r.when, scope, no)
        return ("rule", found, no)

    @staticmethod
    def p_atoms(text: str) -> List[str]:
        from .logic import atoms, is_formula, read
        return atoms(read(text)) if is_formula(text) else [text]

    def compile(self, steps: List[tuple], scope: Dict[str, str], line: int) -> str:
        """The body of a def with a value, as one expression."""
        scope = dict(scope)
        for k, s in enumerate(steps):
            if s[0] == "let":
                scope[s[1]] = replace(s[2], scope)
            elif s[0] == "value":
                return replace(s[1], scope)
            elif s[0] == "if":
                rest = steps[k + 1:]
                out = "" if not s[1][-1][0] else self.compile(rest, scope, line)
                for cond, inner in reversed(s[1]):
                    value = self.compile(inner + rest, scope, line)
                    out = f"({value}) if ({replace(cond, scope)}) else ({out})" if cond else value
                return out
        raise DefineError("syntax", f"{self.name} does not return a value in every case", line)

    # ---- class ----
    def define_class(self, head: str, body: Lines, line: int) -> Class:
        m = re.match(r"^class\s+([^\W\d]\w*)\s*(?:\(\s*(\w*)\s*\))?\s*[:：]$", head)
        if not m:
            raise DefineError("syntax", "this class is not well formed", line, "example:  class Experiment:  or  class Trial(Experiment):")
        base = self.p.classes.get(m[2]) if m[2] else None
        if m[2] and not base:
            raise DefineError("undefined", f"there is no class called {m[2]} above this line", line, self.suggest(m[2], self.p.classes))
        if m[1] in KIND_WORD or m[1] in VALUES | {"any"}:
            raise DefineError("duplicate", f"{m[1]} is already a kind", line)
        fields, asserts, methods = list(base.fields) if base else [], list(base.asserts) if base else [], dict(base.methods) if base else {}
        units = list(base.units) if base else []
        if not body:
            raise DefineError("syntax", f"{m[1]} has no body", line)
        i, indent = 0, body[0][1]
        blocks: List[Tuple[int, str, Lines]] = []
        while i < len(body):
            no, _, text = body[i]
            i += 1
            inner: Lines = []
            while i < len(body) and body[i][1] > indent:
                inner.append(body[i])
                i += 1
            blocks.append((no, text, inner))
        for no, text, inner in blocks:
            if text.startswith(("def ", "assert ", "unit ")) or text == "pass":
                continue
            q = self.params(text, no, "value")
            if inner or len(q) != 1:
                raise DefineError("syntax", f"a class may only contain fields, assert, unit and def, not: {text}", no, 'example:  fair: assumption "Were the groups alike?"')
            fields = [f for f in fields if f.name != q[0].name] + q
        self.name, self.kinds = m[1], {f.name: f.kind for f in fields}
        for k, v in methods.items():  # what the methods of the base are called with is known already
            (self.functions if isinstance(v, Function) else self.patterns)[k] = v
        for no, text, inner in blocks:
            if text.startswith("assert "):
                self.name = m[1]
                cond, message = said(text[7:])
                asserts.append((self.names(cond, self.kinds and {f.name: f.kind for f in fields}, no), message, no))
            elif text.startswith("unit "):
                m_ = MEASURE.match(text)
                if not m_:
                    raise DefineError("syntax", f"cannot read this line: {text}", no, 'example:  unit data["speed"]: m/s')
                try:
                    self.p.units.read(m_[2])
                except UnitProblem as e:
                    raise DefineError("unit", str(e), no, e.hint)
                for x in split(m_[1]):
                    units.append((no, self.names(x, {f.name: f.kind for f in fields}, no), m_[2]))
            elif text.startswith("def "):
                made = self.define(text, inner, no, tuple(fields))
                (self.functions if isinstance(made, Function) else self.patterns)[made.name] = made
                methods[made.name] = made
        return Class(m[1], fields, asserts, methods, line, ([m[2]] + base.bases) if base else [], units)


def said(text: str) -> Tuple[str, str]:
    """assert condition, "message" """
    parts = split(text, ",")
    if len(parts) > 1 and re.fullmatch(r'"[^"]*"', parts[-1]):
        return text[:text.rindex(parts[-1])].rstrip().rstrip(",").rstrip(), parts[-1][1:-1]
    return text, ""


def fits(kind: str, want: str, classes: Dict[str, Class], of: Optional[str]) -> bool:
    """Can a statement of this kind, or an object of this class, be passed where `want` is asked for?"""
    if want in classes:
        return of is not None and (of == want or want in classes[of].bases)
    return want in ("any", kind, IS_A.get(kind))

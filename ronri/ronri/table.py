"""Tables and program results as data: read a tabular into cells and evaluate expressions over them.

    tab:means["Control", "Recall"] - tab:means["Deprived", "Recall"] > 5
    mean(tab:means["Recall"]) >= 10
    stats["p"] < 0.05
    tab:means == stats["means"]              every number of the table, as printed
    to(tab:means["Control", "Time"], "s")    units are taken along; see units.py
"""
from __future__ import annotations

import ast
import math
import operator
import re
import statistics
from typing import Any, Dict, List, Optional, Tuple, Union

from .units import BARE, COMMON, Calc, Q, Unit, UnitProblem, Units, ValueProblem, clean, convert, lift, q, spell

Grid = List[List[str]]
WORDS = re.compile(r"\"[^\"]*\"|'[^']*'|(?<![\w.])([^\W\d](?:[\w:.\-]*\w)?)(\s*\[)?")
NUMBER = re.compile(r"[-+]?(?:\d[\d,]*\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")
FUNCS = {"min": min, "max": max, "sum": sum, "abs": abs, "len": len, "round": round, "any": any, "all": all,
         "sqrt": math.sqrt, "log": math.log, "exp": math.exp, "median": statistics.median, "std": statistics.stdev,
         "mean": lambda xs: sum(xs) / len(xs), "to": lambda x, unit: x}
BINARY = {ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul, ast.Div: operator.truediv, ast.Pow: operator.pow}


class Env(dict):
    """Tables and results by name, together with the defs and objects of the paper."""
    paper = None
    calc: Optional[Calc] = None  # of the last expression: which values had no unit


class NotRun(ValueProblem):
    """The value would come from a program that has no current results."""


class Printed(float):
    """A number as it stands in the paper. It equals whatever rounds to it."""
    places = 0


def equal(a, b) -> bool:
    if isinstance(a, bool) or isinstance(b, bool) or not isinstance(a, (int, float)) or not isinstance(b, (int, float)):
        return a == b
    places = [x.places for x in (a, b) if isinstance(x, Printed)]
    return abs(a - b) <= 0.5 * 10 ** -min(places) + 1e-9 if places else math.isclose(a, b, rel_tol=1e-9, abs_tol=1e-12)


COMPARE = {ast.Lt: operator.lt, ast.LtE: operator.le, ast.Gt: operator.gt, ast.GtE: operator.ge, ast.Eq: equal, ast.NotEq: lambda a, b: not equal(a, b)}


def plain_cell(cell: str) -> str:
    if "\\" in cell:  # units before anything else: \\mu, ^\\circ and siunitx would be lost
        cell = re.sub(r"\\(?:si|unit)\s*\{((?:[^{}]|\{[^{}]*\})*)\}", lambda m: clean(m[1]).strip(), cell)
        cell = re.sub(r"\$?\s*(?:\^\s*\{?\s*\\circ\s*\}?|\\textdegree\b|\\degree\b)\s*\$?\s*", "°", cell)
        cell = re.sub(r"\$?\\(?:mu|upmu|textmu)\b\s*\$?\s*", "μ", cell)
        cell = re.sub(r"\$?\\Omega\b\s*\$?", "Ω", cell)
        cell = re.sub(r"\$?\\Delta\b\s*\$?\s*", "Δ", cell)
    cell = re.sub(r"\\(?:multicolumn|multirow)\s*\{[^{}]*\}\s*\{[^{}]*\}", "", cell)
    cell = re.sub(r"\\(?:text\w+|emph|mathbf|mathrm|num|makecell)\s*(?=\{)", "", cell)
    cell = cell.replace("\\%", "%").replace("\\&", "&").replace("\\_", "_").replace("~", " ")
    cell = re.sub(r"\\(?:pm|times|,|;|!| )", lambda m: {"\\pm": "±", "\\times": "×"}.get(m[0], " "), cell)
    return " ".join(re.sub(r"\\[a-zA-Z]+\*?|[{}$]", "", cell).split())


def grid(body: str) -> Grid:
    """Cells of the first tabular in the text."""
    m = re.search(r"\\begin\{(tabular[xy]?\*?|tabulary|longtable)\}", body)
    if not m:
        return []
    stop = body.find(f"\\end{{{m[1]}}}", m.end())
    inner, i = body[m.end():stop if stop >= 0 else len(body)], 0
    while i < len(inner) and inner[i] in " \n\t[{":  # skip the width and column arguments
        if inner[i] in "[{":
            close, depth = {"[": "]", "{": "}"}[inner[i]], 0
            for j in range(i, len(inner)):
                depth += (inner[j] == inner[i]) - (inner[j] == close)
                if depth == 0:
                    break
            i = j
        i += 1
    rows = []
    for row in re.split(r"\\\\(?:\s*\[[^\]]*\])?|\\tabularnewline", inner[i:]):
        row = re.sub(r"\\(?:hline|toprule|midrule|bottomrule|(?:cline|cmidrule)(?:\([^)]*\))?\s*\{[^}]*\})(?:\[[^\]]*\])?", "", row)
        cells = [plain_cell(c) for c in re.split(r"(?<!\\)&", row)]
        if any(cells):
            rows.append(cells)
    return rows


def number(cell: str) -> Union[float, str]:
    m = NUMBER.search(cell.replace("−", "-"))
    if not m:
        return cell
    out = Printed(m[0].replace(",", ""))
    out.places = len(m[0].split(".")[1]) if "." in m[0] and "e" not in m[0].lower() else 0
    return out


class Table:
    def __init__(self, name: str, cells: Grid):
        self.name, self.cells = name, cells
        self.log: Optional[list] = None  # what was read

    def __repr__(self) -> str:
        return "a whole table"

    def find(self, key, options: List[str], what: str) -> int:
        if isinstance(key, (int, float)):
            if not 1 <= key < len(options):
                raise ValueProblem(f"{self.name} has no {what} {int(key)}")
            return int(key)
        low = [o.lower() for o in options]
        if key.lower() in low:
            return low.index(key.lower())
        hits = [i for i, o in enumerate(low) if o.startswith(key.lower())]
        if len(hits) == 1:
            return hits[0]
        raise ValueProblem(f"{self.name} has no {what} \"{key}\" ({what}s: {', '.join(o for o in options if o)})")

    def unit(self, r: int, c: int, units: Units, said) -> Optional[Unit]:
        """The unit of a cell: as declared, or from the head of its column, its row, or the cell itself."""
        cell = lambda i, j: self.cells[i][j] if j < len(self.cells[i]) else ""
        got = said(self.name, [cell(r, 0), cell(0, c)])
        if got:
            return got
        up, side = units.of_label(cell(0, c)), units.of_label(cell(r, 0))
        if up and side:
            return up if up.same(side) else None
        m = NUMBER.search(cell(r, c))
        return up or side or (units.of_cell(cell(r, c)[m.end():]) if m else None)

    def measured(self, key, units: Units, said):
        """As get(), with units."""
        plain = self.get(key)
        find = lambda k, what: self.find(k, self.cells[0] if what == "column" else [r[0] for r in self.cells], what)
        c = find(key[1] if isinstance(key, tuple) else key, "column")
        with_unit = lambda x, r: q(x, self.unit(r, c, units, said), x.places) if isinstance(x, Printed) else x
        if isinstance(key, tuple):
            return with_unit(plain, find(key[0], "row"))
        return [with_unit(x, r) for x, r in zip(plain, [i for i, row in enumerate(self.cells) if i and c < len(row)])]

    def get(self, key):
        if not self.cells:
            raise ValueProblem(f"{self.name} has no tabular to read")
        head, side = self.cells[0], [r[0] for r in self.cells]
        if isinstance(key, tuple):
            r, c = self.find(key[0], side, "row"), self.find(key[1], head, "column")
            if self.log is not None:
                self.log.append((side[r], head[c]))
            return number(self.cells[r][c] if c < len(self.cells[r]) else "")
        c = self.find(key, head, "column")
        if self.log is not None:
            self.log.append((None, head[c]))
        return [number(r[c]) for r in self.cells[1:] if c < len(r)]


class Output:
    """What a program reported. Names are looked up as printed, then without regard to case; lists count from 1."""

    def __init__(self, name: str, values: Any, root: Optional["Output"] = None, path: Tuple = ()):
        self.name, self.values, self.root, self.path = name, values, root or self, path
        self.log: Optional[list] = None  # what was read

    def __repr__(self) -> str:
        return "a whole report"

    def get(self, key):
        return self.find(key)[0]

    def unit(self, path, units: Units, said) -> Optional[Unit]:
        """As declared; or as the program says it, under "units" or in the name: {"speed (m/s)": 7}."""
        got = said(self.root.name, [str(x) for x in path])
        if got:
            return got
        told = self.root.values.get("units") if isinstance(self.root.values, dict) else None
        if isinstance(told, dict):
            for x in reversed(path):
                if isinstance(told.get(x), str):
                    return units.read(told[x])
        return next((u for x in reversed(path) if isinstance(x, str) for u in [units.of_label(x)] if u), None)

    def measured(self, key, units: Units, said):
        out, path = self.find(key)
        unit = self.unit(path, units, said)
        dress = lambda x: [dress(y) for y in x] if isinstance(x, list) else q(x, unit) if isinstance(x, (int, float)) and not isinstance(x, bool) else x
        return out if isinstance(out, Output) else dress(out)

    def find(self, key):
        at, path, real = self.values, key if isinstance(key, tuple) else (key,), []
        for k in path:
            if isinstance(at, list) and isinstance(k, (int, float)) and 1 <= k <= len(at):
                at = at[int(k) - 1]
                real.append(int(k))
                continue
            if isinstance(at, list) and at and all(isinstance(x, dict) for x in at) and isinstance(k, str):
                at = {str(next(iter(x.values()), "")): x for x in at} if not all(k in x for x in at) else {k: [x[k] for x in at]}
            names = {str(x): x for x in at} if isinstance(at, dict) else {}
            low = {x.lower(): x for x in names}
            hit = names.get(str(k), names.get(low.get(str(k).lower(), "")))
            if hit is None:  # "speed" for "speed (m/s)"
                same = [x for x in names if BRACKET.sub("", x).lower() == str(k).lower()]
                hit = names[same[0]] if len(same) == 1 else None
            if hit is None:
                raise ValueProblem(f"{self.name} did not report \"{k}\"" + (f" (it reported {', '.join(list(names)[:12])})" if names else ""))
            at = at[hit]
            real.append(hit)
        real = (*self.path, *real)
        more = isinstance(at, dict) or isinstance(at, list) and any(isinstance(x, dict) for x in at)
        if self.root.log is not None and not more:
            self.root.log.append(real)
        return (Output(f"{self.name}[{', '.join(map(repr, path))}]", at, self.root, real) if more else at), real


class Pending:
    def __init__(self, note: str):
        self.note = note


class Dry:
    """Stands in for a program that has no results yet: units can be checked before anything is run."""

    def __init__(self, name: str):
        self.name = name

    def measured(self, key, units: Units, said):
        path = [str(x) for x in (key if isinstance(key, tuple) else (key,))]
        return q(1.0, said(self.name, path) or next((u for x in reversed(path) for u in [units.of_label(x)] if u), None))


BRACKET = re.compile(r"\s*[(\[].*$")


def mismatches(table: Table, other, units: Units = COMMON, said=lambda name, path: None) -> List[str]:
    """Every number of the table that differs from the program's, at the precision it is printed with."""
    out, head = [], table.cells[0] if table.cells else []
    if not head:
        raise ValueProblem(f"{table.name} has no tabular to read")
    for r, row in enumerate(table.cells[1:], 1):
        for c, cell in enumerate(row[1:], 1):
            got = number(cell)
            if not isinstance(got, Printed) or c >= len(head):
                continue
            want, key_ = None, None
            for key in ((row[0], head[c]), (head[c], row[0])):
                for k in (key, tuple(BRACKET.sub("", x) for x in key)):  # "Reaction time (ms)" may be reported as "Reaction time"
                    try:
                        if want is None:
                            want, key_ = other.get(k), k
                    except ValueProblem:
                        continue
            if isinstance(want, str):
                want = number(want)
            if want is None and len(head) == 2:
                try:
                    want, key_ = other.get(row[0]), row[0]
                except ValueProblem:
                    pass
            if not isinstance(want, (int, float)):
                raise ValueProblem(f"{other.name} did not report a number for {row[0]}, {head[c]}")
            mine = table.unit(r, c, units, said)
            theirs = getattr(other.measured(key_, units, said), "unit", None) if mine else None
            tail = ""
            if mine and isinstance(theirs, Unit):
                if not mine.like(theirs):
                    raise UnitProblem(f"{row[0]}, {head[c]}: the table is in {mine or 1}, but {other.name} reports {theirs}")
                if not mine.same(theirs):
                    want, tail = convert(want, theirs, mine), f" {mine}"
            if not equal(got, want):
                out.append(f"{row[0]}, {head[c]}: the table says {cell}, {other.name} says {want:g}{tail}")
    return out


def bare(expr: str) -> str:
    """In LaTeX a percent sign has to be written \\%, also inside a quoted name."""
    return re.sub(r"\\([%#&_$])", r"\1", expr)


def words(expr: str) -> List[str]:
    """Names an expression may refer to."""
    expr = spell(expr)
    return list(dict.fromkeys(m[1] for m in WORDS.finditer(expr) if m[1] and not called(expr, m) and m[1] not in ("and", "or", "not", "if", "else", "for", "in", "True", "False")))


def called(expr: str, m) -> bool:
    """Is this the name of a built-in function, and not of something in the paper that happens to be called the same?"""
    return m[1] in FUNCS and expr[m.end():].lstrip()[:1] == "("


class _Typed(Exception):
    """There is a unit in it, so it is computed with units."""


def evaluate(expr: str, tables: Dict[str, Any]):
    """Returns the value and the expression with every table access replaced by its number.

    If there are units, the value is a Q, which knows its own. What rests on a program that has not been run raises
    NotRun, but not before its units have been looked at."""
    expr = spell(bare(expr))
    if isinstance(tables, Env):
        from .define import DefineError
        tables.calc = None
        try:
            expr = tables.paper.plain(expr)
        except DefineError as e:
            raise ValueProblem(e.msg)
    try:
        return compute(expr, tables, False, False)
    except _Typed:
        return compute(expr, tables, True, False)
    except NotRun:
        try:
            compute(expr, tables, True, True)
        except UnitProblem:
            raise
        except Exception:  # the stand-ins have no real values, so nothing else means anything
            pass
        raise


def compute(expr: str, tables: Dict[str, Any], typed: bool, dry: bool):
    names: Dict[str, str] = {}
    paper = tables.paper if isinstance(tables, Env) else None
    units: Units = paper.units if paper else COMMON
    said = paper.unit_said if paper else lambda name, path: None
    calc = Calc()
    if isinstance(tables, Env) and typed:
        tables.calc = calc

    def hide(m):
        if not m[1] or called(expr, m) or m[1] in ("and", "or", "not", "if", "else", "for", "in") or m[1] not in tables and not m[2]:
            return m[0]
        return names.setdefault(m[1], f"T{len(names)}_") + (m[2] or "")

    code = " ".join(WORDS.sub(hide, expr).split("\n")).strip()
    raw = code.encode("utf-8")
    back = {v: k for k, v in names.items()}
    named = lambda text: re.sub(r'\bto\((\d[\d.eE+-]*), "([^"]*)"\)', r"\1[\2]", re.sub(r"\bT\d+_", lambda m: back.get(m[0], m[0]), text))
    show = lambda v: v.name if isinstance(v, (Table, Output)) else str(v) if isinstance(v, Q) else f"{v:g}" if isinstance(v, float) else "[" + ", ".join(show(x) for x in v) + "]" if isinstance(v, list) else repr(v)
    seen, differ, local = {}, [], {}
    try:
        tree = ast.parse(code, mode="eval").body
    except SyntaxError:
        raise ValueProblem("this is not a valid expression")

    def words_of(n) -> str:
        text = named(raw[n.col_offset:n.end_col_offset].decode("utf-8"))
        return text if len(text) <= 60 else text[:57] + "..."

    def note(n, text: str) -> None:
        seen[n.col_offset, n.end_col_offset] = text

    def source(name: str):
        if name not in tables:
            raise ValueProblem(f"{name} is not a table or a program in this paper")
        got = tables[name]
        if isinstance(got, Pending):
            if dry:
                return Dry(name)
            raise NotRun(got.note)
        return got if isinstance(got, (Output, Table)) else Table(name, got)

    def units_in(v) -> bool:
        return isinstance(v, list) and any(units_in(x) for x in v) or isinstance(v, Q) and isinstance(v.unit, Unit)

    def signed(v, n):
        """Values without a unit remember where they come from."""
        for x in v if isinstance(v, list) else [v]:
            if isinstance(x, Q) and x.unit is None:
                x.source = words_of(n)
        return v

    def with_units(op, a, b, ta: str, tb: str):
        a, b = lift(a), lift(b)
        if op in (ast.Add, ast.Sub):
            return calc.add(a, b, 1 if op is ast.Add else -1, ta, tb)
        if op in (ast.Mult, ast.Div):
            return calc.multiply(a, b, 1 if op is ast.Mult else -1, ta, tb)
        return calc.power(a, b, ta, tb)

    def compare(op, a, b, na, nb) -> bool:
        if not (typed and isinstance(a, (int, float)) and isinstance(b, (int, float))) or isinstance(a, bool) or isinstance(b, bool):
            return COMPARE[type(op)](a, b)
        x, y = lift(a), lift(b)
        for v, other, n in ((x, y, na), (y, x, nb)):
            if v.unit is BARE and isinstance(other.unit, Unit) and other.unit.atoms and v and isinstance(n.operand if isinstance(n, ast.UnaryOp) else n, ast.Constant):
                note(n, str(q(v, other.unit)))
                if other.made:
                    calc.guess[words_of(n)] = str(other.unit)
        x, y, _ = calc.meet(x, y, "compared", words_of(na), words_of(nb))
        plain = lambda v: float(v)
        if isinstance(op, (ast.Eq, ast.NotEq)):
            places = [v.places for v in (x, y) if v.places is not None]
            same = equal(printed(x, places), plain(y)) if places else math.isclose(plain(x), plain(y), rel_tol=1e-9, abs_tol=1e-12)
            return same == isinstance(op, ast.Eq)
        if not math.isclose(plain(x), plain(y), rel_tol=1e-12):
            return COMPARE[type(op)](plain(x), plain(y))
        return isinstance(op, (ast.LtE, ast.GtE))  # 0.3 s and 300 ms are the same

    def printed(x, places):
        out = Printed(float(x))
        out.places = min(places)
        return out

    def call(name: str, args: list, n):
        many = [x for a in args for x in (a if isinstance(a, list) else [a])]
        if name == "len" and units_in(many):
            return q(len(*args), Unit({}, units))
        if name in ("len", "any", "all") or any(isinstance(x, str) for x in many):
            return FUNCS[name](*args)
        first = lift(args[0]) if args and not isinstance(args[0], list) else None
        t = words_of(n.args[0]) if n.args else ""
        if first is None and name in ("abs", "round", "sqrt", "log", "exp"):
            return FUNCS[name](*args)  # these take one number, not a column; Python says so
        if name == "abs":
            return q(abs(float(first)), first.unit, source=first.source)
        if name == "round":
            return q(round(float(first), int(args[1]) if len(args) > 1 else 0), first.unit, source=first.source)
        if name == "sqrt":
            return calc.power(first, q(.5), t, "1/2")
        if name in ("log", "exp"):
            base = [float(x) for x in args[1:]]
            x = calc.pure(first, t, f"the argument of {name}")
            return q(FUNCS[name](float(x), *base), x.unit, source=x.source)  # known to have no unit, if x is
        xs = calc.together([lift(x) for x in many], "put together")
        unit, where = (xs[0].unit, xs[0].source) if xs else (BARE, "")
        if name == "sum" and isinstance(unit, Unit) and unit.zero:
            raise UnitProblem(f"{t} are temperatures in {unit}, which cannot be added", "take the mean")
        value = FUNCS[name]([float(x) for x in xs])
        return q(value, unit.difference() if name == "std" and isinstance(unit, Unit) else unit, source=where)

    def go(n):
        if isinstance(n, ast.Name) and n.id in local:
            return local[n.id]
        if isinstance(n, ast.Name) and n.id in ("true", "false"):
            return n.id == "true"
        if isinstance(n, (ast.Tuple, ast.List)):
            return [go(x) for x in n.elts]
        if isinstance(n, ast.IfExp):
            if dry:
                go(n.test), go(n.orelse)
                return go(n.body)
            return go(n.body) if go(n.test) else go(n.orelse)
        if isinstance(n, (ast.GeneratorExp, ast.ListComp)) and len(n.generators) == 1 and isinstance(n.generators[0].target, ast.Name):
            g, out = n.generators[0], []
            items = go(g.iter)
            if not isinstance(items, list):
                raise ValueProblem("for ... in needs a list, such as (\"a\", \"b\") or a column of a table")
            for x in items:
                local[g.target.id] = x
                if all(go(c) for c in g.ifs):
                    out.append(go(n.elt))
            local.pop(g.target.id, None)
            return out
        if isinstance(n, ast.Name) and n.id in back:
            note(n, back[n.id])
            return source(back[n.id])
        if isinstance(n, ast.Constant) and isinstance(n.value, (int, float, str)):
            return n.value
        if isinstance(n, ast.Subscript) and isinstance(n.value, ast.Name) and n.value.id in back:
            name = back[n.value.id]
            got = source(name)
            key = getattr(n.slice, "value", n.slice) if type(n.slice).__name__ == "Index" else n.slice
            key = tuple(go(x) for x in key.elts) if isinstance(key, ast.Tuple) else go(key)
            if isinstance(key, tuple) and len(key) != 2 and isinstance(got, Table):
                raise ValueProblem("write a cell as table[\"row\", \"column\"]")
            out = signed(got.measured(key, units, said), n)
            if not typed:
                if units_in(out):
                    raise _Typed()
                out = got.get(key)
            if not local:
                note(n, show(out))
            return out
        if isinstance(n, ast.UnaryOp) and isinstance(n.op, (ast.USub, ast.UAdd, ast.Not)):
            v = go(n.operand)
            if isinstance(v, Q) and isinstance(n.op, ast.USub):
                return q(-float(v), v.unit, source=v.source)
            return not v if isinstance(n.op, ast.Not) else -v if isinstance(n.op, ast.USub) else v
        if isinstance(n, ast.BinOp) and type(n.op) in BINARY:
            a, b = go(n.left), go(n.right)
            if isinstance(n.op, ast.Pow) and abs(b) > 100:
                raise ValueProblem("exponent is too large")
            if typed and all(isinstance(x, (int, float)) for x in (a, b)):
                return with_units(type(n.op), a, b, words_of(n.left), words_of(n.right))
            return BINARY[type(n.op)](a, b)
        if isinstance(n, ast.BoolOp):
            vals = [go(v) for v in n.values]
            return all(vals) if isinstance(n.op, ast.And) else any(vals)
        if isinstance(n, ast.Compare) and all(type(o) in COMPARE for o in n.ops):
            parts = [n.left, *n.comparators]
            vals = [go(x) for x in parts]
            if any(isinstance(v, (Table, Output)) for v in vals):
                a, b = (vals + [None])[:2]
                if len(vals) != 2 or not isinstance(n.ops[0], ast.Eq) or not (isinstance(a, Table) or isinstance(b, Table)) or not all(isinstance(v, (Table, Output)) for v in vals):
                    raise ValueProblem("a whole table can only be compared with == to the results of a program; otherwise name a cell")
                differ.extend(mismatches(a, b, units, said) if isinstance(a, Table) else mismatches(b, a, units, said))
                return not differ
            return all([compare(o, a, b, x, y) for o, a, b, x, y in zip(n.ops, vals, vals[1:], parts, parts[1:])] if typed else (COMPARE[type(o)](a, b) for o, a, b in zip(n.ops, vals, vals[1:])))
        if isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and n.func.id in FUNCS and not n.keywords:
            if n.func.id == "to":
                if len(n.args) != 2 or not isinstance(n.args[1], ast.Constant) or not isinstance(n.args[1].value, str):
                    raise ValueProblem("to() takes a value and a unit in quotes, for example  to(stats[\"time\"], \"min\")")
                if not typed:
                    raise _Typed()
                unit, x = units.read(n.args[1].value), go(n.args[0])
                out = [calc.to(lift(v), unit, words_of(n.args[0])) for v in x] if isinstance(x, list) else calc.to(lift(x), unit, words_of(n.args[0]))
                if not local:
                    note(n, show(out))
                return out
            args = [go(a) for a in n.args]
            return call(n.func.id, args, n) if typed else FUNCS[n.func.id](*args)
        raise ValueProblem("only table cells, results of programs, numbers, + - * / **, comparisons, and/or/not, x if a else b, and " + ", ".join(sorted(FUNCS)) + " can be used")

    try:
        value = go(tree)
    except (TypeError, ZeroDivisionError, ValueError, OverflowError) as e:
        raise ValueProblem(f"cannot be computed: {e}")
    if differ:
        return False, "; ".join(differ[:4]) + (f"; and {len(differ) - 4} more" if len(differ) > 4 else "")
    if isinstance(value, Output):
        value = bool(value.values) if "[" in value.name else True  # a bare program: it ran without an error
    if isinstance(value, Q) and value.unit is BARE:
        value = float(value)
    shown, end = "", 0
    for (a, b), text in sorted(seen.items(), key=lambda x: (x[0][0], -x[0][1])):
        if a >= end:
            shown, end = shown + raw[end:a].decode("utf-8") + text, b
    return value, named(shown + raw[end:].decode("utf-8"))


def corrected(value, printed: str) -> str:
    """The printed text with the computed number, at the same precision."""
    m = NUMBER.search(printed)
    if not m or isinstance(value, bool) or not isinstance(value, (int, float)):
        return ""
    places = len(m[0].split(".")[1]) if "." in m[0] and "e" not in m[0].lower() else 0
    try:
        return printed[:m.start()] + f"{value:.{places}f}" + printed[m.end():]
    except OverflowError:
        return ""


def agrees(value, printed: str) -> bool:
    """Is the number printed in the prose the computed one, at the precision it is printed with?"""
    got = number(plain_cell(printed))
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not isinstance(got, float):
        return False
    digits = NUMBER.search(plain_cell(printed))[0]
    places = len(digits.split(".")[1]) if "." in digits and "e" not in digits.lower() else 0
    try:
        return abs(value - got) <= 0.5 * 10 ** -places + 1e-9
    except OverflowError:  # a whole number beyond what a float can hold
        return False


def in_text(value, printed: str, after: str, units: Units) -> Tuple[bool, Any, str, str]:
    """Does the printed number, with the unit that follows it, say what was computed?

    Also returns the value in the unit of the text, and that unit to put behind the printed number and the value."""
    m = NUMBER.search(plain_cell(printed))
    rest = plain_cell(printed)[m.end():] if m else ""
    said, sure = units.in_prose(rest) if rest.strip() else units.in_prose(after)
    unit = value.unit if isinstance(value, Q) and isinstance(value.unit, Unit) else None
    if not said or not unit or not m:
        return agrees(value, printed), float(value) if unit else value, "", f" {unit}" if unit and unit.atoms and not said else ""
    if not said.like(unit):
        if sure:
            raise UnitProblem(f"the text says {m[0]} {said}, but this is " + (f"in {unit}" if unit.atoms else "a number without a unit"))
        return agrees(value, printed), float(value), "", f" {unit}" if unit.atoms else ""
    ways = [convert(value, unit, said)]
    if bool(unit.zero) != bool(said.zero):  # a difference of temperatures, printed in degrees
        ways.append(float(value) * unit.factor / said.factor)
    if not unit.atoms and "%" in said.atoms:  # 100 * a / b
        ways.append(float(value))
    best = min(ways, key=lambda x: abs(x - number(m[0])))
    return agrees(best, printed), best, "" if rest.strip() else f" {said}", f" {said}"

"""The formulas of the text: is every symbol explained, and do both sides have the same unit?

    unit $v$: m/s          in a logic block says what a symbol is measured in
    unit $k$, $b$: kg/s

LaTeX says how a formula looks, not what it means, so reading one is partly guessing. Where a reading is ambiguous, as in
a/bc or x(t + s), every reading is tried and one that fits is enough. A formula that cannot be read is left alone.
"""
from __future__ import annotations

import re
from dataclasses import dataclass
from fractions import Fraction
from typing import Dict, FrozenSet, List, Optional, Set, Tuple

from .tex import EQUATIONS, group, mask
from .units import Unit, Units

DISPLAY = re.compile(rf"\\begin\s*\{{({'|'.join(sorted(EQUATIONS))})(\*?)\}}(?:\s*\{{\d+\}})?([\s\S]*?)\\end\s*\{{\1\2\}}|(?<!\\)\\\[([\s\S]*?)(?<!\\)\\\]|(?<!\\)\$\$([\s\S]*?)\$\$")
INLINE = re.compile(r"(?<![\\$])\$((?:[^$\\]|\\[\s\S])+?)\$|(?<!\\)\\\(([\s\S]*?)(?<!\\)\\\)")
TOKEN = re.compile(r"\\[a-zA-Z]+\*?|\\\\(?:\s*\[[^\]]*\])?|\\[\s\S]|\d+(?:\.\d+)?|\.\d+|\s+|[\s\S]")
GREEK = set("alpha beta gamma delta epsilon varepsilon zeta eta theta vartheta iota kappa lambda mu nu xi rho varrho sigma varsigma tau upsilon phi varphi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega ell hbar imath jmath Re Im wp".split())
FN = set("sin cos tan cot sec csc sinh cosh tanh coth arcsin arccos arctan exp log ln lg erf erfc sgn sign sinc".split())
SAME = {"min", "max", "inf", "sup", "lim", "liminf", "limsup", "argmin", "argmax", "Re", "Im"}
ACCENT = {"hat", "bar", "vec", "tilde", "overline", "widehat", "widetilde", "mathbf", "boldsymbol", "bm", "mathcal", "mathbb", "mathit", "mathsf", "mathfrak", "mathscr", "check", "breve", "underline", "acute", "grave"}
ROMAN = {"mathrm", "text", "textrm", "textnormal", "rm", "operatorname", "mbox", "textit"}
EQUAL = {"=", "\\approx", "\\simeq", "\\equiv", "\\cong", "\\le", "\\leq", "\\leqslant", "\\ge", "\\geq", "\\geqslant", "<", ">", "\\lt", "\\gt", "\\ll", "\\gg", "\\ne", "\\neq", "\\lesssim", "\\gtrsim", "\\coloneqq", "\\triangleq", "\\doteq"}
LOOSE = {"\\propto", "\\sim", "\\to", "\\rightarrow", "\\Rightarrow", "\\Leftrightarrow", "\\iff", "\\implies", "\\in", "\\notin", "\\mapsto", "\\subset", "\\subseteq", "\\longrightarrow", "\\leftarrow", "\\leftrightarrow", ":", "\\mid", "\\perp", "\\parallel", "\\forall", "\\exists", "\\land", "\\lor"}
SPACE = {"\\,", "\\;", "\\:", "\\!", "\\ ", "\\>", "~", "\\displaystyle", "\\textstyle", "\\nonumber", "\\notag", "\\limits", "\\nolimits", "\\hfill", "\\big", "\\Big", "\\bigg", "\\Bigg", "\\bigl", "\\bigr", "\\Bigl", "\\Bigr", "\\biggl", "\\biggr", "\\left", "\\right", "\\middle", "\\mathstrut", "\\allowdisplaybreaks"}
OPEN = {"(": ")", "[": "]", "\\{": "\\}", "\\lbrace": "\\rbrace", "\\langle": "\\rangle", "\\lfloor": "\\rfloor", "\\lceil": "\\rceil", "\\lvert": "\\rvert", "\\lVert": "\\rVert"}
SHUT = set(OPEN.values()) | {"}"}
PLUS, TIMES = {"+", "-", "−", "\\pm", "\\mp"}, {"\\cdot", "\\times", "*", "\\ast"}
CONSTANT = {"\\pi", "\\infty", "e", "i", "\\hbar", "k_B", "k_{B}", "\\mathrm{e}", "\\mathrm{i}", "\\emptyset"}
INDEX = re.compile(r"\d+|[ijklmnt]|max|min|\d*[ijklmnt](?:[+\-,]\d+)?")

Dims = FrozenSet[Tuple[str, Fraction]]
PLAIN: Dims = frozenset()
Kinds = Optional[FrozenSet[Dims]]      # every unit a reading allows; None is unknown


class Unread(Exception):
    pass


class Clash(Exception):
    def __init__(self, msg: str, at: int):
        super().__init__(msg)
        self.at = at


@dataclass
class T:
    text: str
    at: int
    end: int


@dataclass
class X:
    """A part of a formula."""
    kind: str                       # num sym unit mul div add pow fn same d deriv any call
    at: int
    end: int
    name: str = ""
    kids: Tuple["X", ...] = ()
    value: Optional[Fraction] = None
    ops: Tuple[str, ...] = ()


def closed(text: str, at: int) -> int:
    """Behind the brace that closes the one at this place. While it is being typed there is none."""
    k = group(text, at) if at >= 0 else -1
    if k < 0:
        raise Unread("an open brace")
    return k


def tokens(text: str, start: int, end: int) -> List[T]:
    out, k = [], start
    while k < end:
        m = TOKEN.match(text, k, end)
        t = m[0]
        k = m.end()
        if t in ("\\label", "\\tag", "\\tag*", "\\ref", "\\eqref", "\\cite", "\\vspace", "\\hspace", "\\phantom", "\\hphantom", "\\color"):
            at = text.find("{", k, end)
            k = closed(text, at) if at >= 0 else k
        elif t == "\\val":
            b = text.find("{", closed(text, text.find("{", k)))
            k = closed(text, b)
            out += tokens(text, b + 1, k - 1)
        elif t in ("\\begin", "\\end"):
            m2 = re.compile(r"\s*\{(aligned|split|gathered|alignedat)\}(?:\s*\{\d+\})?").match(text, k, end)
            if not m2:
                raise Unread(re.compile(r"\s*\{?\w*\}?").match(text, k, end)[0].strip(" {}") or "this")
            k = m2.end()
        elif t.startswith("\\\\"):
            out.append(T("\\\\", m.start(), k))
        elif not t.isspace() and t not in SPACE:
            out.append(T(t, m.start(), k))
    return out


def rows(ts: List[T]) -> List[List[T]]:
    """Lines of an align, with the ones that only go on joined to the line before."""
    out: List[List[T]] = [[]]
    marks = 0
    for t in ts:
        if t.text == "\\\\":
            out.append([])
            marks = 0
        elif t.text == "&":  # every second one begins another formula, except in  a &=& b
            marks += 1
            if marks % 2 == 0 and out[-1] and out[-1][-1].text not in EQUAL | LOOSE | {","}:
                out[-1].append(T(",", t.at, t.end))
        else:
            out[-1].append(t)
    joined: List[List[T]] = []
    for row in out:
        depth = sum((t.text in OPEN or t.text == "{") - (t.text in SHUT) for t in joined[-1]) if joined else 0
        if row and joined and joined[-1] and (row[0].text in PLUS | TIMES | {"/"} or joined[-1][-1].text in PLUS | TIMES | EQUAL or depth > 0):
            joined[-1] += row
        elif row:
            joined.append(row)
    return joined


class Reader:
    def __init__(self, source: str, ts: List[T], known: Set[str]):
        self.source, self.ts, self.i, self.known = source, ts, 0, known
        self.bound: Set[str] = set()

    def peek(self) -> str:
        return self.ts[self.i].text if self.i < len(self.ts) else ""

    def take(self) -> T:
        if self.i >= len(self.ts):
            raise Unread("the end of the formula")
        self.i += 1
        return self.ts[self.i - 1]

    def last(self) -> int:
        return self.ts[self.i - 1].end

    # ---- statements ----
    def chains(self) -> List[List[Tuple[str, Optional[X]]]]:
        """a = b < c, d = e becomes [[("", a), ("=", b), ("<", c)], [("", d), ("=", e)]]"""
        out: List[List[Tuple[str, Optional[X]]]] = [[]]
        op = ""
        while self.i < len(self.ts):
            t = self.peek()
            if t in (",", ";", ".", "\\quad", "\\qquad") or t in ROMAN_T and self.prose():
                if t in (",", ";", ".", "\\quad", "\\qquad"):
                    self.take()
                if out[-1]:
                    out.append([])
                op = ""
            elif t == ":" and self.i + 1 < len(self.ts) and self.ts[self.i + 1].text == "=":
                self.take()
            elif t in EQUAL or t in LOOSE:
                op = self.take().text
                if not out[-1]:
                    out[-1].append(("", None))
            else:
                out[-1].append((op, self.sum()))
                op = "?"  # two expressions with nothing between them cannot happen: sum() reads on until it meets an operator
        return [c for c in out if c]

    def prose(self) -> bool:
        """\\text{ for } between two statements; skipped if it is one."""
        k = self.i + 1
        if k >= len(self.ts) or self.ts[k].text != "{":
            return False
        word = self.word(k)
        if self.ts[self.i].text in ("\\text", "\\textrm", "\\mbox", "\\textnormal") and (word != word.strip() or word.strip().lower() in ("for", "if", "where", "with", "and", "or", "otherwise", "when", "as", "so that", "such that")):
            self.i = self.closing(k) + 1
            return True
        return False

    def closing(self, k: int) -> int:
        depth = 0
        for j in range(k, len(self.ts)):
            depth += (self.ts[j].text == "{") - (self.ts[j].text == "}")
            if depth == 0:
                return j
        raise Unread("an open brace")

    def word(self, k: int) -> str:
        j = self.closing(k)
        return self.source[self.ts[k].end:self.ts[j].at]

    # ---- expressions ----
    def sum(self) -> X:
        a, kids, ops = self.i, [], []
        op = "+"
        if self.peek() in PLUS:
            op = self.take().text
        while True:
            kids.append(self.product())
            ops.append(op)
            if self.peek() not in PLUS:
                break
            op = self.take().text
        if len(kids) == 1 and ops == ["+"]:
            return kids[0]
        if len(kids) == 1:
            return X("mul", self.ts[a].at, self.last(), kids=(kids[0],), value=-kids[0].value if kids[0].value is not None else None)
        return X("add", self.ts[a].at, self.last(), kids=tuple(kids), ops=tuple(ops))

    def starts(self) -> bool:
        t = self.peek()
        return bool(t) and t not in PLUS | TIMES | EQUAL | LOOSE | SHUT | {",", ";", ".", "/", "|", "\\|", "!", "'", "^", "_", "\\quad", "\\qquad", "\\over", "\\div"} and not (t in ROMAN_T and self.is_prose())

    def is_prose(self) -> bool:
        i = self.i
        got = self.prose()
        self.i = i
        return got

    def product(self) -> X:
        a = self.i
        out, slash = self.factor(), False
        while True:
            t = self.peek()
            if t in TIMES:
                self.take()
                x = self.factor()
                out, slash = X("mul", self.ts[a].at, self.last(), kids=(out, x)), False
            elif t in ("/", "\\div"):
                self.take()
                x = self.factor()
                out = X("div", self.ts[a].at, self.last(), kids=(out, x), value=out.value / x.value if out.value is not None and x.value else None)
                slash = x.kind != "num"
            elif self.starts():
                x = self.factor()
                if slash and out.kind == "div":  # a/bc: (a/b)c or a/(bc)
                    out = X("div", self.ts[a].at, self.last(), kids=(out.kids[0], X("mul", out.kids[1].at, self.last(), kids=(out.kids[1], x))), ops=("?",))
                else:
                    out = X("mul", self.ts[a].at, self.last(), kids=(out, x))
            else:
                return out

    def argument(self) -> X:
        """{...}, or the next token."""
        if self.peek() == "{":
            self.take()
            if self.peek() == "}":
                self.take()
                return X("any", self.last(), self.last())
            x = self.sum()
            if self.peek() != "}":
                raise Unread(self.peek() or "an open brace")
            self.take()
            return x
        t = self.peek()
        if re.fullmatch(r"\d{2,}", t):  # x^12 is x^1 2, as LaTeX sees it
            k = self.ts[self.i]
            self.ts[self.i:self.i + 1] = [T(c, k.at + j, k.at + j + 1) for j, c in enumerate(t)]
        return self.atom()

    def script(self) -> str:
        """The tokens of an index, as a name."""
        if self.peek() != "{":
            t = self.take().text
            if t in ROMAN_T or t[1:] in ACCENT:
                return self.script()
            return t
        k = self.closing(self.i)
        got = "".join(t.text for t in self.ts[self.i + 1:k] if t.text not in ROMAN_T | {"{", "}"})
        self.i = k + 1
        return got

    def factor(self) -> X:
        a = self.i
        x = self.atom()
        while self.peek() in ("^", "_", "'", "!"):
            t = self.take().text
            if t in ("'", "!"):
                if x.kind == "sym" and t == "'":
                    x = X("sym", x.at, self.last(), x.name + "'")
                continue
            if t == "_":
                sub = self.script()
                if x.kind == "sym":
                    x = X("sym", x.at, self.last(), f"{x.name}_{{{sub}}}" if len(sub) > 1 else f"{x.name}_{sub}")
                continue
            mark = self.peek()
            inner = self.word(self.i).strip() if mark == "{" else mark
            if inner in ("*", "\\ast", "\\dagger", "\\prime", "+", "-", "\\top", "\\mathsf{T}", "\\mathrm{T}", "\\intercal", "\\circ", "\\star", "\\pm") or re.fullmatch(r"\([^()]*\)", inner):
                self.script()
                if inner == "\\circ":
                    x = X("mul", x.at, self.last(), kids=(x,))
                elif x.kind == "sym":
                    x = X("sym", x.at, self.last(), f"{x.name}^{inner}")
                continue
            p = self.argument()
            x = X("pow", self.ts[a].at, self.last(), kids=(x, p), value=x.value ** int(p.value) if x.value and p.value is not None and p.value.denominator == 1 and abs(p.value) < 9 else None)
        if x.kind == "sym" and self.peek() == "(":
            i = self.i
            try:
                self.take()
                args = [self.sum()]
                while self.peek() in (",", ";"):
                    self.take()
                    args.append(self.sum())
                if self.peek() != ")":
                    raise Unread(self.peek())
                self.take()
                return X("call", x.at, self.last(), kids=(x, *args))
            except Unread:  # P(A | B): what is inside does not matter for the unit
                self.i, depth = i, 0
                while True:
                    t = self.take().text
                    depth += (t == "(") - (t == ")")
                    if depth == 0:
                        return X("call", x.at, self.last(), kids=(x, X("any", x.at, x.at), X("any", x.at, x.at)))
        return x

    def atom(self) -> X:
        t = self.take()
        s, w = t.text, t.text[1:]
        make = lambda kind, name="", kids=(), **k: X(kind, t.at, self.last(), name, tuple(kids), **k)
        if re.match(r"[\d.]", s):
            if s == ".":
                raise Unread(s)
            num = make("num", value=Fraction(s if s[0] != "." else "0" + s))
            nxt = self.peek()
            if nxt in ROMAN_T and self.i + 1 < len(self.ts) and self.ts[self.i + 1].text == "{":  # 9.8\,\mathrm{m/s^2}
                got = Units().try_read(self.word(self.i + 1))
                if got is not None and got.atoms:
                    k = self.closing(self.i + 1)
                    name = self.word(self.i + 1)
                    self.i = k + 1
                    return X("unit", t.at, self.last(), name)
            return num
        if s in ("\\SI", "\\qty", "\\unit", "\\si"):
            if s in ("\\SI", "\\qty"):
                self.i = self.closing(self.i) + 1
            name = self.word(self.i)
            self.i = self.closing(self.i) + 1
            return X("unit", t.at, self.last(), name)
        if s == "{":
            self.i -= 1
            x = self.argument()
            return x
        if s in OPEN or s in ("|", "\\|", "\\Vert", "\\vert"):
            close = OPEN.get(s, s)
            x = self.sum()
            while self.peek() in (",", ";"):
                self.take()
                self.sum()
                x = make("any")
            if self.peek() != close and not (s in "([" and self.peek() in (")", "]")):
                raise Unread(self.peek() or s)
            self.take()
            return X("same", t.at, self.last(), kids=(x,))
        if s in ("\\frac", "\\dfrac", "\\tfrac", "\\cfrac"):
            a, b = self.over(), self.over()
            return make("div", kids=(a, b), value=a.value / b.value if a.value is not None and b.value else None)
        if s == "\\sqrt":
            n = Fraction(2)
            if self.peek() == "[":
                self.take()
                k = self.sum()
                if k.value is None or self.take().text != "]":
                    raise Unread("this root")
                n = k.value
            x = self.argument()
            return make("pow", kids=(x, X("num", t.at, t.at, value=1 / n)))
        if w in FN and s[0] == "\\" or s in ("\\operatorname", "\\mathrm") and self.peek() == "{" and self.word(self.i).strip() in FN:
            name = w
            if s in ("\\operatorname", "\\mathrm"):
                name = self.script()
            p = None
            while self.peek() in ("^", "_"):
                p = self.take().text
                self.argument()
            return make("fn", name, (self.operand(),))
        if s[0] == "\\" and w in SAME and w not in ("Re", "Im"):
            if self.peek() == "_":
                self.take()
                self.binding()
            return make("same", kids=(self.operand(),))
        if s in ("\\sum", "\\int", "\\iint", "\\iiint", "\\oint", "\\prod"):
            while self.peek() in ("_", "^"):
                if self.take().text == "_" and s in ("\\sum", "\\prod"):
                    self.binding()
                else:
                    self.argument()
            return make("any") if s == "\\prod" else make("num", s, value=None)
        if s in ("\\dot", "\\ddot"):
            x = self.argument()
            return make("dot", kids=(x,), value=None, ops=(s,))
        if s[0] == "\\" and w in ACCENT:
            x = self.argument()
            return X("sym", t.at, self.last(), f"{s}{{{x.name}}}") if x.kind == "sym" else X("same", t.at, self.last(), kids=(x,))
        if s == "\\partial" or s == "\\mathrm" and self.peek() == "{" and self.word(self.i).strip() == "d" or s == "d" and "d" not in self.known and (self.peek() in ("^",) or self.letter()):
            if s == "\\mathrm":
                self.script()
            return self.differential(t)
        if s in ("\\Delta", "\\delta") and s not in self.known and self.letter():
            x = self.factor()
            return X("same", t.at, self.last(), kids=(x,))
        if s in ("\\infty", "\\nabla"):
            return make("any")
        if s == "\\pi":
            return make("num", s)
        if s in ROMAN_T:
            name = self.script()
            return X("sym", t.at, self.last(), f"\\mathrm{{{name}}}")
        if s in ("\\dots", "\\ldots", "\\cdots", "\\vdots"):
            return make("any")
        if s == "\\%":
            return make("num", value=Fraction(1, 100))
        if s[0] == "\\" and w in GREEK or re.fullmatch(r"[^\W\d_]", s):
            return X("sym", t.at, self.last(), s)
        raise Unread(s)

    def letter(self) -> bool:
        t = self.peek()
        return bool(re.fullmatch(r"[^\W\d_]", t)) or t[:1] == "\\" and (t[1:] in GREEK or t[1:] in ACCENT)

    def over(self) -> X:
        """The numerator or denominator of a fraction. A lone d is the operator of a derivative."""
        k = self.closing(self.i) if self.peek() == "{" else self.i
        if k > self.i and re.fullmatch(r"\s*(?:d|\\partial|\\mathrm\s*\{d\})\s*(?:\^\s*(?:\w|\{\w+\}))?\s*", self.source[self.ts[self.i].end:self.ts[k].at]) and "d" not in self.known:
            a = self.ts[self.i].at
            self.i = k + 1
            return X("num", a, self.last(), "\\partial")
        return self.argument()

    def differential(self, t: T) -> X:
        if self.peek() == "^":
            self.take()
            self.argument()
        if not self.letter():
            return X("num", t.at, self.last(), "\\partial")
        x = self.factor()
        return X("d", t.at, self.last(), kids=(x,))

    def binding(self) -> None:
        """The index under a sum belongs to the sum."""
        if self.peek() == "{":
            k = self.closing(self.i)
            inside = self.ts[self.i + 1:k]
            self.i = k + 1
        else:
            inside = [self.take()]
        self.bound |= {x.text for x in inside if re.fullmatch(r"[^\W\d_]", x.text) or x.text[1:] in GREEK}

    def operand(self) -> X:
        """What a function is applied to: a bracket, or everything up to the next sign."""
        if self.peek() in OPEN or self.peek() == "{":
            return self.factor()
        a = self.i
        if not self.starts():
            raise Unread(self.peek() or "a function of nothing")
        x = self.factor()
        while self.starts() and not (self.peek()[1:] in FN | SAME or self.peek() in OPEN):
            more = self.factor()
            x = X("mul", self.ts[a].at, self.last(), kids=(x, more))
        return x


ROMAN_T = {"\\" + x for x in ROMAN}


# ---- symbols ----
def canon(name: str) -> str:
    """One spelling for v_t, v_{t} and v_{\\mathrm{t}}."""
    t = re.sub(r"\s+", "", name)
    t = re.sub(r"\\(?:mathrm|text\w*|rm|mathit|operatorname)\{([^{}]*)\}", r"{\1}", t) if "_" in t else t
    t = re.sub(r"_\{+([^{}]*)\}+", lambda m: f"_{{{m[1]}}}" if len(m[1]) > 1 else f"_{m[1]}", t)
    return t


def base(name: str) -> List[str]:
    """Names whose unit this symbol shares if it has none of its own: x_i and \\hat{x} are measured like x."""
    out, now = [name], name
    while True:
        m = re.fullmatch(r"(.+?)(?:'|\^(?:\*|\\ast|\\prime|\+|-|\\star|\\dagger|\\top|\([^()]*\)))", now) or re.fullmatch(r"\\(?:hat|bar|vec|tilde|overline|widehat|widetilde|mathbf|boldsymbol|bm)\{(.+)\}", now)
        s = re.fullmatch(r"(.+)_(?:\{([^{}]*)\}|(.))", now)
        if m:
            now = m[1]
        elif s and INDEX.fullmatch(s[2] or s[3]):
            now = s[1]
        else:
            return out
        out.append(now)


def walk(x: Optional[X]):
    if x is not None:
        yield x
        for k in x.kids:
            yield from walk(k)


def symbols(x: Optional[X]) -> List[X]:
    return [y for y in walk(x) if y.kind == "sym"]


# ---- units ----
def times(a: Kinds, b: Kinds, sign: int = 1) -> Kinds:
    if a is None or b is None:
        return None
    out = set()
    for p in a:
        for q in b:
            d = dict(p)
            for k, v in q:
                d[k] = d.get(k, Fraction(0)) + sign * v
            out.add(frozenset((k, v) for k, v in d.items() if v))
    return frozenset(list(out)[:16])


def power(a: Kinds, n: Fraction) -> Kinds:
    return a and frozenset(frozenset((k, v * n) for k, v in p if v * n) for p in a)


class Measurer:
    def __init__(self, source: str, units: Units, declared: Dict[str, Unit]):
        self.source, self.units, self.declared = source, units, declared
        self.used = False

    def tell(self, a: Kinds) -> str:
        d = min(a, key=lambda p: (len(p), sorted(p)))
        return "in " + str(Unit(dict(sorted(d)), self.units)) if d else "a plain number"

    def text(self, x: X) -> str:
        t = " ".join(self.source[x.at:x.end].split())
        return f"${t}$" if len(t) < 60 else f"${t[:56]}$…"

    def of(self, x: X) -> Kinds:
        k = x.kind
        if k == "num":
            return frozenset([PLAIN])
        if k == "any":
            return None
        if k == "sym":
            u = next((self.declared[b] for b in base(canon(x.name)) if b in self.declared), None)
            if u is None:
                return frozenset([PLAIN]) if x.name in ("e", "i", "\\mathrm{e}", "\\mathrm{i}") else None
            self.used = True
            return frozenset([frozenset(u.dims.items())])
        if k == "unit":
            u = self.units.try_read(x.name)
            return frozenset([frozenset(u.dims.items())]) if u is not None else None
        got = [self.of(y) for y in x.kids]
        if k == "mul":
            out: Kinds = frozenset([PLAIN])
            for g in got:
                out = times(out, g)
            return out
        if k == "div":
            out = times(got[0], got[1], -1)
            if x.ops and x.kids[1].kind == "mul":  # a/bc
                b, c = (self.of(y) for y in x.kids[1].kids)
                more = times(times(got[0], b, -1), c)
                out = None if out is None or more is None else frozenset(out | more)
            return out
        if k in ("same", "d"):
            return got[0]
        if k == "dot":
            return times(got[0], frozenset([frozenset([("s", Fraction(2 if x.ops == ("\\ddot",) else 1))])]), -1)
        if k == "fn":
            if got[0] is not None and PLAIN not in got[0]:
                raise Clash(f"$\\{x.name}$ needs a plain number, but {self.text(x.kids[0])} is {self.tell(got[0])}", x.at)
            return frozenset([PLAIN])
        if k == "pow":
            p = x.kids[1]
            if got[1] is not None and PLAIN not in got[1]:
                raise Clash(f"the exponent {self.text(p)} is {self.tell(got[1])}; it has to be a plain number", p.at)
            n = value(p)
            return power(got[0], n) if n is not None else got[0] if got[0] == frozenset([PLAIN]) else None
        if k == "call":  # v(t) is a speed; m(g + a) is a product
            f, args = got[0], got[1:]
            if len(args) > 1 or f is None:
                return f
            lone = x.kids[1].kind in ("sym", "num")
            both = times(f, args[0])
            return f if lone else None if both is None else frozenset(f | both)
        if k == "add":
            out = None
            first = None
            for y, g in zip(x.kids, got):
                if g is None or y.kind == "num" and y.value == 0:
                    continue
                if out is None:
                    out, first = g, y
                elif not out & g:
                    raise Clash(f"{self.text(first)} is {self.tell(out)} and {self.text(y)} is {self.tell(g)}, so they cannot be added", y.at)
                else:
                    out = out & g
            return out
        return None

    def chain(self, c: List[Tuple[str, Optional[X]]]) -> None:
        """a = b = c: neighbours have to agree."""
        left: Kinds = None
        lx: Optional[X] = None
        for op, x in c:
            g = self.of(x) if x is not None else None
            if x is not None and x.kind == "num" and x.value == 0:
                g = None
            if op in EQUAL and left is not None and g is not None and not left & g:
                raise Clash(f"{self.text(lx)} is {self.tell(left)}, but {self.text(x)} is {self.tell(g)}", x.at)
            if op in LOOSE:
                left = None
            if g is not None:
                left, lx = g if left is None or op not in EQUAL else left & g, x


def value(x: X) -> Optional[Fraction]:
    if x.kind == "num" and x.value is not None:
        return x.value
    if x.kind == "div" and not x.ops:
        a, b = value(x.kids[0]), value(x.kids[1])
        return a / b if a is not None and b else None
    if x.kind == "same":
        return value(x.kids[0])
    if x.kind == "mul" and len(x.kids) == 1:
        a = value(x.kids[0])
        return -a if a is not None else None
    return None


# ---- the paper ----
@dataclass
class Formula:
    start: int
    end: int
    shown: bool                                     # on a line of its own
    chains: Optional[List[List[Tuple[str, Optional[X]]]]]    # None if it cannot be read
    bound: Set[str]
    why: str = ""


def spans(clean: str) -> List[Tuple[int, int, bool]]:
    begin, stop = re.search(r"\\begin\s*\{document\}", clean), next(reversed(list(re.finditer(r"\\end\s*\{document\}", clean))), None)
    a, b = begin.end() if begin else 0, stop.start() if stop else len(clean)
    out = []
    rest = list(clean)
    for m in DISPLAY.finditer(clean, a, b):
        k = 3 if m[3] is not None else 4 if m[4] is not None else 5
        out.append((*m.span(k), True))
        for i in range(m.start(), m.end()):
            if rest[i] != "\n":
                rest[i] = " "
    for m in INLINE.finditer("".join(rest), a, b):
        out.append((*m.span(1 if m[1] is not None else 2), False))
    return sorted(out)


def formulas(clean: str, known: Set[str]) -> List[Formula]:
    out = []
    for a, b, shown in spans(clean):
        bound: Set[str] = set()
        try:
            chains: List[List[Tuple[str, Optional[X]]]] = []
            for row in rows(tokens(clean, a, b)):
                r = Reader(clean, row, known)
                got = r.chains()
                bound |= r.bound
                if got and chains and got[0] and got[0][0] == ("", None):  # &= c goes on from the line above
                    chains[-1] += got[0][1:]
                    got = got[1:]
                chains += got
            out.append(Formula(a, b, shown, chains, bound))
        except (Unread, RecursionError, IndexError) as e:
            out.append(Formula(a, b, shown, None, bound, str(e)))
    return out


def introduced(f: Formula, clean: str) -> Set[str]:
    """The symbols a formula in the running text speaks about: the first one of $v$, $f(x)$, $x, y > 0$ and $0 < a < 1$."""
    out: Set[str] = set()
    if f.chains is None:
        m = re.match(r"\s*(?:\\\w+\s*\{)?\s*(\\[a-zA-Z]+|[^\W\d_])(\s*_\s*(?:\{[^{}]*\}|\w))?", clean[f.start:f.end])
        return {canon(m[1] + (m[2] or "")), canon(m[1])} if m else out
    for c in f.chains:
        for _, x in c:
            if x is None or not symbols(x):
                continue
            got = symbols(x)
            out |= {canon(s.name) for s in (got if x.kind in ("call", "d") else got[:1])}
            break
    return out


def unexplained(fs: List[Formula], clean: str, more: Set[str]) -> List[Tuple[Formula, List[str]]]:
    """Symbols of the displayed formulas that the text never speaks about, each at its first use."""
    said = set(more) | {canon(c) for c in CONSTANT}
    for f in fs:
        if not f.shown:
            said |= introduced(f, clean)
        for c in f.chains or []:
            if f.shown and len(c) > 1 and c[1][0] in EQUAL and c[0][1] is not None:  # v = ... defines v, f(x) = ... defines f
                x = c[0][1]
                x = x.kids[0] if x.kind in ("call", "same", "dot", "pow") else x
                if x.kind == "sym":
                    said.add(canon(x.name))
    roots = {b for s in said for b in base(s)[-1:]} | said
    out = []
    for f in fs:
        if not f.shown or f.chains is None:
            continue
        lost: List[str] = []
        parts = [x for c in f.chains for _, x in c]
        free = {canon(y.kids[0].name) for x in parts for y in walk(x) if y.kind == "d" and y.kids[0].kind == "sym"} if any("\\int" in y.name or "int" in y.name for x in parts for y in walk(x) if y.kind == "num") else set()
        for x in parts:
            for s in symbols(x):
                name = canon(s.name)
                if name in f.bound or name in free or name in lost or name.startswith("\\mathrm{") and "_" not in name and len(name) > 10:
                    continue
                if not any(b in roots for b in [*base(name), re.sub(r"_(?:\{[^{}]*\}|.)$", "", name)]):
                    lost.append(name)
        if lost:
            roots |= set(lost)
            out.append((f, lost))
    return out


@dataclass
class Finding:
    code: str
    start: int
    msg: str
    note: str = ""


def reported(c: List[Tuple[str, Optional[X]]]) -> bool:
    """t(38) = 2.1 and p < .05 are results of a test, even where t is a time and p a pressure."""
    x = c[0][1]
    if len(c) != 2 or x is None or c[1][1] is None or value(c[1][1]) is None:
        return False
    if x.kind == "call":
        return x.kids[0].kind == "sym" and x.kids[0].name in ("t", "F", "r", "z", "\\chi") and all(value(k) is not None for k in x.kids[1:])
    return x.kind == "sym" and x.name in ("p", "P") and 0 <= value(c[1][1]) <= 1


def of_paper(text: str, units: Units, declared: Dict[str, Unit]) -> List[Finding]:
    clean = mask(text)
    if "$" not in clean and "\\[" not in clean and "\\(" not in clean and not DISPLAY.search(clean):
        return []
    known = {k for k in declared} | {canon(m[1]) for m in re.finditer(r"(?<![\\$])\$\s*(d|\\delta|\\Delta)\s*\$", clean)}
    fs = formulas(clean, known)
    out = []
    for f, lost in unexplained(fs, clean, set(declared)):
        names = [f"${x}$" for x in lost[:6]] + ([f"{len(lost) - 6} more symbols"] if len(lost) > 6 else [])
        out.append(Finding("symbol", f.start, f"{names[0] if len(names) == 1 else ', '.join(names[:-1]) + ' and ' + names[-1]} {'is' if len(names) == 1 else 'are'} never explained in the text",
                           f"say what it means near the formula, as in \"where {names[0]} is …\""))
    if declared:
        for f in fs:
            if f.chains is None:
                mine = {k for k in declared if re.search(rf"(?<![a-zA-Z\\]){re.escape(k)}(?![a-zA-Z])", clean[f.start:f.end])}
                if f.shown and mine:
                    out.append(Finding("math", f.start, "the units of this formula were not checked", f"it cannot be read here: {f.why}"))
                continue
            m = Measurer(clean, units, declared)
            for c in f.chains:
                if not f.shown and reported(c):
                    continue
                try:
                    m.chain(c)
                except Clash as e:
                    out.append(Finding("unit", e.at, str(e), "units of symbols are declared with  unit $v$: m/s"))
                    break
    return out

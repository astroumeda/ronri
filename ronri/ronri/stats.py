"""Statistics as they are reported in the text, computed again.

    t(38) = 2.10, p = .042          does the p follow from the statistic and its degrees of freedom?
    d = 0.66, 95% CI [0.02, 1.30]   does the interval contain the estimate?
    12 of 40 participants (30%)     is the percentage right?

Rounding is allowed for. Nothing here can tell whether the right test was used.
"""
from __future__ import annotations

import bisect
import math
import re
from dataclasses import dataclass
from typing import List, Optional, Tuple

from .tex import mask

NUM = r"[-−]?\s?(?:\d+(?:,\d{3})*(?:\.\d+)?|\.\d+)(?![\d])"
POWER = r"(?:\s*(?:×|x|·|\*)\s*10\s*\^?\s*([-−]?\d+)|[eE]([-−]?\d+))?"
DF = r"(?:df\s*=\s*)?(\d+(?:\.\d+)?)"
START = r"(?<![A-Za-z\d_\\.])"
TESTS = re.compile(
    rf"{START}(?:(?P<t>t)\s*_?\s*(?:\(\s*{DF}\s*\)|(?<=_){DF})|(?P<F>F)\s*_?\s*(?:\(\s*{DF}\s*[,;]\s*{DF}\s*\)|(?<=_){DF}\s*,\s*{DF})"
    rf"|(?P<c>χ)\s*(?:\^?2|²)?\s*_?\s*(?:\(\s*{DF}\s*(?:[,;]\s*[Nn]\s*=\s*[\d,]+\s*)?\)|(?<=_){DF})\s*(?:\^2|²)?|(?P<r>r)\s*\(\s*{DF}\s*\)|(?P<z>[zZ]))\s*=\s*(?P<x>{NUM})")
P = re.compile(rf"(?<![A-Za-z\d_\\])[pP](?:[- ]values?)?\s*(?P<op>=|<|>|≤|≥)\s*(?P<x>{NUM}){POWER}(?!\s*(?:[kMGhm]?Pa|atm|k?bar|mmHg|Torr|psi|[kMG]?eV|kg|N)\b)")
CI = re.compile(rf"(?<![A-Za-z\d_\\])(?P<name>[dgrbBMβηκΔμ]|OR|HR|RR|AUC|ICC|[Mm]ean|[Dd]ifference)\s*=\s*(?P<x>{NUM})\s*%?\s*[,;]?\s*[(\[]?\s*\d+(?:\.\d+)?\s*%\s*(?:CI|confidence interval)\s*[:=]?\s*[\[(]?\s*(?P<a>{NUM})\s*%?\s*(?:,|;|to|–|--)\s*(?P<b>{NUM})")
SHARE = re.compile(rf"(?<![\d.,/])(?P<a>\d+(?:,\d{{3}})*)\s*(?:/|(?:out )?of(?: the| all)?)\s*(?P<b>\d+(?:,\d{{3}})*)(?:\s+[a-z][a-z\-]*){{0,4}}\s*[(\[]\s*(?P<c>\d+(?:\.\d+)?)\s*%")
ONE_SIDED = re.compile(r"\b(?:one|1)[- ](?:tailed|sided)|\bdirectional (?:test|hypothes)|片側", re.I)
ADJUSTED = re.compile(r"Bonferroni|\bHolm\b|Greenhouse|Huynh|Benjamini|\bFDR\b|false discovery|Tukey|Šidák|Sidak|(?:corrected|adjusted|correction) (?:for|p\b|P\b)|多重比較", re.I)
RESAMPLED = re.compile(r"permutation|bootstrap|randomi[sz]ation test|\bexact\b|Monte Carlo|並べ替え", re.I)


# ---- distributions ----
def beta(a: float, b: float, x: float) -> float:
    """The regularised incomplete beta function, by its continued fraction."""
    if x <= 0 or x >= 1:
        return 0.0 if x <= 0 else 1.0
    if x > (a + 1) / (a + b + 2):
        return 1 - beta(b, a, 1 - x)
    front = math.exp(math.lgamma(a + b) - math.lgamma(a) - math.lgamma(b) + a * math.log(x) + b * math.log1p(-x)) / a
    tiny = 1e-300
    c, d = 1.0, 1 - (a + b) * x / (a + 1)
    d = 1 / (d if abs(d) > tiny else tiny)
    out = d
    for m in range(1, 5000):
        for top in (m * (b - m) * x / ((a + 2 * m - 1) * (a + 2 * m)), -(a + m) * (a + b + m) * x / ((a + 2 * m) * (a + 2 * m + 1))):
            d, c = 1 + top * d, 1 + top / c
            d, c = 1 / (d if abs(d) > tiny else tiny), c if abs(c) > tiny else tiny
            out *= d * c
        if abs(d * c - 1) < 1e-14:
            break
    return front * out


def gamma_tail(a: float, x: float) -> float:
    """The upper regularised incomplete gamma function."""
    if x <= 0:
        return 1.0
    front = math.exp(-x + a * math.log(x) - math.lgamma(a))
    if x < a + 1:
        term = total = 1 / a
        n = a
        while abs(term) > abs(total) * 1e-16:
            n += 1
            term *= x / n
            total += term
        return 1 - total * front
    tiny = 1e-300
    b, c = x + 1 - a, 1 / tiny
    d = out = 1 / b
    for i in range(1, 100000):
        an = -i * (i - a)
        b += 2
        d, c = an * d + b, b + an / c
        d, c = 1 / (d if abs(d) > tiny else tiny), c if abs(c) > tiny else tiny
        out *= d * c
        if abs(d * c - 1) < 1e-15:
            break
    return front * out


def p_value(kind: str, x: float, df: Tuple[float, ...]) -> float:
    """Two-tailed for t, r and z."""
    if kind == "r":
        return 0.0 if abs(x) >= 1 else p_value("t", x * math.sqrt(df[0] / (1 - x * x)), df)
    if kind == "z":
        return math.erfc(abs(x) / math.sqrt(2))
    if kind == "t":
        return beta(df[0] / 2, .5, df[0] / (df[0] + x * x))
    if kind == "F":
        return beta(df[1] / 2, df[0] / 2, df[1] / (df[1] + df[0] * x)) if x > 0 else 1.0
    return gamma_tail(df[0] / 2, x / 2)


# ---- the text, without its markup ----
WORDS = {"chi": "χ", "eta": "η", "beta": "β", "kappa": "κ", "Delta": "Δ", "mu": "μ", "leq": "≤", "le": "≤", "leqslant": "≤", "geq": "≥", "ge": "≥", "geqslant": "≥", "lt": "<", "gt": ">", "times": "×", "cdot": "·", "approx": "≈", "sim": "~", "lbrack": "[", "rbrack": "]"}
PIECE = re.compile(r"\\val\s*\{[^{}]*\}\s*\{(?P<val>[^{}]*)\}|\\(?:label|cite\w*|(?:[cC]|auto|name|eq|page)?ref)\*?(?:\[[^\]]*\])*\s*\{[^{}]*\}|\\states\s*\{[^{}]*\}|\\(?P<word>[a-zA-Z]+)\*?\s*|\\(?P<sign>[%&#_$])|\\.|(?P<gap>\s*\n\s*\n\s*)|[{}$]|(?P<minus>--(?=\s*[\d.]))|~")


def bare(text: str, start: int, end: int) -> Tuple[str, List[int]]:
    """What a reader sees, and where each character of it stands in the source."""
    out: List[str] = []
    at: List[int] = []

    def put(s: str, i: int, step: int = 0) -> None:
        for k, c in enumerate(s):
            out.append(c)
            at.append(i + k * step)
    k = start
    for m in PIECE.finditer(text, start, end):
        put(text[k:m.start()].replace("\n", " "), k, 1)
        k = m.end()
        if m["val"] is not None:
            put(m["val"], m.start("val"), 1)
        elif m["word"]:
            put(WORDS.get(m["word"], "" if re.match(r"math|text|emph|left$|right$|rm$|it$|bf$|big|Big|val$", m["word"]) else " "), m.start())
        elif m["sign"]:
            put(m["sign"], m.start("sign"))
        elif m["gap"]:
            put("\n", m.start())
        elif m["minus"]:
            put("–", m.start())
        elif m[0] == "~" or m[0][0] == "\\":
            put(" " if m[0] != "\\!" else "", m.start())
    put(text[k:end].replace("\n", " "), k, 1)
    return "".join(out), at + [end]


def number(t: str) -> Tuple[float, float]:
    """A printed number and half of its last digit."""
    t = re.sub(r"[\s,]", "", t).replace("−", "-")
    return float(t), .5 * 10 ** -len(t.partition(".")[2])


def show_p(p: float, like: str = ".000") -> str:
    """A p value in the style of the text, .042 or 0.042."""
    places = max(3, len(like.partition(".")[2]))
    s = f"{p:.{places}f}" if p >= .0005 else ""
    lead = like.strip().startswith("0")
    return ("= " + (s if lead or s.startswith("1") else s[1:])) if s else f"< {'0' if lead else ''}.001"


@dataclass
class Finding:
    start: int
    msg: str
    notes: List[str]
    fix: Optional[Tuple[int, int, str]] = None


def fits(op: str, p: float, half: float, lo: float, hi: float) -> bool:
    slack = 1e-9
    if op == "=":
        return p - half <= hi + slack and p + half >= lo - slack
    return lo < p + slack if op in "<≤" else hi > p - slack


def examine(source: str, start: int, end: int) -> List[Finding]:
    text, at = bare(source, start, end)
    out: List[Finding] = []
    breaks = [-1] + [m.start() for m in re.finditer("\n", text)] + [len(text)]
    paragraph = lambda i: text[breaks[bisect.bisect_right(breaks, i) - 1] + 1:breaks[bisect.bisect_right(breaks, i)]]
    one_sided, adjusted = bool(ONE_SIDED.search(text)), bool(ADJUSTED.search(text))
    say = lambda m: " ".join(m[0].split())
    tests = list(TESTS.finditer(text))
    for i, m in enumerate(tests):
        kind = next(k for k in ("t", "F", "c", "r", "z") if m[k])
        df = tuple(float(x) for x in m.groups()[1:-1] if x and re.fullmatch(r"[\d.]+", x))
        x, half = number(m["x"])
        if kind != "z" and (not df or min(df) <= 0):
            continue
        if kind == "r" and abs(x) > 1:
            out.append(Finding(at[m.start()], f"{say(m)}: a correlation lies between -1 and 1", []))
            continue
        if kind in "Fc" and x < 0:
            out.append(Finding(at[m.start()], f"{say(m)}: {'F' if kind == 'F' else 'χ²'} cannot be negative", []))
            continue
        stop = min(m.end() + 160, tests[i + 1].start() if i + 1 < len(tests) else len(text))
        rest = re.split(r"\n|[.!?。]\s+(?=[A-Z\u3040-\u9fff])", text[m.end():stop], maxsplit=1)[0]
        q = P.search(rest)
        if q and kind == "z" and re.search(r"[^\s,;()]", rest[:q.start()]):
            q = None  # z and p can be a depth and a pressure
        if not q or RESAMPLED.search(paragraph(m.start())):
            continue
        p, h = number(q["x"])
        tens = (q[3] or q[4] or "0").replace("−", "-")
        p, h = p * 10 ** int(tens), h * 10 ** int(tens)
        if p > 1 or p <= 0:
            out.append(Finding(at[m.end() + q.start()], f"{say(q)}: a p value is {'never 0' if p <= 0 else 'at most 1'}", ["write p < .001"] if p <= 0 else []))
            continue
        lo, hi = p_value(kind, abs(x) + half, df), p_value(kind, max(abs(x) - half, 0), df)
        if fits(q["op"], p, h, lo, hi):
            continue
        halved = kind in "trz" and fits(q["op"], p, h, lo / 2, hi / 2)
        if halved and one_sided or adjusted and p + h > hi:
            continue
        true = p_value(kind, x, df)
        notes = ["this decides whether p is below .05"] if (true < .05) != (p < .05 or p <= .05 and q["op"] in "<≤") else []
        if halved:
            notes.append("it would fit a one-tailed test; if it is one, say so in the text")
        elif kind != "z" and not adjusted:
            notes.append("if p was corrected for several comparisons, say so in the text")
        a, b = at[m.end() + q.start("x")], at[m.end() + q.end("x") - 1] + 1
        good = show_p(true, q["x"].strip())
        plain = q["op"] == "=" and tens == "0" and re.fullmatch(r"0?\.\d+", source[a:b]) and good[0] == "=" and "\\val" not in source[source.rfind("\n", 0, a) + 1:a][-60:]
        out.append(Finding(at[m.start()], f"{say(m)} gives p {good}, but the text says {say(q)}", notes, (a, b, good[2:]) if plain else None))
    for m in CI.finditer(text):
        (x, h), (a, ha), (b, hb) = number(m["x"]), number(m["a"]), number(m["b"])
        if a > b:
            out.append(Finding(at[m.start()], f"the interval from {m['a'].strip()} to {m['b'].strip()} ends before it begins", []))
        elif x + h < a - ha or x - h > b + hb:
            out.append(Finding(at[m.start()], f"{m['name']} = {m['x'].strip()} lies outside its own confidence interval, {m['a'].strip()} to {m['b'].strip()}", []))
    for m in SHARE.finditer(text):
        a, b, (c, h) = number(m["a"])[0], number(m["b"])[0], number(m["c"])
        if 0 < b and a <= b and abs(100 * a / b - c) > 2 * h + 1e-9:
            places = len(m["c"].partition(".")[2])
            s, e = at[m.start("c")], at[m.end("c") - 1] + 1
            good = f"{100 * a / b:.{places}f}"
            out.append(Finding(at[m.start()], f"{m['a']} of {m['b']} is {good}%, but the text says {m['c']}%", [], (s, e, good) if source[s:e] == m["c"] else None))
    return sorted(out, key=lambda f: f.start)


def of_paper(text: str) -> List[Finding]:
    clean = mask(text)
    begin, stop = re.search(r"\\begin\s*\{document\}", clean), re.search(r"\\end\s*\{document\}|\\begin\s*\{thebibliography\}", clean)
    return examine(clean, begin.end() if begin else 0, stop.start() if stop else len(clean))

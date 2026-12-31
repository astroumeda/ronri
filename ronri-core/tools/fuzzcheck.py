"""Papers made at random, and what the checker of the Python version says about them:
fuzzcheck.py RONRI OUT COUNT SEED KIND      KIND: logic values text import forms edges, or docs FOLDER for real papers in LaTeX
"""
import json
import os
import random
import re
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
UNITS = ["ms", "s", "min", "m", "km", "m/s", "km/h", "kg", "g", "°C", "K", "%", "N", "J", "1/s", "Hz", "mol/L", "mm^2", "°F"]

PRINTED = ["7.5\\,ms", "3 s", "12\\%", "1,000", "five", "-2", "$1.2$"]
AFTER = ["", "~ms", " s", " km/h", "\\%", " percent", " m", "."]


def number(r):
    return r.choice(["0", "1", "2", "3", "5", "0.5", "0.05", "12", "100", "1000", "1e3", "2.50", ".3", "7", "36", "20.0"])


def report(r):
    """What a program may have printed."""
    x = lambda: r.choice([r.randrange(0, 60), round(r.uniform(-5, 90), r.choice([1, 2, 5])), r.choice([0, 1, 0.03, 0.2, 7, 7.0, 25.2])])
    cell = lambda: {k: x() for k in ("Time (ms)", "Recall", "Speed")}
    out = {"p": r.choice([0.03, 0.2, 0.049, x()]), "q": x(), "n": r.choice([25, 40, 12]), "speed": x(), "low": x(), "ok": r.random() < .5, "xs": [x() for _ in range(r.choice([0, 1, 3, 4]))],
           "name": "seven", "Means": {"A": cell(), "B": cell()}, "rows": [{"group": "A", "Time": x()}, {"group": "B", "Time": x()}], "time (s)": x(), "none": None}
    if r.random() < .4:
        out["units"] = {"speed": r.choice(UNITS), "q": r.choice(UNITS + ["blob"]), "xs": r.choice(UNITS)}
    return out


def expr(r, deep=0):
    k = r.random()
    if deep > 3 or k < .38:
        cell = lambda: f'tab:x["{r.choice(["A", "B", "b", "C", "A"])}", "{r.choice(["Time", "Time (ms)", "Recall", "Speed", "speed (km/h)", "Tem"])}"]'
        return r.choice([lambda: number(r), lambda: number(r), cell, cell, lambda: f'tab:x["{r.choice(["Time", "Recall", "Speed"])}"]', lambda: f'stats["{r.choice(["p", "q", "n", "speed", "low", "ok", "xs", "name", "time", "Time", "none", "nil"])}"]',
                         lambda: f'stats["Means"]["{r.choice("AB")}"]' if r.random() < .1 else f'stats["Means", "{r.choice("AB")}", "{r.choice(["Time", "Recall", "Speed"])}"]', lambda: f'stats["rows", "{r.choice(["A", "Time", "group"])}"]', lambda: f'stats["xs", {r.randrange(0, 4)}]',
                         lambda: f"{number(r)}[{r.choice(UNITS)}]", lambda: r.choice(["True", "stats", "tab:x", "more", '"a"', "None", "grid"])])()
    a, b = expr(r, deep + 1), expr(r, deep + 1)
    if k < .6:
        return f"{a} {r.choice(['+', '-', '*', '/', '+', '-', '**'])} {b}" if r.random() < .6 else f"({a} {r.choice('+-*/')} {b})"
    if k < .72:
        return f"{a} {r.choice(['<', '>', '==', '<=', '>=', '!='])} {b}"
    if k < .86:
        f = r.choice(["min", "max", "sum", "abs", "len", "round", "any", "all", "sqrt", "log", "exp", "median", "std", "mean"])
        many = r.choice(['tab:x["Time"]', 'stats["xs"]', 'tab:x["Recall"]', 'tab:x["Speed"]', f"({a}, {b})", f"[{a}, {b}, {number(r)}]", f'({r.choice(["x", "2 * x", "tab:x[x, " + chr(34) + "Time" + chr(34) + "]"])} for x in {r.choice([chr(39) + "AB" + chr(39), "(" + chr(34) + "A" + chr(34) + ", " + chr(34) + "B" + chr(34) + ")", "stats[" + chr(34) + "xs" + chr(34) + "]"])}{r.choice(["", " if x > 1"])})'])
        return f"{f}({a if f in ('abs', 'round', 'sqrt', 'log', 'exp') and r.random() < .8 else many}{r.choice(['', ', 2']) if f in ('round', 'log') else ''})"
    if k < .91:
        return f'to({a}, "{r.choice(UNITS)}")'
    if k < .95:
        return f"({a} {r.choice(['and', 'or'])} {'not ' if r.random() < .3 else ''}{b})"
    return f"-{a}" if r.random() < .5 else f"({a} if {b} else {number(r)})"


def values(r):
    x = lambda: r.choice([f"{r.uniform(0, 60):.1f}", f"{r.randrange(90)}", f"{r.uniform(0, 9):.2f}\\,ms", "--", f"${r.randrange(9)} \\pm 1$", "\\textbf{7}"])
    head = ["Time (ms)", r.choice(["Recall", "Recall (\\%)", "Recall [kg]"]), r.choice(["Speed", "Speed (km/h)", "Speed / m/s"])]
    rows = "".join(f"{g} & {x()} & {x()} & {x()} \\\\\n" for g in ("A", r.choice(["B", "B", "Bo"])))
    logic = ['code stats = run("a.py", 3, reads="d.csv")', 'code more = run("b.py")', 'code grid = run("a.py", out="g.csv")']
    for _ in range(r.randrange(4)):
        logic.append(f'unit {r.choice([chr(34).join(["stats[", x, "]"]) for x in ("speed", "low", "q", "xs", "Recall", "nope")] + ["tab:x[" + chr(34) + "Recall" + chr(34) + "]", "tab:x[" + chr(34) + "A" + chr(34) + ", " + chr(34) + "Speed" + chr(34) + "]"])}: {r.choice(UNITS)}')
    logic += [f"assert {expr(r)}" for _ in range(4)] + [f"E1 -> C1 when {expr(r)}", f"tab:x == {r.choice(['stats', 'grid', 'stats[' + chr(34) + 'Means' + chr(34) + ']'])}"] * r.randrange(2)
    vals = "".join(f"It is \\val{{{expr(r)}}}{{{r.choice([number(r), *PRINTED])}}}{r.choice(AFTER)} here. " for _ in range(5))
    return "p.tex", f"""\\begin{{document}}
\\begin{{table}}\\caption{{Means}}\\label{{tab:x}}\\begin{{tabular}}{{lrrr}}\\toprule Group & {' & '.join(head)} \\\\ \\midrule {rows}\\end{{tabular}}\\end{{table}}
\\begin{{question}}{{Q1}} Why? \\end{{question}}
\\begin{{evidence}}[test={{{expr(r)}}}]{{E1}} It was seen. {vals}\\end{{evidence}}
\\begin{{hypothesis}}[test={{{expr(r)}}}]{{H1}} It may be. \\end{{hypothesis}}
\\begin{{claim}}[test={{{expr(r)} > {number(r)}}}, judged={r.choice(['true', 'false', 'unsure', 'yes'])}{r.choice(['', ', by={A. B.}'])}]{{C1}} So it is. \\end{{claim}}
\\begin{{conclusion}}[answers=Q1]{{K1}} Thus. \\end{{conclusion}}
\\begin{{logic}}
""" + "\n".join(logic) + "\nC1, H1 -> K1\n\\end{logic}\n\\end{document}\n"


def text(r):
    n = lambda a, b, d: f"{r.uniform(a, b):.{r.choice(d)}f}"
    p = lambda: r.choice(["p", "P", "p-value", "$p$"]) + r.choice([" = ", " < ", "=", " \\leq ", " > "]) + r.choice([n(0, .2, [2, 3]), n(0, .2, [2, 3])[1:], ".001", "0.05", ".000", f"{n(1, 9, [1])} \\times 10^{{-{r.randrange(1, 9)}}}", "1.2", "2e-5"])
    say = lambda: r.choice([
        lambda: f"$t({r.choice([n(1, 90, [0]), n(5, 60, [1, 2])])}) = {n(-5, 6, [1, 2])}$, {p()}", lambda: f"F({r.randrange(1, 5)}, {r.randrange(0, 120)}) = {n(-.2, 12, [1, 2])}, {p()}", lambda: f"$\\chi^2({r.randrange(1, 9)}{r.choice(['', ', N = 80'])}) = {n(0, 20, [1, 2])}$, {p()}",
        lambda: f"r({r.randrange(3, 90)}) = {r.choice(['', '−', '-'])}{n(0, 1.05, [2])}, {p()}", lambda: f"z = {n(-4, 4, [2])}, {p()}", lambda: f"$F_{{{r.randrange(1, 5)},{r.randrange(9, 90)}}} = {n(0, 9, [2])}$, {p()}", lambda: f"$t_{{{r.randrange(3, 50)}}}={n(0, 5, [2])}$ ({p()})",
        lambda: f"d = {n(-1, 2, [2])}, 95\\% CI [{n(-1, 1, [2])}, {n(0, 2, [2])}]", lambda: f"OR = {n(0, 4, [1, 2])} (95\\% CI {n(0, 2, [2])} to {n(1, 5, [2])})", lambda: f"{r.randrange(1, 60)} of {r.choice(['', 'the '])}{r.randrange(1, 90)} {r.choice(['people', 'of them were', ''])} ({n(0, 100, [0, 1])}\\%)",
        lambda: f"{r.randrange(1, 60)}/{r.randrange(20, 90)} ({n(0, 100, [0, 1])}\\%)", lambda: f"\\val{{x}}{{{r.randrange(1, 60)}}} of 60 (30\\%)", lambda: r.choice(["one-tailed", "Bonferroni", "a permutation test", "その結果。次に", "See \\cite{a}.", "% a note\n", "~", "--"])])()
    tail = lambda: "".join(r.choice([". ", ", ", "; ", "\n\n", "\n", " and "]) + say() for _ in range(9))
    return "p.tex", "\\begin{document}\n" + say() + tail() + tail() + "\n" + r.choice(["\\end{document}", "\\begin{thebibliography}{9} t(3) = 9, p = .9", ""]) + "\n"


SYM = ["v", "x", "t", "a", "m", "g", "F", "E", "k", "\\rho", "\\hat{x}", "x_i", "v_0", "v_{\\mathrm{max}}", "x'", "T", "\\lambda", "c", "P", "\\mathbf{F}", "f"]


def formula(r, deep=0):
    k = r.random()
    if deep > 3 or k < .42:
        return r.choice([lambda: r.choice(SYM), lambda: r.choice(SYM), lambda: r.choice(["2", "0", "0.5", "\\pi", "10", "e", "9.8\\,\\mathrm{m/s^2}", "\\SI{3}{km}", "\\infty", "12", "\\dots", "\\%"])])()
    f, g = formula(r, deep + 1), formula(r, deep + 1)
    return r.choice([lambda: f"{f} + {g}", lambda: f"{f} - {g}", lambda: f"{f} {g}", lambda: f"{f} \\cdot {g}", lambda: f"\\frac{{{f}}}{{{g}}}", lambda: f"{f}/{g} {r.choice(SYM)}", lambda: f"({f} + {g})", lambda: f"{r.choice(SYM)}({f})", lambda: f"\\sqrt{{{f}}}", lambda: f"\\sqrt[3]{{{f}}}",
                     lambda: f"{r.choice(SYM)}^{r.choice(['2', '{2}', '{-1}', '{1/2}', '{' + g + '}', '*', '12', '{0.5}'])}", lambda: f"\\exp({f})", lambda: f"\\sin {f}", lambda: f"\\ln\\left({f}\\right)", lambda: f"\\frac{{d {r.choice(SYM)}}}{{d t}}", lambda: f"\\dot{{{r.choice(SYM)}}}", lambda: f"\\frac{{d}}{{dt}} {f}",
                     lambda: f"\\int_0^t {f}\\,dt", lambda: f"\\sum_{{i=1}}^n {f}", lambda: f"-{f}", lambda: f"\\Delta {r.choice(SYM)}", lambda: f"|{f}|", lambda: f"\\max_{{x}} {f}", lambda: f"P({f} | {g})", lambda: f"\\mathrm{{d}}{r.choice(SYM)}", lambda: f"\\partial_t {f}", lambda: f"{f}, {g}", lambda: f"\\text{{{r.choice(['if ', 'max', 'for'])}}} {f}",
                     lambda: f"\\left[{f}\\right]", lambda: f"{{{f}}}", lambda: f"{f} \\label{{eq:{r.randrange(99)}}}"])()


def forms(r):
    def eq():
        a, rel = formula(r), lambda: r.choice(["=", "=", "\\approx", "<", "\\le", "\\sim", "\\to", ":=", "\\propto"])
        s = a + "".join(f" {rel()} {formula(r)}" for _ in range(r.choice([1, 1, 2])))
        return s if r.random() < .93 else s[:r.randrange(1, len(s) + 1)]
    kinds = [lambda: f"$${eq()}$$", lambda: f"\\[{eq()}\\]", lambda: f"\\begin{{equation}}\\label{{eq:{r.randrange(9**5)}}}{eq()}\\end{{equation}}", lambda: f"\\begin{{align*}}{eq().replace('=', '&=')} \\\\ {r.choice(['&= ', '', '+ '])}{eq()}\\end{{align*}}", lambda: f"${eq()}$", lambda: f"where ${r.choice(SYM)}$ is this and ${formula(r)}$",
             lambda: f"\\begin{{gather}}{eq()} \\\\[2pt] {eq()}\\end{{gather}}", lambda: f"\\begin{{equation*}}\\begin{{split}}{eq()} \\\\ {eq()}\\end{{split}}\\end{{equation*}}", lambda: f"$t({r.randrange(50)}) = 2.1$, $p = .0{r.randrange(9)}$", lambda: f"\\({eq()}\\)"]
    units = "".join(f"unit ${s}${r.choice(['', ', $a$'])}: {r.choice(['m/s', 'm', 's', 'm/s^2', 'kg', 'N', 'J', 'm', 's', 'kg/m^3', '1', '%'])}\n" for s in r.sample(SYM, r.randrange(0, 12)))
    return "p.tex", "\\begin{document}\n" + "\nText. ".join(r.choice(kinds)() for _ in range(8)) + f"\n\\begin{{logic}}\n{units}\\end{{logic}}\n\\end{{document}}\n"


def imports(r):
    def small(name, others):
        ids = {"assume": ["A1", "A2"], "given": ["G1"], "evidence": ["E1"], "claim": ["C1", "C2"], "rebuttal": ["R1"], "hypothesis": ["H1"], "question": ["Q1"], "conclusion": ["K1"]}
        head = "".join(f"from {o} import {', '.join(r.sample(['K1', 'C1 as X1', 'K1 as X2', 'A1 as X3', 'nope', 'C2 as X4', 'H1 as X5'], 2))}\n" for o in others)
        body = "".join(f"{k} {i}{r.choice(['', '', ' [strict]'])}: words of {i} in {name}\n" + ("    answers: Q1\n" if k == "conclusion" else "    concede: yes\n" if k == "rebuttal" and r.random() < .5 else "    source: here\n" if k == "evidence" else "") + r.choice(["", "", "    under: A1\n"]) for k, xs in ids.items() for i in xs)
        pick = lambda: r.choice(["A1", "A2", "G1", "E1", "C1", "C2", "H1", "X1", "X2", "X3", "X4", "not H1", "C1 or C2"])
        rules = "".join(f"{', '.join({pick(), pick()} if r.random() < .5 else [pick()])} {r.choice(['=>', '->', '~>', '->[A2]'])} {r.choice(['C1', 'C2', 'K1', 'K1', 'H1', 'C1 xor C2'])}\n" for _ in range(6))
        return head + body + "C1 -> K1\nR1 -x C2\n" + rules + r.choice(["", "lambda A1: C1 => K1\n", "... -> C2\n", "exclusive(C1, C2, H1)\n"])
    files = {"base.ronri": small("base", []), "sub/mid.ronri": small("mid", ["../base.ronri"])}
    return "p.ronri", small("p", ["base.ronri", "sub/mid.ronri"]), files


def edges(r):
    """Values at the edge of what still rounds to a printed one, and whole numbers of any size."""
    d = r.choice([0, 1, 2, 3])
    v = round(r.uniform(-9, 99), d)
    cell = f"{v:.{d}f}"
    near = lambda: repr(round(v + r.choice([-1, 1]) * 10 ** -d * r.choice([0, .3, .45, .49, .5, .51, .55, .7]), d + 3))
    whole = lambda: r.choice(["2", "3", "7", "10", "100", "-5", "2 ** 31", "2 ** 53", "2 ** 63", "9223372036854775807", "10 ** 18", "100 ** 36", "3 ** 50", "99999999999999999999", "(10 ** 99) ** 4", "-(7 ** 90)", "0xfffffffffffffffffff", "1e300", "0.5"])
    op = lambda: r.choice(["==", "!=", "<", "<=", ">", ">="])
    big = lambda: f"{whole()} {r.choice(['+', '-', '*', '/', '**'] if r.random() < .3 else ['+', '-', '*', '/'])} {whole()}"
    lines = [f'assert tab:x["A", "Time"] {op()} {near()}' for _ in range(3)] + [f'assert {near()} {op()} tab:x["A", "Time"]', f'assert tab:x["A", "Time"] {op()} tab:x["B", "Time"]', f'assert ({big()}) {op()} {whole()}', f'assert {big()}', f'assert tab:x["B", "Name"] / ({big()})',
                                                                          f'assert abs({whole()}) {op()} max({whole()}, {whole()})', f'assert sum([{whole()}, {whole()}]) {op()} {big()}', f'assert round({near()}, {r.randrange(4)}) {op()} {near()}',
                                                                          f'assert round({whole()}, {r.randrange(-25, 2)}) {op()} {whole()}', f'assert round({r.randrange(-99, 99)}5, -1) {op()} {r.randrange(-99, 99)}0', f'assert round({r.choice([15, 25, 250, 350, 450, 1500, 2500])}, {r.randrange(-4, 0)}) == 7', f'assert {r.choice(["log", "sqrt", "exp", "mean", "median"])}({r.choice([whole(), "[" + whole() + ", " + whole() + "]"])}) {op()} {near()}', f'assert round({big()}) + {whole()}']
    vals = " ".join(f"\\val{{{r.choice([f'round({r.randrange(-99, 99)}5, -1)', near(), 'tab:x[' + chr(34) + 'A' + chr(34) + ', ' + chr(34) + 'Time' + chr(34) + ']', big(), whole()])}}}{{{r.choice([cell, near(), '12'])}}}" for _ in range(6))
    return "p.tex", f"\\begin{{document}}\n\\begin{{table}}\\caption{{T}}\\label{{tab:x}}\\begin{{tabular}}{{lrl}}Group & Time & Name \\\\ A & {cell} & a \\\\ B & {near()} & b \\\\ \\end{{tabular}}\\end{{table}}\n{vals}\n\\begin{{logic}}\n" + "\n".join(lines) + "\n\\end{logic}\n\\end{document}\n"


def logic(r):
    import fuzz
    name, t = fuzz.paper(r)
    return name, fuzz.damage(t, r)


def tale(r):
    """A paper with its story, with numbers in its prose, and with programs that ran before."""
    ids = {"question": ["Q1", "Q2"], "given": ["G1"], "assume": ["A1", "A2"], "evidence": ["E1", "E2"], "hypothesis": ["H1", "H2"], "claim": ["C1", "C2", "C3", "C4"], "rebuttal": ["R1"], "conclusion": ["K1", "K2"]}
    kind = {i: k for k, xs in ids.items() for i in xs if r.random() < .97}
    have = list(kind) + ["fig:a"]
    word = lambda: r.choice(["sleep", "memory", "recall", "loss", "a night", "睡眠", "記憶", "the $x_1$ effect", "5\\% of it", "speed"])
    strong = lambda: r.choice(["shows", "proves", "suggests", "may lower", "lowers", "is", "demonstrated", "を示した", "かもしれない", "whether", "confirms"])
    say = lambda: f"{word().capitalize()} {strong()} {word()}{r.choice(['', '', ' and ' + word()])}{r.choice(['.', '.', '?', '。', ''])}"
    num = lambda: r.choice(["0.03", "7", "25.2", "12", "36 people", "7.0\\,ms", "3\\%", "25\\%", "1,000", "-5", "$n = 40$", "$p < 0.05$", "$2.5 \\times 10^{-3}$", "in 2013", "2020 people", "Figure 3", "Section 2", "$x_2^3$", "(4)", "0.2", ".049", "\\val{}{24}", "\\val{cite=smith2020}{12}", "\\val{cite=lee99, a}{7}",
                            '\\val{stats["p"]}{0.03}', '\\val{stats["n"]}{25} people', '\\val{tab:x["A", "Time"]}{7}', '\\val{round(stats["q"])}{12}', "3rd", "1st to 5", "$\\pm 3$", "20--30", "図3", "24時間", "3 \\cite{smith2020}", "\\(k = 12\\)", "\\textbf{36}", "0.030", "18 of 25", "10-fold"])
    prose = lambda: f"{say()} We saw {num()} and {num()}{r.choice([' here', ' (' + num() + ')', ''])}. "
    options = {"question": lambda: "", "given": lambda: r.choice(["[cite=smith2020]", "[cite=lee99]", ""]), "assume": lambda: "", "evidence": lambda: r.choice(["[cite=smith2020]", '[test={stats["p"] < 0.05}]', "[source=G1]", ""]), "hypothesis": lambda: r.choice(["", '[test={stats["q"] > 9}]']),
               "claim": lambda: r.choice(["", "", "[strict]", "[conjecture]", "[judged=true, by={A. B.}]", "[judged=false]", "[under=A1]"]), "rebuttal": lambda: r.choice(["", "[concede]"]), "conclusion": lambda: r.choice(["[answers=Q1]", "[answers={Q1, Q2}]", ""])}
    block = lambda i: f"\\begin{{{kind[i]}}}{options[kind[i]]()}{{{i}}} {say()} {r.choice(['', '', prose()])}\\end{{{kind[i]}}}\n"
    order = sorted(kind, key=lambda i: (list(ids).index(kind[i]) + r.choice([0, 0, 0, 3, -3]), i))
    heads = ["Introduction", "Methods", "Results", "Discussion", "Conclusions", "Acknowledgements", "付録"]
    r.random() < .2 and r.shuffle(heads)
    cut = max(1, -(-len(order) // 5))
    label = lambda k: r.choice(["", f"\\label{{sec:{k}}}"])
    body = "".join(f"\\{r.choice(['section', 'section', 'section', 'subsection', 'section*'])}{{{h}}}{label(k)}\n{prose()}\n" + "".join(block(i) + r.choice(["", prose() + "\n\n"]) for i in order[k * cut:(k + 1) * cut]) for k, h in enumerate(heads))
    pick = lambda *ks: r.choice([i for i, k in kind.items() if k in ks] or have)
    low = lambda: pick("given", "assume", "evidence", "claim", "claim", "hypothesis")
    arrow = lambda: r.choice(["=>", "->", "->", "~>"])
    logic = [f"{', '.join(dict.fromkeys(low() for _ in range(r.choice([1, 1, 2, 3]))))} {arrow()} {pick('claim', 'claim', 'claim', 'hypothesis', 'conclusion')}" for _ in range(r.randrange(3, 10))]
    if r.random() < .6:  # everything hangs together
        base = lambda: r.choice([i for i in ("G1", "A1", "A2", "E1", "E2") if i in kind] or have)
        logic = [f"{', '.join(dict.fromkeys(base() for _ in range(r.choice([1, 2]))))} {arrow()} {i}" for i in kind if i in ("C1", "C2", "H1") for _ in range(r.choice([1, 1, 2, 4]))]
        logic += [f"{', '.join(dict.fromkeys(r.choice(['C1', 'C2', base()]) for _ in range(r.choice([1, 2]))))} {arrow()} {i}" for i in ("C3", "C4") for _ in range(r.choice([1, 1, 2, 4]))]
        logic += [f"{', '.join(dict.fromkeys(r.choice(['C3', 'C4', 'C2', 'H1', base()]) for _ in range(r.choice([1, 2]))))} {arrow()} {i}" for i in ("K1", "K2", "K1") for _ in range(r.choice([1, 1, 2]))] + r.choice([[], ["K1 -> K2"], ["K1 -> C4"]])
    logic += [f"{low()}, {pick('claim')} {arrow()} {pick('conclusion')}" for _ in range(r.randrange(1, 3))] + r.choice([[], [f"{pick('rebuttal')} -x {pick('claim', 'conclusion')}"]]) + r.choice([[], [f"{low()} -> not R1"]]) + r.choice([[], [f"lambda A1: {pick('claim')} => {pick('claim', 'conclusion')}"]])
    logic += r.choice([[], ["exclusive(H1, H2)"]]) + r.choice([[], [f"E1 -> {pick('claim')} when stats[\"ok\"]"]]) + r.choice([[], ["... -> C2"]]) + r.choice([[], ["not H2 -> K1"]]) + r.choice([[], ['unit stats["q"]: ms']]) + ['code stats = run("a.py", 3, reads="d.csv")'] + r.choice([[], ['code grid = run("a.py", out="g.csv")']])
    ties = lambda: ", ".join(r.choice([lambda: r.choice(have), lambda: pick("claim", "conclusion", "question"), lambda: pick("claim", "conclusion"), lambda: "not H1", lambda: r.choice(["¬H2", "not  C1", "Z9"]) if r.random() < .3 else pick("claim")])() for _ in range(r.choice([0, 1, 1, 1, 1, 2, 3])))
    told = lambda: say() + r.choice(["", "", " " + num() + "."])
    one = r.choice(["", "one={" + told() + "}", "one={\\states{" + ties() + "}{" + told() + "}}"])
    head = ", ".join(x for x in [one, r.choice(["", "", "", "agreed={A. B.}", "agreed=Me, on=2026-01-02, seen=abc"]), r.choice([""] * 30 + ["aggreed=x"])] if x)
    beats = "".join(f"  \\beat{r.choice(['', '', '', '[why={' + say() + '}]'])}{{{ties()}}}{{{told()}}}\n" for _ in range(r.randrange(0, 8)))
    asides = "".join(f"  \\aside{{{r.choice(['Methods', 'methods', 'Results', 'Q1', 'K2', 'sec:1', 'Nowhere', 'Discussion', '付録'])}}}{{{r.choice(['It is only how it was done.', '', say()])}}}\n" for _ in range(r.randrange(0, 3)))
    env = r.choice(["story", "story", "ronristory"])
    story = f"\\begin{{{env}}}" + (f"[{head}]" if head else "") + f"\n{beats}{asides}{r.choice([''] * 30 + ['stray words'])}\\end{{{env}}}\n" if r.random() < .93 else ""
    table = f"\\begin{{table}}\\caption{{Means of {num()}}}\\label{{tab:x}}\\begin{{tabular}}{{lrr}} & Time & Recall (\\%) \\\\ A & 7.0 & 25 \\\\ B & {r.randrange(60)} & 3 \\\\ \\end{{tabular}}\\end{{table}}\n"
    rest = f"\\begin{{abstract}}{prose()}\\states{{K1}}{{{say()}}} \\end{{abstract}}\n"
    return "p.tex", f"\\title{{\\states{{K1}}{{{say()}}}}}\n\\begin{{document}}\n\\maketitle\n" + r.choice([story + rest, rest + story]) + body + table + "\\begin{figure}\\includegraphics{a}\\caption{A picture with 12 dots}\\label{fig:a}\\end{figure}\n\\begin{logic}\n" + "\n".join(logic) + "\n\\end{logic}\n\\end{document}\n"


def agreed(path, t, r):
    """Somebody agrees to the story, and then the paper changes."""
    from ronri import story
    from ronri.check import check
    from ronri.edit import EditError, Editor
    from ronri.parser import parse
    ed = Editor(path, t)
    if ed.paper.story is None:
        return t
    d = story.as_data(check(ed.paper), lambda i: i)
    try:
        ed.apply(dict(op="story_agree", by="A. B.", on="2026-01-02", seen=d["seen"], held=d["held"]))
        for _ in range(r.randrange(0, 3)):
            beats = len(ed.paper.story.beats)
            ed.apply(r.choice([dict(op="story_set", n=r.randrange(0, beats + 1), text="Something else now."), dict(op="story_drop", n=max(1, beats)), dict(op="rename", id="C1", name="Cx"), dict(op="set_node", id="C2", body="Other words."), dict(op="delete_node", id="C3"),
                              dict(op="story_aside", what="Methods", reason="It is how."), dict(op="story_add", ties=["K1"]), dict(op="set_node", id="K1", strength=1)]))
    except (EditError, ValueError):
        pass
    return ed.text.replace("=>", "~>", r.choice([0, 0, 2])) if r.random() < .5 else ed.text


MAKE = {"tale": tale, "logic": logic, "values": values, "text": text, "forms": forms, "import": imports, "edges": edges}


def one(job):
    import dump
    from ronri import code
    from ronri.check import check
    from ronri.parser import parse
    kind, seed, n = job
    r, out = random.Random(f"{kind}{seed}"), []
    for _ in range(n):
        name, t, *more = MAKE[kind](r)
        with tempfile.TemporaryDirectory() as tmp:
            for f, x in {"a.py": "print(1)", "b.py": "print(2)", "d.csv": "a,b\n1,2\n", "e.csv": "c\n", **(more[0] if more else {})}.items():
                if r.random() < .985:
                    os.makedirs(os.path.dirname(os.path.join(tmp, f)), exist_ok=True)
                    open(os.path.join(tmp, f), "w").write(x)
            path = os.path.join(tmp, name)
            try:
                if kind == "tale" and r.random() < .5:
                    t = agreed(path, t, r)
                p, records = parse(path, t), {}
                for g in p.programs.values():
                    rec = {"ok": r.random() < .93, "error": "stopped", "log": "a\n\nb\nc\nd\ne\nf", "values": report(r)}
                    if g.out == "g.csv":
                        rec.update(values=None, grid=[["", "Time", "Recall (%)"], ["A", "5", "7.25"], ["B", "7.1 ms", "x"]])
                    if kind == "tale" and r.random() < .6:
                        old = report(r)
                        rec["before"] = {"values": {**rec["values"], **{k: old[k] for k in r.sample(sorted(old), 4)}} if rec["values"] else None, "grid": rec.get("grid") and [["", "Time", "Recall (%)"], ["A", "7", "7.25"], ["C", "12", "x"]], "time": "2026-01-01T00:00:00"}
                        rec["time"] = "2026-01-02T00:00:00"
                    if r.random() < .05:
                        rec["unstable"] = ["p: 0.1, 0.2"]
                    try:
                        rec["key"] = code.fingerprint(g, tmp) if r.random() < .95 else "old"
                    except OSError:
                        continue
                    if r.random() < .95:
                        records[g.id] = rec
                if records:
                    code.save(path, records)
                out.append(json.dumps({"path": path, "text": t, "files": dump.files(path), "want": dump.check(check(p))}, ensure_ascii=False))
            except Exception as e:
                import traceback
                out.append(json.dumps({"crash": repr(e)[:80] + " " + traceback.format_exc().strip().split("\n")[-3 if "File" in traceback.format_exc().strip().split("\n")[-3] else -2].strip()[-90:], "text": t}))
    return out


def doc(path):
    import dump
    from ronri.check import check
    from ronri.parser import parse
    try:
        return [json.dumps({"path": path, "text": None, "files": None, "want": dump.check(check(parse(path)))}, ensure_ascii=False)]
    except UnicodeDecodeError:
        return []


if __name__ == "__main__":
    ronri, to, count, seed, kind = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
    sys.path[:0] = [ronri, HERE]
    os.environ["PYTHONPATH"] = ronri + ":" + HERE
    if kind == "docs":
        jobs = [json.loads(x)["path"] for x in open(sys.argv[6])]
        jobs, make = jobs[seed::int(sys.argv[7])][:count], doc
    else:
        jobs, make = [(kind, seed * 1000 + i, 20) for i in range(count // 20)], one
    crashed, n = {}, 0
    with ProcessPoolExecutor(int(os.environ.get("WORKERS", 2))) as ex, open(to, "w") as f:
        for out in ex.map(make, jobs):
            for x in out:
                if x.startswith('{"crash"'):
                    e = json.loads(x)
                    crashed.setdefault(e["crash"], []).append(e["text"])
                else:
                    n += 1
                    f.write(x + "\n")
    print(kind, n, "papers; crashes of the Python version:", {k: len(v) for k, v in crashed.items()})
    json.dump(crashed, open(to + ".crashes", "w"))

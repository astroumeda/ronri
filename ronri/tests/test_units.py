"""Units. A result must not depend on the units it was computed in, and labels that are not units must not be taken for them."""
import math
import os
import random
import re
import tempfile
import time
import unittest

from ronri import code
from ronri.check import check
from ronri.edit import Editor
from ronri.library import cautions
from ronri.parser import parse
from ronri.studio import fixes, view
from ronri.table import NotRun, Output, Pending, ValueProblem, evaluate, plain_cell
from ronri.units import COMMON, UnitProblem, Units

TABLES = {"tab:r": [["Run", "Distance (km)", "Time (min)", "Temp (°C)", "Accuracy (%)", "Score"], ["A", "1.2", "4.0", "20.5", "45", "3"], ["B", "2.0", "8.0", "22.5", "40", "4"]],
          "st": Output("st", {"speed": 5.0, "d (m)": 1200, "t": 240, "p": .01, "n": 40, "units": {"t": "s"}}), "z": Pending("z has not been run yet")}
PAPER = r"""\documentclass{article}
\usepackage{ronri}
\begin{document}
\section{Introduction}
\begin{question}{Q}
q?
\end{question}
\section{Results}
\begin{table}
\begin{tabular}{lrrr}
Run & Distance (km) & Time (min) & Shift ($^\circ$C) \\ \hline
A & 1.2 & 4.0 & 20 \\
B & 2.0 & 8.0 & 21 \\
\end{tabular}\caption{T}\label{tab:r}\end{table}
PROSE
\begin{claim}OPTS{C}
c.
\end{claim}
\begin{conclusion}[answers=Q]{K}
k.
\end{conclusion}
\begin{logic}
  code s = run("s.py")
  LOGIC
  C -> K
\end{logic}
\end{document}
"""
PROGRAM = 'import json\nprint(json.dumps({"speed":5.0,"speed_b":4.0,"t":240,"d":1200,"rt (ms)":312,"share":0.064,"p":0.01,"by":{"A":{"Time":4},"B":{"Time":8}},"m":3}))\n'


class Reading(unittest.TestCase):
    def test_units(self):
        for text, want in {"m/s": "m/s", "km/h": "km/h", "J/(kg K)": "J/(kg K)", "m s-1": "m/s", "ms⁻¹": "1/ms", "m2": "m^2", "s$^{-1}$": "1/s", "m/s/s": "m/s^2", "\\si{\\metre\\per\\second\\squared}": "m/s^2",
                           "\\kilo\\metre\\per\\hour": "km/h", "\\unit{\\kilogram\\metre\\squared\\per\\second}": "kg m^2/s", "$\\mu$s": "μs", "\\mu g/mL": "μg/mL", "℃": "°C", "$^\\circ$C": "°C", "\\%": "%", "percent": "%", "秒": "s",
                           "V/Hz^(1/2)": "V/Hz^(1/2)", "1": "1", "10^3 m": "10^3 m", "W/(m^2 °C)": "W/(m^2 K)", "minutes": "min", "kWh": "kWh"}.items():
            self.assertEqual(str(COMMON.read(text)), want, text)
        for text in ("J/kg K", "J/kg*K", "words", "m//s", "", "m/", "(m", "furlong", "m+s"):
            with self.assertRaises(UnitProblem, msg=text):
                COMMON.read(text)

    def test_definitions(self):
        for a, b in (("N", "kg m/s^2"), ("J", "N m"), ("W", "J/s"), ("Pa", "N/m^2"), ("V", "W/A"), ("Ω", "V/A"), ("F", "C/V"), ("S", "1/Ω"), ("Wb", "V s"), ("T", "Wb/m^2"), ("H", "Wb/A"), ("L", "dm^3"), ("Hz", "1/s"), ("M", "mol/L"), ("Gy", "J/kg"),
                     ("kWh", "kW h"), ("ha", "10^4 m^2"), ("lx", "lm/m^2"), ("km/h", "10^3 m/h"), ("mph", "mi/h"), ("B", "8 bit"), ("kat", "mol/s")):
            self.assertTrue(COMMON.read(a).same(COMMON.read(b)), f"{a} = {b}")

    def test_labels(self):
        said = {"Time (s)": "s", "Reaction time (ms)": "ms", "Force (N)": "N", "Speed [m/s]": "m/s", "Time / s": "s", "Accuracy (mean, %)": "%", "RT (mean ± SD, ms)": "ms", "Temperature (°C)": "°C", "ΔT (°C)": "K", "Age (d)": "d", "Sugar (g)": "g",
                "時間 (秒)": "s", "速さ（m/s）": "m/s", "Rate (1/s)": "1/s", "Time (min)": "min", "Time, s": "s"}
        for text, want in said.items():
            self.assertEqual(str(COMMON.of_label(text)), want, text)
        for text in ("Participants (N)", "Mean (M)", "M (SD)", "Group (n = 12)", "Effect (d)", "Cohen (d)", "Hedges (g)", "Score (min)", "Temperature (min)", "Year (2019)", "Pre/post", "Errors / s", "SS (MS)", "Panel (A)", "Mean, SD", "Level (95)", "Recall", "t (F)", "p", "", "Test (T)", "Vitamin (C)", "Site (B)"):
            self.assertIsNone(COMMON.of_label(text), text)

    def test_prose(self):
        for text, want in {"~ms longer": "ms", "\\,m\\,s$^{-1}$ in": "m/s", "\\% of": "%", "\\si{ms}": "ms", "$\\,\\mathrm{km/h}$": "km/h", " kg m^-3 of": "kg/m^3", " minutes later": "min", "秒だった": "s", "°C warmer": "°C", " m above": "m", " s.": "s"}.items():
            self.assertEqual(str(COMMON.in_prose(text)[0]), want, text)
        for text in (" words.", " in the", " s per word", " a day", ". Next", "分の1", " pm", "-fold", ", m", " fewer s", "\n\nm is", " as", ""):
            self.assertIsNone(COMMON.in_prose(text)[0], text)

    def test_cells_keep_their_units(self):
        self.assertEqual([plain_cell(x) for x in ("Time ($\\mu$s)", "Shift ($^\\circ$C)", "Load (\\si{\\newton})")], ["Time (μs)", "Shift (°C)", "Load (N)"])

    def test_own(self):
        u = Units()
        u.add("words"), u.add("session", "45 min")
        self.assertTrue(u.read("word").same(u.read("words")) and u.read("sessions").same(u.read("2700 s")))
        self.assertFalse(u.read("words/min").like(u.read("1/min")))
        for bad in (("m", ""), ("words", ""), ("x2", ""), ("cup", "furlong")):
            with self.assertRaises(UnitProblem):
                u.add(*bad)
        self.assertIsNone(COMMON.known("words"))


class Computing(unittest.TestCase):
    def test_values(self):
        for text, want in {'tab:r["A","Distance"] > 500[m]': True, 'tab:r["A","Distance"] > 5': False, 'to(tab:r["A","Distance"]/tab:r["A","Time"],"m/s")': "5 m/s", 'tab:r["A","Distance"] == st["d"]': True, 'tab:r["A","Time"] == st["t"]': True,
                           'tab:r["B","Temp"]-tab:r["A","Temp"]': "2 K", 'to(tab:r["A","Temp"],"K")': "293.65 K", 'tab:r["A","Temp"] > 290[K]': True, 'mean(tab:r["Temp"])': "21.5 °C", 'tab:r["A","Accuracy"]*st["n"]': "1800", 'tab:r["A","Accuracy"] * tab:r["B","Accuracy"]': "0.18",
                           '9.8[m/s^2]*2[kg] > 19[N]': True, '0.3[s] == 300[ms]': True, '0.3[s] <= 300[ms]': True, '0.3[s] < 300[ms]': False, 'sqrt(9[m^2])': "3 m", 'len(tab:r["Time"])': "2", 'all(x > 3[min] for x in tab:r["Time"])': True,
                           'max(tab:r["A","Distance"], 1500[m])': "1.5 km", 'st["n"] > 20 and st["p"] < 0.05': True, 'st["speed"] + st["n"]': "45", 'abs(tab:r["A","Time"]-tab:r["B","Time"])': "4 min", '1 < tab:r["A","Time"] < 5': True, '1[s] - 1': "0 s", '1 + 6[N]/(2[kg]*3[m/s^2])': "2"}.items():
            got = evaluate(text, TABLES)[0]
            self.assertEqual(got if isinstance(got, bool) else f"{got:g}" if type(got) is float else str(got), want, text)

    def test_mistakes(self):
        for text in ('tab:r["A","Distance"] + tab:r["A","Time"]', 'tab:r["A","Distance"] > 3[s]', 'sum(tab:r["Temp"])', 'tab:r["A","Temp"]*2', 'tab:r["A","Temp"]+tab:r["B","Temp"]', 'log(tab:r["A","Time"])', 'exp(1[m])', 'log(2[m]/1[m]) > 3[m]', 'len(tab:r["Time"]) > 3[s]', '2**3[s]', '5[furlong]', 'to(5[m],"s")', 'max(1[m], 2[s])',
                     'z["t (s)"] > 3[m]', 'z["a"] > 3 and 1[s] > 1[m]', '3[m] == 3[s]'):
            with self.assertRaises(UnitProblem, msg=text):
                evaluate(text, TABLES)
        for text in ('z["t (s)"] > 3[ms]', 'z["a"] + 3', 'log(z["a"] - 1)', '1 / (z["a"] - 1)'):
            with self.assertRaises(NotRun, msg=text):
                evaluate(text, TABLES)

    def test_the_choice_of_units_does_not_matter(self):
        rng = random.Random(5)
        kinds = {"L": ["m", "km", "cm", "mm"], "T": ["s", "ms", "min", "h"], "V": ["m/s", "km/h", "mm/ms"], "A": ["m^2", "cm^2", "ha"], "1": ["1", "%"]}

        def make(kind, depth):
            """An expression of a kind, as (text with one set of units, text with another)."""
            if depth == 0 or rng.random() < .25:
                x, us = rng.uniform(1, 9), [rng.choice(kinds[kind]) for _ in range(2)]
                return tuple(f"{x / COMMON.read(u).factor:.17f}[{u}]" for u in us)
            sub = lambda k: make(k, depth - 1)
            join = lambda f, *xs: tuple(f(*[x[i] for x in xs]) for i in (0, 1))
            ways = [lambda: join("({} + {})".format, sub(kind), sub(kind)), lambda: join("max({}, {})".format, sub(kind), sub(kind)), lambda: join("abs({} - {})".format, sub(kind), sub(kind)), lambda: join("({} * {})".format, sub(kind), sub("1"))]
            ways += {"L": [lambda: join("({} * {})".format, sub("V"), sub("T")), lambda: join("sqrt({})".format, sub("A"))], "V": [lambda: join("({} / {})".format, sub("L"), sub("T"))], "T": [lambda: join("({} / {})".format, sub("L"), sub("V"))],
                     "A": [lambda: join("({} * {})".format, sub("L"), sub("L")), lambda: join("{} ** 2".format, sub("L"))], "1": [lambda: join("({} / {})".format, sub("T"), sub("T")), lambda: join("log(1 + {} / {})".format, sub("L"), sub("L"))]}[kind]
            return rng.choice(ways)()
        for _ in range(400):
            kind = rng.choice("LTVA")
            a, b = make(kind, 3)
            try:
                x, y = (evaluate(f'to({t}, "{kinds[kind][0]}")', {})[0] for t in (a, b))
            except ValueProblem as e:
                self.assertNotIsInstance(e, UnitProblem, a)
                continue
            plain = eval(re.sub(r"([\d.]+)\[([^\]]+)\]", lambda m: repr(float(m[1]) * COMMON.read(m[2]).factor), a), {"sqrt": math.sqrt, "log": math.log})
            self.assertTrue(math.isclose(x, y, rel_tol=1e-6, abs_tol=1e-6) and math.isclose(x, plain, rel_tol=1e-6, abs_tol=1e-6), (a, x, b, y, plain))
            wrong = rng.choice([k for k in "LTVA" if k != kind])
            with self.assertRaises(UnitProblem):
                evaluate(f"{a} > {make(wrong, 1)[0]}", {})

    def test_large_tables(self):
        big = {"tab:b": [["Run", "Time (ms)"]] + [[f"r{i}", str(i)] for i in range(5000)]}
        t = time.time()
        self.assertEqual(str(evaluate('mean(tab:b["Time"])', big)[0]), "2499.5 ms")
        self.assertLess(time.time() - t, 2)


class Papers(unittest.TestCase):
    def test_a_whole_number_too_large_for_a_float(self):
        """Once this ended the whole check."""
        r = check(parse("/nowhere/p.tex", "It is \\val{(10 ** 99) ** 4}{5} here.\n"))
        self.assertIn("the text says 5, but (10 ** 99) ** 4 is 1000", " ".join(d.msg for d in r.diags if d.code == "value"))

    def test_a_column_where_one_number_belongs(self):
        """Once this ended the whole check."""
        table = "\\begin{table}\\caption{T}\\label{tab:x}\\begin{tabular}{ll}G & Time (ms) \\\\ A & 5 \\\\ B & 7\\end{tabular}\\end{table}\n"
        for f in ("sqrt", "log", "exp", "abs", "round"):
            r = check(parse("/nowhere/p.tex", f'{table}\\begin{{logic}}\nassert {f}(tab:x["Time"]) > 1\n\\end{{logic}}\n'))
            self.assertIn("cannot be computed", " ".join(d.msg for d in r.diags if d.code == "value"), f)

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.old = os.environ.get("RONRI_STATE")
        os.environ["RONRI_STATE"] = os.path.join(self.tmp.name, "state")
        self.path = os.path.join(self.tmp.name, "p.tex")
        with open(os.path.join(self.tmp.name, "s.py"), "w") as f:
            f.write(PROGRAM)

    def tearDown(self):
        os.environ.pop("RONRI_STATE") if self.old is None else os.environ.__setitem__("RONRI_STATE", self.old)
        self.tmp.cleanup()

    def text(self, logic, prose="", opts=""):
        return PAPER.replace("PROSE", prose).replace("OPTS", opts).replace("LOGIC", logic.replace("\n", "\n  "))

    def check(self, logic, prose="", opts="", run=True):
        self.now = self.text(logic, prose, opts)
        p = parse(self.path, self.now)
        if run:
            code.approve(p, [code.command(x) for x in p.programs.values()])
            code.Session().run(p, True, lambda x: None)
        self.r = check(parse(self.path, self.now))
        return [(d.level[0], d.code, d.msg) for d in self.r.diags if d.code not in ("abstract", "orphan", "not-run")]

    def has(self, got, *wanted):
        self.assertEqual(len(got), len(wanted), got)
        for (level, code_, msg), (want, part) in zip(got, wanted):
            self.assertEqual(f"{level} {code_}", want, msg)
            self.assertIn(part, msg)

    def test_before_anything_is_run(self):
        self.has(self.check('unit s["speed"]: m/s\nunit s["t"]: s\ns -> C when s["speed"] > s["t"]', run=False), ("e unit", "cannot be compared"))
        self.has(self.check('unit s["speed"]: m/s\ns -> C when s["speed"] > 3[km/h]', run=False))

    def test_conditions(self):
        self.has(self.check('unit s["speed"], s["speed_b"]: m/s\ns -> C when s["speed"] - s["speed_b"] > 1[km/h]'))
        self.assertEqual(self.r.truth["C"].value, "true")
        self.has(self.check('s -> C when tab:r["A","Time"] + tab:r["A","Distance"] > 1'), ("e unit", "cannot be added"))
        self.assertEqual(self.r.truth["C"].value, "unknown")
        self.has(self.check('unit s["t"]: s\ns -> C', opts='[test={s["t"] < 5[min]}]'))
        self.has(self.check('unit s["by", "Time"]: min\ns -> C when s["by","A","Time"] == 240[s]'))

    def test_missing_units_are_only_pointed_out_where_units_are_used(self):
        self.has(self.check('s -> C when s["rt"] > s["speed_b"]'))
        got = self.check('unit s["speed"]: m/s\ns -> C when s["speed"] > s["speed_b"]')
        self.has(got, ("w unit", 's["speed_b"] has no unit'))
        d = next(d for d in self.r.diags if d.code == "unit")
        op = dict(fixes(self.r, d)[0]["ops"][0])
        e = Editor(self.path, self.now)
        getattr(e, "op_" + op.pop("op"))(**op)
        self.assertIn('unit s["speed"]: m/s\n  unit s["speed_b"]: m/s\n  s -> C', e.text)
        self.assertNotIn("unit", [d.code for d in check(parse(self.path, e.text)).diags])
        self.has(self.check('s -> C when tab:r["A","Distance"]/tab:r["A","Time"] > 0.2'), ("w unit", "0.2 is read as 0.2 km/min"))

    def test_mistakes_in_unit_lines(self):
        got = self.check('unit s["sped"]: m/s\nunit tab:r["Tme"]: s\nunit x["a"]: s\nunit s["t"]: sq\nunit s["t"]: %\ns -> C')
        self.assertEqual(sorted(x[1] for x in got), ["syntax", "undefined", "unit", "unit", "unit"])
        self.has(self.check('unit s["rt"]: s\nunit tab:r["Time"]: s\nunit s["t"]: s\nunit s["t"]: min\ns -> C'), *[("e unit", "is said to be in")] * 3)

    def test_functions_and_classes(self):
        got = self.check('unit s["speed"]: m/s\nunit s["t"]: s\ndef fast(v: number[m/s], limit: number[km/h] = 3):\n  return v > limit\ns -> C when fast(s["speed"])\nassert fast(5)\nassert fast(5[km/h], 6)\nassert fast(s["t"])\ndef g(v: number[mz/s]):\n  return v > 1[m/s]\ndef h(v: text[s]):\n  return v == 1')
        self.has(got, ("e condition", "is false"), ("e unit", 's["t"] is in s'), ("e unit", '"mz"'), ("e type", "only a number has a unit"))
        got = self.check('class Run:\n  data: program\n  unit data["speed"]: m/s\n  unit data["t"]: s\n  def far(least: number[m]) -> claim:\n    if data["speed"] * data["t"] > least:\n      data -> return\n    else:\n      pass\nr = Run(s)\nC = r.far(1[km])\nassert r.data["t"] > 200[s]\nassert r.data["t"] > 200[m]')
        self.has(got, ("e unit", "in m, so they cannot be compared"))
        self.assertEqual(self.r.truth["C"].value, "true")

    def test_text(self):
        declared = 'unit s["t"]: s\nunit s["share"]: 1\nunit s["speed"]: m/s\ns -> C'
        for prose in ('{s["t"]}{240}~s', '{s["t"]}{4.0} min', '{s["t"]}{4.0}分', '{s["rt"]}{0.31}~s', '{s["share"]}{6.4}\\%', '{s["share"]}{0.064}', '{s["speed"]}{18}\\,km\\,h$^{-1}$', '{s["speed"]}{5.0} in', '{s["speed"]}{18~km/h}', '{s["m"]}{3}~kg', '{s["t"]}{240}',
                      '{100*(tab:r["B","Time"]-tab:r["A","Time"])/tab:r["A","Time"]}{100}\\%', '{tab:r["B","Shift"]-tab:r["A","Shift"]}{1}$^\\circ$C', '{tab:r["A","Shift"]}{293.15}~K'):
            self.has(self.check(declared, "It is \\val" + prose + " there."))
        self.has(self.check(declared, '\\val{s["t"]}{4.0}~s'), ("e value", "the text says 4.0 s, but"))
        d = next(d for d in self.r.diags if d.code == "value")
        self.assertEqual(fixes(self.r, d)[0]["ops"][0]["text"], "240.0")
        self.has(self.check(declared, '\\val{s["t"]}{4.1}~min'), ("e value", "is 4 min"))
        self.assertEqual(fixes(self.r, next(d for d in self.r.diags if d.code == "value"))[0]["ops"][0]["text"], "4.0")
        self.has(self.check(declared, '\\val{s["t"]}{240}~m'), ("e unit", "the text says 240 m"))

    def test_whole_tables(self):
        with open(os.path.join(self.tmp.name, "s.py"), "w") as f:
            f.write('import json\nprint(json.dumps({"A":{"Distance":1200,"Time":4,"Shift":20},"B":{"Distance":2000,"Time":8,"Shift":21}}))\n')
        self.has(self.check('unit s["Distance"]: m\nassert tab:r == s\ns -> C'))
        self.has(self.check('unit s["Distance"]: s\nassert tab:r == s\ns -> C'), ("e unit", "the table is in km"))
        self.assertEqual(len(self.check('assert tab:r == s\ns -> C')), 1)

    def test_editing(self):
        self.check('unit s: s\nunit s["speed"], tab:r["Shift"]: m/s\ns -> C when s["speed"] > 3[s]')
        e = Editor(self.path, self.now)
        e.op_rename("s", "zz")
        self.assertIn('unit zz: s\n  unit zz["speed"], tab:r["Shift"]: m/s\n  zz -> C when zz["speed"] > 3[s]', e.text)
        e = Editor(self.path, self.now)
        e.op_delete_node("s")
        self.assertIn('\n  unit tab:r["Shift"]: m/s\n  ... -> C', e.text)
        self.assertNotIn("unit s", e.text)

    def test_the_app_and_revisions(self):
        self.check('unit s["speed"]: m/s\ns -> C')
        values = {x["key"]: x["unit"] for x in view(self.path, self.now)["programs"][0]["values"] if x["number"]}
        self.assertEqual((values["speed"], values["rt (ms)"], values["p"]), ("m/s", "ms", ""))
        new = self.now.replace("]: m/s", "]: km/h")
        self.assertTrue(any("was in m/s and is now in km/h" in x for x in cautions(self.path, self.now, new)))

    def test_import(self):
        with open(os.path.join(self.tmp.name, "tools.ronri"), "w") as f:
            f.write("unit words\ndef enough(n: number[words]):\n  return n > 2[words]\n")
        self.has(self.check('from "tools.ronri" import enough\nunit s["m"]: words\ns -> C when enough(s["m"])'))
        self.assertEqual(self.r.truth["C"].value, "true")


if __name__ == "__main__":
    unittest.main()

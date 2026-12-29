"""Formulas, def and class. Whatever the checker derives has to follow by the truth tables."""
import itertools
import os
import random
import shutil
import tempfile
import unittest

from ronri import code
from ronri.check import check
from ronri.convert import to_tex
from ronri.define import split
from ronri.edit import Editor
from ronri.graph import render
from ronri.logic import FormulaError, atoms, key, neg, read, show, value
from ronri.model import ARROW
from ronri.parser import parse
from ronri.revise import Comparison
from ronri.studio import App, view

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HEAD = ("question Q: q\nassume A: a\nassume B: b\nevidence E: e\n    source: x\nevidence F: f\n    source: x\n"
        "claim C: c\nclaim D: d\nhypothesis H1: h1\nhypothesis H2: h2\nhypothesis H3: h3\nhypothesis P: p\nconclusion K: k\n    answers: Q\n    under: A, B\n")


def paper(body):
    r = check(parse("p.ronri", HEAD + body))
    r.diags = [d for d in r.diags if d.code not in ("orphan", "open-hypothesis") and not (d.code == "unsupported" and d.nodes[0] in "CD" and not any(d.nodes[0] in x.premises for x in r.rules))]
    return r


class Reading(unittest.TestCase):
    def test_forms(self):
        for text, want in {"A or B": "A or B", "not (A or B)": "not A and not B", "A nor B": "not A and not B", "A nand B": "not A or not B", "not not A": "A", "A xor B": "A xor B", "one_of(A, B)": "A xor B",
                           "not (A xor B)": "A <=> B", "A iff B": "A <=> B", "A and B or C": "(A and B) or C", "A or A": "A", "exclusive(A, B, C)": "exclusive(A, B, C)", "A or (B or C)": "A or B or C",
                           "not exclusive(A, B)": "A and B", "equivalent(A, B, C)": "(A <=> B) and (B <=> C)", "fig:a-b or prior.A1": "fig:a-b or prior.A1"}.items():
            self.assertEqual(show(read(text)), want, text)
        self.assertEqual(key(read("A or B")), key(read("B or A")))

    def test_mistakes(self):
        for text in ("A or", "or B", "(A or B", "A or B)", "A xor B xor C", "A nand B nand C", "A or B nor C", "exclusive(A)", "exclusive(A, A)", "not one_of(A, B, C)", "A B", "", "A && B"):
            with self.assertRaises(FormulaError, msg=text):
                read(text)

    def test_negation_is_the_opposite(self):
        rng = random.Random(3)

        def make(d):
            if d == 0 or rng.random() < .3:
                return rng.choice("ABCD")
            op = rng.choice(["not", "and", "or", "xor", "<=>", "nor", "nand"])
            return f"not ({make(d - 1)})" if op == "not" else f"({make(d - 1)}) {op} ({make(d - 1)})"
        plain = {"xor": "!=", "<=>": "=="}
        for _ in range(400):
            text = make(3)
            try:
                f = read(text)
            except FormulaError:  # A xor A
                continue
            for bits in itertools.product((True, False), repeat=4):
                v = dict(zip("ABCD", bits))
                self.assertNotEqual(value(f, v), value(neg(f), v))
                if " nor " not in text and " nand " not in text:
                    py = text
                    for a, b in plain.items():
                        py = py.replace(f" {a} ", f" {b} ")
                    self.assertEqual(value(f, v), eval(py, {}, v), text)
                self.assertEqual(value(f, v), value(read(show(f)), v))


class Inference(unittest.TestCase):
    def reaches(self, body, strength, *assumed):
        r = paper(body)
        self.assertEqual([d.msg for d in r.errors], [], body)
        self.assertEqual(r.chosen["K"], (strength, frozenset(assumed)), body)
        self.assertEqual(r.truth["K"].value, "true", body)
        return r

    def test_connectives(self):
        self.reaches("E -> C\nC or P -> K\n", 2)
        self.reaches("E -> C and D\nC and D -> K\n", 2)
        self.reaches("E -> not H1\nF -> not H2\nH1 nor H2 => K\n", 2)
        self.reaches("E -> not H1\nH1 nand H2 => K\n", 2)
        self.reaches("E -> H1\nF ->[A] not H2\nH1 xor H2 => K\n", 2, "A")
        self.reaches("E -> not (H1 or H2)\nnot H2 => K\n", 2)

    def test_equivalence(self):
        self.reaches("E -> C\nC <=>[A] D\nD => K\n", 2, "A")
        self.reaches("E => C\nC <~> D\nD => K\n", 1)
        self.reaches("E -> not H2\nH1 <=> H2\nnot H1 => K\n", 2)
        self.assertEqual([d.code for d in paper("C <=> D\nD => K\n").errors], ["circular"])
        self.assertEqual([d.code for d in paper("E -> C\nC <=> D\nD => K\n").diags], [])  # no complaint about a circle

    def test_elimination(self):
        r = self.reaches("A => one_of(H1, H2, H3)\nE -> not H1\nF ->[B] not H3\nH2 => K\n", 2, "A", "B")
        self.assertEqual([r.truth[h].value for h in ("H1", "H2", "H3")], ["false", "true", "false"])
        self.assertEqual([d.code for d in paper("one_of(H1, H2)\nE -> not H1\nH2 => K\n").diags], ["exhaustive"])

    def test_a_failed_prediction_refutes(self):
        r = self.reaches("H1, B => P\nE -> not P\nnot H1 -> K\n", 2, "B")  # only as far as the auxiliary assumption holds
        self.assertIn("predicts something that did not happen", r.truth["H1"].note)
        self.assertEqual([d.code for d in paper("H1, B -> P\nE -> not P\nnot H1 -> K\n").errors], ["unsupported"])  # an empirical arrow has exceptions

    def test_cases(self):
        self.reaches("A => H1 or H2\nH1 => K\nH2 -> K\n", 2, "A")
        self.reaches("A => one_of(H1, H2)\nH1 => P\nP, E -> K\nH2 ->[B] K\n", 2, "A", "B")
        self.assertEqual([d.code for d in paper("A => one_of(H1, H2, H3)\nH1 => K\nH2 -> K\n").errors], ["unsupported"])

    def test_exclusion(self):
        r = self.reaches("exclusive(H1, H2)\nE -> H1\nH1 -> K\n", 2)
        self.assertEqual((r.truth["H2"].value, r.truth["H2"].note), ("false", "H1 excludes it (line 17)"))
        r = paper("exclusive(H1, H2)\nE -> H1\nF -> H2\nH1 -> K\n")
        self.assertEqual([d.msg for d in r.errors], ["both H1 (h1) and H2 (h2) can be derived"])
        r = paper("exclusive(H1, H2)\nE -> H1\nF ~> H2\nH1 -> K\n")
        self.assertEqual(([d.code for d in r.errors], [d.code for d in r.diags]), ([], ["contradiction"]))

    def test_one_contradiction_is_reported_once(self):
        for body in ("E -> C\nF -> not C\nC -> K\n", "C <=> D\nE -> C\nF -> not D\nC -> K\n", "H1 => P\nE -> H1\nF -> not P\nH1 -> K\n"):
            self.assertEqual([d.code for d in paper(body).errors], ["contradiction"], body)

    def test_absence_of_support_is_no_evidence(self):
        r = paper("E -> C\nC, not H1 -> K\n")
        self.assertEqual([d.code for d in r.errors], ["unsupported"])
        self.assertIn("that nothing supports H1 is no evidence against it", r.errors[0].notes)

    def test_hypotheses(self):
        self.assertEqual([d.code for d in paper("E -> K\nH1 => P\n").errors], [])
        r = paper("H1 -> K\n")
        self.assertEqual((r.errors[0].code, r.errors[0].nodes, len(r.errors)), ("unsupported", ["H1"], 1))
        self.assertIn("which the paper itself excludes", paper("E -> not H1\nH1 -> K\n").errors[0].msg)

    def test_impossible_declarations(self):
        r = paper("H1 <=> H2\nH1 xor H2\nE -> K\nH3 or P\n")
        self.assertEqual([(d.code, d.line) for d in r.errors], [("inconsistent", 18)])
        self.assertNotIn("H3", r.errors[0].msg)

    def test_mistakes(self):
        for body, code_ in {"C and D": "syntax", "not C": "syntax", "C xor D xor P -> K": "syntax", "E -> Z or C": "undefined", "Q or C -> K": "type", "C <= D": "syntax", "C or -> K": "syntax", "one_of(C) -> K": "syntax"}.items():
            self.assertIn((code_, 17), [(d.code, d.line) for d in paper(body + "\nE -> K\n").errors], body)

    def test_nothing_is_derived_that_does_not_follow(self):
        rng, names, seen = random.Random(5), ["H1", "H2", "H3", "P"], 0
        lit = lambda: rng.choice(["", "", "not "]) + rng.choice(names)
        form = lambda: rng.choice([lit(), lit(), f"{lit()} or {lit()}", f"{lit()} xor {lit()}", f"({lit()} <=> {lit()})", f"exclusive({', '.join(rng.sample(names, 3))})", f"one_of({', '.join(rng.sample(names, 3))})", f"{lit()} nor {lit()}", f"{lit()} nand {lit()}"])
        for _ in range(1500):
            lines = [f"{', '.join(rng.sample(['A', 'B', 'E', form(), form()], rng.randint(1, 2)))} {rng.choice(['=>', '=>', '->', '~>'])} {rng.choice([form(), form(), 'K'])}" for _ in range(rng.randint(2, 6))]
            r = check(parse("p.ronri", HEAD + "\n".join(lines) + "\n"))
            if any(d.code in ("syntax", "circular") for d in r.errors):
                continue
            rules = []
            for x in lines:
                arrow = next(a for a in ARROW if f" {a} " in x)
                left, right = x.split(f" {arrow} ")
                rules.append((ARROW[arrow], [read(p) for p in split(left)], read(right)))
            every = ["A", "B", "E", *names, "K"]
            worlds = [dict(zip(every, bits)) for bits in itertools.product((True, False), repeat=len(every))]
            for n, grades in r.grades.items():
                if n in r.nodes and r.nodes[n].kind not in ("hypothesis", "formula", "conclusion"):
                    continue
                f = r.paper.formulas.get(n) or (n if n in r.nodes else read(n))  # formulas that no route uses are tidied away
                if set(atoms(f)) - set(every):
                    continue
                for s, h in grades:
                    if any(a[0] == "?" for a in h):
                        continue
                    seen += 1
                    for w in worlds:
                        if w["E"] and all(w[a] for a in h) and all(value(t, w) or not all(value(p, w) for p in ps) for strength, ps, t in rules if strength >= s):
                            self.assertTrue(value(f, w), (lines, n, s, h))
        self.assertGreater(seen, 1500)


class Programs(unittest.TestCase):
    """def and class, with results that exist."""
    SIG = 'def significant(data, key, alpha: number = 0.05):\n    p = data["p", key]\n    return p < alpha\n'
    TEST = SIG + ('def tested(data: program, key: text, fair: assumption "Were they alike?", least=20) -> claim:\n    assert data["n"] >= least, "Is the sample large enough?"\n'
                  '    if significant(data, key):\n        data ->[fair] return\n    elif data["p", key] < 0.1:\n        data ~>[fair] return\n    elif key == "open":\n        pass\n    else:\n        data -> not return\n')
    CLASS = SIG + ('class Experiment:\n    data: program\n    fair: assumption "Were they alike?"\n    alpha: number = 0.05\n    assert data["n"] >= 20, "Is the sample large enough?"\n'
                   '    def effect(key):\n        return data["diff", key]\n    def lowers(key, least=1) -> claim:\n        assert effect(key) > least\n        if significant(data, key, alpha):\n            data ->[fair] return\n        else:\n            data -> not return\n'
                   'class Trial(Experiment):\n    blind: assumption "Was it blind?"\n    def cured(key) -> claim:\n        return = lowers(key)\n')
    HEAD = "question Q: q\nconclusion K: k\n    answers: Q\n    under: A\nassume A: a\nclaim C: c\nhypothesis H: h\n" 'code s = run("s.py")\ncode t = run("s.py", "again")\ncode new = run("s.py", "new")\n'

    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.mkdtemp()
        cls.state = os.environ.get("RONRI_STATE")
        os.environ["RONRI_STATE"] = os.path.join(cls.dir, "state")
        with open(os.path.join(cls.dir, "s.py"), "w") as f:
            f.write('import json\nprint(json.dumps({"p": {"R": 0.001, "M": 0.07, "A": 0.4, "open": 0.3}, "n": 40, "diff": {"R": 6.6, "A": 2}, "xs": [1, 2, 3]}))\n')
        p = parse(cls.path(), cls.HEAD)
        ready = [p.programs["s"], p.programs["t"]]
        code.approve(p, [code.command(x) for x in ready])
        del p.programs["new"]
        code.Session().run(p, False, lambda x: None)

    @classmethod
    def tearDownClass(cls):
        os.environ.pop("RONRI_STATE") if cls.state is None else os.environ.update(RONRI_STATE=cls.state)
        shutil.rmtree(cls.dir)

    @classmethod
    def path(cls):
        return os.path.join(cls.dir, "p.ronri")

    def go(self, body):
        r = check(parse(self.path(), self.HEAD + body))
        r.diags = [d for d in r.diags if d.code not in ("orphan", "open-hypothesis", "not-run") and not (d.code == "unsupported" and d.nodes == ["C"] and "nothing supports" in d.msg)]
        return r

    def test_values(self):
        r = self.go(self.SIG + 's -> C when significant(s, "R")\nC -> K\n')
        self.assertEqual((r.diags, r.truth["K"].value), ([], "true"))
        r = self.go(self.SIG + 's -> C when significant(s, "A") and s["n"] > 3\nC -> K\n')
        self.assertEqual([(d.code, d.msg) for d in r.errors], [("condition", "the condition for C is false: (0.4 < 0.05) and 40 > 3")])
        self.assertEqual(self.go(self.SIG + 's -> K when all(significant(s, k, alpha=0.5) for k in ("R", "A")) and sqrt(s["n"]) > 6 and max(x for x in s["xs"] if x < 3) == 2\n').diags, [])
        r = self.go('def size(x):\n    if x > 5:\n        return "large"\n    return "small"\ns -> K when size(s["diff", "R"]) == "large"\n')
        self.assertEqual((r.diags, r.truth["K"].value), ([], "true"))

    def test_the_result_decides_what_follows(self):
        for key_, grade, truth in (("R", (2, frozenset("A")), "true"), ("M", (1, frozenset("A")), "true")):
            r = self.go(self.TEST + f'H = tested(s, "{key_}", fair=A)\nH -> K\n')
            self.assertEqual((r.errors, r.chosen["H"], r.truth["H"].value), ([], grade, truth))
        r = self.go(self.TEST + 'H = tested(s, "A", fair=A)\nnot H -> K\n')
        self.assertEqual((r.errors, r.truth["H"].value, r.truth["K"].value), ([], "false", "true"))
        self.assertIn("which the paper itself excludes", self.go(self.TEST + 'H = tested(s, "A", fair=A)\nH -> K\n').errors[0].msg)
        r = self.go(self.TEST + 'H = tested(s, "open", fair=A)\ns -> K\n')
        self.assertEqual((r.errors, r.truth["H"].value), ([], "unknown"))

    def test_undecided_before_the_program_has_run(self):
        for conclusion in ("H -> K\n", "not H -> K\n"):
            r = self.go(self.TEST + 'H = tested(new, "A", fair=A)\n' + conclusion)
            self.assertEqual((r.errors, r.truth["K"].value), ([], "unknown"), conclusion)

    def test_tests_of_hypotheses(self):
        for test, want, conclusion in (('s["n"] > 5', "true", "H -> K"), ('s["n"] > 50', "false", "not H -> K")):
            r = check(parse(self.path(), self.HEAD.replace("hypothesis H: h\n", f"hypothesis H: h\n    test: {test}\n") + conclusion + "\n"))
            self.assertEqual(([d.code for d in r.errors], r.truth["H"].value, r.truth["K"].value), (["unsupported"], want, "true"))  # C, which nobody argues for

    def test_requirements(self):
        r = self.go(self.TEST + 'C = tested(s, "R", fair=A, least=50)\nC -> K\n')
        self.assertEqual([(d.code, d.notes[0]) for d in r.errors], [("condition", "Is the sample large enough?")])
        self.assertEqual(r.truth["K"].value, "unknown")
        r = self.go(self.CLASS.replace(">= 20", ">= 200") + 'x = Experiment(s, fair=A)\nC = x.lowers("R")\nC -> K\n')
        self.assertEqual([(d.msg, d.notes[0]) for d in r.errors], [("the assertion is false: 40 >= 200", "every Experiment has to satisfy this: Is the sample large enough?")])
        self.assertIn("does not meet its own standard", r.truth["C"].note)

    def test_classes(self):
        r = self.go(self.CLASS + 'x = Experiment(s, fair=A)\nC = x.lowers("R")\nC -> K when x.effect("R") > x.alpha\n')
        self.assertEqual((r.diags, r.chosen["K"], r.truth["K"].value), ([], (2, frozenset("A")), "true"))
        r = self.go(self.CLASS + "x = Experiment(s, A)\nx.data ->[x.fair] C\nC -> K\n")
        self.assertEqual([x.premises for x in r.rules_to("C")], [["s", "A"]])
        r = self.go(self.CLASS + 'def both(a: Experiment, b: Trial, key) -> claim:\n    assert a.effect(key) * b.effect(key) > 0\n    return = b.cured(key)\n    a.data ->[a.fair] return\nx = Experiment(s, A)\ny = Trial(t, A, blind=A)\nC = both(x, y, "R")\nC -> K\n')
        self.assertEqual((r.diags, sorted(p for x in r.rules_to("C") for p in x.premises)), ([], ["A", "A", "s", "t"]))

    def test_mistakes_are_named(self):
        for text, code_, line, part in [
                ("def f(a: evidence) -> claim:\n    b -> return\n", "undefined", 12, "b is not a parameter of f"), ("def f(a):\n    return a + z\n", "undefined", 12, "z is not"),
                ('def f(a):\n    return s["n"] + a\n', "undefined", 12, "s is not"), ("def f(a):\n    x = 1\n", "syntax", 11, "never says"), ("def f(a):\n    if a > 1:\n        return 2\n", "syntax", 11, "in every case"),
                ("def f(a: evidence):\n    a -> return\n    return 2\n", "syntax", 11, "cannot also"), ("def f(a):\n    return f(a)\n", "undefined", 12, "no function called f"), ("def f(a):\n    a -> return\n", "type", 12, "is a value"),
                ("def f(a: evidense) -> claim:\n    a -> return\n", "type", 11, "no kind"), (TEST_ + 'C = tested(s, "R")\n', "type", 24, "needs \"fair\""), (TEST_ + "C = tested(s, 5, A)\n", "type", 24, "must be a text"),
                (SIG_ + 's -> C when significant(s, "R", 1, 2)\n', "value", 14, "too many arguments"), (SIG_ + 'C = significant(s, "R")\n', "type", 14, "returns a value"),
                (CLASS_ + "def g(a: Experiment) -> claim:\n    a.data -> return\nC = g(s)\n", "type", 33, "must be an Experiment, but s is a program"), (CLASS_ + "def g(a: Experiment) -> claim:\n    a.dat -> return\n", "undefined", 32, "has no dat"),
                (CLASS_ + 'x = Experiment(s, A)\nC = x.lower("R")\n', "undefined", 32, "has no lower"), (CLASS_ + "x = Experiment(s, A)\nx -> C\n", "type", 32, "not a statement"), ("class T(Zzz):\n    a: program\n", "undefined", 11, "no class called Zzz"),
                ("def f(a):\n    else:\n        return 1\n", "syntax", 12, "belongs to no if"), ('def f(a: program) -> claim:\n    if a["n"] > 100:\n        a -> return\nC = f(s)\nC -> K\n', "condition", 14, "no case of f applies: 40 > 100"),
                ("def f(a):\n    x = 1\n        y = 2\n    return x\n", "syntax", 13, "indented"), ("def f(a):\n    return a +\n", "syntax", 12, "not a valid"), ("def f(a):\n    return a.real\n", "undefined", 12, "a.real"),
                ("def max(a):\n    return a\n", "duplicate", 11, "built in"), ("def f(a, a):\n    return a\n", "duplicate", 11, "twice")]:
            found = [(d.code, d.line, d.msg) for d in self.go(text).errors if "nothing supports" not in d.msg]
            self.assertTrue(len(found) == 1 and found[0][:2] == (code_, line) and part in found[0][2], (text, found))

    def test_import(self):
        with open(os.path.join(self.dir, "tools.ronri"), "w") as f:
            f.write(self.CLASS)
        r = self.go('from "tools.ronri" import Trial\nfrom std import significance_test, interval_test, significant\ny = Trial(s, A, blind=A)\nC = y.cured("R")\nH = significance_test(s, "A", A)\nC -> K when significant(s, "R")\n')
        self.assertEqual((r.errors, r.truth["K"].value, r.truth["H"].value), ([], "true", "unknown"))


SIG_, TEST_, CLASS_ = Programs.SIG, Programs.TEST, Programs.CLASS


class Everywhere(unittest.TestCase):
    EXAMPLE = os.path.join(ROOT, "examples", "fall.tex")

    def setUp(self):
        with open(self.EXAMPLE, encoding="utf-8") as f:
            self.src = f.read()

    def test_example(self):
        with tempfile.TemporaryDirectory() as tmp:
            for f in ("fall.tex", "fall.py", "fall.csv"):
                shutil.copy(os.path.join(ROOT, "examples", f), tmp)
            old, path = os.environ.get("RONRI_STATE"), os.path.join(tmp, "fall.tex")
            os.environ["RONRI_STATE"] = os.path.join(tmp, "state")
            try:
                self.assertEqual(check(parse(path)).errors, [])  # nothing is wrong before the first run
                p = parse(path)
                code.approve(p, [code.command(x) for x in p.programs.values()])
                code.Session().run(p, False, lambda x: None)
                r = check(parse(path))
                self.assertEqual([d.msg for d in r.diags], [])
                self.assertEqual((r.truth["H1"].value, r.truth["H2"].value, r.truth["K1"].value, r.chosen["K1"]), ("false", "true", "true", (2, frozenset({"A1", "A2", "A3"}))))
                v = view(path, self.src)
                self.assertEqual((v["nodes"]["H1"]["status"], v["nodes"]["not H1"]["kind"], v["objects"][0]["name"]), ("excluded", "formula", "flat"))
                self.assertTrue(any(e["cls"] == "member" for e in v["edges"]))
                self.assertIn("not H1", render(r))
                worse = check(parse(path, self.src.replace("H2 -> K1", "H2 ~> K1").replace("strength=empirical, ", "")))
                self.assertIn("is now conjecture", Comparison(r, worse).weaker[0])
            finally:
                os.environ.pop("RONRI_STATE") if old is None else os.environ.update(RONRI_STATE=old)

    def test_new_examples_reach_a_folder_with_old_ones(self):
        with tempfile.TemporaryDirectory() as tmp:
            app = App(tmp, "t")
            try:
                app.do_examples()
                self.assertFalse(app.do_list()["examples"])
                os.remove(os.path.join(tmp, "fall.tex"))
                with open(os.path.join(tmp, "sleep.tex"), "w") as f:
                    f.write("mine")
                self.assertTrue(app.do_list()["examples"])
                app.do_examples()
                self.assertTrue(os.path.exists(os.path.join(tmp, "fall.tex")))
                with open(os.path.join(tmp, "sleep.tex")) as f:
                    self.assertEqual(f.read(), "mine")
            finally:
                app.clean()

    def test_edits(self):
        def after(**op):
            e = Editor(self.EXAMPLE, self.src)
            e.apply(op)
            return e.text
        text = after(op="rename", id="H1", name="Linear")
        self.assertIn("one_of(Linear, H2)", text)
        self.assertEqual({d.msg for d in check(parse(self.EXAMPLE, text)).errors}, set())
        text = after(op="delete_node", id="H1")
        self.assertNotIn("one_of", text)
        self.assertEqual([d.code for d in check(parse(self.EXAMPLE, text)).errors if d.code in ("undefined", "syntax")], [])
        text = after(op="add_relation", a="H1", b="H2", how="exclusive")
        self.assertIn("  exclusive(H1, H2)\n", text)
        e = Editor(self.EXAMPLE, self.src.replace("H2 -> K1", "H2, one_of(H1, H2) -> K1"))
        line = next(r.line for r in e.paper.rules if r.target == "K1" and not r.made)
        e.apply(dict(op="set_rule", line=line, strength=1))
        self.assertIn("H2, one_of(H1, H2) ~> K1", e.text)

    def test_conversion(self):
        src = HEAD + "class T:\n    data: evidence\n    def f() -> claim:\n        data -> return\nx = T(E)\nC = x.f()\nA => H1 or H2\nF -> not H1\nC, H2 -> K\n"
        old, new = check(parse("p.ronri", src)), check(parse("p.tex", to_tex(parse("p.ronri", src))))
        self.assertEqual(old.chosen["K"], new.chosen["K"])
        self.assertEqual({k for k, n in old.nodes.items()}, {k for k, n in new.nodes.items()})


if __name__ == "__main__":
    unittest.main()

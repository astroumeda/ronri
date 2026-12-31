"""What if something the paper starts from did not hold?"""
import os
import random

from ronri import whatif
from ronri.check import check
from ronri.parser import parse
from ronri.studio import App

from .test_code import Case

START = "\\documentclass{article}\n\\usepackage{ronri}\n\\begin{document}\n\\section{A}\n\\begin{question}{Q1}\nWhat?\n\\end{question}\n"
ARROW = {1: "~>", 2: "->", 3: "=>"}


def paper(nodes, logic):
    """nodes: (kind, name, options)"""
    body = "".join(f"\\begin{{{k}}}[{o}]{{{i}}}\nText of {i}.\n\\end{{{k}}}\n" for k, i, o in nodes)
    return START + body + "\\begin{logic}\n" + "\n".join(logic) + "\n\\end{logic}\n\\end{document}\n"


class WhatIf(Case):
    def look(self, nodes, logic, what):
        self.r = check(parse("p.tex", paper(nodes, logic)))
        self.assertEqual([d.msg for d in self.r.errors], [])
        got = whatif.aside(self.r, what)
        return got, {e["id"]: e["change"] for e in got["ends"]}

    def test_it_falls_or_stays(self):
        nodes = [("given", "G1", ""), ("evidence", "E1", "cite=lee"), ("claim", "C1", ""), ("conclusion", "K1", "answers=Q1"), ("conclusion", "K2", "answers=Q1")]
        logic = ["E1 -> C1", "C1 -> K1", "G1 -> K2"]
        got, ends = self.look(nodes, logic, "E1")
        self.assertEqual(ends, {"K1": "undecided", "K2": "same"})
        self.assertEqual((got["ends"][0]["way"], got["ends"][0]["before"], got["ends"][0]["after"]), (["E1", "C1"], "empirical", "undecided"))
        self.assertEqual(got["nodes"], {"E1": "aside", "C1": "undecided", "K1": "undecided"})
        self.assertEqual(self.look(nodes, logic, "lee")[1], ends)

    def test_another_way(self):
        nodes = [("assumption", "A1", ""), ("given", "G1", ""), ("evidence", "E1", "cite=lee"), ("evidence", "E2", "cite=kim"), ("conclusion", "K1", "answers=Q1, under=A1")]
        got, ends = self.look(nodes, ["G1 => K1", "E1 -> K1"], "G1")
        self.assertEqual((ends, got["ends"][0]["before"], got["ends"][0]["after"]), ({"K1": "weaker"}, "strict", "empirical"))
        got, ends = self.look(nodes, ["E1 -> K1", "E2 ->[A1] K1"], "E1")
        self.assertEqual((ends, got["ends"][0]["more"]), ({"K1": "assumes"}, ["A1"]))
        self.assertEqual(self.look(nodes, ["E1 -> K1", "E2 ->[A1] K1"], "A1")[1], {"K1": "same"})

    def test_if_an_assumption_holds(self):
        """A statement of the form "if A1" does not need A1, but it needs everything else."""
        nodes = [("assumption", "A1", ""), ("given", "G1", ""), ("claim", "C1", ""), ("conclusion", "K1", "answers=Q1"), ("conclusion", "K2", "answers=Q1, under=A1")]
        logic = ["G1 ->[A1] C1", "lambda A1: C1 -> K1", "C1 -> K2"]
        self.assertEqual(self.look(nodes, logic, "A1")[1], {"K1": "same", "K2": "undecided"})
        self.assertEqual(self.look(nodes, logic, "G1")[1], {"K1": "undecided", "K2": "undecided"})

    def test_a_reply_that_falls(self):
        nodes = [("evidence", "E1", "cite=lee"), ("evidence", "E2", "cite=kim"), ("claim", "C1", ""), ("rebuttal", "R1", ""), ("conclusion", "K1", "answers=Q1")]
        got, ends = self.look(nodes, ["E1 -> K1", "E2 -> C1", "R1 -x K1", "C1 -x R1"], "E2")
        self.assertEqual((ends, got["nodes"]["R1"], got["ends"][0]["way"]), ({"K1": "undecided"}, "stands", ["E2", "C1", "R1"]))

    def test_what_excludes_a_hypothesis(self):
        nodes = [("assumption", "A1", ""), ("given", "G1", ""), ("evidence", "E1", "cite=lee"), ("hypothesis", "H1", ""), ("hypothesis", "H2", ""), ("hypothesis", "P1", ""), ("conclusion", "K1", "answers=Q1, under=A1")]
        logic = ["A1 => one_of(H1, H2)", "H1, G1 => P1", "E1 -> not P1", "H2 -> K1"]
        for what in ("A1", "G1", "E1", "lee"):
            got, ends = self.look(nodes, logic, what)
            self.assertEqual((ends, got["nodes"]["H2"]), ({"K1": "undecided"}, "undecided"), what)
        self.assertEqual(got["nodes"]["H1"], "undecided")  # it is excluded no longer

    def test_a_test_beside_an_argument(self):
        """A test beside an argument is one more check, and no way around what the argument needs."""
        self.put("s.py", "print('p = 0.01')")
        text = paper([("evidence", "E1", "cite=lee"), ("claim", "C1", "test={s[\"p\"] < 0.05}"), ("conclusion", "K1", "answers=Q1")], ['code s = run("s.py")', "E1 -> C1", "C1 -> K1"])
        self.put("p.tex", text)
        r = self.go(parse(self.path))
        self.assertEqual([d.msg for d in r.errors], [])
        for what in ("E1", "s"):
            self.assertEqual(whatif.aside(r, what)["ends"][0]["change"], "undecided", what)

    def test_one_source_behind_two_statements(self):
        nodes = [("evidence", "E1", "cite={lee, kim}"), ("evidence", "E2", "cite=lee"), ("conclusion", "K1", "answers=Q1"), ("conclusion", "K2", "answers=Q1")]
        got, ends = self.look(nodes, ["E1 -> K1", "E2 -> K2"], "lee")
        self.assertEqual((ends, got["ids"], got["also"]), ({"K1": "undecided", "K2": "undecided"}, ["E1", "E2"], {"E1": ["kim"]}))

    def test_the_list(self):
        nodes = [("evidence", "E1", "cite=lee"), ("given", "G1", ""), ("given", "G2", ""), ("assumption", "A1", ""), ("conclusion", "K1", "answers=Q1, under=A1"), ("conclusion", "K2", "answers=Q1")]
        r = check(parse("p.tex", paper(nodes, ["E1, G1 ->[A1] K1", "G2 => K2", "E1 -> K2"])))
        got = whatif.all_aside(r)
        self.assertEqual([(x["what"], x["checked"], [(e["id"], e["change"]) for e in x["ends"]]) for x in got],
                         [("G1", False, [("K1", "undecided")]), ("A1", False, [("K1", "undecided")]), ("E1", True, [("K1", "undecided")]), ("lee", True, [("K1", "undecided")]), ("G2", False, [("K2", "weaker")])])

    def test_what_cannot_be_set_aside(self):
        nodes = [("given", "G1", ""), ("conclusion", "K1", "answers=Q1")]
        for what in ("K1", "Q1", "nobody"):
            with self.assertRaises(ValueError):
                self.look(nodes, ["G1 -> K1"], what)

    def test_nothing_else_changes(self):
        """The result that is on the screen stays as it is, however often something is set aside."""
        for name in ("sleep", "fall", "pendulum"):
            path = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "examples", name + ".tex")
            r = check(parse(path))
            state = lambda: repr((r.overview(), [vars(d) for d in r.diags], list(r.nodes), r.rules, r.truth, r.grades))
            before = state()
            first, again = whatif.all_aside(r), whatif.all_aside(r)
            self.assertEqual((state(), again), (before, first))

    def test_the_page(self):
        self.put("p.tex", paper([("given", "G1", ""), ("conclusion", "K1", "answers=Q1")], ["G1 -> K1"]))
        app = App(self.dir, "t")
        self.assertEqual(app.do_aside("p.tex", self.text(), "G1")["ends"][0]["change"], "undecided")
        self.assertEqual([x["what"] for x in app.do_aside_all("p.tex", self.text())["items"]], ["G1"])

    def test_against_a_plain_calculation(self):
        """The same question answered by a few lines that know nothing of the checker, for papers made at random."""
        rng, met = random.Random(5), set()
        for _ in range(150):
            roots = [f"G{k}" for k in range(1, 4)]
            assumed = [f"A{k}" for k in range(1, 4)]
            claims, rules = [f"C{k}" for k in range(1, 6)], []
            for k, c in enumerate(claims + ["K1"]):
                for _ in range(rng.choice([1, 1, 2, 2, 3])):
                    pool = roots + claims[:k]
                    premises = sorted(set(rng.choices(pool, k=rng.choice([1, 2, 2]))))
                    with_ = sorted(set(rng.sample(assumed, rng.choice([0, 0, 1, 2]))))
                    off = sorted(rng.sample(assumed, rng.choice([0, 0, 0, 1])))
                    rules.append((premises + with_, c, rng.choice([1, 2, 3]), off, with_))
            shown = [(f"lambda {', '.join(o)}: " if o else "") + f"{', '.join(p[:len(p) - len(w)])} {ARROW[s]}{'[' + ', '.join(w) + ']' if w else ''} {t}" for p, t, s, o, w in rules]
            nodes = [("given", g, "") for g in roots] + [("assumption", a, "") for a in assumed] + [("claim", c, "") for c in claims] + [("conclusion", "K1", "answers=Q1, under={A1, A2, A3}")]
            r = check(parse("p.tex", paper(nodes, shown)))
            self.assertEqual([d.msg for d in r.errors], [])

            def firm(gone):
                got = {x: 3 for x in roots + assumed if x not in gone}
                while True:
                    size = dict(got)
                    for premises, t, s, off, _ in rules:
                        if t not in gone:
                            there = firm(gone - set(off)) if gone & set(off) else got
                            got[t] = max(got.get(t, 0), min([s] + [there.get(p, 0) for p in premises]))
                    if got == size:
                        return got
            for what in roots + assumed + claims:
                was, now = firm(frozenset()), firm(frozenset([what]))
                got = whatif.aside(r, what)
                want = {x: "aside" if x == what else "undecided" if not now.get(x) else "weaker" for x in roots + assumed + claims + ["K1"] if x == what or now.get(x, 0) < was[x]}
                self.assertEqual(got["nodes"], want, (what, shown))
                met |= set(want.values()) | {got["ends"][0]["change"]}
        self.assertEqual(met, {"aside", "undecided", "weaker", "assumes", "same"})


del Case

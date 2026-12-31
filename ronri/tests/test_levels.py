"""The four levels of the map: what is hidden is merged, and never looks better than it is."""
import os
import random
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from ronri.check import MAX_ROUTES, check
from ronri.graph import render
from ronri.levels import SHOW, chart, fold, recompute, trouble
from ronri.parser import parse

EXAMPLES = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "examples")
PAPER = r"""\documentclass{article}\usepackage{ronri}\title{T}
\begin{document}
\begin{story}[one={\states{K1}{It works.}}]
  \beat{Q1}{Does it work?}
  \beat{C1}{The first part works.}
  \beat{C2}{So does the second.}
  \beat{K1}{It works.}
\end{story}
\begin{abstract}\states{Q1}{q} \states{K1}{k}\end{abstract}
\section{One}
\begin{question}{Q1}Does it work?\end{question}
\begin{evidence}{E1}Seen.\end{evidence}
\begin{assumption}{A1}Fair.\end{assumption}
\begin{claim}{C0}A step between.\end{claim}
\begin{claim}{C1}First.\end{claim}
\begin{claim}{C2}Second.\end{claim}
\begin{conclusion}[answers=Q1, under=A1]{K1}It works.\end{conclusion}
\begin{conclusion}[answers=Q1, under=A1]{K2}More.\end{conclusion}
\begin{logic}
E1 -> C1
C1, A1 ~> C0
C0 => C2
C2 -> K1
C1, A1 -> K2
\end{logic}
\end{document}
"""


def paper(change=lambda t: t):
    return check(parse("x.tex", change(PAPER)))


def invented(seed: int) -> str:
    pick = random.Random(seed)
    kinds, made, src = ["given", "assume", "evidence", "claim", "claim", "claim", "hypothesis", "conclusion"], [], ["question Q1: q"]
    for j in range(pick.randint(4, 11)):
        kind = pick.choice(kinds) if j else "evidence"
        made.append((f"{kind[0].upper()}{j}x", kind))
        src.append(f"{kind} {made[-1][0]}: text {j}")
    ids, free = [i for i, _ in made], [i for i, k in made if k == "assume"]
    for j, (i, kind) in enumerate(made):
        for _ in range(pick.randint(1, 3) if kind in ("claim", "conclusion", "hypothesis") else 0):
            pool = [p for p in (ids if pick.random() < .15 else ids[:j] or ids) if p != i]
            pre = pick.sample(pool, min(pick.randint(1, 3), len(pool)))
            off = f"lambda {pick.choice(free)}: " if free and pick.random() < .2 else ""
            src.append(f"{off}{', '.join(pre)} {pick.choice(['=>', '->', '~>'])} {i}")
    if pick.random() < .4:
        src += ["rebuttal R1: but", f"R1 -x {pick.choice(ids)}"]
    return "\n".join(src) + "\n"


class Levels(unittest.TestCase):
    def papers(self):
        for f in sorted(os.listdir(EXAMPLES)):
            if f.endswith(".tex"):
                yield f, check(parse(os.path.join(EXAMPLES, f)))
        yield "PAPER", paper()
        for k in range(150):
            yield f"invented {k}", check(parse("x.ronri", invented(k)))

    def test_what_is_merged_gives_what_the_full_calculation_gives(self):
        looked = 0
        for name, r in self.papers():
            if any(len(g) >= MAX_ROUTES for g in r.grades.values()):
                continue
            for shown in (SHOW, ("question", "conclusion")):
                visible = {i for i, n in r.nodes.items() if n.kind in shown}
                ways = fold(r, visible)
                if ways is None:
                    continue
                again = recompute(r, visible, ways)
                for i in visible:
                    looked += 1
                    self.assertEqual(set(again[i]), set(r.grades.get(i, [])), (name, i))
        self.assertGreater(looked, 500)

    def test_trouble_is_seen_from_every_level(self):
        for name, r in self.papers():
            for level in (1, 2, 3) if r.paper.story else (1, 3):
                got = chart(r, level)
                seen = set(got["boxes"]) | {m["id"] for b in got["boxes"].values() for m in b["marks"]} | {m["id"] for m in got["marks"]} | {m["id"] for a in got["merged"] for m in a["marks"]}
                self.assertEqual(set(trouble(r)) - seen, set(), (name, level))

    def test_one_error_below(self):
        r = paper(lambda t: t.replace("E1 -> C1\n", ""))
        self.assertIn("unsupported", {d.code for d in r.errors})
        for level, box in ((1, "K1"), (2, "§2")):
            self.assertIn("C1", [m["id"] for m in chart(r, level)["boxes"][box]["marks"]])
        r = paper(lambda t: t.replace("C0 => C2", "C0 => C2\nE2 -> C2").replace("\\begin{assumption}", "\\begin{evidence}[judged=false, by={A. Person}]{E2}Else.\\end{evidence}\n\\begin{assumption}"))
        for level in (1, 2, 3):
            got = chart(r, level)
            self.assertIn("E2", [m["id"] for b in got["boxes"].values() for m in b["marks"]] + [m["id"] for m in got["marks"]], level)

    def test_an_arrow_through_a_hidden_box(self):
        r = paper()
        got = chart(r, 2)
        self.assertEqual([b for b in got["boxes"]], ["§1", "§2", "§3", "§4", "K2"])
        arrow = next(m for m in got["merged"] if m["target"] == "C2")
        self.assertEqual((arrow["premises"], arrow["strength"], arrow["through"], arrow["with"], arrow["assumptions"]), (["C1"], 1, ["C0"], ["A1"], ["A1"]))
        self.assertEqual({(e["a"], e["b"], e["cls"]) for e in got["edges"]}, {("§2", "§3", "conjecture"), ("§3", "§4", "empirical"), ("§2", "K2", "empirical"), ("§4", "§1", "answers"), ("K2", "§1", "answers")})
        self.assertTrue(got["boxes"]["K2"]["outside"])
        self.assertEqual(got["boxes"]["§3"]["grade"], dict(strength=1, hole=False, assumptions=["A1"]))
        self.assertLess(got["boxes"]["§1"]["y"], got["boxes"]["§2"]["y"])

    def test_the_weakest_arrow_on_the_way_is_not_enough(self):
        r = check(parse("x.ronri", "question Q1: q\nevidence E1: e\nclaim C1: a\nclaim C2: b\nclaim C3: weak\nconclusion K1: k\n    answers: Q1\nE1 -> C1\nE1 ~> C3\nC1, C3 => C2\nC2 => K1\n"))
        for hidden in ({"C2", "C3"},):
            ways = fold(r, set(r.nodes) - hidden)["K1"]
            self.assertEqual({tuple(x for x, _ in w): g for w, g in ways.items()}, {("C1", "E1"): [(1, frozenset())]})

    def test_a_way_that_does_not_hold_is_still_drawn(self):
        r = check(parse("x.ronri", "question Q1: q\nevidence E1: e\nclaim C1: a\nassume A1: x\nclaim C2: nothing\nconclusion K1: k\n    answers: Q1\nE1 -> C1\nC1, C2 => K1\n"))
        got = chart(r, 3)
        self.assertEqual(len(got["merged"]), 1)
        ways = fold(r, {"C1", "K1"})["K1"]
        self.assertEqual(list(ways.values()), [[(3, frozenset({"?C2"}))]])
        r = check(parse("x.ronri", "question Q1: q\nevidence E1: e\nclaim C1: a\nhypothesis H1: perhaps\nconclusion K1: k\n    answers: Q1\nE1 -> C1\nC1, H1 => K1\n"))
        self.assertEqual(list(fold(r, {"C1", "K1"})["K1"].values()), [[(3, frozenset({"?H1"}))]])
        r.rules = [x for x in r.rules if not x.hole]  # as if nothing stood in for the missing support
        self.assertEqual(list(fold(r, {"C1", "K1"})["K1"].values()), [[(3, frozenset({"!H1"}))]])
        self.assertEqual(recompute(r, {"C1", "K1"}, fold(r, {"C1", "K1"}))["K1"], [])

    def test_open_and_close(self):
        r = paper()
        closed, opened = chart(r, 3), chart(r, 3, ["C1"])
        self.assertEqual(set(opened["boxes"]) - set(closed["boxes"]), {"E1"})
        self.assertEqual((closed["boxes"]["C1"]["holds"], closed["boxes"]["C1"]["open"], opened["boxes"]["C1"]["open"]), (1, False, True))
        got = chart(r, 1, ["K1", "§2", "C1"])
        self.assertEqual(list(got["boxes"]), ["§t", "§0", "Q1", "K1", "§2", "C1", "E1", "§3", "§4", "K2"])
        self.assertIn(("E1", "C1", "member"), {(e["a"], e["b"], e["cls"]) for e in got["edges"]})

    def test_where_something_is(self):
        r = paper()
        self.assertEqual(chart(r, 1)["home"]["E1"], ["K1", "K2"])
        self.assertEqual(chart(r, 2)["home"]["C1"], ["§2"])
        self.assertEqual(chart(r, 3)["home"]["A1"], ["C0", "K2"])

    def test_no_boxes_on_top_of_each_other(self):
        for name, r in self.papers():
            for level in (1, 2, 3) if r.paper.story else (1, 3):
                b = list(chart(r, level, list(r.nodes) + ["§1", "§2", "§3", "§4"])["boxes"].values())
                for i, p in enumerate(b):
                    for q in b[:i]:
                        apart = abs(p["x"] - q["x"]) >= (p["w"] + q["w"]) / 2 - .01 or p["y"] + p["h"] <= q["y"] + .01 or q["y"] + q["h"] <= p["y"] + .01
                        self.assertTrue(apart, (name, level, p["id"], q["id"]))

    def test_without_a_story(self):
        r = check(parse("x.ronri", invented(3)))
        self.assertRaises(ValueError, chart, r, 2)
        self.assertRaises(ValueError, chart, r, 7)
        chart(r, 1)

    def test_too_many_ways(self):
        src = ["question Q1: q", "conclusion K1: k\n    answers: Q1", "claim T: t"]
        for k in range(12):
            src += [f"evidence E{k}: e", f"claim C{k}: c", f"claim D{k}: d", f"E{k} -> C{k}", f"E{k} ~> D{k}", f"given G{k}: g", f"equation X{k}: x"]
        src += [f"C{k} => X{k}" for k in range(12)] + [f"D{k} => X{k}" for k in range(12)] + [", ".join(f"X{k}" for k in range(12)) + " => K1"]
        got = chart(check(parse("x.ronri", "\n".join(src) + "\n")), 3)
        self.assertTrue(got["together"])
        self.assertEqual(len([m for m in got["merged"] if m["target"] == "K1"]), 1)

    def test_the_page_has_the_same_switch(self):
        page = render(paper())
        for level in "1234":
            self.assertIn(f'data-level="{level}"', page)
        self.assertIn('data-level="2" disabled', render(check(parse("x.ronri", invented(3)))))


if __name__ == "__main__":
    unittest.main()

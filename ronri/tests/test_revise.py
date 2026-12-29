"""Does a revision keep the argument? Strength, assumptions, rebuttals, names."""
import itertools
import os
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

from ronri.check import check
from ronri.library import Library, review
from ronri.mcp import call
from ronri.parser import parse
from ronri.revise import Comparison, lines

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PAPER = os.path.join(ROOT, "examples", "sleep.tex")
with open(PAPER, encoding="utf-8") as f:
    SRC = f.read()


def compare(old, new, path="p.ronri"):
    return Comparison(check(parse(path, old)), check(parse(path, new)))


class Example(unittest.TestCase):
    def go(self, *swaps, base=SRC, path=PAPER):
        new = base
        for a, b in swaps:
            self.assertIn(a, new)
            new = new.replace(a, b)
        return compare(base, new, path)

    def test_same(self):
        c = self.go()
        self.assertEqual((c.weaker, c.unsure, c.stronger, c.kept), ([], [], [], 1))
        self.assertIn("as strongly as before", c.verdict)

    def test_weaker_though_it_has_no_error(self):
        swaps = ("strength=empirical, ", ""), ("fig:recall ->[A1] C1", "fig:recall ~>[A1] C1")
        c = self.go(*swaps)
        self.assertEqual(c.new.errors, [])
        self.assertEqual(len(c.weaker), 1)
        self.assertRegex(c.weaker[0], r"^K1 .* is now conjecture, no longer empirical \(line \d+, tab:recall, fig:recall, A1 ~> C1\)$")
        self.assertEqual(c.verdict, "")

    def test_one_more_assumption(self):
        new = "\\begin{assumption}{A3}\nMemory is recall.\n\\end{assumption}\n\\section{Results}"
        c = self.go(("\\section{Results}", new), ("C1, G1 ->[A2] K1", "C1, G1 ->[A2, A3] K1"), ("under={A1, A2, R2}", "under={A1, A2, A3, R2}"))
        self.assertEqual(c.new.errors, [])
        self.assertRegex(c.weaker[0], r"^K1 .* now also assumes A3 \(Memory is recall\) \(line \d+, .*A3 -> K1\)$")

    def test_one_more_limitation(self):
        new = "\\begin{rebuttal}[concede]{R3}\nOnly one night was tested.\n\\end{rebuttal}\n\\section{Conclusion}"
        c = self.go(("\\section{Conclusion}", new), ("R2 -x K1", "R2 -x K1\n  R3 -x C1"), ("R2}]{K1}", "R2, R3}]{K1}"))
        self.assertIn("now also admits the limitation R3 (Only one night was tested) (R3 is conceded against C1)", c.weaker[0])

    def test_new_names_are_not_a_loss(self):
        for a, b in (("A1", "Alike"), ("K1", "Main"), ("R2", "Young"), ("C1", "Recall")):
            c = self.go((a, b))
            self.assertEqual((c.weaker, c.unsure, c.stronger), ([], [], []), a)

    def test_swapped_names(self):
        c = self.go(("A1", "A9"), ("A2", "A1"), ("A9", "A2"))
        self.assertEqual((c.weaker, c.unsure, c.stronger), ([], [], []))

    def test_an_assumption_that_says_something_else(self):
        c = self.go(("The two groups were alike in every respect other than sleep.", "The two groups were identical."))
        self.assertEqual((c.weaker, c.verdict), ([], ""))
        self.assertIn("relies on A1, whose wording has changed", c.unsure[0])

    def test_an_assumption_turned_into_a_given_is_shown(self):
        c = self.go(("\\begin{assumption}{A2}", "\\begin{given}{A2}"), ("was consolidated.\n\\end{assumption}", "was consolidated.\n\\end{given}"))
        self.assertIn("no longer assumes A2", c.stronger[0])
        self.assertTrue(c.stronger[0].endswith("which is now given"), c.stronger)

    def test_rebuttals(self):
        c = self.go(("[concede]{R2}", "{R2}"))
        self.assertIn("now faces R2", c.weaker[0])
        self.assertEqual(c.stronger, [])
        back = Comparison(c.new, c.old)  # to admit what stood unanswered is no loss
        self.assertEqual(back.weaker, [])

    def test_gaps_and_removal(self):
        self.assertIn("has lost its support: nothing complete leads to C1", self.go(("tab:recall, fig:recall ->[A1] C1", "... -> C1")).weaker[0])
        gone = SRC[:SRC.index("\\begin{conclusion}")] + SRC[SRC.index("\\end{conclusion}") + 16:]
        self.assertIn("K1 (Sleep loss impairs memory consolidation) is gone", compare(SRC, gone, PAPER).weaker)
        c = compare(SRC.replace("tab:recall, fig:recall ->[A1] C1", "... -> C1"), SRC, PAPER)
        self.assertEqual(c.weaker, [])
        self.assertIn("now has complete support: empirical", c.stronger[0])

    def test_a_result_that_changes_the_verdict(self):
        with tempfile.TemporaryDirectory() as tmp:
            for f in ("sleep.tex", "sleep.py", "sleep_figure.py", "sleep.csv", "references.bib", "sleep-recall.pdf"):
                shutil.copy(os.path.join(ROOT, "examples", f), tmp)
            path, env = os.path.join(tmp, "sleep.tex"), os.environ.get("RONRI_STATE")
            os.environ["RONRI_STATE"] = os.path.join(tmp, "state")
            try:
                from ronri import code
                paper = parse(path)
                code.approve(paper, [code.command(p) for p in paper.programs.values()])
                code.Session().run(paper, False, lambda p: None)
                self.assertEqual(check(parse(path, SRC)).truth["K1"].value, "true")
                self.assertEqual(self.go(path=path).weaker, [])
                false = self.go(("< 0.05", "< 0.00001"), path=path)
                self.assertIn("was established and is now undecided", false.weaker[0])
                unrun = self.go(('run("sleep.py",', 'run("sleep.py", "--all",'), path=path)
                self.assertEqual(unrun.weaker, [])
                self.assertIn("undecided until the programs have run", unrun.unsure[0])
            finally:
                os.environ.pop("RONRI_STATE") if env is None else os.environ.update(RONRI_STATE=env)


class Routes(unittest.TestCase):
    BASE = "question Q: 問い\nassume A: 仮定\nassume B: 別の仮定\nevidence E: 観測\n    source: 図1\nclaim C: 主張\nconclusion K: 結論\n    answers: Q\n    under: A, B\n"

    def test_a_second_way_is_lost(self):
        both = self.BASE + "given M: 既知\nM, A => C\nE -> C\nC => K\n"
        c = compare(both, both.replace("E -> C\n", ""))
        self.assertIn("K (結論) has lost a way to reach it: empirical, without any assumption", c.weaker)
        self.assertEqual(compare(both.replace("E -> C\n", ""), both).weaker, [])

    def test_of_two_ways_lost_the_stronger_is_named(self):
        ways = ["M =>[A] K", "M ->[B] K", "M ~> K"]
        src = "question Q: 問い\nconclusion K: 結論\n    answers: Q\ngiven M: 既知\nassume A: 仮定\nassume B: 別の仮定\n"
        for order in itertools.permutations(ways):
            c = compare(src + "\n".join(order) + "\n", src + ways[2] + "\n")
            self.assertEqual(c.weaker, ["K (結論) has lost a way to reach it: strict, assuming only A"])

    def test_a_claim_is_named_only_if_no_conclusion_suffers(self):
        side = self.BASE + "claim D: 補足\nE -> C\nC -> K\nE -> D\n"
        self.assertEqual([x.split()[0] for x in compare(side, side.replace("E -> D", "E ~> D")).weaker], ["D"])
        self.assertEqual([x.split()[0] for x in compare(side, side.replace("E -> C", "E ~> C")).weaker], ["K"])

    def test_lambda(self):
        src = self.BASE + "E, A -> C\nlambda A: C => K\n"
        self.assertIn("now also assumes A (仮定)", compare(src, src.replace("lambda A: ", "")).weaker[0])


def paper(rng, rules=None):
    if rules is None:
        rules = [rule(rng) for _ in range(rng.randint(4, 9))]
    head = "".join(f"assume {a}: 仮定{a}\n" for a in "XYZ") + "given G: 既知\n" + "".join(f"claim C{i}: 主張{i}\n" for i in range(3)) + "conclusion K: 結論\n"
    return head + "".join((f"lambda {d}: " if d else "") + f"{', '.join(ps)} {arrow} {t}\n" for ps, arrow, t, d in rules), rules


def rule(rng):
    return (rng.sample(["X", "Y", "Z", "G", "C0", "C1", "C2"], rng.randint(1, 3)), rng.choice(["=>", "->", "~>"]), rng.choice(["C0", "C1", "C2", "K", "K"]), rng.choice(["", "", "", "X", "Y"]))


def reach(rules):
    """The definition, computed another way: what can K reach if exactly these assumptions are granted?"""
    sets = [frozenset(c) for k in range(4) for c in itertools.combinations("XYZ", k)]
    best = {h: 0 for h in sets}
    for s in (1, 2, 3):
        true = {h: set(h) | {"G"} for h in sets}
        while True:
            size = sum(map(len, true.values()))
            for ps, arrow, t, d in rules:
                for h in sets:
                    if {"=>": 3, "->": 2, "~>": 1}[arrow] >= s and set(ps) <= true[h | set(d)]:
                        true[h].add(t)
            if sum(map(len, true.values())) == size:
                break
        for h in sets:
            best[h] = s if "K" in true[h] else best[h]
    return best


class Laws(unittest.TestCase):
    """The map between two papers exists exactly if K reaches at least as much under every set of assumptions."""

    def test_against_the_definition(self):
        rng, seen = random.Random(7), {True: 0, False: 0}
        for _ in range(1200):
            old, rules = paper(rng)
            new = list(rules)
            for _ in range(rng.randint(1, 2)):
                at = rng.randrange(len(new))
                new = rng.choice([new[:at] + new[at + 1:] or new, new + [rule(rng)], new[:at] + [rule(rng)] + new[at + 1:]])
            text, _ = paper(rng, new)
            a, b = reach(rules), reach(new)
            holds = all(a[h] <= b[h] for h in a)
            c = compare(old, text)
            named = [x for x in c.weaker if x.startswith("K ")]
            self.assertEqual(not named, holds, f"{old}\n---\n{text}\n{c.weaker}")
            if named and any(a.values()) and not any(b.values()):
                self.assertIn("lost its support", named[0])
            seen[holds] += 1
        self.assertGreater(min(seen.values()), 150, seen)

    def test_identity_and_composition(self):
        rng, chains = random.Random(11), 0
        for _ in range(500):
            a, rules = paper(rng)
            b, more = paper(rng, rules + [rule(rng)])
            c, _ = paper(rng, [x for i, x in enumerate(more) if i != rng.randrange(len(more))])
            self.assertEqual(compare(a, a).weaker, [])
            if not compare(a, b).weaker and not compare(b, c).weaker:
                chains += 1
                self.assertEqual([x for x in compare(a, c).weaker if x.startswith("K ")], [])
        self.assertGreater(chains, 50)


class Everywhere(unittest.TestCase):
    WEAK = SRC.replace("strength=empirical, ", "").replace("fig:recall ->[A1] C1", "fig:recall ~>[A1] C1")

    def test_review_and_mcp(self):
        r = review(SRC, self.WEAK, PAPER)
        self.assertEqual((r["fresh"], len(r["weaker"]), r["unsure"], r["verdict"]), ([], 1, [], ""))
        with tempfile.TemporaryDirectory() as tmp:
            lib = Library(tmp)
            lib.write("p.tex", SRC, None)
            self.assertIn("Weaker than before:\n- K1", call(lib, "check_text", dict(paper="p.tex", text=self.WEAK), "t"))
            self.assertIn("as strongly as before", call(lib, "check_text", dict(paper="p.tex", text=SRC), "t"))
            self.assertIn("which the author will see:\n- K1", call(lib, "propose_revision", dict(paper="p.tex", text=self.WEAK, summary="s"), "t"))
            self.assertEqual(lib.read("p.tex"), SRC)

    def test_command(self):
        with tempfile.TemporaryDirectory() as tmp:
            a, b = os.path.join(tmp, "a.tex"), os.path.join(tmp, "b.tex")
            for p, t in ((a, SRC), (b, self.WEAK)):
                with open(p, "w", encoding="utf-8") as f:
                    f.write(t)
            run = lambda *x: subprocess.run([sys.executable, "-m", "ronri", "compare", *x], cwd=ROOT, capture_output=True, text=True, timeout=60)
            got = run(a, b)
            self.assertEqual(got.returncode, 1, got.stderr)
            self.assertIn("K1 (Sleep loss impairs memory consolidation) is now conjecture", got.stdout)
            self.assertEqual(run(a, a).returncode, 0)
            self.assertEqual(run(a, a + "x").returncode, 2)


if __name__ == "__main__":
    unittest.main()

"""Reported statistics, computed again."""
import random
import unittest

from ronri.check import check
from ronri.edit import Editor
from ronri.parser import parse
from ronri.stats import of_paper, p_value, show_p
from ronri.studio import view


def said(text):
    doc = "\\begin{document}\n" + text + "\n\\end{document}"
    return [(f.msg, doc[f.fix[0]:f.fix[1]] + " to " + f.fix[2] if f.fix else None) for f in of_paper(doc)]


class Statistics(unittest.TestCase):
    def test_distributions(self):
        for kind, x, df, p in [("t", 2.0243941639, (38,), .05), ("t", 12.7062047364, (1,), .05), ("F", 3.1588427192, (2, 57), .05), ("F", 4.0011913768, (1, 60), .05), ("c", 3.8414588207, (1,), .05),
                               ("c", 124.3421134, (100,), .05), ("c", 6.6348966, (1,), .01), ("z", 2.5758293035, (), .01), ("r", .361007, (28,), .05), ("t", 0, (5,), 1), ("F", 0, (2, 9), 1), ("c", 0, (3,), 1)]:
            self.assertAlmostEqual(p, p_value(kind, x, df), 6, (kind, x, df))
        for x, df in [(2.3, 17), (.4, 3), (6, 80)]:  # t squared is F, z squared is chi squared
            self.assertAlmostEqual(p_value("t", x, (df,)), p_value("F", x * x, (1, df)), 12)
            self.assertAlmostEqual(p_value("z", x, ()), p_value("c", x * x, (1,)), 12)

    def test_what_agrees(self):
        for t in [r"$t(38) = 2.10$, $p = .042$", r"\textit{t}(38) = 2.10, \textit{p} = 0.04", r"$F_{2,57}=4.10$, $p<.05$", r"$F(1, 20) = 12$, ns", r"$\chi^2(1, N = 90) = 3.50$, $p = .061$", r"$\chi^{2}_{(1)} = 3.50$, $p > .05$",
                  r"$r(28) = .45$, $p = .013$", r"$z = -2.58$, $p = .010$", r"$t(120) = 8.1$, $p = 4.6 \times 10^{-13}$", r"$t(38) = 2.10$, $d = 0.66$, 95\% CI [0.02, 1.30], $p = .042$",
                  r"$t(38) = 2.1$, one-tailed $p = .021$", r"$t(38) = 2.1$, $p = .13$, Bonferroni-corrected", r"A permutation test gave $t(38) = 2.1$, $p = .13$.", r"$t(38) = 2.10$. For the others, $p = .9$",
                  r"$t(9) = 1.0$, $p > .05$", r"at a depth $z = 3.2$ m the pressure is $p = 0.5$ MPa", r"at $z = 3.2$ we have $p = 1.5$", r"at zero momentum, $p = 0$", r"$T(10) = 300$ K, $p = 0.5$", r"% $t(38) = 2.10$, $p = .42$",
                  r"12 of 40 (30\%), 1/3 (33\%), 2/3 of them (66\%), 1,200 of the 4,000 participants (30.0\%)", r"$M = 5$, $SD = 1$, 95\% CI [4.5, 5.5]", r"$d = 0.66$, 95\% CI [0.67, 1.3]", r"$t(38)=2.10$ was found (Table 3). In the second study, $p < .001$"]:
            self.assertEqual([], said(t), t)

    def test_what_does_not(self):
        for t, msg, fix in [(r"$t(38) = 2.10$, $p = .42$", "t(38) = 2.10 gives p = .042, but the text says p = .42", ".42 to .042"), (r"\textit{t}(38) = 2.10, \textit{p} = 0.021", "t(38) = 2.10 gives p = 0.042, but the text says p = 0.021", "0.021 to 0.042"),
                            (r"$F(2, 57) = 1.10$ ($p < .05$)", "F(2, 57) = 1.10 gives p = .340, but the text says p < .05", None), (r"$\chi_{1}^{2} = 3.50$, $p = .03$", "χ_1^2 = 3.50 gives p = .061, but the text says p = .03", ".03 to .061"),
                            (r"$t(38) = 2.10$, $p = .000$", "p = .000: a p value is never 0", None), (r"$t(38) = 2.10$, $p = 4.2$", "p = 4.2: a p value is at most 1", None), (r"$t(38) = 9.10$, $p = .2$", "t(38) = 9.10 gives p < .001, but the text says p = .2", None),
                            (r"$t(38)=2.10$, $p = \val{s}{0.2}$", "t(38)=2.10 gives p = 0.042, but the text says p = 0.2", None), (r"$t(38) = 2.1$, $p = .013$, Bonferroni-corrected", "t(38) = 2.1 gives p = .042, but the text says p = .013", ".013 to .042"),
                            (r"$r(28) = 1.45$, $p = .013$", "r(28) = 1.45: a correlation lies between -1 and 1", None), (r"12 of 40 participants (35\%)", "12 of 40 is 30%, but the text says 35%", "35 to 30"), (r"$d = 0.66$, 95\% CI [0.80, 1.30]", "d = 0.66 lies outside its own confidence interval, 0.80 to 1.30", None),
                            (r"$d = 0.66$, 95\% CI [1.30, 0.20]", "the interval from 1.30 to 0.20 ends before it begins", None)]:
            self.assertEqual([(msg, fix)], said(t), t)

    def test_correct_reports_are_never_questioned(self):
        r = random.Random(11)
        for _ in range(4000):
            kind = r.choice("tFcrz")
            df = {"t": (r.randrange(1, 300),), "F": (r.randrange(1, 9), r.randrange(2, 200)), "c": (r.randrange(1, 30),), "r": (r.randrange(3, 200),), "z": ()}[kind]
            x = {"t": r.uniform(-6, 6), "F": r.uniform(0, 12), "c": r.uniform(0, 60), "r": r.uniform(-.99, .99), "z": r.uniform(-5, 5)}[kind]
            p = p_value(kind, x, df)
            head = {"t": "t(%d)", "F": "F(%d, %d)", "c": "\\chi^2(%d)", "r": "r(%d)", "z": "z"}[kind] % df
            tail = show_p(p) if r.random() < .5 or p < .001 else f"= {p:.2f}" if p >= .005 else "< .01"
            t = f"${head} = {x:.2f}$, $p {tail}$"
            self.assertEqual([], said(t), (t, p))

    def test_in_a_paper(self):
        doc = "\\documentclass{article}\n\\usepackage{ronri}\n\\begin{document}\n\\begin{claim}{C1}\nIt was faster, $t(38) = 2.10$, $p = .42$.\n\\end{claim}\n\\end{document}\n"
        d = next(d for d in check(parse("/x/p.tex", doc)).diags if d.code == "statistics")
        self.assertEqual(("warning", 5), (d.level, d.line))
        fix = next(d for d in view("/x/p.tex", doc)["diags"] if d["code"] == "statistics")["fixes"]
        self.assertEqual("Write .042", fix[0]["label"])
        ed = Editor("/x/p.tex", doc)
        ed.apply(fix[0]["ops"][0])
        self.assertIn("$p = .042$", ed.text)
        self.assertNotIn("statistics", [d.code for d in check(ed.paper).diags])


if __name__ == "__main__":
    unittest.main()

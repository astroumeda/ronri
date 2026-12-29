import contextlib
import io
import os
import tempfile
import unittest

from ronri.check import check
from ronri.cli import main
from ronri.graph import render
from ronri.parser import parse

HERE = os.path.dirname(os.path.abspath(__file__))
HEAD = "question Q: 問い\nconclusion K: 結論\n    answers: Q\n"


class Case(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name

    def run_src(self, src, name="main.ronri", head=HEAD):
        path = os.path.join(self.dir, name)
        with open(path, "w", encoding="utf-8") as f:
            f.write(head + src)
        return check(parse(path))

    def codes(self, src, level="error", **kw):
        return sorted(d.code for d in self.run_src(src, **kw).diags if d.level == level)


class Support(Case):
    def test_minimal_paper_passes(self):
        self.assertEqual(self.codes("given M: 事実\nM => K\n"), [])

    def test_unsupported_claim_reported_once(self):
        self.assertEqual(self.codes("claim C: 主張\nclaim D: 主張\nC => D\nD => K\n"), ["unsupported"])

    def test_hole(self):
        self.assertEqual(self.codes("claim C: 主張\n... -> C\nC -> K\n"), ["hole"])

    def test_circular_argument_is_error(self):
        self.assertEqual(self.codes("claim C: あ\nclaim D: い\nC => D\nD => C\nC => K\n"), ["circular"])

    def test_loop_with_outside_support_is_only_warning(self):
        src = "given M: 事実\nclaim C: あ\nclaim D: い\nM => C\nC => D\nD => C\nD => K\n"
        self.assertEqual(self.codes(src), [])
        self.assertEqual(self.codes(src, "warning"), ["loop"])

    def test_two_loops_in_a_row_each_reported(self):
        src = "claim A: あ\nclaim B: い\nclaim C: う\nclaim D: え\nA => B\nB => A\nB, D => C\nC => D\nC => K\n"
        self.assertEqual(self.codes(src), ["circular", "circular"])

    def test_undefined_name_does_not_cascade(self):
        self.assertEqual(self.codes("given M1: 事実\nM2 => K\n"), ["undefined"])

    def test_question_cannot_be_premise(self):
        self.assertIn("type", self.codes("Q => K\n"))

    def test_conclusion_must_answer(self):
        codes = self.codes("given M: 事実\nM => K\n", head="question Q: 問い\nconclusion K: 結論\n")
        self.assertEqual(set(codes), {"unanswered", "aimless"})


class Strength(Case):
    def grades(self, src, nid="K"):
        return {(s, h) for s, h in self.run_src(src).grades[nid]}

    def test_weakest_link_and_union(self):
        src = "given M: 事実\nassume A: 仮\nassume B: 仮\nclaim C: 主張\nM =>[A] C\nC ~>[B] K\n"
        self.assertEqual(self.grades(src), {(1, frozenset("AB"))})

    def test_evidence_caps_strict_arrow(self):
        self.assertEqual(self.grades("evidence E: 観測\nE => K\n"), {(2, frozenset())})

    def test_parallel_routes_keep_incomparable(self):
        src = "given M: 事実\nevidence E: 観測\nassume A: 仮\nM =>[A] K\nE -> K\nE ~> K\n"
        self.assertEqual(self.grades(src), {(3, frozenset("A")), (2, frozenset())})

    def test_overclaim_that_rests_on_nothing(self):
        r = check(parse("/nowhere/p.ronri", "question Q: why\ngiven G: g\nassume A: a\nhypothesis H: h\nclaim C [strict]: c\nconclusion K: k\n    answers: Q\n    under: A\nnot H => C\nC -> K\nG ->[A] C\n"))
        d = [d for d in r.diags if d.code == "overclaim"]
        self.assertEqual([x.notes for x in d], [["weak spot: nothing supports not H on line 9"]])

    def test_overclaim(self):
        r = self.run_src("evidence E: 観測\n    source: 図1\nE ~> K\n", head=HEAD.replace("K:", "K [実証]:"))
        d = [d for d in r.diags if d.code == "overclaim"][0]
        self.assertIn("E ~> K", d.notes[0])

    def test_hidden_assumption_and_disclosure(self):
        src = "given M: 事実\nassume A: 仮\nM =>[A] K\n"
        self.assertEqual(self.codes(src), ["hidden-assumption"])
        self.assertEqual(self.codes(src, head=HEAD + "    under: A\n"), [])
        self.assertEqual(self.codes(src, head=HEAD + "    @{A}とすれば結論になる。\n"), [])

    def test_lambda_discharges(self):
        src = "given M: 事実\nassume A: 仮\nclaim C: 主張\nM =>[A] C\nlambda A: C => K\n"
        self.assertEqual(self.codes(src), [])
        self.assertEqual(self.grades(src), {(3, frozenset())})

    def test_proving_an_assumption_removes_it(self):
        src = "given M: 事実\nevidence E: 観測\nassume A: 仮\nE -> A\nM =>[A] K\n"
        self.assertIn((2, frozenset()), self.grades(src))
        self.assertEqual(self.codes(src), [])

    def test_tone(self):
        src = "evidence E: 観測\n    source: 図1\nclaim C: 主張\n    This proves it.\nE -> C\nC -> K\n"
        self.assertEqual(self.codes(src, "warning"), ["tone"])


class Rebuttals(Case):
    BASE = "given M: 事実\nM => K\nrebuttal R: 反論\nR -x K\n"

    def test_open(self):
        self.assertEqual(self.codes(self.BASE), ["open-rebuttal"])

    def test_answered(self):
        self.assertEqual(self.codes(self.BASE + "claim P: 応答\nM => P\nP -x R\n"), [])

    def test_undermined_reply_does_not_count(self):
        src = self.BASE + "claim L: 補題\nM => L\nclaim P: 応答\nL => P\nP -x R\nrebuttal S: 補題への反論\nS -x L\n"
        self.assertEqual(self.codes(src), ["open-rebuttal", "open-rebuttal"])

    def test_standoff(self):
        src = self.BASE + "claim P: 応答\nM => P\nP -x R\nR -x P\n"
        self.assertEqual(set(self.codes(src)), {"standoff"})

    def test_conceded_rebuttal_becomes_assumption(self):
        src = self.BASE.replace("反論\n", "反論\n    concede: yes\n", 1)
        self.assertEqual(self.codes(src), ["hidden-assumption"])
        self.assertEqual(self.codes(src, head=HEAD + "    under: R\n"), [])


class Negation(Case):
    def test_contradiction(self):
        src = "given M: 事実\nclaim C: 主張\nclaim D: 否定\n    negates: C\nM => C\nM => D\nC, D => K\n"
        self.assertEqual(self.codes(src), ["contradiction"])

    def test_reductio_is_allowed(self):
        src = "given M: 事実\nassume A: 仮\nclaim C: 主張\nclaim D: 否定\n    negates: C\nM =>[A] C\nM => D\nlambda A: C, D => K\n"
        self.assertEqual(self.codes(src), [])


class Functions(Case):
    SRC = "from std import controlled_experiment\nevidence E: あ\nevidence F: い\nassume A: 仮\n"

    def test_call(self):
        self.assertEqual(self.codes(self.SRC + "K = controlled_experiment(E, control=F, no_confound=A)\n", head=HEAD + "    under: A\n"), [])

    def test_missing_argument_asks_the_question(self):
        r = self.run_src(self.SRC + "K = controlled_experiment(E, F)\n")
        self.assertEqual([d.code for d in r.errors], ["type"])
        self.assertIn("critical question", r.errors[0].notes[0])

    def test_wrong_kind(self):
        self.assertEqual(self.codes(self.SRC + "K = controlled_experiment(E, A, F)\n"), ["type", "type"])

    def test_user_defined(self):
        src = "def 三段論法(大: given, 小: given) -> claim:\n    大, 小 => return\ngiven M: あ\ngiven N: い\nK = 三段論法(M, N)\n"
        self.assertEqual(self.codes(src), [])


class Imports(Case):
    def test_grade_travels_between_papers(self):
        self.run_src("evidence E: 観測\nassume A: 仮\nE ->[A] K\n", "prior.ronri", HEAD + "    under: A\n")
        src = 'from "prior.ronri" import K as P\nP => K\n'
        r = self.run_src(src)
        self.assertEqual([d.code for d in r.errors], ["hidden-assumption"])
        self.assertEqual(r.grades["K"], [(2, frozenset({"prior.A"}))])
        self.assertEqual(self.codes(src, head=HEAD + "    under: prior.A\n"), [])

    def test_broken_paper_cannot_be_used(self):
        self.run_src("", "prior.ronri")
        self.assertIn("import", self.codes('from "prior.ronri" import K as P\nP => K\n'))

    def test_papers_citing_each_other(self):
        self.run_src('from "main.ronri" import K as P\nP => K\n', "prior.ronri")
        self.assertIn("import-cycle", self.codes('from "prior.ronri" import K as P\nP => K\n'))


class Output(Case):
    def cli(self, *args):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = main(list(args))
        return code, out.getvalue()

    def test_draft_forgives_what_is_unfinished_but_not_circularity(self):
        self.run_src("claim C: x\n... -> C\nC -> K\n")
        path = os.path.join(self.dir, "main.ronri")
        self.assertEqual((self.cli("check", path)[0], self.cli("check", "--draft", path)[0]), (1, 0))
        self.run_src("claim C: x\nC => C\nC -> K\n")
        self.assertEqual(self.cli("check", "--draft", path)[0], 1)

    def test_graph_renders_every_shape(self):
        self.assertIn("failed", render(self.run_src("claim C: </script>\nclaim D: x\nC => D\nD => C\nC, D => K\nrebuttal R: y\nR -x R\nR -x C\n")))
        self.assertIn("failed", render(self.run_src("", head="")))

    def test_convert_keeps_the_argument(self):
        src = 'def step(a: given) -> claim:\n    a => return\nsection: Results\ngiven M: 50% & more\n    cite: key_1\nassume A: calm\nclaim C: holds\n    With @{A} it holds for $a_{1}$.\nC = step(M)\nC =>[A] K\n'
        old = self.run_src(src, head=HEAD + "    under: A\n")
        path = os.path.join(self.dir, "main.tex")
        self.assertEqual(self.cli("convert", os.path.join(self.dir, "main.ronri"))[0], 0)
        new = check(parse(path))
        self.assertEqual({k: sorted(map(str, v)) for k, v in new.grades.items()}, {k: sorted(map(str, v)) for k, v in old.grades.items()})
        self.assertEqual([d.code for d in new.errors], [])
        self.assertEqual(self.cli("convert", os.path.join(self.dir, "main.ronri"))[0], 1)  # never overwrites
        with open(path, encoding="utf-8") as f:
            self.assertIn("50\\% \\& more", f.read())


if __name__ == "__main__":
    unittest.main()

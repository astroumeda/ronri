"""LaTeX as the source: reading, checking, editing in place, running."""
import base64
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

from ronri import run
from ronri.check import check
from ronri.code import Session
from ronri.edit import Editor, EditError
from ronri.parser import parse
from ronri.studio import App, view
from ronri.table import ValueProblem, evaluate, grid

_tmp = tempfile.TemporaryDirectory()  # a copy, because running the programs of a paper leaves results beside it
os.environ["RONRI_STATE"] = os.path.join(_tmp.name, "state")  # never the permissions of the person
EXAMPLES = os.path.join(_tmp.name, "examples")
shutil.copytree(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "examples"), EXAMPLES)


def example(name):
    with open(os.path.join(EXAMPLES, name + ".tex"), encoding="utf-8") as f:
        return f.read()


PATH = os.path.join(EXAMPLES, "sleep.tex")
SLEEP = example("sleep")
for _name in ("sleep", "sleep-broken"):
    Session().run(parse(os.path.join(EXAMPLES, _name + ".tex")))
HEAD = "\\documentclass{article}\\usepackage{ronri}\n\\begin{document}\n"


def codes(text, level=None):
    return [d.code for d in check(parse(PATH, text)).diags if level in (None, d.level)]


class Reading(unittest.TestCase):
    def test_examples(self):
        for name in ("sleep", "pendulum"):
            self.assertEqual(codes(example(name)), [], name)
        self.assertEqual({d.code for d in check(parse(os.path.join(EXAMPLES, "sleep-broken.tex"))).errors},
                         {"unanswered", "value", "false", "condition", "unsupported", "overclaim", "hidden-assumption", "circular", "open-rebuttal", "undefined"})

    def test_floats_equations_and_theorems_are_objects(self):
        p = parse(PATH, HEAD + r"""\newtheorem{thm}{Theorem}
\begin{thm}[Main]\label{thm:a} It is true. More.\end{thm}
\begin{figure*}\caption[s]{A \emph{fine} plot. More.}\label{fig:a}\end{figure*}
\begin{gather}a=1\label{eq:a}\\ b=2\nonumber\\ c=3\label{eq:c}\end{gather}
\end{document}""")
        self.assertEqual({k: (n.kind, n.text) for k, n in p.nodes.items()},
                         {"fig:a": ("figure", "A fine plot"), "eq:a": ("equation", "$a=1$"), "eq:c": ("equation", "$c=3$")})
        p = parse(PATH, r"\newtheorem{thm}{Theorem}" + HEAD + r"\begin{thm}[Main]\label{thm:a} It is true. More.\end{thm}\end{document}")
        self.assertEqual((p.nodes["thm:a"].kind, p.nodes["thm:a"].text, p.nodes["thm:a"].strength), ("claim", "Main: It is true", 3))

    def test_comments_and_verbatim_are_not_read(self):
        p = parse(PATH, HEAD + "% \\begin{claim}{C1}x\\end{claim}\n\\begin{verbatim}\\begin{claim}{C2}x\\end{claim}\\end{verbatim}\n50\\% \\begin{claim}{C3}x\\end{claim}\\end{document}")
        self.assertEqual(list(p.nodes), ["C3"])

    def test_sections(self):
        p = parse(PATH, HEAD + "\\section{Introduction}\\subsection{Aims}\\section*{Thanks}\\section{Results and Discussion}\\appendix\\section{Data}\\end{document}")
        self.assertEqual([(s.number, s.role) for s in p.outline], [("1", "introduction"), ("1.1", "introduction"), ("", ""), ("2", "results"), ("A", "")])

    def test_broken_nesting_is_located(self):
        d = [d for d in parse(PATH, HEAD + "\\begin{claim}{C1}\nx\n\\begin{itemize}\n\\end{claim}\n\\end{foo}\n\\end{document}").diags if d.code == "latex"]
        self.assertEqual([x.line for x in d], [5, 7])

    def test_abstract(self):
        self.assertIn("abstract", codes(SLEEP.replace("\\states{K1}{These data", "{These data")))
        self.assertIn("tone", codes(SLEEP.replace("These data suggest", "These data prove")))
        self.assertIn("abstract", codes(re.sub(r"\\begin\{abstract\}[\s\S]*?\\end\{abstract\}", "", SLEEP)))

    def test_the_title_states_something(self):
        title = lambda new, text=SLEEP: re.sub(r"\\title\{[^}]*\}", lambda m: "\\title" + new, text, count=1)
        found = lambda text: [(d.level, d.code) for d in check(parse(PATH, text)).diags if d.code in ("title", "tone", "undefined", "latex")]
        guess = title("{\\states{K9}{Sleep Builds Memory}}").replace("\\begin{logic}", "\\begin{hypothesis}{K9}\nSleep builds memory.\n\\end{hypothesis}\n\\begin{logic}\n  K1 ~> K9", 1)
        self.assertEqual([("error", "undefined")], found(title("{\\states{K9}{Sleep}}")))
        self.assertEqual([("error", "latex")], found(title("{\\states{K1}}")))
        self.assertEqual([("warning", "title")], found(guess))
        self.assertEqual([("warning", "title")], found(guess.replace("  K1 ~> K9", "")))  # left open
        self.assertEqual([("warning", "tone")], found(guess.replace("{Sleep Builds", "{Proof That Sleep Shows")))
        for fine in ("Sleep May Build Memory", "Does Sleep Build Memory?", "睡眠は記憶を作るか"):
            self.assertEqual([], found(guess.replace("Sleep Builds Memory}}", fine + "}}")), fine)
        self.assertEqual([], found(title("[Short]{\\states{K1}{Sleep Loss Impairs Memory}}")))
        self.assertEqual([], found(title("{\\states{}{Sleep Builds Memory}}")))
        self.assertEqual([], found(title("{Sleep} % \\title{\\states{K9}{x}}")))

    def test_what_the_paper_says(self):
        o = check(parse(PATH, SLEEP)).overview()
        self.assertEqual(([], ["K1"], "nobody"), (o["tied"], o["questions"][0]["ends"], o["ends"][0]["judged"]))
        tied = SLEEP.replace("\\title{", "\\title{\\states{K1}{", 1).replace("\\begin{conclusion}[", "\\begin{conclusion}[judged=true, by={A. Person}, ")
        tied = re.sub(r"(\\title\{.*)", r"\1}", tied, count=1)
        o = check(parse(PATH, tied)).overview()
        self.assertEqual((["K1"], "A. Person"), ([x["id"] for x in o["tied"]], o["ends"][0]["judged"]))
        judged = lambda x: check(parse(PATH, tied.replace("judged=true, by={A. Person}", x))).overview()["ends"][0]["judged"]
        self.assertEqual("A. Person, before its wording changed", judged("judged=true, by={A. Person}, seen=0"))
        self.assertEqual("A. Person, as unsure", judged("judged=unsure, by={A. Person}"))

    def test_order_and_placement(self):
        a, b = SLEEP.index("\\begin{claim}[test"), SLEEP.index("\\begin{logic}\n  tab:recall")
        claims = SLEEP[a:b]
        late = (SLEEP[:a] + SLEEP[b:]).replace("\\bibliographystyle", claims + "\\bibliographystyle")
        self.assertIn("order", codes(late))
        moved = SLEEP.replace("\\section{Introduction}", "\\section{Introduction}\\section{Methods 0}")
        self.assertIn("placement", codes(moved))

    def test_missing_picture_and_reference(self):
        self.assertIn("missing-file", codes(SLEEP.replace("{sleep-recall}", "{nowhere}")))
        self.assertIn("undefined", codes(SLEEP.replace("\\ref{fig:recall}", "\\ref{fig:recal}")))

    def test_the_same_paper_reads_the_same(self):
        """Python puts names in another order at every start; what is reported must not follow it."""
        body = ("\\begin{align}\n a &= b \\label{eq:a}\\\\ c &= d \\label{eq:b}\\\\ e &= f \\label{eq:c}\n\\end{align}\n\\begin{claim}{C1}\nOne.\n\\end{claim}\n\\begin{claim}{C2}\nTwo.\n\\end{claim}\n"
                "\\begin{logic}\n E1 -> eq:a\n eq:a -> eq:b\n eq:b -> eq:c\n eq:c -> eq:a\n C1 -> C2\n C2 -> C1\n\\end{logic}\n")
        script = f"from ronri.parser import parse; from ronri.check import check; r = check(parse('p.tex', {body!r})); print([(d.code, d.line, d.msg) for d in r.diags], [(x.line, x.target) for x in r.rules])"
        runs = [subprocess.Popen([sys.executable, "-c", script], stdout=subprocess.PIPE, env=dict(os.environ, PYTHONHASHSEED=str(k)), cwd=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))) for k in range(6)]
        said = {p.communicate()[0] for p in runs}
        self.assertEqual(len(said), 1)
        self.assertIn(b"circular", said.pop())


class Tables(unittest.TestCase):
    T = {"tab:a": grid(r"\begin{tabular}[t]{l@{ }r|p{2cm}}\hline G & N \% & T\\[2pt] \cline{1-2} A \& B & $1{,}200$ & \textbf{3.5} $\pm$ 1\\ C & -2 & --\\ \hline\end{tabular}")}

    def test_cells(self):
        self.assertEqual(self.T["tab:a"][0], ["G", "N %", "T"])
        for e, v in {'tab:a["A & B","N"]': 1200, 'tab:a[2,1]': -2, 'sum(tab:a["N"])': 1198, 'tab:a["A & B","T"] * 2 > 6 and not 1 > 2': True}.items():
            self.assertEqual(evaluate(e, self.T)[0], v, e)

    def test_only_arithmetic(self):
        for e in ('__import__("os")', "(1).real", 'tab:a["Z","N"]', "tab:b[1,1]", "9**9**9", "1/0", "tab:a[", "[x for x in 1]", "[x.real for x in (1,)]", "[y for x in (1,) for y in (1,)]", "().__class__", "(lambda: 1)()", "f'{1}'", 'tab:a["C","T"] + 1'):
            with self.assertRaises(ValueProblem, msg=e):
                evaluate(e, self.T)

    def test_condition_stops_the_inference(self):
        self.assertIn("condition", codes(SLEEP.replace("> 5", "> 7")))
        self.assertIn("value", codes(SLEEP.replace("}{17.8}\n(perm", "}{17.9}\n(perm")))
        self.assertEqual(codes(SLEEP.replace("}{17.8} (Table", "}{18} (Table")), [])  # rounding is fine


class Editing(unittest.TestCase):
    def edit(self, text, *ops):
        e = Editor(PATH, text)
        for op in ops:
            e.apply(op)
        return e.text

    def test_changes_only_what_it_says(self):
        self.assertEqual(self.edit(SLEEP, dict(op="set_node", id="C2", body="New text.")), re.sub(r"Attention was comparable[\s\S]*?~ms\.", lambda m: "New text.", SLEEP))
        self.assertEqual(self.edit(SLEEP, dict(op="set_node", id="K1", strength=1)), SLEEP.replace("[answers=Q1, strength=empirical, under={A1, A2, R2}]", "[answers=Q1, under={A1, A2, R2}, strength=conjecture]"))
        self.assertEqual(self.edit(SLEEP, dict(op="set_node", id="R2", attrs=dict(concede=[]))), SLEEP.replace("{rebuttal}[concede]", "{rebuttal}"))
        self.assertEqual(self.edit(SLEEP, dict(op="set_node", id="C2", kind="evidence")).count("{evidence}"), 2)
        self.assertEqual(self.edit(SLEEP, dict(op="set_node", id="fig:recall", body="A plot.")), SLEEP.replace("Recalled words per participant. Bars show the group means.", "A plot."))

    def test_rename_everywhere_and_back(self):
        for a, b in (("tab:recall", "tab:x"), ("C1", "C10"), ("A1", "alike"), ("K1", "main")):
            new = self.edit(SLEEP, dict(op="rename", id=a, name=b))
            self.assertEqual(codes(new), [], a)
            self.assertEqual(self.edit(new, dict(op="rename", id=b, name=a)), SLEEP)
        with self.assertRaises(EditError):
            self.edit(SLEEP, dict(op="rename", id="C1", name="C2"))

    def test_delete_leaves_no_reference(self):
        for n in parse(PATH, SLEEP).nodes:
            new = self.edit(SLEEP, dict(op="delete_node", id=n))
            left = [d.msg for d in check(parse(PATH, new)).diags if d.code == "undefined" and "\\label" not in d.msg]
            self.assertEqual(left, [], n)

    def test_new_objects_go_where_they_belong(self):
        for kind, title in (("question", "Introduction"), ("assume", "Methods"), ("figure", "Results"), ("equation", "Methods"), ("rebuttal", "Discussion"), ("conclusion", "Conclusion")):
            e = Editor(PATH, SLEEP)
            made = e.apply(dict(op="add_node", kind=kind, text="x = 1"))
            n = e.paper.nodes[made]
            self.assertEqual(e.paper.outline[n.section].title, title)

    def test_pattern_imports_once(self):
        op = lambda t: dict(op="apply_pattern", name="comparison", target=t, args=dict(data="tab:recall", comparable="A1"), std=True)
        new = self.edit(SLEEP, op("C1"), op("C2"))
        self.assertEqual(new.count("import comparison"), 1)
        self.assertEqual(codes(new), [])

    def test_fixes_repair(self):
        text = example("sleep-broken")
        for _ in range(12):
            v = view(PATH, text)
            todo = [d for d in v["diags"] if d["fixes"] and d["level"] == "error" and d["code"] != "unsupported"]
            if not todo:
                break
            text = self.edit(text, *todo[0]["fixes"][0]["ops"])
        self.assertEqual({d["code"] for d in v["diags"] if d["level"] == "error"}, {"unanswered", "unsupported", "circular", "undefined", "false", "condition"})
        self.assertIn("{11.2} words", text)

    def test_random_edits_keep_the_paper_readable(self):
        rnd = random.Random(7)
        for name in ("sleep", "pendulum", "sleep-broken"):
            for _ in range(12):
                e = Editor(PATH, example(name))
                for _ in range(14):
                    p = e.paper
                    ids = list(p.nodes)
                    pick = lambda: rnd.choice(ids)
                    op = rnd.choice([
                        lambda: dict(op="add_node", kind=rnd.choice(["claim", "evidence", "figure", "table", "equation", "assume", "question"]), text="1 = 1", after=pick()),
                        lambda: dict(op="rename", id=pick(), name=f"n{rnd.randrange(999)}"),
                        lambda: dict(op="delete_node", id=pick()),
                        lambda: dict(op="add_rule", premises=[pick(), pick()], target=pick(), strength=rnd.randint(1, 3)),
                        lambda: dict(op="set_rule", line=rnd.choice(p.rules).line, strength=rnd.randint(1, 3)),
                        lambda: dict(op="add_attack", src=pick(), dst=pick()),
                        lambda: dict(op="state", id=pick()),
                        lambda: dict(op="set_node", id=pick(), body="Some $x$ text.", attrs=dict(under=[pick()]))])()
                    try:
                        e.apply(op)
                    except EditError:
                        continue
                    self.assertNotIn("latex", [d.code for d in e.paper.diags], op)
                    self.assertNotIn("syntax", [d.code for d in e.paper.diags], op)
                    self.assertTrue(e.text.startswith("\\documentclass") and e.text.endswith("\\end{document}\n"))

    def test_nothing_makes_the_reader_fail(self):
        rnd = random.Random(3)
        for name in ("sleep", "pendulum"):
            for _ in range(120):
                t = example(name)
                for _ in range(rnd.randint(1, 5)):
                    i = rnd.randrange(len(t))
                    t = t[:i] + rnd.choice(["", "{", "}", "\\", "%", "$", "\\begin{claim}", "\\end{logic}", "[", "\U0001F600", "\\states{", "\\label{x"]) + t[i + rnd.randint(0, 9):]
                view(PATH, t)


@unittest.skipUnless(run.find_tex("pdflatex"), "needs LaTeX")
class Running(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.app = App(tmp.name, "t")
        self.addCleanup(self.app.clean)
        self.app.do_examples()

    def test_run(self):
        r = self.app.do_run("sleep.tex", SLEEP, programs="allow", commands=["python3 sleep.py", "python3 sleep_figure.py"])
        self.assertEqual((r["ok"], r["diags"]), (True, []))
        self.assertTrue(self.app.do_page("sleep.tex", 1)["data"].startswith("data:image/png"))
        size = lambda d: int.from_bytes(base64.b64decode(d["data"].split(",")[1][:64])[16:20], "big")
        plain, sharp = size(self.app.do_page("sleep.tex", 2)), size(self.app.do_page("sleep.tex", 2, sharp=4))
        self.assertAlmostEqual(sharp / plain, 2, delta=.01)
        line = SLEEP[:SLEEP.index("Forty participants")].count("\n") + 1
        box = self.app.do_to_page("sleep.tex", line)["boxes"][0]
        self.assertIn(self.app.do_to_line("sleep.tex", box["page"], box["x"] + 30, box["y"] + 4)["line"], range(line, line + 9))
        self.assertTrue(self.app.do_picture("sleep.tex", "sleep-recall")["data"])
        self.assertEqual(self.app.do_save_pdf("sleep.tex")["file"], "sleep.pdf")

    def test_logic_errors_stop_the_run(self):
        self.assertEqual(self.app.do_run("sleep-broken.tex", example("sleep-broken"), programs="skip")["stage"], "logic")
        self.assertTrue(self.app.do_run("sleep-broken.tex", example("sleep-broken"), True, programs="skip")["pages"])

    def test_latex_errors_point_to_the_source(self):
        bad = SLEEP.replace("Forty participants", "Forty \\participants").replace("\\cite{rasch2013}", "\\cite{nobody}")
        got = {d["code"] + ":" + d["level"]: d["line"] for d in self.app.do_run("sleep.tex", bad, programs="skip")["diags"]}
        at = lambda t: bad[:bad.index(t)].count("\n") + 1
        self.assertEqual(got["latex:error"], at("\\participants"))
        self.assertEqual(got["latex:warning"], at("\\cite{nobody}"))

    def test_package_does_not_change_the_page(self):
        plain = re.sub(r"\\begin\{logic\}[\s\S]*?\\end\{logic\}\n?", "", SLEEP)
        plain = re.sub(r"\\val\{[^{}]*\}\{([^}]*)\}", r"\1", plain)
        plain = re.sub(r"\\states\{\w*\}\{([^{}]*)\}", r"\1", plain).replace("\\usepackage{ronri}\n", "")
        plain = re.sub(r"\\begin\{(claim|question|given|assumption|rebuttal|conclusion)\}(\[[^\n]*\])?\{\w+\}\n", "", plain)
        plain = re.sub(r"\\begin\{hidden\}[\s\S]*?\\end\{hidden\}\n?", "", plain)
        plain = re.sub(r"\n\\end\{(claim|question|given|assumption|rebuttal|conclusion)\}", "", plain)
        self.assertNotIn("ronri", plain.split("\\begin{document}")[0].replace("ronri}", ""))
        folder, got = self.app.lib.root, []
        for i, t in enumerate((SLEEP, plain)):
            build = os.path.join(folder, f"b{i}")
            pdf, diags = run.compile(os.path.join(folder, "x.tex"), t, build)
            self.assertEqual(diags, [])
            sizes = run.pages(pdf, os.path.join(build, "p"), 1)
            got.append([open(os.path.join(build, f"p-{k + 1}.png"), "rb").read() for k in range(len(sizes))])
        self.assertEqual(got[0], got[1])


if __name__ == "__main__":
    unittest.main()

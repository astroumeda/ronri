"""Programs linked to a paper, and what makes a statement true."""
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.request

from ronri import code
from ronri.check import check
from ronri.edit import Editor
from ronri.convert import template
from ronri.library import Library, cautions
from ronri.parser import parse
from ronri.parts import BEGIN, END
from ronri.studio import App, view
from ronri.table import NotRun, Output, Pending, ValueProblem, evaluate

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HEAD = r"""\documentclass{article}
\usepackage{ronri}
\begin{document}
\begin{abstract}
\states{K1}{It holds.}
\end{abstract}
\section{Introduction}
\begin{question}{Q1}
Does it hold?
\end{question}
\section{Results}
"""
TAIL = r"""
\section{Conclusion}
\begin{conclusion}[answers=Q1]{K1}
It holds.
\end{conclusion}
\end{document}
"""
TABLE = r"""\begin{table}
\begin{tabular}{lrr}
Group & Recall & Time (ms) \\
A & 17.8 & 312 \\
B & 11.2 & 318
\end{tabular}
\caption{T}\label{tab:r}
\end{table}
"""


class Case(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = os.path.realpath(tmp.name)
        old = os.environ.get("RONRI_STATE")
        os.environ["RONRI_STATE"] = os.path.join(self.dir, "state")
        self.addCleanup(lambda: os.environ.pop("RONRI_STATE") if old is None else os.environ.update(RONRI_STATE=old))
        self.path = os.path.join(self.dir, "p.tex")

    def put(self, name, text):
        with open(os.path.join(self.dir, name), "w") as f:
            f.write(text)

    def text(self):
        with open(self.path) as f:
            return f.read()

    def paper(self, middle, logic, tail=TAIL):
        text = HEAD + middle + "\\begin{logic}\n" + logic + "\n\\end{logic}\n" + tail
        self.put("p.tex", text)
        return parse(self.path)

    def go(self, paper, **k):
        code.Session().run(paper, **k)
        return check(parse(self.path))

    def codes(self, r, level="error"):
        return [d.code for d in r.diags if d.level == level]


class Values(unittest.TestCase):
    env = {"s": Output("s", {"p": 0.012, "diff": 6.6000001, "xs": [1, 2, 3], "g": {"A": {"Recall": 17.81, "Time": 312.2}, "B": {"Recall": 11.2, "Time": 318}}, "ok": True, "rows": [{"g": "A", "n": 20}]}),
           "tab:r": [["Group", "Recall", "Time (ms)"], ["A", "17.8", "312"], ["B", "11.2", "318"]], "late": Pending("late has not been run yet")}

    def test_reading(self):
        for expr, want in [('s["p"] < 0.05', True), ('s["G", "a", "recall"]', 17.81), ('mean(s["xs"])', 2), ('s["xs", 1]', 1), ('s["ok"]', True), ('s["rows", "A", "n"]', 20), ('s["rows", 1, "n"]', 20), ("s", True)]:
            self.assertEqual(evaluate(expr, self.env)[0], want, expr)
        with self.assertRaisesRegex(ValueProblem, 'did not report "q" .it reported p, diff'):
            evaluate('s["q"]', self.env)
        with self.assertRaises(NotRun):
            evaluate('late["x"] > 1', self.env)
        for bad in ('__import__("os")', "s.values", 's["xs"].append(1)', "(lambda: 1)()"):
            with self.assertRaises(ValueProblem, msg=bad):
                evaluate(bad, self.env)

    def test_printed_precision(self):
        self.assertTrue(evaluate('tab:r["A", "Recall"] == s["g", "A", "Recall"]', self.env)[0])  # 17.8 is 17.81 as printed
        self.assertFalse(evaluate('tab:r["A", "Recall"] == 17.86', self.env)[0])
        self.assertFalse(evaluate("17.8 == 17.81", self.env)[0])

    def test_whole_table(self):
        self.assertEqual(evaluate('tab:r == s["g"]', self.env)[0], True)
        env = dict(self.env, **{"tab:r": [["Group", "Recall"], ["A", "18.7"], ["B", "11.2"]]})
        value, shown = evaluate('s["g"] == tab:r', env)
        self.assertFalse(value)
        self.assertEqual(shown, 'A, Recall: the table says 18.7, s[\'g\'] says 17.81')
        with self.assertRaisesRegex(ValueProblem, "did not report a number for A, Recall"):
            evaluate("tab:r == s", dict(env, s=Output("s", {"p": 1})))

    def test_no_single_number(self):
        """What stands for a whole table is told in words."""
        self.assertEqual(str(evaluate("tab:r", self.env)[0]), "a whole table")


class Output_(unittest.TestCase):
    def test_formats(self):
        self.assertEqual(code.read_output('{"a": 1}'), {"a": 1})
        self.assertEqual(code.read_output('epoch 1: 3\nnoise\n{"a": 1.5}\n'), {"a": 1.5})
        self.assertEqual(code.read_output("difference = 6.6\nn: 1,200\nok = True\nname = Anna\n  p = 4e-4"), {"difference": 6.6, "n": 1200, "ok": True, "name": "Anna", "p": 4e-4})
        self.assertEqual(code.read_output("nothing here"), {})


class Programs(Case):
    USE = "  code s = run(\"s.py\", reads=\"d.txt\")\n  C1 -> K1"
    CLAIM = "\\begin{claim}[test={s[\"p\"] < 0.05}]{C1}\nIt differs by \\val{s[\"d\"]}{6.6}.\n\\end{claim}\n"
    SCRIPT = "print('p =', open('d.txt').read())\nprint('d = 6.6')\n"

    def test_life_of_a_result(self):
        self.put("s.py", self.SCRIPT)
        self.put("d.txt", "0.01")
        p = self.paper(self.CLAIM, self.USE)
        r = check(p)
        self.assertEqual((self.codes(r), self.codes(r, "warning")), ([], ["not-run"]))
        self.assertEqual((r.truth["C1"].value, r.truth["K1"].value), ("unknown", "unknown"))
        r = self.go(p)
        self.assertEqual((r.diags, r.truth["C1"].value, r.truth["K1"].basis), ([], "true", "derived"))
        self.assertIn("computed by s", r.rests("K1"))
        self.put("d.txt", "0.5")  # the data change: results are no longer current, and nothing is concluded from them
        r = check(p)
        self.assertEqual((r.states["s"].status, r.truth["C1"].value, self.codes(r)), ("changed", "unknown", []))
        r = self.go(p)
        self.assertEqual((self.codes(r), r.truth["C1"].value, r.truth["K1"].value), (["false"], "false", "unknown"))
        self.assertIn("C1, which is false", r.truth["K1"].note)

    def test_text_that_disagrees(self):
        self.put("s.py", self.SCRIPT.replace("6.6", "7.1"))
        self.put("d.txt", "0.01")
        p = self.paper(self.CLAIM, self.USE)
        r = self.go(p)
        self.assertEqual(self.codes(r), ["value"])
        fix = view(self.path, self.text())["diags"][0]["fixes"][0]
        self.assertEqual(fix["label"], "Write 7.1")

    def test_failures(self):
        self.put("d.txt", "0.01")
        for script, says in [("import sys\nprint('d = 6.6')\nsys.exit('bad data')", "ended with an error (1): bad data"), ("x = 1/0", "ZeroDivisionError")]:
            self.put("s.py", script)
            r = self.go(self.paper(self.CLAIM, self.USE))
            self.assertEqual((self.codes(r), r.truth["C1"].value), (["code"], "unknown"))
            self.assertIn(says, r.diags[0].msg)
        self.put("s.py", "print('other = 1')")
        r = self.go(self.paper(self.CLAIM, self.USE))
        self.assertIn("did not report", " ".join(d.msg for d in r.errors))
        os.remove(os.path.join(self.dir, "d.txt"))
        self.assertIn("missing-file", self.codes(check(parse(self.path))))
        os.remove(os.path.join(self.dir, "s.py"))
        self.assertIn("missing-file", self.codes(self.go(parse(self.path))))

    def test_timeout_and_stop(self):
        self.put("s.py", "import time\ntime.sleep(30)")
        self.put("d.txt", "")
        p = self.paper(self.CLAIM, self.USE.replace("d.txt\"", "d.txt\", timeout=0.4"))
        self.assertIn("did not finish within 0.4 seconds", self.go(p).diags[0].msg)
        p = self.paper(self.CLAIM, self.USE)
        s, start = code.Session(), time.time()
        threading.Timer(.4, s.stop).start()
        s.run(p)
        self.assertLess(time.time() - start, 5)
        self.assertTrue(s.stopped)

    def test_figures_and_result_files(self):
        fig = "\\begin{figure}\n\\includegraphics{plot}\n\\caption{F}\\label{fig:f}\n\\end{figure}\n"
        self.put("s.py", "open('plot.pdf','w').write('x')\nopen('o.csv','w').write('group,Recall,Time\\nA,17.8,312\\nB,11.23,318\\n')")
        p = self.paper(fig + TABLE + "\\begin{claim}{C1}\nSee it.\n\\end{claim}\n", '  code s = run("s.py", makes="plot.pdf", out="o.csv")\n  assert tab:r == s\n  fig:f, tab:r -> C1\n  C1 -> K1')
        r = self.go(p)
        self.assertEqual((r.errors, r.truth["fig:f"].note, r.truth["tab:r"].basis), ([], "made by s", "computed"))
        self.assertEqual(r.truth["K1"].grounds, {"computed": {"s"}})
        self.put("s.py", "print(1)  # leaves the old files alone")
        os.utime(os.path.join(self.dir, "plot.pdf"), (1, 1))
        self.assertIn("left plot.pdf as it was", self.go(p).diags[0].msg)

    def test_reuse(self):
        self.put("s.py", "f = open('n.txt','a')\nf.write('x')\nf.close()\nprint('p = 0')")
        n = lambda: os.path.getsize(os.path.join(self.dir, "n.txt"))
        p = self.paper(self.CLAIM, '  code s = run("s.py")\n  C1 -> K1')
        self.go(p), self.go(p), self.go(p, stale_only=True)
        self.assertEqual(n(), 2)  # a run repeats everything, watch only what changed
        p = self.paper(self.CLAIM, '  code s = run("s.py", keep=true)\n  C1 -> K1')
        self.go(p)
        self.assertEqual(n(), 2)

    def test_unstable_results(self):
        self.put("s.py", "import os\nprint('p = 0.0%d' % (os.getpid() % 97 + 1))\nprint('d = 6.6')")
        self.put("d.txt", "")
        p = self.paper(self.CLAIM, self.USE)
        self.go(p)
        found = [self.codes(self.go(p), "warning") for _ in range(3)]
        self.assertIn(["unstable"], found)

    def test_nothing_runs_without_permission(self):
        self.put("s.py", "open('ran','w').write('x')\nprint('p = 0.01')\nprint('d = 6.6')")
        self.put("d.txt", "")
        self.paper(self.CLAIM, self.USE)
        ran = lambda: os.path.exists(os.path.join(self.dir, "ran"))
        env = dict(os.environ, PYTHONPATH=ROOT)
        cli = lambda *a: subprocess.run([sys.executable, "-m", "ronri", *a], env=env, cwd=self.dir, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT).stdout.decode()
        self.assertIn("not run yet", cli("check", "p.tex").replace("has not been run yet", "not run yet"))
        self.assertIn("--allow-code", cli("test", "p.tex"))
        app = App(self.dir, "x")
        text = self.text()
        got = app.do_run("p.tex", text)
        self.assertEqual((got["stage"], got["programs"][0]["command"]), ("permission", "python3 s.py"))
        app.do_analyze("p.tex", text), app.do_run("p.tex", text, programs="skip")
        app.do_run("p.tex", text, programs="allow", commands=["python3 other.py"])
        self.assertFalse(ran())
        app.do_run("p.tex", text, programs="allow", commands=["python3 s.py"])
        self.assertTrue(ran())
        self.assertEqual(code.unapproved(parse(self.path)), [])
        more = text.replace('run("s.py",', 'run("s.py", "--all",')  # another command, e.g. from a proposal
        self.assertEqual(app.do_run("p.tex", more)["stage"], "permission")
        self.assertIn("runs a program on your computer: python3 s.py --all", " ".join(cautions("p.tex", text, more)))
        self.assertIn("form: no errors", cli("test", "p.tex"))

    def test_programs_end_with_the_app(self):
        self.put("s.py", "import os, time\nopen('pid', 'w').write(str(os.getpid()))\ntime.sleep(30)")
        self.put("d.txt", "")
        code.approve(self.paper(self.CLAIM, self.USE), ["python3 s.py"])
        env = dict(os.environ, PYTHONPATH=ROOT, RONRI_TOKEN="t")
        p = subprocess.Popen([sys.executable, "-m", "ronri", "studio", self.dir, "--no-open"], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.addCleanup(p.stdout.close)
        url = p.stdout.readline().decode().split("/#")[0]
        body = json.dumps(dict(name="p.tex", text=self.text())).encode()

        def ask():
            try:
                urllib.request.urlopen(urllib.request.Request(url + "/api/run", body, {"Content-Type": "application/json", "X-Ronri-Token": "t"}), timeout=20).read()
            except OSError:
                pass
        threading.Thread(target=ask, daemon=True).start()
        at = os.path.join(self.dir, "pid")
        for _ in range(100):
            if os.path.exists(at) and os.path.getsize(at):
                break
            time.sleep(.05)
        with open(at) as f:
            pid = int(f.read())
        p.terminate()
        p.wait(10)
        time.sleep(.3)
        with self.assertRaises(ProcessLookupError):
            os.kill(pid, 0)

    def test_syntax(self):
        for line, says in [('code s = run()', "needs the file"), ('code s = run("a.py", when=3)', 'no option "when"'), ("code s = run(open('x'))", "cannot read how"), ('code s = run("a.py", timeout="x")', "number of seconds")]:
            r = check(self.paper("", "  " + line))
            self.assertIn(says, " ".join(d.msg for d in r.errors), line)
        r = check(self.paper("", '  code s = run("notes.txt")'))
        self.assertIn("missing-file", self.codes(r))
        p = parse(self.path, HEAD + '\\begin{logic}\ncode s = run("a.py", "-n", 3, reads=["x", "y"], keep=true)\n\\end{logic}' + TAIL)
        self.assertEqual((p.programs["s"].args, p.programs["s"].reads, p.programs["s"].keep, p.nodes["s"].kind), (["-n", "3"], ["x", "y"], True, "code"))


class Truths(Case):
    def verdict(self, options, kind="claim", extra="", logic="", name="C1"):
        return check(self.paper(f"\\begin{{{kind}}}[{options}]{{{name}}}\nIt is so.\n\\end{{{kind}}}\n{extra}", logic or f"  {name} -> K1"))

    def test_bases(self):
        for options, kind, want in [("cite=x", "given", ("true", "literature")), ("strength=strict", "given", ("true", "given")), ("judged=true, by={N. U.}", "claim", ("true", "judged")), ("judged=false, by=me", "claim", ("false", "judged")),
                                    ("judged=unsure, by=me", "claim", ("unknown", "judged")), ("test={tab:r[\"A\",\"Recall\"] > 5}", "claim", ("true", "computed")), ("strength=empirical", "evidence", ("true", "reported"))]:
            r = self.verdict(options, kind, TABLE)
            t = r.truth["C1"]
            self.assertEqual((t.value, t.basis), want, options)
            self.assertEqual(r.truth["K1"].value, "true" if want[0] == "true" else "unknown", options)

    def test_a_judgement_is_a_conjecture_at_most(self):
        r = self.verdict("judged=true, by=me")
        self.assertEqual({s for s, _ in r.grades["K1"]}, {1})
        self.assertEqual(self.codes(r), [])

    def test_judgement_of_other_words(self):
        r = self.verdict("judged=true, by=me, seen=00000000")
        self.assertEqual((self.codes(r, "warning"), r.truth["C1"].value), (["judgement"], "unknown"))
        self.assertIn("judgement", self.codes(self.verdict("judged=true"), "warning"))
        self.assertIn("syntax", self.codes(self.verdict("judged=maybe, by=me")))

    def test_computation_outranks_a_person(self):
        r = self.verdict('judged=true, by=me, test={tab:r["A","Recall"] < 5}', extra=TABLE)
        self.assertEqual((sorted(self.codes(r)), r.truth["C1"].value), (["conflict", "false"], "false"))

    def test_a_test_does_not_hide_assumptions(self):
        extra = TABLE + "\\begin{assumption}{A1}\nAlike.\n\\end{assumption}\n"
        r = self.verdict('test={tab:r["A","Recall"] > 5}', extra=extra, logic="  tab:r ->[A1] C1\n  C1 -> K1")
        self.assertIn("hidden-assumption", self.codes(r))
        self.assertEqual((r.truth["C1"].basis, r.truth["K1"].grounds["assumed"]), ("computed", {"A1"}))

    def test_a_refuted_rebuttal_is_answered(self):
        extra = TABLE + "\\begin{evidence}{E1}\nSeen.\n\\end{evidence}\n\\begin{rebuttal}[%s]{R1}\nChance.\n\\end{rebuttal}\n"
        logic = "  E1 -> C1\n  R1 -x C1\n  C1 -> K1"
        r = self.verdict("strength=empirical", extra=extra % 'test={tab:r["A","Recall"] < 5}', logic=logic)
        self.assertEqual((self.codes(r), r.truth["K1"].value), ([], "true"))
        r = self.verdict("strength=empirical", extra=extra % 'test={tab:r["A","Recall"] > 5}', logic=logic)
        self.assertIn("open-rebuttal", self.codes(r))
        self.assertEqual(r.truth["C1"].value, "unknown")

    def test_an_open_objection_leaves_the_conclusion_undecided(self):
        extra = TABLE + "\\begin{rebuttal}{R1}\nChance.\n\\end{rebuttal}\n"
        r = self.verdict('test={tab:r["A","Recall"] > 5}', extra=extra, logic="  R1 -x C1\n  C1 -> K1")
        self.assertEqual((r.truth["C1"].value, r.truth["K1"].value), ("true", "unknown"))
        self.assertIn("R1 stands against", r.truth["K1"].note)

    def test_false_premise_leaves_the_conclusion_open(self):
        r = self.verdict("judged=false, by=me, why={no, it is not}")
        self.assertEqual((r.truth["K1"].value, self.codes(r)), ("unknown", ["false"]))
        self.assertIn("no, it is not", r.errors[0].msg)

    def test_basis_line_and_editing(self):
        self.paper("\\begin{equation}\nx=1 \\label{eq:a}\n\\end{equation}\n", "  eq:a => K1")
        e = Editor(self.path, self.text())
        e.op_set_node("eq:a", attrs={"cite": ["newton"]})
        e.op_set_node("eq:a", attrs={"judged": ["true"], "by": ["N. U."], "why": ["50% sure, or so"]})
        self.assertIn("basis eq:a: cite=newton, judged=true, by={N. U.}, why={50\\% sure, or so}", e.text)
        r = check(parse(self.path, e.text))
        self.assertEqual((r.errors, r.truth["eq:a"].basis, r.nodes["eq:a"].attrs["cite"]), ([], "judged", ["newton"]))
        self.assertIn("50% sure, or so", r.truth["eq:a"].note)
        e.op_set_node("eq:a", attrs={k: [] for k in ("cite", "judged", "by", "why")})
        self.assertNotIn("basis", e.text)
        e.op_add_code("s", "my run.py", reads="a.csv, b.csv")
        self.assertEqual(parse(self.path, e.text).programs["s"].reads, ["a.csv", "b.csv"])
        e.op_rename("s", "t")
        self.assertIn('code t = run("my run.py"', e.text)
        e.op_delete_node("t")
        self.assertEqual(parse(self.path, e.text).programs, {})

    def test_cautions(self):
        a = HEAD + '\\begin{claim}[test={x["a"] > 1}]{C1}\nSo.\n\\end{claim}' + TAIL
        got = " ".join(cautions("p.tex", a, a.replace('[test={x["a"] > 1}]', "[judged=true, by={N. U.}]")))
        self.assertIn("C1 is marked as judged true by N. U.. Only that person can say so", got)
        self.assertIn("the test of C1 was", got)
        b = a.replace("\\begin{claim}", BEGIN + "parts/b.tex\n\\begin{claim}").replace("\\end{claim}", "\\end{claim}\n" + END + "parts/b.tex")
        self.assertEqual(cautions("p.tex", a, b), ["it adds the file parts/b.tex"])
        self.assertEqual(cautions("p.tex", b, b), [])

    def test_a_title_is_escaped(self):
        self.assertIn("\\title{a\\textasciitilde b \\textasciicircum  c\\textbackslash d \\$5 \\& 50\\%\\_\\#\\{x\\}}\n", template("a~b ^ c\\d $5 & 50%_#{x}"))


if __name__ == "__main__":
    unittest.main()

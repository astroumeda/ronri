"""Parts that stay in the source and in the argument, but are not printed."""
import os
import re
import subprocess
import tempfile
import unittest

from ronri import run
from ronri.check import check
from ronri.edit import Editor, EditError
from ronri.library import cautions
from ronri.parser import parse
from ronri.studio import App, fixes, view

PAPER = r"""\documentclass{article}
\usepackage{amsmath,ronri}
\begin{document}
\begin{abstract}\states{K1}{It holds.}\end{abstract}
\section{Introduction}
\begin{question}{Q1}Does it hold?\end{question}
\section{Methods}
There are numbers $b$ and $d$.
\begin{assumption}{A1}WORDASSUME\end{assumption}
\begin{evidence}[source=self]{E1}WORDSEEN \begin{equation}a=b\label{eq:in}\end{equation}\end{evidence}
\begin{equation}
  c=d
  \label{eq:a}
\end{equation}
\begin{claim}{L1}
WORDSTEP one.
\end{claim}
\section{Conclusion}
\begin{conclusion}[answers=Q1, under=A1]{K1}WORDEND\end{conclusion}
\begin{logic}
  E1, eq:a ->[A1] L1
  L1, E1 -> K1
\end{logic}
\end{document}
"""


class Hiding(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name
        self.path = os.path.join(self.dir, "p.tex")

    def look(self, text):
        return check(parse(self.path, text))

    def said(self, text):
        return [(d.level, d.msg.split(",")[0]) for d in self.look(text).diags if d.code == "hidden"]

    def edit(self, text, **op):
        e = Editor(self.path, text)
        e.apply(op)
        return e.text

    def words(self, pdf):
        js = "ObjC.import('PDFKit');function run(a){return ObjC.unwrap($.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(a[0])).string)}"
        return subprocess.run(["/usr/bin/osascript", "-l", "JavaScript", "-e", js, pdf], stdout=subprocess.PIPE).stdout.decode()

    def test_order_matters_only_among_what_is_printed(self):
        a, b = PAPER.index("\\begin{equation}\n"), PAPER.index("\\begin{claim}")
        t = PAPER[:a] + PAPER[b:PAPER.index("\\section{Conclusion}")] + PAPER[a:b] + PAPER[PAPER.index("\\section{Conclusion}"):]
        self.assertEqual([d.code for d in self.look(t).diags], ["order"])
        self.assertEqual(self.look(self.edit(t, op="hide", id="L1")).diags, [])

    def test_the_paper_is_sound(self):
        self.assertEqual(self.look(PAPER).diags, [])

    def test_hidden_things_stay_in_the_argument(self):
        for name in ("L1", "eq:a"):
            t = self.edit(PAPER, op="hide", id=name)
            r = self.look(t)
            self.assertEqual(r.diags, [], name)
            self.assertEqual(r.nodes[name].hidden, "self")
            self.assertEqual(r.chosen["K1"], self.look(PAPER).chosen["K1"])
            self.assertEqual(self.edit(t, op="hide", id=name, on=False), PAPER)

    def test_what_is_said_instead(self):
        for name in ("L1", "eq:a"):
            t = self.edit(PAPER, op="hide", id=name, say="Left out, see [2].")
            n = view(self.path, t)["nodes"][name]
            self.assertEqual((n["hidden"], n["say"]), ("self", "Left out, see [2]."), name)
            self.assertEqual(self.edit(t, op="hide", id=name, on=False), PAPER)
            self.assertIn("Now", self.edit(t, op="hide", id=name, say="Now"))

    def test_other_options_survive(self):
        t = self.edit(PAPER, op="hide", id="K1", say="x")
        self.assertIn("[answers=Q1, under=A1, hide=x]{K1}", t)

    def test_hidden_passages(self):
        t = PAPER.replace("\\begin{evidence}", "\\begin{hidden}\nSome words.\n\\begin{evidence}").replace("\\section{Conclusion}", "\\end{hidden}\n\\section{Conclusion}")
        r = self.look(t)
        self.assertEqual({i for i, n in r.nodes.items() if n.hidden}, {"E1", "L1", "eq:in", "eq:a"})
        self.assertEqual(r.nodes["L1"].hidden, "inside")
        self.assertEqual(self.said(t), [("warning", "nothing that is printed supports K1 (WORDEND): L1")])
        self.assertEqual(self.said(t.replace("\\begin{hidden}", "\\begin{hidden}[See the supplement.]")), [])
        with self.assertRaises(EditError):
            self.edit(t, op="hide", id="L1", on=False)

    def test_a_reference_to_something_hidden(self):
        t = self.edit(PAPER, op="hide", id="eq:a").replace("WORDEND", "WORDEND by \\eqref{eq:a}")
        self.assertEqual(self.said(t), [("error", "the paper refers to eq:a")])
        r = self.look(t)
        fix = fixes(r, next(d for d in r.diags if d.code == "hidden"))[0]
        self.assertEqual(self.said(self.edit(t, **fix["ops"][0])), [])
        self.assertEqual(self.said(t.replace("WORDEND by \\eqref{eq:a}", "WORDEND\\hide{ by \\eqref{eq:a}}")), [])
        self.assertEqual(self.said(t.replace("{amsmath,ronri}", "{amsmath}\\usepackage[full]{ronri}")), [])

    def test_a_hidden_assumption_is_reported(self):
        t = self.edit(PAPER, op="hide", id="A1")
        self.assertEqual(self.said(t), [("warning", "K1 depends on A1 (WORDASSUME)")])
        self.assertEqual(self.said(t.replace("WORDEND", "WORDEND\\states{A1}{ if so}")), [])
        self.assertEqual(self.said(t.replace("WORDEND", "WORDEND\\hide{\\states{A1}{ if so}}")), [("warning", "K1 depends on A1 (WORDASSUME)")])
        self.assertIn("A1 is no longer printed: WORDASSUME", cautions(self.path, PAPER, t))

    def test_a_hidden_conclusion(self):
        t = self.edit(PAPER, op="hide", id="K1")
        self.assertEqual(self.said(t), [])  # the abstract states it
        self.assertEqual(self.said(t.replace("\\states{K1}{It holds.}", "\\hide{\\states{K1}{It holds.}}")), [("warning", "K1 (WORDEND) is a conclusion")])

    def test_text_of_a_statement(self):
        r = self.look(PAPER.replace("WORDEND", "It \\hide[surely]{really} holds"))
        self.assertEqual(r.nodes["K1"].text, "It really holds")

    def test_short_and_full_paper(self):
        t = self.edit(PAPER, op="hide", id="E1", say="Details omitted.")
        t = t.replace("WORDEND", "WORDEND \\hide{WORDMORE} by \\eqref{eq:a}")
        out = {}
        for full in (False, True):
            pdf, diags = run.compile(self.path, t, os.path.join(self.dir, str(full)), full)
            self.assertEqual(diags, [])
            out[full] = self.words(pdf)
        self.assertNotRegex(out[False], "WORDSEEN|WORDMORE")
        self.assertRegex(out[False], r"Details omitted\.[\s\S]*WORDEND by \(1\)")
        self.assertRegex(out[True], r"WORDSEEN[\s\S]*WORDEND WORDMORE by \(2\)")
        self.assertNotIn("Details omitted", out[True])

    def test_run_in_full(self):
        app = App(self.dir, "t")
        self.addCleanup(app.clean)
        t = self.edit(PAPER, op="hide", id="eq:a").replace("WORDEND", "WORDEND by \\eqref{eq:a}")
        app.lib.write("p.tex", t, None)
        self.assertEqual(app.do_run("p.tex", t)["stage"], "logic")
        r = app.do_run("p.tex", t, full=True)
        self.assertTrue(r["ok"] and r["full"])
        self.assertEqual(app.do_save_pdf("p.tex")["file"], "p-full.pdf")

    def test_an_old_style_file_is_replaced_and_a_changed_one_is_not(self):
        to = os.path.join(self.dir, "ronri.sty")
        run.place_style(self.dir)
        with open(to) as f:
            new = f.read()
        with open(to, "w") as f:
            f.write(new + "% mine\n")
        run.place_style(self.dir)
        with open(to) as f:
            self.assertTrue(f.read().endswith("% mine\n"))
        old, run.OLD_STYLES = run.OLD_STYLES, {__import__("hashlib").sha256((new + "% mine\n").encode()).hexdigest()}
        self.addCleanup(setattr, run, "OLD_STYLES", old)
        run.place_style(self.dir)
        with open(to) as f:
            self.assertEqual(f.read(), new)


if __name__ == "__main__":
    unittest.main()

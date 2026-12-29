"""A paper in several files."""
import os
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

from ronri.check import check
from ronri.edit import Editor
from ronri.library import Library, LibraryError, digest
from ronri.parser import parse
from ronri.parts import PartsError, join, place, printable, segments, split
from ronri.studio import App

MAIN = r"""\documentclass{article}
\usepackage{ronri}
\input{macros}
\begin{document}
\input{sec/intro}
  \include{sec/results.tex} % the middle
% \input{sec/old}
\input{sec/end}
\end{document}
"""
FILES = {
    "macros.tex": "\\newcommand{\\x}{1}\n",
    "sec/intro.tex": "\\section{Introduction}\n\\begin{question}{Q1}\nWhy?\n\\end{question}\n",
    "sec/results.tex": "\\section{Results}\n\\input{sec/table}\n\\begin{claim}{C1}\nIt grows (\\ref{tab:a}).\n\\end{claim}\n\\begin{logic}\n  tab:a -> C1\n  C1 -> K1\n\\end{logic}",
    "sec/table.tex": "\\begin{table}\\begin{tabular}{lr}A & 1 \\\\ B & 2\\end{tabular}\\caption{Numbers}\\label{tab:a}\\end{table}\n",
    "sec/end.tex": "\\section{Conclusion}\n\\begin{conclusion}[answers=Q1]{K1}\nIt does.\n\\end{conclusion}\n",
    "sec/old.tex": "\\section{Old}\n",
}


class Parts(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.dir)
        for f, t in {"p.tex": MAIN, **FILES}.items():
            self.put(f, t)
        self.lib, self.main = Library(self.dir), os.path.join(self.dir, "p.tex")

    def put(self, f, t):
        os.makedirs(os.path.dirname(os.path.join(self.dir, f)), exist_ok=True)
        with open(os.path.join(self.dir, f), "wb") as h:
            h.write(t if isinstance(t, bytes) else t.encode())

    def get(self, f):
        with open(os.path.join(self.dir, f), "rb") as h:
            return h.read().decode()

    def codes(self, text=None):
        return [(d.code, d.line) for d in check(parse(self.main, text)).diags]

    def test_one_text(self):
        p = parse(self.main)
        self.assertEqual({"Q1", "C1", "K1", "tab:a"}, set(p.nodes))
        self.assertEqual(["Introduction", "Results", "Conclusion"], [s.title for s in p.outline])
        self.assertNotIn("input", [d.code for d in p.diags])
        for n in p.nodes.values():  # every object is found on disk where place() says
            file, no = p.place(n.line)
            with open(file) as f:
                self.assertIn("\\begin", f.read().split("\n")[no - 1], n.id)

    def test_split_gives_the_files_back(self):
        text = self.lib.read("p.tex")
        main, parts = split(text)
        self.assertEqual(MAIN, main)
        self.assertEqual({k: v if v.endswith("\n") else v + "\n" for k, v in FILES.items() if k != "sec/old.tex"}, parts)
        self.assertEqual(text, join(self.main, text))

    def test_random_files_survive(self):
        r = random.Random(5)
        for k in range(300):
            bits = ["a", "", "%", "\\input{x} b", "  c", "\\begin{verbatim}\n\\input{f1}\n\\end{verbatim}", "é語", "% \\input{f2}"]
            files = {f"f{i}.tex": "\n".join(r.choice(bits + [f"\\input{{f{j}}}" for j in range(i + 1, 5)]) for _ in range(r.randrange(6))) for i in range(5)}
            text = join("/nowhere/f0.tex", files["f0.tex"], lambda f: files[f].encode() if f in files else None)
            main, parts = split(text)
            self.assertEqual(files["f0.tex"], main)
            for f, t in parts.items():
                self.assertIn(t, (files[f], files[f] + "\n"))
            lines = text.split("\n")
            for no, line in enumerate(lines, 1):
                file, at = place(text, no)
                if "%%% to here" not in line:
                    self.assertEqual((parts[file] if file else main).split("\n")[at - 1], line.split(" %%% from here")[0])
            self.assertEqual(len(lines), len(printable(text).split("\n")))

    def test_only_changed_files_are_written(self):
        text, before = self.lib.read("p.tex"), {f: os.stat(os.path.join(self.dir, f)).st_mtime_ns for f in ["p.tex", *FILES]}
        now = self.lib.write("p.tex", text.replace("It does.", "It does indeed."), digest(text))
        self.assertEqual(now, digest(self.lib.read("p.tex")))
        after = {f: os.stat(os.path.join(self.dir, f)).st_mtime_ns for f in before}
        self.assertEqual(["sec/end.tex"], [f for f in before if before[f] != after[f]])
        self.assertIn("indeed", self.get("sec/end.tex"))

    def test_windows_line_ends_stay(self):
        self.put("sec/end.tex", FILES["sec/end.tex"].replace("\n", "\r\n"))
        text = self.lib.read("p.tex")
        self.lib.write("p.tex", text.replace("It does.", "Yes."), digest(text))
        self.assertEqual(FILES["sec/end.tex"].replace("\n", "\r\n").replace("It does.", "Yes."), self.get("sec/end.tex"))

    def test_a_change_in_any_file_is_noticed(self):
        text = self.lib.read("p.tex")
        self.put("sec/end.tex", FILES["sec/end.tex"] + "More.\n")
        with self.assertRaisesRegex(LibraryError, "conflict"):
            self.lib.write("p.tex", text + "\n", digest(text))

    def test_broken_marks_are_never_saved(self):
        text = self.lib.read("p.tex")
        for bad in [text.replace("%%% to here: sec/intro.tex\n", ""), text.replace("\\input{sec/intro} ", ""), text.replace("\\input{sec/intro} ", "\\input{sec/other} "),
                    text.replace(" %%% from here: sec/end.tex", ""), text.replace("sec/end", "../end"), text.replace("sec/end", ".hidden/end"), text + "\\input{sec/end} %%% from here: sec/end.tex\n%%% to here: sec/end.tex\n"]:
            self.assertNotEqual(text, bad)
            with self.assertRaises(LibraryError):
                self.lib.write("p.tex", bad, digest(text))
            self.assertIn("parts", [c for c, _ in self.codes(bad)])
        self.assertEqual(text, self.lib.read("p.tex"))
        self.assertFalse(os.path.exists(os.path.join(os.path.dirname(self.dir), "end.tex")))

    def test_other_files_are_not_overwritten(self):
        text = self.lib.read("p.tex")
        more = text.replace("\\end{document}", "\\input{sec/old} %%% from here: sec/old.tex\nmine\n%%% to here: sec/old.tex\n\\end{document}")
        with self.assertRaisesRegex(LibraryError, "exists already"):
            self.lib.write("p.tex", more, digest(text))
        self.lib.write("p.tex", more.replace("sec/old.tex", "sec/new.tex").replace("\\input{sec/old} %", "\\input{sec/new} %"), digest(text))
        self.assertEqual("mine\n", self.get("sec/new.tex"))

    def test_an_input_that_is_still_being_typed(self):
        text = MAIN.replace("\\begin{document}", "\\begin{document}\n\\input{sec/in\n\\emph{x}", 1)
        self.assertIn("\\input{sec/in\n", text)
        self.assertNotIn("input", [d.code for d in parse(self.main, text).diags])

    def test_a_new_input_is_opened(self):
        app, text = App(self.dir, "t"), self.lib.read("p.tex")
        self.assertFalse(app.do_save("p.tex", text, digest(text))["opened"])
        new = text.replace("% \\input{sec/old}", "\\input{sec/old}")
        r = app.do_save("p.tex", new, digest(text))
        self.assertTrue(r["opened"])
        self.assertIn("sec/old.tex", [x[0] for x in app.do_open("p.tex")["files"]])
        app.do_save("p.tex", new + "\n", r["hash"])  # typing goes on before the page has seen it

    def test_what_cannot_be_opened(self):
        self.put("bad.tex", b"\xff\xfe\x00")
        self.put("end.tex", "a\n\\endinput\nb")
        self.put("pic.pgf", "x")
        for name, says in [("nothing", "there is no file"), ("bad", "typeset but not checked"), ("end", "typeset but not checked"), ("../q", "typeset but not checked"), ("sec/end", "typeset but not checked"), ("pic.pgf", None)]:
            with self.subTest(name):
                self.put("q.tex", MAIN.replace("\\end{document}", f"\\input{{{name}}}\n\\ref{{fig:elsewhere}}\n\\end{{document}}"))
                diags = [d for d in parse(os.path.join(self.dir, "q.tex")).diags]
                self.assertEqual([says] if says else [], [says for d in diags if d.code == "input" and says and says in d.msg])
                self.assertNotIn("undefined", [d.code for d in diags])  # the label may be there

    def test_a_file_that_reads_itself(self):
        self.put("sec/end.tex", FILES["sec/end.tex"] + "\\input{sec/end}\n\\input{p}\n")
        self.assertEqual(2, sum(c == "input" for c, _ in self.codes()))

    def test_edits_go_into_the_file_of_the_section(self):
        for kind, file in [("claim", "sec/results.tex"), ("rebuttal", "sec/results.tex"), ("question", "sec/intro.tex"), ("conclusion", "sec/end.tex")]:
            ed = Editor(self.main, self.lib.read("p.tex"))
            name = ed.apply(dict(op="add_node", kind=kind, text="New here."))
            self.assertIn("New here.", split(ed.text)[1][file], kind)
            self.assertIn(name, ed.paper.nodes)
        ed = Editor(self.main, self.lib.read("p.tex"))
        ed.apply(dict(op="rename", id="tab:a", name="tab:numbers"))
        self.assertIn("\\label{tab:numbers}", split(ed.text)[1]["sec/table.tex"])
        self.assertIn("tab:numbers -> C1", split(ed.text)[1]["sec/results.tex"])

    def test_proposals(self):
        self.lib.propose("p.tex", MAIN.replace("the middle", "the centre"), "s", "c")  # parts that were left closed are not taken for deleted
        text = self.lib.proposals("p.tex")[0]["text"]
        self.assertEqual(self.lib.read("p.tex").replace("the middle", "the centre"), text)
        with self.assertRaisesRegex(LibraryError, "%%%"):
            self.lib.propose("p.tex", text.replace("%%% to here: sec/end.tex", ""), "s", "c")

    def test_command_line(self):
        self.put("sec/end.tex", FILES["sec/end.tex"].replace("answers=Q1", "answers=Q9"))
        out = subprocess.run([sys.executable, "-m", "ronri", "check", self.main], stdout=subprocess.PIPE, cwd=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))).stdout.decode()
        self.assertIn(os.path.join(self.dir, "sec/end.tex") + ":2", out)
        out = subprocess.run([sys.executable, "-m", "ronri", "explain", self.main, "C1"], stdout=subprocess.PIPE, cwd=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))).stdout.decode()
        self.assertIn("(line 7 of sec/results.tex)", out)

    def test_typesetting(self):
        from ronri.run import compile, find_tex
        text = self.lib.read("p.tex")
        self.assertEqual(3, printable(text).count("\\clearpage") + 1)
        if not find_tex("pdflatex"):
            self.skipTest("no LaTeX")
        with tempfile.TemporaryDirectory() as tmp:
            bad = text.replace("It does.", "It \\undefinedthing.")
            pdf, diags = compile(self.main, bad, tmp)
            line = bad[:bad.index("\\undefinedthing")].count("\n") + 1
            self.assertIn(("latex", line), [(d.code, d.line) for d in diags])
            self.assertEqual(("sec/end.tex", 3), place(bad, line))
            pdf, diags = compile(self.main, text, tmp)
            self.assertTrue(pdf)
            self.assertEqual([], diags)


if __name__ == "__main__":
    unittest.main()

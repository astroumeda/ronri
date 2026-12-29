"""An ordinary LaTeX paper is marked up, and none of its words change."""
import contextlib
import io
import json
import os
import random
import re
import subprocess
import tempfile
import unittest

from ronri import cli, mcp
from ronri.adopt import AdoptError, adopt, guess, read, same_words, settle
from ronri.check import check
from ronri.edit import Editor
from ronri.library import Library, LibraryError
from ronri.parser import parse
from ronri.run import find_tex, compile
from ronri.studio import App

PAPER = r"""\documentclass{article}
\usepackage{graphicx}
\title{Sleep and Recall}
\begin{document}
\maketitle
\begin{abstract}
Sleep matters. We show that sleep loss lowers recall in healthy adults.
\end{abstract}
\section{Introduction}
Earlier work has shown that sleep supports memory \cite{walker2009}. Here we ask whether one night
without sleep is enough to lower recall.  % a remark
\section{Methods}
We assume that the word lists were equally hard. Forty people took part.
\section{Results}
Recall was significantly lower after sleep loss than after sleep (Table~\ref{tab:means}). The effect was
large, $d = 1.2$.

\begin{table}
\begin{tabular}{lr} Group & Recall \\ Control & 14 \\ Deprived & 8 \end{tabular}
\caption{Words recalled.}\label{tab:means}
\end{table}
\begin{figure}
\rule{3cm}{2cm}
\caption{The same.}
\end{figure}
\begin{figure}
\rule{3cm}{2cm}
\caption{The same.}
\end{figure}
\section{Discussion}
One limitation is that we tested only students. \textbf{Taken together, these results suggest that one night without sleep lowers recall.}
\bibliographystyle{plain}
\bibliography{refs}
\end{document}
"""
REPLY = {"items": [
    {"id": "Q1", "kind": "question", "quote": "Here we ask whether one night without sleep is enough to lower recall.", "why": "the question"},
    {"id": "G1", "kind": "given", "quote": "Earlier work has shown that sleep supports memory \\cite{walker2009}.", "why": "known", "cite": "walker2009"},
    {"id": "A1", "kind": "assumption", "quote": "We assume that the word lists were equally hard.", "why": "assumed"},
    {"id": "C1", "kind": "claim", "quote": "Recall was significantly lower after sleep loss than after sleep (Table~\\ref{tab:means}).", "why": "the result"},
    {"id": "R1", "kind": "rebuttal", "quote": "One limitation is that we tested only students.", "why": "a limitation", "concede": True},
    {"id": "K1", "kind": "conclusion", "quote": "\\textbf{Taken together, these results suggest that one night without sleep lowers recall.}", "why": "the answer"},
    {"id": "C9", "kind": "claim", "quote": "This sentence was made up.", "why": "?"}],
    "links": [{"from": ["tab:means"], "to": "C1", "how": "empirical", "assuming": ["A1"]}, {"from": ["C1", "G1"], "to": "K1", "how": "empirical", "assuming": []},
              {"from": ["R1"], "to": "K1", "how": "attacks", "assuming": []}, {"from": ["C9"], "to": "K1", "how": "strict", "assuming": []}],
    "abstract": [{"quote": "We show that sleep loss lowers recall in healthy adults.", "id": "K1"}, {"quote": "Sleep matters.", "id": ""}]}


class Adopting(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name
        self.path = os.path.join(self.dir, "p.tex")
        with open(self.path, "w") as f:
            f.write(PAPER)

    def mark(self, text, reply):
        got = settle(self.path, text, reply)
        return got, adopt(self.path, text, got["items"], got["links"], got["abstract"])

    def test_a_reply_becomes_an_argument(self):
        got, new = self.mark(PAPER, REPLY)
        self.assertEqual(1, got["lost"])
        r = check(parse(self.path, new))
        self.assertEqual(["G1", "Q1", "A1", "C1", "R1", "K1"], [n.id for n in sorted(r.nodes.values(), key=lambda n: n.start) if n.kind != "table"])
        self.assertEqual({"A1", "¬R1"}, set(r.chosen["K1"][1]))
        self.assertEqual(["", "K1"], [s.id for s in r.paper.states])
        self.assertIn("  tab:means ->[A1] C1\n  C1, G1 -> K1\n  R1 -x K1\n", new)
        self.assertEqual(1, new.count("\\usepackage{ronri}"))
        self.assertIn("% a remark", new)
        self.assertLess(new.index("\\end{logic}"), new.index("\\bibliographystyle"))
        self.assertEqual({"hidden-assumption"}, {d.code for d in r.diags if d.level == "error" and d.code != "citation"})  # K1 does not admit A1 yet

    def test_a_kind_can_be_changed(self):
        got = settle(self.path, PAPER, REPLY)
        got["items"][3]["kind"] = "evidence"
        new = adopt(self.path, PAPER, got["items"], got["links"], got["abstract"])
        self.assertEqual("evidence", parse(self.path, new).nodes["E1"].kind)
        self.assertIn("->[A1] E1", new)

    def test_only_whole_passages(self):
        for bad in ("One limitation is that", "Recall was significantly lower", "Words recalled.", "Results", "}", "", "Sleep matters."):
            got = settle(self.path, PAPER, {"items": [{"id": "C1", "kind": "claim", "quote": bad, "why": ""}]})
            self.assertLessEqual(len(got["items"]), 1)
            if got["items"]:  # a part of a sentence is allowed, for the person sees it; nothing else is
                self.assertIn(bad, ("One limitation is that", "Recall was significantly lower"))
        self.assertEqual([], settle(self.path, PAPER, {"items": [{"id": "C1", "kind": "claim", "quote": "Taken together, these results", "why": ""}, {"kind": 3}, None, {"kind": "claim", "quote": ["x"]}]})["items"][1:])

    def test_paragraphs_stay_whole(self):
        for gap in (" ", "\n", "\n   ", "  \n\t", " % note\n  ", "~"):
            text = "\\begin{document}\nWe assume that one is odd.%sWe find that two is even.%sThen it ends.\n\\end{document}\n" % (gap, gap)
            items = [dict(id="A1", kind="assume", quote="We assume that one is odd.", why=""), dict(id="C1", kind="claim", quote="We find that two is even.", why="")]
            for part in (items, items[:1], items[1:]):
                self.assertNotRegex(adopt(self.path, text, part, [], []).split("\\begin{document}")[1].split("\\end{document}")[0], r"\n[ \t]*\n")

    def test_the_source_moved_on(self):
        got = settle(self.path, PAPER, REPLY)
        with self.assertRaisesRegex(AdoptError, "has changed"):
            adopt(self.path, PAPER.replace("only students", "students"), got["items"], got["links"], [])
        with self.assertRaisesRegex(AdoptError, "nothing is selected"):
            adopt(self.path, PAPER, [], [], [])

    def test_wording(self):
        got = settle(self.path, PAPER, guess(self.path, PAPER))
        self.assertEqual({"G1": "given", "Q1": "question", "A1": "assume", "C1": "claim", "R1": "rebuttal", "K1": "conclusion", "fig:1": "figure", "fig:2": "figure"}, {x["id"]: x["kind"] for x in got["items"]})
        self.assertEqual("walker2009", got["items"][0]["cite"])
        self.assertIn({"from": ["tab:means"], "to": "C1", "how": "empirical", "assuming": []}, got["links"])
        new = adopt(self.path, PAPER, got["items"], got["links"], got["abstract"])
        self.assertTrue({"fig:1", "fig:2", "K1"} <= set(parse(self.path, new).nodes))
        self.assertEqual(settle(self.path, new, guess(self.path, new))["items"], [])  # nothing is marked twice

    def test_any_choice_keeps_the_words(self):
        r = random.Random(4)
        got = settle(self.path, PAPER, guess(self.path, PAPER))
        text_only = lambda t: re.sub(r"\s+", " ", t)
        for _ in range(150):
            items = [dict(x, kind=x["kind"] if x["kind"] in ("figure", "table") else r.choice(["claim", "given", "evidence", "assume", "rebuttal"])) for x in got["items"] if r.random() < .5]
            if not items:
                continue
            new = adopt(self.path, PAPER, items, got["links"], got["abstract"])
            self.assertTrue(same_words(PAPER, new))
            for word in ("Forty people took part.", "The effect was", "$d = 1.2$", "% a remark"):
                self.assertIn(word, text_only(new))
        self.assertFalse(same_words(PAPER, PAPER.replace("Forty", "Fifty")))
        self.assertFalse(same_words(PAPER, PAPER.replace(" Forty", "\n\nForty"), breaks=True))
        self.assertTrue(same_words(PAPER, PAPER.replace(" Forty", "\nForty"), breaks=True))
        self.assertFalse(same_words(PAPER, new.replace("students", "adults")))

    def test_names_that_the_paper_uses_itself(self):
        text = PAPER.replace("\\title", "\\newtheorem{claim}{Claim}\n\\title")
        _, new = self.mark(text, REPLY)
        self.assertIn("\\begin{ronriclaim}{C1}", new)
        p = parse(self.path, new)
        self.assertEqual("claim", p.nodes["C1"].kind)
        ed = Editor(self.path, new)
        ed.apply(dict(op="add_node", kind="claim", text="More."))
        ed.apply(dict(op="set_node", id="C1", kind="evidence"))
        self.assertIn("\\begin{ronriclaim}{C2}\nMore.\n\\end{ronriclaim}", ed.text)
        self.assertEqual("evidence", ed.paper.nodes["C1"].kind)
        with open(os.path.join(self.dir, "own.cls"), "w") as f:
            f.write("\\LoadClass{article}\\newtheorem{claim}{Claim}\\newtheorem{question}{Question}")
        _, new = self.mark(PAPER.replace("{article}", "{own}"), REPLY)
        self.assertIn("\\begin{ronriclaim}{C1}", new)
        self.assertIn("\\begin{ronriquestion}{Q1}", new)
        if find_tex("pdflatex"):
            with open(self.path, "w") as f:
                f.write(new)
            pdf, diags = compile(self.path, new, os.path.join(self.dir, "b"))
            self.assertTrue(pdf)
            self.assertEqual([], [d.msg for d in diags if d.level == "error" and "refs.bib" not in d.msg])

    def test_it_looks_the_same(self):
        """The printed words before and after, from the PDF."""
        if not find_tex("pdflatex"):
            self.skipTest("no LaTeX")
        js = "ObjC.import('PDFKit');function run(a){return ObjC.unwrap($.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(a[0])).string)}"
        words = []
        for k, t in enumerate((PAPER, self.mark(PAPER, REPLY)[1])):
            pdf, _ = compile(self.path, t, os.path.join(self.dir, f"b{k}"))
            words.append(subprocess.run(["/usr/bin/osascript", "-l", "JavaScript", "-e", js, pdf], stdout=subprocess.PIPE).stdout.decode())
        self.assertIn("Forty people", words[0])
        self.assertEqual(words[0], words[1])

    def test_replies(self):
        text = "Here it is.\n```json\n" + json.dumps(REPLY, indent=1) + "\n```\nDone."
        self.assertEqual(REPLY, read(text))
        self.assertEqual(REPLY, read(json.dumps(REPLY)))
        for bad in ("", "no", "{}", "```json\n[1]\n```", "{\"items\": 3}"):
            with self.assertRaises(AdoptError):
                read(bad)

    def test_in_the_app(self):
        app = App(self.dir, "t")
        v = app.do_open("p.tex")
        self.assertTrue(v["bare"])
        first = app.do_adopt("p.tex", PAPER)
        self.assertEqual("", first["source"])
        self.assertIn("```json", app.do_adopt_ask("p.tex", PAPER, "copy")["prompt"])
        app.do_adopt_paste("p.tex", json.dumps(REPLY))
        got = app.do_adopt("p.tex", PAPER)
        self.assertEqual((got["source"], got["id"]), ("a pasted reply", app.do_poll("p.tex")["suggestion"]))
        v = app.do_adopt_apply("p.tex", PAPER, got["items"][:3], [], [])
        self.assertFalse(v["bare"])
        self.assertEqual("Before marking up (automatic)", app.do_versions("p.tex")["versions"][0]["label"])
        self.assertEqual({"C1", "R1", "K1"}, {x["id"] for x in app.do_adopt("p.tex", v["text"])["items"]})  # the rest can follow later
        app.do_adopt_drop("p.tex")
        self.assertEqual("", app.do_poll("p.tex")["suggestion"])

    def test_through_the_claude_app(self):
        lib = Library(self.dir)
        app = App(self.dir, "t")
        app.do_adopt_ask("p.tex", PAPER, "app")
        self.assertIn("suggest_argument", mcp.call(lib, "get_request", dict(paper="p.tex"), "t"))
        self.assertIn("suggest_argument", mcp.call(lib, "read_paper", dict(paper="p.tex"), "t"))
        said = mcp.call(lib, "suggest_argument", dict(paper="p.tex", **REPLY), "Claude")
        self.assertIn("6 passages and 3 steps", said)
        self.assertIn("1 passages were not found", said)
        self.assertIsNone(lib.request("p.tex"))
        self.assertEqual("Claude", app.do_adopt("p.tex", PAPER)["source"])
        with open(self.path) as f:
            self.assertEqual(PAPER, f.read())
        with self.assertRaisesRegex(LibraryError, "none of these quotes"):
            mcp.call(lib, "suggest_argument", dict(paper="p.tex", items=REPLY["items"][-1:], links=[], abstract=[]), "Claude")

    def test_command(self):
        def ask(*args):
            out = io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
                code = cli.main(["adopt", self.path, *args])
            return code, out.getvalue()
        code, out = ask()
        self.assertEqual(0, code)
        self.assertIn("K1", out)
        made = os.path.join(self.dir, "q.tex")
        code, out = ask("--only", "C1,K1", "-o", made)
        self.assertEqual(0, code, out)
        self.assertEqual({"C1", "K1", "tab:means"}, set(parse(made).nodes))
        self.assertIn("# How to reply", ask("--prompt")[1])


if __name__ == "__main__":
    unittest.main()

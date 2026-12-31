"""The story of a paper: what is compared, what is not, and whose word counts."""
import json
import os
import shutil
import subprocess
import tempfile
import unittest

from ronri import mcp, story
from ronri.check import check
from ronri.cli import says
from ronri.digits import listing
from ronri.edit import EditError, Editor
from ronri.library import Library, cautions
from ronri.parser import parse
from ronri.studio import App, view

from .test_code import Case

PAPER = r"""\documentclass{article}
\usepackage{ronri}
\title{Sleep and Recall}
\begin{document}
\maketitle
STORY\begin{abstract}
\states{Q1}{We ask.} \states{K1}{Sleep loss lowers recall.} \states{K2}{Attention stays.}
\end{abstract}
\section{Introduction}\label{sec:intro}
\begin{question}{Q1}
Does sleep matter?
\end{question}
\begin{hypothesis}{H1}
Recall falls because of attention.
\end{hypothesis}
\section{Methods}
\begin{assumption}{A1}
The groups were alike.
\end{assumption}
\section{Results}
\begin{evidence}[cite=lee]{E1}
Recall fell \cite{lee}.
\end{evidence}
\begin{claim}{C1}
Recall fell after the night.
\end{claim}
\begin{claim}{C2}
Attention did not change.
\end{claim}
\section{Conclusion}
\begin{conclusion}[answers=Q1, under=A1]{K1}
Sleep loss lowers recall.
\end{conclusion}
\begin{conclusion}[answers=Q1]{K2}
Attention stays.
\end{conclusion}
\begin{logic}
  E1 -> C1
  E1 -> C2
  C1, not H1 ->[A1] K1
  C2 -> K2
  C2 -> not H1
\end{logic}
\end{document}
"""
GOOD = [("Q1", "Does sleep matter for memory?"), ("C1", "Recall fell."), ("C2, not H1", "Attention did not, so it is not the reason."), ("K1", "Sleep loss lowers recall."), ("K2", "Attention stays as it is.")]
ASIDE = "\\aside{Methods}{Only how it was done.}\n"


def tell(beats=GOOD, opts="", rest=ASIDE, env="story"):
    rows = "".join(f"  \\beat{f'[why={{{b[2]}}}]' if len(b) > 2 else ''}{{{b[0]}}}{{{b[1]}}}\n" for b in beats)
    return f"\\begin{{{env}}}{opts}\n{rows}  {rest}\\end{{{env}}}\n\n"


class Told(Case):
    def look(self, block, change=lambda t: t):
        self.text = change(PAPER.replace("STORY", block))
        self.r = check(parse("p.tex", self.text))
        return [d.msg for d in self.r.diags if d.code == "story"]

    def test_nothing_differs(self):
        self.assertEqual(self.look(tell()), [])
        self.assertEqual([(d.code, d.msg) for d in self.r.diags], [])
        self.assertEqual(self.r.tale.settled, [dict(what='no sentence of the story belongs to the section "Methods"', reason="Only how it was done.", line=12)])
        self.assertIn("  no difference in ties, order and strength", story.words(self.r))
        self.assertIn("  not looked at: whether it is a good story, and whether its sentences mean what the statements say", says(self.r))

    def test_a_paper_without_a_story_is_as_before(self):
        self.assertEqual(self.look(""), [])
        self.assertEqual([d.msg for d in self.r.diags], [])
        self.assertEqual((self.r.tale, view("p.tex", self.text)["story"], story.words(self.r)), (None, None, []))

    # ---- the six differences ----
    def test_1_tied_to_nothing(self):
        beats = GOOD[:1] + [("", "People forget.")] + GOOD[1:]
        self.assertEqual(self.look(tell(beats)), ["sentence 2 of the story is tied to nothing: People forget."])
        self.assertEqual(self.r.tale.marks[2], ["sentence 2 of the story is tied to nothing: People forget."])
        self.assertEqual(self.look(tell([*GOOD[:1], ("", "People forget.", "Common knowledge.")] + GOOD[1:])), [])
        self.assertIn(dict(what="sentence 2 is tied to nothing", reason="Common knowledge.", line=8), self.r.tale.settled)

    def test_2_a_question_or_conclusion_is_left_out(self):
        self.assertEqual(self.look(tell(GOOD[1:])), ["the story leaves out Q1 (Does sleep matter?)"])
        self.assertEqual(self.look(tell(GOOD[:4])), ["the story leaves out K2 (Attention stays)"])
        self.assertEqual(self.look(tell(GOOD[:4], rest=ASIDE + "\\aside{K2}{A side result.}\n")), [])
        self.assertEqual(self.look(tell(GOOD[:4], rest=ASIDE + "\\aside{K2}{}\n")), ["K2 is set aside without a reason"])

    def test_3_a_section_no_sentence_belongs_to(self):
        self.assertEqual(self.look(tell(rest="")), ['no sentence of the story belongs to the section "Methods"'])
        self.assertEqual(self.look(tell(GOOD + [("A1", "The groups were alike.", "Said last.")], rest="")), [])
        more = lambda t: t.replace("\\section{Conclusion}", "\\section{Limits}\\label{sec:limits}\n\\subsection{Age}\nOnly the young.\n\\section{Conclusion}").replace("\\end{document}", "\\section*{Acknowledgements}\nThanks.\n\\end{document}")
        self.assertEqual(self.look(tell(), more), ['no sentence of the story belongs to the section "Limits"'])
        self.assertEqual(self.look(tell(rest=ASIDE + "\\aside{sec:limits}{Said in one line.}\n"), more), [])
        self.assertEqual(self.look(tell(), lambda t: more(t).replace("Only the young.", "\\states{K1}{Only the young.}")), [])

    def test_4_another_order(self):
        beats = [GOOD[0], GOOD[3], *GOOD[1:3], GOOD[4]]
        self.assertEqual(self.look(tell(beats)), ["sentence 2 of the story comes before sentence 3, but in the text K1 (line 40) comes after C1 (line 33)"])
        beats[1] += ("The answer comes first.",)
        self.assertEqual(self.look(tell(beats)), [])
        self.assertEqual([x["reason"] for x in self.r.tale.settled], ["Only how it was done.", "The answer comes first."])
        # several sentences around one that is out of place: only that one is named
        self.assertEqual(self.look(tell(GOOD[1:] + GOOD[:1])), ["sentence 5 of the story comes after sentence 4, but in the text Q1 (line 19) comes before K2 (line 43)"])

    def test_5_stronger_than_the_statement(self):
        beats = [*GOOD[:1], ("C1", "We prove that recall fell."), *GOOD[2:]]
        self.assertEqual(self.look(tell(beats)), ['sentence 2 of the story says "prove", but C1 is empirical'])
        guess = lambda t: t.replace("E1 -> C1", "E1 ~> C1")
        got = self.look(tell(), guess)
        self.assertEqual(got, ["sentence 2 of the story states C1 as a fact, but it is conjecture", "sentence 4 of the story states K1 as a fact, but it is conjecture"])
        soft = [GOOD[0], ("C1", "Recall may have fallen."), GOOD[2], ("K1", "Sleep loss possibly lowers recall."), GOOD[4]]
        self.assertEqual(self.look(tell(soft), guess), [])
        both = [GOOD[0], ("C2, C1", "The data show that recall fell and attention did not."), GOOD[2], soft[3], GOOD[4]]
        self.assertEqual(self.look(tell(both), guess), ['sentence 2 of the story says "show", but C1 is conjecture'])
        self.assertEqual(self.look(tell(opts="[one={\\states{K1}{We proved it.}}]")), ['the one sentence of the story says "proved", but K1 is empirical'])

    def test_5_a_hypothesis(self):
        self.assertEqual(self.look(tell([GOOD[0], ("H1", "It is attention."), *GOOD[1:]])), ["sentence 2 of the story states H1 as a fact, but it is excluded"])
        self.assertEqual(self.look(tell([GOOD[0], ("H1", "One explanation is attention."), *GOOD[1:]])), [])
        self.assertEqual(self.look(tell(), lambda t: t.replace("  C2 -> not H1\n", ""))[:1], ["sentence 3 of the story says that H1 does not hold, but H1 is not excluded"])

    def test_6_false_undecided_or_weaker(self):
        judged = lambda x: lambda t: t.replace("\\begin{claim}{C1}", "\\begin{claim}[judged=" + x + ", by=A]{C1}")
        self.assertIn("sentence 2 of the story tells C1, which is false: judged false by A", self.look(tell(), judged("false")))
        self.assertIn("sentence 2 of the story tells C1, which is undecided: judged unsure by A", self.look(tell(), judged("unsure")))
        soft = [GOOD[0], ("C1", "Recall may have fallen."), GOOD[2], ("K1", "Sleep loss possibly lowers recall."), GOOD[4]]
        self.look(tell(soft))
        d = story.as_data(self.r)
        mark = f"[agreed={{N. U.}}, on={{2026-12-31}}, seen={{{d['seen']}}}, held={{{d['held']}}}]"
        self.assertEqual(self.look(tell(soft, mark)), [])
        self.assertEqual(self.look(tell(soft, mark), lambda t: t.replace("E1 -> C1", "E1 ~> C1")), [f"sentence {k} of the story tells {i}, which was empirical when N. U. agreed to the story and is now conjecture" for k, i in ((2, "C1"), (4, "K1"))])
        self.assertEqual(self.look(tell(soft), lambda t: t.replace("E1 -> C1", "E1 ~> C1")), [])

    def test_not_run_is_said_once(self):
        self.put("run.py", 'print(\'{"d": 6.6}\')')
        self.put("p.tex", PAPER.replace("STORY", tell()).replace("\\begin{claim}{C1}", '\\begin{claim}[test={run["d"] > 5}]{C1}').replace("\\begin{logic}\n", '\\begin{logic}\n  code run = run("run.py")\n'))
        r = check(parse(self.path))
        self.assertEqual([d.code for d in r.diags], ["not-run"])
        self.assertEqual(r.truth["K1"].value, "unknown")
        self.go(parse(self.path))
        self.assertEqual([d.msg for d in check(parse(self.path)).diags], [])
        self.put("run.py", 'print(\'{"d": 1}\')')
        self.go(parse(self.path))
        got = [d.msg for d in check(parse(self.path)).diags if d.code == "story"]
        self.assertTrue(got[0].startswith("sentence 2 of the story tells C1, which is false: "), got)
        self.assertTrue(got[1].startswith("sentence 4 of the story tells K1, which is undecided: "), got)

    # ---- the mark ----
    def test_the_mark_falls_off(self):
        self.look(tell(opts="[one={Sleep matters.}]"))
        ed, d = Editor("p.tex", self.text), story.as_data(self.r)
        self.assertEqual(d["status"], "draft")
        ed.apply(dict(op="story_agree", by=" N.  Umeda ", on="2026-12-31", seen=d["seen"], held=d["held"]))
        state = lambda t: story.status(t, parse("p.tex", t).story)
        said = lambda t: [x.msg for x in check(parse("p.tex", t)).diags if x.code == "story"]
        self.assertEqual((state(ed.text), said(ed.text), ed.paper.story.agreed), ("agreed", [], "N. Umeda"))
        for old, new, what in [("Recall fell.}", "Recall fell a lot.}", "sentence 2"), ("\\beat{C1}", "\\beat{E1}", "sentence 2"), ("Sleep matters.", "Sleep is good.", "the one sentence"), ("Only how", "Merely how", "what is set aside"),
                               ("  \\beat{K2}{Attention stays as it is.}\n", "", "a sentence was taken out")]:
            now = ed.text.replace(old, new, 1)
            self.assertEqual(state(now), "changed", what)
            self.assertIn(f"the story has changed since N. Umeda agreed to it ({what}), so that no longer counts", said(now))
        for same in [ed.text.replace("Recall fell.}", "Recall\n    fell.}", 1), ed.text.replace("  \\beat{C1}", "  % why not\n  \\beat{ C1 }")]:
            self.assertEqual((state(same), said(same)), ("agreed", []))
        ed.apply(dict(op="rename", id="C1", name="C9"))
        self.assertEqual((state(ed.text), said(ed.text)), ("agreed", []))
        ed.apply(dict(op="set_node", id="C9", body="Recall fell after one night."))
        r = check(parse("p.tex", ed.text))
        self.assertEqual((r.tale.notes[2], [x.msg for x in r.diags if x.code == "story"]), (["the wording of C9 has changed since N. Umeda agreed"], []))
        ed.apply(dict(op="story_agree"))
        self.assertEqual((state(ed.text), ed.paper.story.one.text), ("draft", "Sleep matters."))

    def test_a_name_alone_is_no_agreement(self):
        self.assertEqual(self.look(tell(opts="[agreed={N. Umeda}]")), ["N. Umeda is named as having agreed to the story, but nothing says to which wording, so it counts as a draft"])
        self.assertEqual(story.as_data(self.r)["status"], "draft")
        self.look(tell(opts="[agreed={N. Umeda}, seen={- 1 2 3 4 5 6}]"))
        self.assertEqual(story.as_data(self.r)["status"], "changed")

    # ---- mistakes ----
    def test_mistakes_are_errors(self):
        for block, want in [(tell([("C7", "x")] + GOOD), "sentence 1 of the story is tied to C7, which is not defined"), (tell() + tell(), "the paper has a story already, on line 6"), (tell(opts="[two={x}]"), 'story has no option "two"'),
                            (tell(rest="\\aside{Method}{x}\n"), '\\aside names "Method", which is no section, question or conclusion of the paper'), (tell(rest="Hello there.\n" + ASIDE), 'only \\beat and \\aside belong in a story, not "Hello there."'),
                            (tell(rest="\\beat{C1}\n"), "\\beat takes two arguments: \\beat{C1}{a sentence}"), (tell(rest="\\beat[when={x}]{C1}{Recall fell.}\n" + ASIDE), '\\beat has no option "when"')]:
            self.look(block)
            self.assertIn(want, [d.msg for d in self.r.errors])
        self.look("\\begin{story}\n\\beat{C1}{x}\n")
        self.assertIn("\\begin{story} is never closed", [d.msg for d in self.r.errors])

    def test_a_story_of_the_paper_itself(self):
        own = lambda t: t.replace("\\begin{document}", "\\newenvironment{story}{}{}\n\\begin{document}")
        self.assertEqual(self.look("\\begin{story}\nOnce \\states{K1}{it was dark}. We had 24 of them.\n\\end{story}\n", own), [])
        self.assertEqual((self.r.paper.story, len(self.r.paper.states), [n["text"] for n in listing(self.r)["numbers"]]), (None, 4, ["24"]))
        self.assertEqual(self.look(tell(GOOD[:4], env="ronristory"), own), ["the story leaves out K2 (Attention stays)"])
        self.assertEqual(self.look("\\begin{story}\nOnce it was dark.\n\\end{story}\n"), [])
        self.assertIsNone(self.r.paper.story)

    def test_the_rest_of_the_paper_does_not_see_it(self):
        self.look(tell([("K1", "See \\ref{nowhere} and \\cite{nobody}.")] + GOOD))
        self.assertNotIn("undefined", [d.code for d in self.r.diags])
        self.assertEqual(len(self.r.paper.states), 3)

    def test_numbers_in_it(self):
        self.look(tell([*GOOD[:1], ("C1", "Recall fell by 6.6 of \\val{}{24} words, as in \\val{nix}{3}."), *GOOD[2:]], opts="[one={Of 31 people.}]"))
        got = listing(self.r)
        self.assertEqual([(n["text"], n["where"], n["before"]) for n in got["numbers"]], [("31", "story", "Of"), ("6.6", "story", "Recall fell by")])
        self.assertEqual((got["free"], got["tied"]), (1, 1))
        self.assertIn("value", [d.code for d in self.r.errors])

    # ---- writing ----
    def test_editing(self):
        ed = Editor("p.tex", PAPER.replace("STORY", "").replace("\\section{Methods}", "\\section{Methods \\& Data}"))
        with self.assertRaises(EditError):
            ed.apply(dict(op="story_add", ties=["K1"]))
        ed.apply(dict(op="story_new", one=None, beats=[dict(text="Does it?", ties=["Q1"])]))
        self.assertEqual((ed.paper.story.one, len(ed.paper.story.beats)), (None, 1))
        ed.apply(dict(op="story_new", one=dict(text="Sleep matters by 5%.", ties=["K1"]), beats=[dict(text="Does it?", ties=["Q1"]), dict(text="It is so.", ties=["K1"], why="Here.")]))
        self.assertEqual(ed.text[ed.text.index("\\begin{story}"):ed.text.index("\\begin{abstract}")],
                         "\\begin{story}[one={\\states{K1}{Sleep matters by 5\\%.}}]\n  \\beat{Q1}{Does it?}\n  \\beat[why={Here.}]{K1}{It is so.}\n\\end{story}\n\n")
        ed.apply(dict(op="story_add", ties=["C1"]))
        ed.apply(dict(op="story_add", ties=["not H1"], text="It is not attention."))
        ed.apply(dict(op="story_aside", what="Methods \\& Data", reason="Only how."))
        ed.apply(dict(op="story_aside", what="K2", reason="Minor."))
        ed.apply(dict(op="story_aside", what="K2", reason="A side result."))
        s = ed.paper.story
        self.assertEqual([(b.ties, b.text) for b in s.beats], [(["Q1"], "Does it?"), (["not H1"], "It is not attention."), (["C1"], "Recall fell after the night."), (["K1"], "It is so.")])
        self.assertEqual([(a.what, a.reason) for a in s.asides], [("Methods \\& Data", "Only how."), ("K2", "A side result.")])
        ed.apply(dict(op="story_set", n=3, text="Recall fell.", ties=["C1", "E1"]))
        ed.apply(dict(op="story_set", n=0, text="Sleep helps."))
        ed.apply(dict(op="story_drop", n=2))
        ed.apply(dict(op="delete_node", id="K2"))
        s = ed.paper.story
        self.assertEqual((s.one.text, s.one.ties, [(b.ties, b.text, b.why) for b in s.beats], [a.what for a in s.asides]),
                         ("Sleep helps.", ["K1"], [(["Q1"], "Does it?", ""), (["C1", "E1"], "Recall fell.", ""), (["K1"], "It is so.", "Here.")], ["Methods \\& Data"]))
        ed.apply(dict(op="delete_node", id="K1"))
        self.assertEqual((ed.paper.story.one.text, ed.paper.story.one.ties, ed.paper.story.beats[2].ties), ("Sleep helps.", [], []))
        for bad in ("open {", "\\end{story}", "x\\"):
            with self.assertRaises(EditError):
                ed.apply(dict(op="story_set", n=1, text=bad))

    def test_fixes(self):
        text = PAPER.replace("STORY", tell(GOOD[:3] + [("", "Sleep loss lowers recall.")]))
        fixes = {f["label"]: f["ops"] for d in view("p.tex", text)["diags"] if d["code"] == "story" for f in d["fixes"]}
        ed = Editor("p.tex", text)
        for label in ("It tells K1", "Add a Sentence for K2"):
            for op in fixes[label]:
                ed.apply(op)
        self.assertEqual([d.msg for d in check(ed.paper).diags], [])

    def test_a_first_draft(self):
        self.look("")
        got = story.start(self.r)
        self.assertEqual([(b["ties"], b["text"]) for b in got["beats"]], [(["Q1"], "Does sleep matter?"), (["C1"], "Recall fell after the night."), (["C2"], "Attention did not change."), (["K1"], "Sleep loss lowers recall."), (["K2"], "Attention stays.")])

    # ---- a draft from an assistant, and a revision ----
    def test_a_draft(self):
        with tempfile.TemporaryDirectory() as d:
            lib = Library(d)
            lib.write("p.tex", PAPER.replace("STORY", ""), None)
            app, text = App(d, "t"), lib.read("p.tex")
            self.assertEqual(app.do_story("p.tex", text)["source"], "")
            ask = app.do_story_ask("p.tex", text, "copy")["prompt"]
            self.assertIn("- H1: hypothesis, excluded. Recall falls because of attention", ask)
            app.do_story_ask("p.tex", text, "app")
            self.assertIn("Send the draft with suggest_story", mcp.call(lib, "get_request", dict(paper="p.tex"), ""))
            got = dict(one=dict(text="Sleep matters.", ties=["K1"]), beats=[dict(text="Does it?", ties=["Q1", "Q9"]), dict(text="Bad \\end{story}", ties=[])], asides=[dict(what="methods", reason="How."), dict(what="Nowhere", reason="x")])
            self.assertIn("1 sentences. The author reads it in the app and decides. 3 ties or passages", mcp.call(lib, "suggest_story", dict(got, paper="p.tex"), "C"))
            self.assertIsNone(lib.request("p.tex"))
            draft = app.do_story("p.tex", text)
            self.assertEqual((draft["source"], draft["lost"], draft["beats"], [a["what"] for a in draft["asides"]]), ("C", 3, [dict(text="Does it?", ties=["Q1"])], ["methods"]))
            self.assertEqual(app.do_poll("p.tex")["draft"], draft["id"])
            v = app.do_op("p.tex", text, [dict(op="story_new", one=draft["one"], beats=draft["beats"], asides=draft["asides"])])
            self.assertEqual(v["story"]["status"], "draft")
            self.assertEqual(lib.read("p.tex"), text)
            app.do_story_drop("p.tex")
            app.do_story_paste("p.tex", "Here:\n```json\n" + json.dumps(got) + "\n```\n")
            self.assertEqual(app.do_story("p.tex", text)["source"], "a pasted reply")
            with self.assertRaises(story.StoryError):
                app.do_story_paste("p.tex", '{"items": []}')
            app.clean()

    def test_a_revision_is_told(self):
        old = PAPER.replace("STORY", tell())
        said = lambda new: [x for x in cautions("p.tex", old, new) if "story" in x]
        self.assertEqual(said(old), [])
        self.assertEqual(cautions("p.tex", PAPER.replace("STORY", ""), old), ["it adds a story of 5 sentences. It is a draft until you agree to it"])
        self.assertEqual(said(PAPER.replace("STORY", "")), ["the story is taken out"])
        self.assertEqual(said(old.replace("\\beat{C1}{Recall fell.}", "\\beat[why={So.}]{K1}{Recall fell.}")), ['"Recall fell." in the story was tied to C1 and is now tied to K1', '"Recall fell." in the story is now excused: So.'])
        self.assertEqual(said(old.replace("{Recall fell.}", "{Recall rose.}")), ["the story no longer says: Recall fell.", "the story now says: Recall rose. (tied to C1)"])
        self.assertEqual(said(old.replace("\\begin{story}", "\\begin{story}[agreed={N. Umeda}, seen={- a b}]")), ["the story is marked as agreed by N. Umeda. Only that person can say so"])
        self.assertEqual(said(old.replace(ASIDE, ASIDE + "\\aside{K2}{Minor.}\n")), ["the story now sets aside K2: Minor."])

    @unittest.skipUnless(shutil.which("pdflatex") or os.path.exists("/Library/TeX/texbin/pdflatex"), "needs LaTeX")
    def test_it_is_not_printed(self):
        tex = shutil.which("pdflatex") or "/Library/TeX/texbin/pdflatex"
        sty = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "ronri", "latex", "ronri.sty")
        body = "\\documentclass{article}\n\\usepackage[full]{ronri}\nHEAD\\begin{document}\nBefore.\nSTORY\\typeout{after: \\the\\inputlineno}\nAfter.\n\\end{document}\n"
        block = tell(opts="[one={\\states{K1}{100% sure}},\n  agreed={A}, seen={- 1}]").replace("Recall fell.", "Odd \\undefined % $ # text")
        with tempfile.TemporaryDirectory() as d:
            shutil.copy(sty, d)
            for head, env in [("", block), ("\\newenvironment{story}{Mine: }{}\n", block.replace("{story}", "{ronristory}") + "\\begin{story}\nOnce.\n\\end{story}\n")]:
                with open(os.path.join(d, "p.tex"), "w") as f:
                    f.write(body.replace("HEAD", head).replace("STORY", env))
                got = subprocess.run([tex, "-interaction=nonstopmode", "-halt-on-error", "p.tex"], cwd=d, capture_output=True, text=True)
                self.assertEqual(got.returncode, 0, got.stdout[-1500:])
                self.assertIn("after: ", got.stdout)

"""Numbers that no result stands behind, and what a new run changed."""
import json
import os

from ronri import code, digits
from ronri.check import check
from ronri.library import cautions
from ronri.parser import parse
from ronri.studio import App, view
from ronri.truth import wording

from .test_code import HEAD, TABLE, TAIL, Case

DATA = "\\begin{claim}[test={run[\"n\"] > 5}]{C1}\nRecall fell by \\val{run[\"diff\"]}{6.6} words.\n\\end{claim}\n"
LOGIC = 'code run = run("run.py")\nC1 ~> K1\n'


class Digits(Case):
    def list(self, middle="", logic="C1 ~> K1", tail=TAIL, head=HEAD):
        text = head + '\\begin{claim}[judged=true, by=A]{C1}\nIt does.\n\\end{claim}\n' + middle + "\\begin{logic}\n" + logic + "\n\\end{logic}\n" + tail
        self.put("p.tex", text)
        self.r = check(parse(self.path))
        return digits.listing(self.r)

    def found(self, middle, **k):
        return [n["text"] for n in self.list(middle, **k)["numbers"]]

    def test_what_is_listed(self):
        for text, want in [("We tested 24 people and 1,200 trials.", ["24", "1,200"]), ("It fell by 6.6 words, or $-3.5$ units.", ["6.6", "-3.5"]), ("$n = 40$ and $p < .001$", ["40", ".001"]), ("About $3 \\times 10^{-5}$ m.", ["3 \\times 10^{-5}"]),
                           ("With 2000 participants in 2019.", ["2000"]), ("between 2010 and 2015", []), ("See Figure 3, Section 2.1 and Tables 4 and 5.", []), ("Lee (2004) saw it; \\cite[p. 12]{a}.", []), ("the 3rd trial, a 2D map, COVID-19, H2O", []),
                           ("$x_1 + 2y^2$ and $f(3x)$", []), ("\\begin{equation} a = 12 b \\end{equation}", []), ("% 77 in a comment\nNone.", []), ("\\vspace{3mm}\\includegraphics[width=0.5\\textwidth]{f1}", []), ("(1) first, (2) second", []), ("35\\% of them", ["35"]), ("図3のとおり、40人が参加した。", ["40"])]:
            self.assertEqual(self.found(text + "\n"), want, text)

    def test_marked_numbers_are_left_out(self):
        got = self.list("We gave \\val{}{24} words; earlier work found \\val{cite=lee}{12} \\cite{lee}.\n")
        self.assertEqual((got["numbers"], got["free"], self.codes(self.r)), ([], 2, []))
        self.assertNotIn("source", self.codes(self.r, "warning"))
        self.list("Earlier work found \\val{cite = lee}{12}.\n")
        self.assertIn("12 is said to come from lee, but the paper does not cite lee", [d.msg for d in self.r.diags])

    def test_order_and_place(self):
        head = HEAD.replace("It holds.}", "It holds for 31 people.}")
        tail = TAIL.replace("It holds.\n", "It holds for 32 people.\n")
        got = self.list("There were 33.\n\\begin{figure}\\caption{Of 34 people.}\\label{fig:a}\\end{figure}\n", head=head, tail=tail)["numbers"]
        self.assertEqual([(n["text"], n["where"]) for n in got], [("31", "abstract"), ("32", "conclusion"), ("34", "caption"), ("33", "text")])

    def test_the_words_around(self):
        n, = self.list("\\section{Data}\nEarlier. We had 24 people \\emph{here}. Later.\n")["numbers"]
        self.assertEqual((n["before"], n["after"]), ("We had", "people here."))

    def test_hidden_parts_are_left_out(self):
        self.assertEqual(self.found("\\begin{hidden}\nWe had 24.\n\\end{hidden}\nAnd 25.\n"), ["25"])

    def test_candidates(self):
        self.put("run.py", 'print(\'{"diff": 6.6124, "share": 0.352, "n": 40, "small": 0.9}\')')
        paper = self.paper("There were 40 people; 35.2\\% forgot; it fell by 6.6. Only 1 left, and 7.7.\n" + DATA, LOGIC)
        self.go(paper)
        got = digits.listing(check(parse(self.path)))
        self.assertEqual([(n["text"], [x["expr"] for x in n["hits"]]) for n in got["numbers"]], [("40", ['run["n"]']), ("35.2", ['run["share"]']), ("6.6", ['run["diff"]']), ("1", []), ("7.7", [])])
        self.assertEqual((got["tied"], got["programs"]), (1, 1))

    def test_tables_that_nothing_compares(self):
        self.assertEqual([t["id"] for t in self.list(TABLE + "See Table~\\ref{tab:r}.\n")["tables"]], ["tab:r"])
        self.assertEqual(self.found(TABLE), [])

    def test_positions_for_the_page(self):
        text = "𝑛 people, 24 of them.\n"
        n = self.list(text)["numbers"][0]
        with open(self.path) as f:
            page = f.read().encode("utf-16-le")
        self.assertEqual(page[2 * n["start"]:2 * n["end"]].decode("utf-16-le"), "24")

    def test_tying_keeps_a_judgement(self):
        plain = lambda body: parse("p.tex", HEAD + "\\begin{claim}{C1}\n" + body + "\n\\end{claim}\n" + TAIL).nodes["C1"]
        self.assertEqual(wording(plain("It fell by 6.6 words.")), wording(plain('It fell by \\val{run["diff"]}{6.6} words.')))
        self.assertNotEqual(wording(plain("It fell by 6.6 words.")), wording(plain('It fell by \\val{run["diff"]}{6.1} words.')))

    def test_a_revision_that_marks_numbers(self):
        old = HEAD + "We gave 24 words and 6 pictures.\n" + TAIL
        said = cautions("p.tex", old, old.replace("24", "\\val{}{24}").replace("6 p", "\\val{cite=lee}{6} p"))
        self.assertIn("the number 24 is now said not to be a result of a computation", said)
        self.assertIn("the number 6 is now said to come from lee", said)


class Again(Case):
    def start(self, more=""):
        self.put("run.py", "import json; print(json.dumps(json.load(open('run.json'))))")
        self.put("run.json", '{"diff": 6.6, "n": 40}')
        logic = 'code run = run("run.py", reads="run.json")\nC1 ~> K1 when run["diff"] > 6.3\nassert run["n"] == 40\n'
        r = self.go(self.paper(DATA + more, logic))
        self.assertEqual((digits.changes(r), view(self.path, self.text())["changed"]), ([], 0))
        return r

    def rerun(self, diff):
        self.put("run.json", json.dumps({"diff": diff, "n": 40}))
        return self.go(parse(self.path))

    def test_changes_and_places(self):
        self.start("Later it was 6.6 again.\n")
        r = self.rerun(6.1)
        c, = digits.changes(r)
        x, = c["items"]
        self.assertEqual((x["expr"], x["old"], x["new"]), ('run["diff"]', "6.6", "6.1"))
        self.assertEqual([(p["what"], p["text"], p["was"], p["now"], p["fine"]) for p in x["places"]], [("text", "6.6", "6.6", "6.1", False), ("the condition for K1", "", "true", "false", False)])
        self.assertEqual([n["text"] for n in x["loose"]], ["6.6"])
        self.assertEqual(self.codes(r), ["value", "condition"])
        stale, = [d for d in r.diags if d.code == "stale-number"]
        self.assertIn('6.6 in the text is tied to nothing, and it is what run["diff"] was before the last run; now it is 6.1', stale.msg)
        a, b, new = stale.fix
        self.assertEqual((self.text()[a:b], new), ("6.6", '\\val{run["diff"]}{6.1}'))

    def test_a_number_that_only_looks_the_same(self):
        self.start("The bottle weighed \\val{}{6.6} kg, and the box 6.7.\n")
        self.assertNotIn("stale-number", self.codes(self.rerun(6.1), "warning"))

    def test_it_stays_until_it_is_seen(self):
        self.start()
        self.rerun(6.2)
        r = self.rerun(6.1)
        self.assertEqual([(x["old"], x["new"]) for x in digits.changes(r)[0]["items"]], [("6.6", "6.1")])
        self.put("run.json", "broken")
        self.go(parse(self.path))
        r = self.rerun(6.1)
        self.assertEqual(len(digits.changes(r)), 1)
        self.assertEqual(view(self.path, self.text())["changed"], 1)
        code.forget(self.path)
        self.assertEqual(digits.changes(check(parse(self.path))), [])
        self.assertEqual(self.codes(check(parse(self.path))), ["value", "condition"])  # what does not fit is still said

    def test_back_to_the_same_values(self):
        self.start()
        self.rerun(6.1)
        self.assertEqual(digits.changes(self.rerun(6.6)), [])

    def test_a_result_that_is_gone(self):
        self.start()
        self.put("run.json", '{"n": 40}')
        r = self.go(parse(self.path))
        self.assertIsNone(digits.changes(r)[0]["items"][0]["new"])

    def test_the_page(self):
        self.start("Later it was 6.6 again.\n")
        self.rerun(6.1)
        app = App(self.dir, "t")
        got = app.do_numbers("p.tex", self.text())
        self.assertEqual((got["changes"][0]["id"], [n["text"] for n in got["numbers"]]), ("run", ["6.6"]))
        self.assertEqual(app.do_numbers_seen("p.tex", self.text())["changed"], 0)


del Case

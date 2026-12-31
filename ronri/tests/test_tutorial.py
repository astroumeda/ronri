"""The tutorial has to work as written: its own code blocks are applied, step by step."""
import html
import os
import re
import sys
import tempfile
import unittest

from ronri import adopt, code
from ronri.check import check
from ronri.edit import Editor
from ronri.parser import parse
from ronri.studio import TUTORIAL, App, fixes


class Tutorial(unittest.TestCase):
    folder, title = os.path.dirname(TUTORIAL), "Coffee and the Speed of Mental Arithmetic"

    @classmethod
    def setUpClass(cls):
        with open(os.path.join(cls.folder, "index.html"), encoding="utf-8") as f:
            cls.page = f.read()
        cls.block = {k: html.unescape(v) for k, v in re.findall(r'<code id="([\w-]+)">([\s\S]*?)</code>', cls.page)}

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.app = App(tmp.name, "t")
        self.addCleanup(self.app.clean)
        self.text = self.app.do_new(self.title, self.title)["text"]
        self.path = self.app.lib.path(self.title + ".tex")
        self.dir = tmp.name

    def swap(self, old, new):
        self.assertEqual(self.text.count(old), 1, old)
        self.text = self.text.replace(old, new)

    def op(self, **op):
        e = Editor(self.path, self.text)
        e.apply(op)
        self.text = e.text

    def look(self):
        return check(parse(self.path, self.text))

    def found(self):
        return [d.code for d in self.look().diags]

    def program(self, text):
        with open(os.path.join(self.dir, "coffee.py"), "w", encoding="utf-8") as f:
            f.write(text)
        code.Session().run(parse(self.path, self.text))

    def fix(self, label):
        r = self.look()
        f = next(f for d in r.diags for f in fixes(r, d) if f["label"] == label)
        for o in f["ops"]:
            self.op(**o)

    def walk(self):
        start = self.page.index('id="texts"')
        rows = re.findall(r"<tr><td>[^\n]*?</td><td>([A-Z][^<]*)</td><td>([^<]*)</td></tr>", self.page[start:self.page.index("</table>", start)])
        self.assertEqual(len(rows), 4)
        for old, new in rows:
            self.swap(old, new)
        self.assertEqual(self.found(), [])
        self.op(op="add_code", id="coffee", file="coffee.py")
        self.program(self.block["program"])
        self.assertEqual(self.found(), ["orphan"])
        a, b = self.text.index("\\begin{evidence}"), self.text.index("\\end{evidence}") + len("\\end{evidence}")
        self.text = self.text[:a] + self.block["table-new"] + self.text[b:]
        self.swap("  E1 ->[A1] C1", self.block["table-logic"])
        self.assertEqual(self.found(), ["condition"])
        self.swap("53.5", "54.5")
        self.assertEqual(self.found(), [])
        self.swap("\\begin{claim}{C1}\nWhat the observation means.", self.block["claim-new"])
        self.assertEqual((self.found(), self.look().truth["C1"].basis), ([], "computed"))
        self.op(op="add_node", kind="rebuttal", after="C1", id="R1")
        self.op(op="add_attack", src="R1", dst="C1")
        self.swap("Describe R1 here.", self.block["rebuttal-text"])
        self.assertEqual((self.found(), self.look().truth["K1"].value), (["open-rebuttal"], "unknown"))
        self.fix("Accept as a Limitation")
        self.assertEqual(self.found(), ["hidden-assumption"])
        self.fix("Admit A1, R1 in K1")
        self.assertEqual(self.found(), [])
        self.swap("\\end{assumption}\n", "\\end{assumption}\n\n\\begin{hidden}\n" + self.block["detail"] + "\n\\end{hidden}\n")
        self.assertEqual(self.found(), [])

    def test_every_step(self):
        self.walk()
        self.assertEqual(self.text.strip(), self.block["final"].strip())
        sound = self.text
        self.op(op="hide", id="A1")
        self.assertEqual(self.found(), ["hidden"])
        self.fix("Show A1")
        self.assertEqual(self.text, sound)
        self.program(re.sub(r"^coffee = .*$", self.block["new-data"], self.block["program"], flags=re.M))
        self.assertEqual(sorted(self.found()), ["condition", "false", "value"])
        self.assertEqual(self.look().truth["K1"].value, "unknown")

    def test_the_story(self):
        if "tale" not in self.block:
            self.skipTest("the former tutorial does not have this section")
        self.text = self.block["final"].replace("\\begin{abstract}", self.block["tale"] + "\n\n\\begin{abstract}") + "\n"
        self.program(self.block["program"])
        self.assertEqual(self.found(), [])
        sound, r = self.text, self.look()
        self.assertEqual((r.paper.story.agreed, [d for d in r.diags]), ("", []))
        self.swap("Those who drank it finished sooner.", "This proves that coffee helps.")
        self.assertEqual(self.found(), ["story"])
        self.text = sound
        got = self.app.do_aside(self.title + ".tex", self.text, "A1")
        self.assertEqual({i for i, s in got["nodes"].items() if s == "undecided"}, {"C1", "K1"})
        self.assertEqual(list(self.app.do_level(self.title + ".tex", self.text, 2, ["§2"])["boxes"]), ["§1", "§2", "C1", "§3"])

    def test_pictures_and_links(self):
        used = re.findall(r'src="([^"]+)"', self.page)
        self.assertEqual(sorted(used), sorted(f for f in os.listdir(self.folder) if f.endswith(".jpg")))
        for x in re.findall(r'href="#([^"]+)"', self.page):
            self.assertIn(f'id="{x}"', self.page)

    def test_formulas_and_functions(self):
        with open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "examples", "fall.tex"), encoding="utf-8") as f:
            text = f.read()
            self.assertIn(self.block["fall-logic"], text)
            self.assertIn(self.block["fall-unit"], text)
        key = re.search(r'tested\(stats, "([^"]+)"', self.page)[1]
        head = "question Q: q\nconclusion K: k\n    answers: Q\n    under: A1\nassume A1: a\nclaim C1: c\ncode stats = run(\"stats.py\")\n"
        use = re.search(r"<code>(C1 = tested[^<]*)</code>", self.page)[1]
        lines = [x[2:] for x in self.block["fall-def"].split("\n")]
        for p, n, want in ((0.01, 30, 2), (0.07, 30, 1), (0.5, 30, None), (0.01, 5, "assert")):
            with open(os.path.join(self.dir, "stats.py"), "w", encoding="utf-8") as f:
                f.write(f'print("{{\\"n\\": {n}, \\"p\\": {{\\"{key}\\": {p}}}}}")\n')
            path, text = os.path.join(self.dir, "t.ronri"), head + "\n".join(lines) + "\n" + html.unescape(use) + "\nC1 -> K\n"
            code.approve(parse(path, text), ["python3 stats.py"])
            code.Session().run(parse(path, text), False, lambda x: None)
            r = check(parse(path, text))
            if want == "assert":
                self.assertEqual([d.notes[0] for d in r.errors], re.findall(r'>= 20, "([^"]+)"', self.block["fall-def"]))
            elif want is None:
                self.assertIn("unsupported", [d.code for d in r.errors])
            else:
                self.assertEqual(([d.msg for d in r.errors], r.chosen["C1"][0], r.truth["K"].value), ([], want, "true"))

    def test_statistics_symbols_and_an_ordinary_paper(self):
        if "stat" not in self.block:
            self.skipTest("the former tutorial does not have these sections")
        root = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "examples")
        text = {}
        for name in ("plain", "pendulum"):
            with open(os.path.join(root, name + ".tex"), encoding="utf-8") as f:
                text[name] = f.read()
        self.assertIn(self.block["stat"], text["plain"])
        paper = parse(os.path.join(root, "plain.tex"), text["plain"])
        result = check(paper)
        found = [d for d in result.diags if d.code == "statistics"]
        self.assertEqual(1, len(found))
        self.assertIn([f["label"] for f in fixes(result, found[0])][0], self.page)
        self.assertTrue(adopt.bare_paper(paper))
        self.assertIn(self.block["symbols"], text["pendulum"])
        was = html.unescape(re.search(r"Find <code>([^<]*)</code> and swap", self.page)[1])
        self.assertEqual(1, text["pendulum"].count(was))
        units = lambda t: [d.msg for d in check(parse(os.path.join(root, "pendulum.tex"), t)).diags if d.code == "unit"]
        self.assertEqual([], units(text["pendulum"]))
        self.assertIn("1/s", units(text["pendulum"].replace(was, was.replace(r"\frac{\ell}{g}", r"\frac{g}{\ell}")))[0])


class Japanese(Tutorial):
    """The former tutorial, kept outside the package: a paper in Japanese goes through the same steps."""
    folder, title = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "tutorial-ja"), "コーヒーを飲むと計算は速くなるか"


if __name__ == "__main__":
    if sys.argv[1:] == ["--write"]:  # put the finished paper into the page
        t = Tutorial("test_every_step")
        t.setUpClass(), t.setUp()
        try:
            t.walk()
        finally:
            t.doCleanups()
        with open(TUTORIAL, "w", encoding="utf-8") as f:
            f.write(re.sub(r'(<code id="final">)[\s\S]*?(</code>)', lambda m: m[1] + html.escape(t.text.strip(), quote=False) + m[2], t.page))
    else:
        unittest.main()

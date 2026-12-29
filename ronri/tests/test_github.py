"""Several authors: the history in git, what a merge leaves behind, and the check on GitHub."""
import contextlib
import io
import os
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from ronri import cli, github
from ronri.check import check
from ronri.parser import parse
from ronri.studio import App

PAPER = r"""\documentclass{article}
\usepackage{ronri}
\begin{document}
\section{Introduction}
\begin{question}{Q1}
Does it hold?
\end{question}
\input{parts/body}
\section{Conclusion}
\begin{conclusion}[answers=Q1]{K1}
It holds: 100\% of the time.
\end{conclusion}
\begin{logic}
  C1 -> K1
\end{logic}
\end{document}
"""
BODY = r"""\section{Results}
\begin{evidence}[source=self]{E1}
It was seen.
\end{evidence}
\begin{claim}{C1}
So it is.
\end{claim}
\begin{logic}
  E1 -> C1
\end{logic}
"""
WEAK = BODY.replace("E1 -> C1", "E1 ~> C1")


@unittest.skipUnless(github.find_git(), "no git")
class Together(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = os.path.realpath(tmp.name)
        self.path = os.path.join(self.root, "my paper", "p.tex")
        self.write("my paper/p.tex", PAPER)
        self.write("my paper/parts/body.tex", BODY)

    def write(self, name, text):
        to = os.path.join(self.root, name)
        os.makedirs(os.path.dirname(to), exist_ok=True)
        with open(to, "w", encoding="utf-8") as f:
            f.write(text)

    def git(self, *args, ok=True):
        got = subprocess.run([github.find_git(), "-c", "user.name=Ann", "-c", "user.email=ann@example.org", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main", *args], cwd=self.root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if ok:
            self.assertEqual(0, got.returncode, got.stdout)
        return got.stdout.decode()

    def commit(self, label):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", label)
        return self.git("rev-parse", "HEAD").strip()

    def run_ci(self, *args, **env):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), mock.patch.dict(os.environ, env):
            code = cli.main(["ci", self.path, *args])
        return code, out.getvalue()

    def test_without_git(self):
        self.assertEqual([], github.commits(self.path))
        self.assertEqual("", github.status(self.path)["root"])
        with self.assertRaisesRegex(github.GitError, "not in a git repository"):
            github.setup(self.path)

    def test_history(self):
        self.git("init", "-q")
        first = self.commit("First; with $(odd) \"text\"")
        self.write("other.txt", "x")
        self.commit("Not about the paper")
        self.write("my paper/parts/body.tex", WEAK)
        self.commit("Weaker")
        got = github.commits(self.path)
        self.assertEqual(["Weaker", "First; with $(odd) \"text\""], [c["label"] for c in got])
        self.assertEqual("Ann", got[0]["who"])
        self.assertEqual("git:" + first, got[1]["id"])
        self.assertIn("E1 -> C1", github.at_commit(self.path, first))
        self.assertIn("E1 -> C1", github.at_commit(self.path, "HEAD~2"))
        for bad in ("", "nothing", "--help", "-x", "a b", "0" * 40, first + "\n"):
            self.assertIsNone(github.at_commit(self.path, bad), bad)
        app = App(self.root, "t")
        v = app.do_versions("my paper/p.tex")
        self.assertEqual((2, self.root, False), (len(v["commits"]), v["github"]["root"], v["github"]["on"]))
        r = app.do_version("my paper/p.tex", "git:" + first, parse(self.path).text)
        self.assertEqual("First; with $(odd) \"text\"", r["label"])
        self.assertIn("is now conjecture, no longer empirical", r["weaker"][0])

    def test_check_on_github(self):
        self.git("init", "-q")
        first = self.commit("First")
        self.write("my paper/parts/body.tex", WEAK)
        page = os.path.join(self.root, "page.md")
        code, out = self.run_ci("--base", first, GITHUB_ACTIONS="true", GITHUB_STEP_SUMMARY=page)
        self.assertEqual(0, code)
        self.assertIn("::warning file=my paper/p.tex,title=A conclusion is weaker than before::K1", out)
        self.assertIn("100%25 of the time", out)
        with open(page, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("## my paper/p.tex: no errors in its form", text)
        self.assertIn("Not checked: whether the arrows are sound", text)
        self.assertIn("tied to nothing", text)
        self.assertIn("| nobody |", text)
        self.assertIn("### Weaker than before", text)
        self.assertEqual(1, self.run_ci("--base", first, "--strict")[0])
        self.assertNotIn("::", self.run_ci("--base", first)[1].replace("::error", "::x") if "GITHUB_ACTIONS" not in os.environ else "")
        self.write("my paper/parts/body.tex", BODY.replace("  E1 -> C1\n", ""))
        code, out = self.run_ci("--base", "0" * 40, GITHUB_ACTIONS="true")
        self.assertEqual(1, code)
        self.assertRegex(out, r"::error file=my paper/parts/body.tex,line=5,title=Ronri%3A unsupported::")
        self.assertIn("no earlier version", out)

    def test_files_for_github(self):
        self.git("init", "-q")
        self.assertEqual(sorted([github.FLOW, github.TOOL]), sorted(github.setup(self.path)))
        self.assertEqual([], github.setup(self.path))
        self.assertEqual((True, False), (github.status(self.path)["on"], github.status(self.path)["stale"]))
        self.write("q.tex", PAPER)
        self.assertEqual([github.FLOW], github.setup(os.path.join(self.root, "q.tex")))
        flow = os.path.join(self.root, github.FLOW)
        with open(flow, encoding="utf-8") as f:
            text = f.read()
        self.assertEqual(["my paper/p.tex", "q.tex"], github.papers_in(text))
        self.write(github.FLOW, text + "# mine\n")
        self.write("r.tex", PAPER)
        with self.assertRaisesRegex(github.GitError, "changed by hand"):
            github.setup(os.path.join(self.root, "r.tex"))
        self.assertEqual([], github.setup(self.path))
        self.write(github.TOOL, "old")
        self.assertTrue(github.status(self.path)["stale"])
        self.assertEqual([github.TOOL], github.setup(self.path))
        first = self.commit("With the check")
        self.assertEqual("", self.git("status", "--porcelain"))  # nothing was committed or left behind by the app
        self.write("my paper/parts/body.tex", WEAK)
        env = {k: v for k, v in os.environ.items() if k != "PYTHONPATH"}  # as on GitHub: only the one file
        run = lambda *a: subprocess.run([sys.executable, github.TOOL, "ci", *a], cwd=self.root, env=dict(env, GITHUB_ACTIONS="true"), stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        got = run("my paper/p.tex", "--base", first)
        self.assertEqual(0, got.returncode, got.stdout)
        self.assertIn(b"title=A conclusion is weaker", got.stdout)
        self.assertEqual(1, run("my paper/p.tex", "--base", first, "--strict").returncode)

    def test_a_link_is_not_followed(self):
        self.git("init", "-q")
        with tempfile.TemporaryDirectory() as away:
            os.symlink(away, os.path.join(self.root, ".github"))
            with self.assertRaisesRegex(github.GitError, "is a link"):
                github.setup(self.path)
            self.assertEqual([], os.listdir(away))

    def test_a_merge_that_failed(self):
        self.git("init", "-q")
        self.commit("First")
        self.git("checkout", "-q", "-b", "bob")
        self.write("my paper/parts/body.tex", BODY.replace("So it is.", "So it surely is."))
        self.commit("Bob")
        self.git("checkout", "-q", "main")
        self.write("my paper/parts/body.tex", BODY.replace("So it is.", "So it may be."))
        self.commit("Ann")
        self.git("merge", "bob", ok=False)
        p = parse(self.path)
        d = [d for d in check(p).diags if d.code == "conflict"]
        self.assertEqual(1, len(d))
        self.assertEqual("two versions of this passage were left by git: HEAD and bob", d[0].msg)
        self.assertEqual((os.path.join(self.root, "my paper/parts/body.tex"), 6), p.place(d[0].line))
        app = App(self.root, "t")
        v = app.do_open("my paper/p.tex")
        fix = next(x for x in v["diags"] if x["code"] == "conflict")["fixes"]
        self.assertEqual(["Keep HEAD", "Keep bob", "Keep Both"], [f["label"] for f in fix])
        for f, want in zip(fix, (["may be"], ["surely is"], ["may be", "surely is"])):
            v2 = app.do_op("my paper/p.tex", v["text"], f["ops"])
            self.assertEqual([], [x for x in v2["diags"] if x["level"] == "error"])
            self.assertEqual(want, [w for w in ("may be", "surely is") if w in v2["text"]])
            self.assertNotIn("<<<<", v2["text"])


if __name__ == "__main__":
    unittest.main()

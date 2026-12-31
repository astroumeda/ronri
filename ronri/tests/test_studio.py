"""The app server, requests to Claude, proposals and MCP."""
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from http.server import ThreadingHTTPServer

from ronri import claude
from ronri.edit import hunks, merge
from ronri.library import Library, LibraryError, cautions, digest
from ronri.studio import App, handler

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = r"""\documentclass{article}
\usepackage{ronri}
\title{T}
\begin{document}
\maketitle
\begin{abstract}
\states{K1}{It holds.}
\end{abstract}
\section{Introduction}
\begin{question}{Q1}
Does it hold?
\end{question}
\section{Results}
\begin{evidence}[source=self]{E1}
We saw it.
\end{evidence}
\begin{claim}{C1}
It is so.
\end{claim}
\section{Conclusion}
\begin{conclusion}[answers=Q1, strength=strict]{K1}
It holds.
\end{conclusion}
\begin{logic}
  E1 -> C1
  C1 -> K1
\end{logic}
\end{document}
"""
NEW = SRC.replace("strength=strict", "strength=empirical").replace("It is so.\n\\end{claim}", "It is so.\n\\end{claim}\n\\begin{evidence}{E2}\nThe effect was 42~\\cite{Nobody2020}.\n\\end{evidence}")


class Base(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.app = App(tmp.name, "secret")
        self.lib = self.app.lib
        self.lib.write("p.tex", SRC, None)


class Files(Base):
    def test_line_endings_and_style_file(self):
        path = self.lib.path("w.tex")
        with open(path, "wb") as f:
            f.write(SRC.replace("\n", "\r\n").encode())
        text = self.lib.read("w.tex")
        self.assertEqual(text, SRC)
        self.lib.write("w.tex", text.replace("It is so.", "So it is."), digest(text))
        with open(path, "rb") as f:
            self.assertEqual(f.read(), SRC.replace("It is so.", "So it is.").replace("\n", "\r\n").encode())
        self.assertTrue(os.path.exists(os.path.join(self.lib.root, "ronri.sty")))

    def test_only_whole_papers_are_listed(self):
        os.makedirs(os.path.join(self.lib.root, "sub"))
        for n, t in (("part.tex", "just a chapter"), ("sub/main.tex", SRC)):
            with open(os.path.join(self.lib.root, n), "w") as f:
                f.write(t)
        self.assertEqual({x["name"] for x in self.lib.names()}, {"p.tex", "sub/main.tex"})

    def test_saved_pdf_never_replaces_a_foreign_file(self):
        self.assertEqual(os.path.basename(self.lib.deliver("p.tex", ".pdf", b"one")), "p.pdf")
        self.assertEqual(os.path.basename(self.lib.deliver("p.tex", ".pdf", b"two")), "p.pdf")
        with open(os.path.join(self.lib.root, "p.pdf"), "wb") as f:
            f.write(b"foreign")
        self.assertEqual(os.path.basename(self.lib.deliver("p.tex", ".pdf", b"three")), "p 2.pdf")

    def test_a_dropped_picture_does_not_replace_another(self):
        self.assertEqual(self.app.do_add_file("p.tex", "a b.png", "QQ==")["file"], "a-b.png")
        self.assertEqual(self.app.do_add_file("p.tex", "a b.png", "QQ==")["file"], "a-b.png")
        self.assertEqual(self.app.do_add_file("p.tex", "a b.png", "Qg==")["file"], "a-b-2.png")
        with self.assertRaises(LibraryError):
            self.app.do_add_file("p.tex", "x.tex", "QQ==")

    def test_names_cannot_leave_the_folder(self):
        for bad in ("../x.tex", "a/../../b.tex", "a//b.tex", ".git/b.tex", "x.txt", ".x.tex", "..", "", "a\0.tex"):
            with self.assertRaises(LibraryError, msg=bad):
                self.lib.path(bad)

    def test_outside_change_is_not_overwritten(self):
        base = digest(SRC)
        with open(self.lib.path("p.tex"), "a", encoding="utf-8") as f:
            f.write("\n# 外で足した\n")
        with self.assertRaisesRegex(LibraryError, "conflict"):
            self.lib.write("p.tex", "消える", base)
        self.assertIn("外で足した", self.lib.read("p.tex"))

    def test_new_does_not_overwrite(self):
        with self.assertRaises(LibraryError):
            self.app.do_new("p")
        self.assertEqual(self.lib.read("p.tex"), SRC)

    def test_versions_compare(self):
        self.app.do_save_version("p.tex", SRC, "first draft")
        v = self.app.do_versions("p.tex")["versions"][0]
        got = self.app.do_version("p.tex", v["id"], NEW)
        self.assertEqual((got["before"], got["after"], got["text"]), (1, 0, SRC))


class Proposals(Base):
    def test_accept_part(self):
        self.lib.propose("p.tex", NEW, "fixed", "test")
        p = self.app.do_proposals("p.tex", SRC)["proposals"][0]
        self.assertEqual((p["before"], p["after"]), (1, 0))
        pick = [c["i"] for c in p["changes"] if "strength" in c["new"]]
        got = self.app.do_accept("p.tex", p["id"], SRC, pick)
        self.assertEqual(got["text"], SRC.replace("strength=strict", "strength=empirical"))
        self.assertEqual(self.app.do_proposals("p.tex", SRC)["proposals"], [])
        self.assertIn("Before accepting", self.app.do_versions("p.tex")["versions"][0]["label"])

    def test_merging_everything_equals_new_and_nothing_equals_old(self):
        self.assertEqual(merge(SRC, NEW, list(range(len(hunks(SRC, NEW))))), NEW)
        self.assertEqual(merge(SRC, NEW, []), SRC)

    def test_cautions_name_facts_that_were_not_there(self):
        text = "\n".join(cautions(self.lib.path("p.tex"), SRC, NEW))
        for x in ("E2", "Nobody2020", "42"):
            self.assertIn(x, text)
        self.assertEqual(cautions(self.lib.path("p.tex"), SRC, SRC.replace("strength=strict", "strength=empirical")), [])

    def test_reply_is_read_from_the_code_block(self):
        got = claude.read_reply("弱めました。\n\n```latex\n" + NEW + "```\n\n確認してください。")
        self.assertEqual(got["text"], NEW)
        self.assertIn("弱めました", got["summary"])

    def test_nonsense_is_refused(self):
        with self.assertRaises(LibraryError):
            self.app.do_paste("p.tex", "すみません、できません。")


class Command(Base):
    """claude コマンドの代わりに、同じ形の返事をする小さなプログラムを使う。"""

    def ask(self, body):
        fake = os.path.join(self.lib.root, "claude")
        with open(fake, "w", encoding="utf-8") as f:
            f.write(f"#!{sys.executable}\nimport json,sys,time\nprompt=sys.stdin.read()\nassert 'strength=strict' in prompt and '--tools' in sys.argv\n{body}\n")
        os.chmod(fake, 0o755)
        os.environ["RONRI_CLAUDE"] = fake
        self.addCleanup(os.environ.pop, "RONRI_CLAUDE")
        return self.app.do_ask("p.tex", SRC, "直して", ["K1"], "cli")["job"]

    def wait(self, jid):
        for _ in range(200):
            r = self.app.do_job("p.tex", jid)
            if r["state"] != "running":
                return r
            time.sleep(.05)
        self.fail("終わらない")

    def test_reply_becomes_proposal(self):
        r = self.wait(self.ask(f"print(json.dumps(dict(type='result',is_error=False,result='',structured_output=dict(summary='弱めた',text={NEW!r}))))"))
        self.assertEqual(r["state"], "done")
        self.assertEqual(self.lib.proposals("p.tex")[0]["summary"], "弱めた")
        self.assertEqual(self.lib.read("p.tex"), SRC)

    def test_failure_is_reported(self):
        r = self.wait(self.ask("print(json.dumps(dict(type='result',is_error=True,result='Not logged in')))"))
        self.assertEqual((r["state"], r["error"]), ("failed", "Not logged in"))

    def test_stop(self):
        jid = self.ask("time.sleep(60)")
        self.app.do_job("p.tex", jid, stop=True) if jid in self.app.jobs else None
        if jid in self.app.jobs:
            self.assertEqual(self.wait(jid)["state"], "stopped")


class Mcp(Base):
    def talk(self, *msgs):
        run = subprocess.run([sys.executable, "-m", "ronri", "mcp", "--library", self.lib.root], cwd=ROOT, timeout=60, stdout=subprocess.PIPE,
                             input="".join((m if isinstance(m, str) else json.dumps(m)) + "\n" for m in msgs).encode())
        return [json.loads(x) for x in run.stdout.splitlines()]

    def test_handshake_era(self):
        self.app.do_ask("p.tex", SRC, "結論を見直して", ["K1"], "app")
        out = self.talk(
            dict(jsonrpc="2.0", id=1, method="initialize", params=dict(protocolVersion="2025-06-18", capabilities={}, clientInfo=dict(name="Claude", version="1"))),
            dict(jsonrpc="2.0", method="notifications/initialized"),
            dict(jsonrpc="2.0", id=2, method="tools/list"),
            dict(jsonrpc="2.0", id=3, method="tools/call", params=dict(name="get_request", arguments=dict(paper="p.tex"))),
            dict(jsonrpc="2.0", id=4, method="tools/call", params=dict(name="propose_revision", arguments=dict(paper="p.tex", text=NEW, summary="弱めた"))),
            dict(jsonrpc="2.0", id=5, method="tools/call", params=dict(name="read_paper", arguments=dict(paper="../../etc/passwd"))))
        self.assertEqual([x["id"] for x in out], [1, 2, 3, 4, 5])
        self.assertEqual(out[0]["result"]["protocolVersion"], "2025-06-18")
        self.assertIn("結論を見直して", out[2]["result"]["content"][0]["text"])
        self.assertIn("from 1 to 0", out[3]["result"]["content"][0]["text"])
        self.assertTrue(out[4]["result"]["isError"])
        self.assertEqual(self.lib.proposals("p.tex")[0]["source"], "Claude")
        self.assertIsNone(self.lib.request("p.tex"))
        self.assertEqual(self.lib.read("p.tex"), SRC)

    def test_stateless_era(self):
        meta = {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientInfo": dict(name="X", version="1"), "io.modelcontextprotocol/clientCapabilities": {}}}
        old = {"_meta": {"io.modelcontextprotocol/protocolVersion": "1900-01-01"}}
        out = self.talk(dict(jsonrpc="2.0", id="d", method="server/discover", params=meta), dict(jsonrpc="2.0", id=2, method="tools/list", params=meta),
                        dict(jsonrpc="2.0", id=3, method="tools/call", params=dict(name="list_papers", arguments={}, **meta)), dict(jsonrpc="2.0", id=4, method="tools/list", params=old), "{壊れた")
        self.assertEqual(out[0]["result"]["supportedVersions"], ["2026-07-28"])
        self.assertEqual({x["result"]["resultType"] for x in out[:3]}, {"complete"})
        self.assertIn("p.tex", out[2]["result"]["content"][0]["text"])
        self.assertEqual((out[3]["error"]["code"], out[4]["error"]["code"]), (-32022, -32700))


class Menus(unittest.TestCase):
    def test_the_apps_name_the_same_views_as_the_page(self):
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        read = lambda *p: open(os.path.join(here, *p), encoding="utf-8").read()
        views = re.findall(r"(\w+): '(\w+)'", re.search(r"const VIEWS = \{(.*?)\}", read("ronri", "web", "app.js"))[1])
        self.assertGreater(len(views), 6)
        ids, names = re.search(r'var ids: \[String\] = \[(.*?)\], names = \[(.*?)\]', read("mac", "window.swift")).groups()
        self.assertEqual(list(zip(re.findall(r'"(\w+)"', ids), re.findall(r'"(\w+)"', names))), views)
        rust = os.path.join("..", "ronri-app", "src", "menu.rs")
        if os.path.exists(os.path.join(here, rust)):
            self.assertEqual(re.findall(r'\("(\w+)", "(\w+)"\)', re.search(r"const VIEWS.*", read(rust))[0]), views)


class Connect(Base):
    def test_only_adds_its_own_entry(self):
        path = os.path.join(self.lib.root, "claude_desktop_config.json")
        before = {"preferences": {"a": 1}, "mcpServers": {"other": {"command": "x"}}}
        with open(path, "w") as f:
            json.dump(before, f)
        os.environ["RONRI_CLAUDE_CONFIG"] = path
        self.addCleanup(os.environ.pop, "RONRI_CLAUDE_CONFIG")
        self.assertFalse(self.app.do_claude()["connection"]["connected"])
        self.assertTrue(self.app.do_connect()["connected"])
        with open(path) as f:
            now = json.load(f)
        entry = now["mcpServers"].pop("ronri")
        self.assertEqual(now, before)
        with open(path + ".ronri-backup") as f:
            self.assertEqual(json.load(f), before)
        run = subprocess.run([entry["command"], *entry["args"]], env=entry["env"], cwd="/", input=b'{"jsonrpc":"2.0","id":1,"method":"ping"}\n', stdout=subprocess.PIPE, timeout=60)
        self.assertEqual(json.loads(run.stdout)["result"], {})

    def test_broken_config_is_left_alone(self):
        path = os.path.join(self.lib.root, "c.json")
        with open(path, "w") as f:
            f.write("{broken")
        os.environ["RONRI_CLAUDE_CONFIG"] = path
        self.addCleanup(os.environ.pop, "RONRI_CLAUDE_CONFIG")
        with self.assertRaises(LibraryError):
            self.app.do_connect()
        with open(path) as f:
            self.assertEqual(f.read(), "{broken")


class Server(Base):
    def setUp(self):
        super().setUp()
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), handler(self.app))
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

    def post(self, path, body, **headers):
        req = urllib.request.Request(f"http://127.0.0.1:{self.server.server_port}{path}", json.dumps(body).encode(), headers)
        try:
            with urllib.request.urlopen(req) as r:
                return r.status, json.load(r)
        except urllib.error.HTTPError as e:
            with e:
                return e.code, json.loads(e.read() or b"{}")

    def test_needs_token_and_local_host(self):
        self.assertEqual(self.post("/api/list", {})[0], 403)
        self.assertEqual(self.post("/api/list", {}, **{"X-Ronri-Token": "secret", "Host": "evil.example"})[0], 403)
        self.assertEqual(self.post("/api/list", {}, **{"X-Ronri-Token": "secret"})[0], 200)

    def test_error_is_a_message(self):
        code, out = self.post("/api/op", dict(name="p.tex", text=SRC, ops=[dict(op="rename", id="C1", name="K1")]), **{"X-Ronri-Token": "secret"})
        self.assertEqual((code, out["error"]), (400, "K1 is already in use"))


if __name__ == "__main__":
    unittest.main()

"""Puts the same requests to the Python version and to this one, each with its own copy of a folder, and compares
what they answer and what they leave behind: programs, LaTeX, pages, versions, git, and the claude command (a stand-in).

    /usr/bin/python3 tools/desk.py ../ronri WORK_FOLDER

On another system, where there is no Python version to ask, the answers of this one are compared with those it gave on a Mac:

    /usr/bin/python3 tools/desk.py ../ronri WORK_FOLDER --write tests/mac.json      (on the Mac)
    python tools\\desk.py ..\\ronri WORK_FOLDER --against tests\\mac.json             (there)
"""
import hashlib, itertools, json, os, re, shutil, subprocess, sys, threading, time
import io
WIN = os.name == "nt"
if WIN:
    sys.stdout.reconfigure(encoding="utf-8")
open = lambda f, mode="r", **k: io.open(f, mode, **(k if "b" in mode else {"encoding": "utf-8", **k}))
ANYWHERE = len(sys.argv) > 3  # then without a script for sh and a signal, which Windows does not have
PY, WORK = os.path.abspath(sys.argv[1]), os.path.realpath(sys.argv[2])
sys.path.insert(0, PY)
CORE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EX = os.path.join(PY, "examples")
HEAD = "\\documentclass{article}\n\\usepackage{ronri}\n\\begin{document}\n"
TAIL = "\n\\end{document}\n"


def paper(code="", body="", logic=""):
    block = "\n\\begin{logic}\n" + code + ("\n" + logic if logic else "") + "\n\\end{logic}\n" if code or logic else ""
    return HEAD + body + block + TAIL


def make(at):
    """The folder that both start from."""
    shutil.copytree(EX, at)
    put = lambda name, text, mode=0o644: (os.makedirs(os.path.dirname(os.path.join(at, name)), exist_ok=True), open(os.path.join(at, name), "w", newline="").write(text), os.chmod(os.path.join(at, name), mode))
    progs = {
        "a_lines.py": "print('mean speed = 6.6'); print('n: 12'); print('name = \"x y\"'); print('ok = True'); print('big = 1,234,567'); print('e = 1e5'); print('nonsense')",
        "b_json.py": "import json; print('noise'); print(json.dumps({'a': [1, 2.5, None], 'b': {'c': 'é'}, 'big': 10**30}))",
        "c_fail.py": "import sys; print('so far'); sys.exit('no luck here')",
        "d_code.sh": "echo problem >&2\nexit 3",
        "e_slow.py": "import time; time.sleep(30)",
        "f_none.py": "pass",
        "g_old.py": "print('x = 1')",
        "h_csv.py": "open('out.csv','w',newline='').write('g,mean\\n\"a, b\",1.5\\n\\nc,\"say \"\"hi\"\"\"\\n')",
        "i_out.py": "import json; json.dump({'v': 3}, open('out.json','w')); print('v = 4')",
        "j_kill.py": "import os; os._exit(9)" if ANYWHERE else "import os, signal; os.kill(os.getpid(), signal.SIGKILL)",
        "k_much.py": "import json; print(json.dumps({'x': 'a' * 1100000}))",
        "l_args.py": "import sys, json; print(json.dumps({'args': sys.argv[1:], 'env': [k for k in __import__('os').environ if k.startswith('RONRI')]}))",
        "m_move.py": "import time; print('t =', time.time_ns()); print('same = 1')",
        "n_text.txt": "not a program",
    }
    for k, v in progs.items():
        put(f"prog/{k}", v + "\n")
    put("prog/o_exec", "#!/bin/sh\necho 'r = 7'\n", 0o755)
    put("prog/old.csv", "a,b\n1,2\n"); os.utime(os.path.join(at, "prog/old.csv"), (1e9, 1e9))
    code = "\n".join(f'  code {k[0]} = run("{k}")' for k in sorted(progs) if k[0] not in "eghil")
    code += '\n  code e = run("e_slow.py", timeout=0.6)\n  code g = run("g_old.py", out="old.csv")\n  code h = run("h_csv.py", out="out.csv")\n  code i = run("i_out.py", out="out.json")\n  code l = run("l_args.py", "--x", 3, "two words", "it\'s")' + ('' if ANYWHERE else '\n  code o = run("o_exec")') + '\n  code p = run("gone.py")\n  code q = run("a_lines.py", reads="nowhere.csv")\n  code r = run("a_lines.py", makes="fig.pdf")'
    put("prog/main.tex", paper(code, "Speed was \\val{a[\"mean speed\"]}{6.6}.\n\n\\begin{claim}{C1}\nSo it is.\n\\end{claim}\n"))
    put("prog/slow.tex", paper('  code s = run("e_slow.py")'))
    put("prog/venv.tex", paper('  code v = run("l_args.py")'))
    put("latex/errors.tex", HEAD + "A \\foo here.\n\nSee \\ref{nowhere} and \\cite{nobody}.\n\n\\noindent\\hbox{" + "very wide text " * 20 + "}\n\n$x^2^3$\n\\begin{itemize}\nno item\n\\end{itemize}\n" + TAIL)
    put("latex/bib.tex", HEAD + "As \\cite{rasch2013} and \\cite{missing} say.\n\\bibliographystyle{plain}\n\\bibliography{refs,absent}\n" + TAIL)
    shutil.copy(os.path.join(EX, "references.bib"), os.path.join(at, "latex/refs.bib"))
    put("latex/parts.tex", HEAD + "\\input{sec/one}\n\\include{sec/two}\nEnd.\n\\undefinedhere\n" + TAIL)
    put("latex/sec/one.tex", "\\section{One}\n\\begin{claim}{C1}\nFirst.\n\\end{claim}\n"); put("latex/sec/two.tex", "\\section{Two}\r\nWords.\r\n")
    put("latex/fatal.tex", "\\documentclass{nosuchclass}\n\\begin{document}\nx\n\\end{document}\n")
    put("latex/japanese.tex", "% !TEX program = lualatex\n\\documentclass{article}\n\\usepackage{ronri}\n\\begin{document}\nPlain words.\n\\end{document}\n")
    put("latex/lua.tex", "% !TEX program = lualatex\n" + HEAD + "Here \\undefinedhere it is.\n\nSee \\ref{nowhere}.\n" + TAIL)
    put("crlf.tex", (HEAD + "One.\nTwo.\n" + TAIL).replace("\n", "\r\n")); put("old.ronri", "question Q: 問い\nconclusion K: 結論\n    answers: Q\ngiven M: 既知\n    cite: k\nM => K\n")
    put("notes.tex", "\\section{only a part}\n"); put("deep/a/b/four.tex", paper()); put("deep/a/b/c/five.tex", paper())
    open(os.path.join(at, "latin.tex"), "wb").write(HEAD.encode() + b"caf\xe9" + TAIL.encode())
    os.symlink(os.environ["SystemRoot"] if WIN else "/etc", os.path.join(at, "away"), target_is_directory=True); os.symlink(os.path.join(os.path.dirname(at), "outside.tex"), os.path.join(at, "link.tex"))
    if not WIN:
        os.makedirs(os.path.join(at, "prog/sub/.venv/bin")); os.symlink("/usr/bin/python3", os.path.join(at, "prog/sub/.venv/bin/python"))
    put("prog/sub/x.py", "print('x = 1')\n"); put("prog/sub/p.tex", paper('  code x = run("x.py")'))
    git = lambda *a: subprocess.run(["git", "-c", "user.name=A", "-c", "user.email=a@b", "-c", "commit.gpgsign=false", *a], cwd=os.path.join(at, "repo"), check=True, capture_output=True, env={**os.environ, "GIT_AUTHOR_DATE": "2026-01-02T03:04:05+0000", "GIT_COMMITTER_DATE": "2026-01-02T03:04:05+0000", "GIT_CONFIG_GLOBAL": "/dev/null"})
    put("repo/in/p.tex", HEAD + "\\input{part}\n" + TAIL); put("repo/in/part.tex", "One.\n"); git("init", "-q"); git("add", "."); git("commit", "-qm", "first é")
    put("repo/in/part.tex", "Two.\n"); git("commit", "-qam", "second"); put("repo/other.txt", "x"); git("add", "."); git("commit", "-qm", "other")
    put("repo/in/p.tex", HEAD + "\\input{part}\nMore.\n" + TAIL); git("commit", "-qam", "third")


FAKE = '''#!/usr/bin/python3
import json, sys, time
t = sys.stdin.read(); a = sys.argv
if "WAIT" in t: time.sleep(30)
if "FAIL" in t: print(json.dumps({"type": "result", "is_error": True, "result": "not signed in"})); sys.exit(1)
if "NONE" in t: sys.stderr.write("it broke\\n"); sys.exit(1)
s = json.loads(a[a.index("--json-schema") + 1])
if "beats" in s["properties"]: got = {"one": {"text": "Sleep matters.", "ties": ["K1"]}, "beats": [{"text": "It does.", "ties": ["C1", "Z9"]}], "asides": [], "given": [a[1:], t]}
elif "items" in s["properties"]: got = {"items": [], "links": [], "abstract": [], "given": [a[1:], t]}
else: got = {"summary": "args " + json.dumps([x if len(x) < 40 else len(x) for x in a[1:]]), "text": t.split("<manuscript>\\n")[1].split("</manuscript>")[0].replace("Sleep", "Rest")}
print(json.dumps([{"type": "system"}, {"type": "result", "is_error": False, "structured_output": got}]))
'''


class Python:
    def __init__(self, root):
        from ronri.studio import App
        self.app = App(root, "x")
        if not hasattr(Python, "allow"):  # all of these share one process, whose permissions are written without a lock
            from ronri import code
            Python.allow, turn = code.approve, threading.Lock()

            def approve(*a):
                with turn:
                    Python.allow(*a)
            code.approve = approve

    def __call__(self, what, body):
        try:
            return json.loads(json.dumps(getattr(self.app, "do_" + what)(**body)))
        except Exception as e:
            return {"error": str(e)}


class Rust:
    def __init__(self, root, env):
        self.p = subprocess.Popen([os.path.join(CORE, "target", "release", "ronri-core" + ".exe" * WIN), "serve", root], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env)
        self.n, self.got, self.lock = itertools.count(), {}, threading.Condition()
        threading.Thread(target=self.listen, daemon=True).start()

    def listen(self):
        for line in self.p.stdout:
            x = json.loads(line)
            with self.lock:
                self.got[x["id"]] = x
                self.lock.notify_all()

    def __call__(self, what, body):
        i = next(self.n)
        with self.lock:
            self.p.stdin.write((json.dumps(dict(id=i, call=what, body=body)) + "\n").encode())
            self.p.stdin.flush()
            assert self.lock.wait_for(lambda: i in self.got, 200), what
            x = self.got.pop(i)
        return x["out"] if "out" in x else {"error": x["error"]}


def scenario(call, root, lane):
    log = []

    def ask(what, _show=None, **b):
        r = call(what, b)
        log.append((f"{lane}: {what} {json.dumps({k: (v if len(str(v)) < 60 else '…') for k, v in b.items()}, ensure_ascii=False)}", _show(r) if _show and "error" not in r else r))
        return r
    read = lambda n: call("open", dict(name=n)).get("text", "")
    disk = lambda f: open(os.path.join(root, f), "rb").read()

    def run(name, **k):
        t = read(name)
        r = ask("run", name=name, text=t, **k)
        if r.get("stage") == "permission":
            r = ask("run", name=name, text=t, **{**k, "programs": "allow", "commands": [p["command"] for p in r["programs"]] + ["rm -rf x"]})
        return r
    if lane == "sleep":
        for full in (False, True):
            r = run("sleep.tex", full=full)
            for p in range(1, len(r.get("pages", [])) + 2):
                ask("page", lambda x: hashlib.sha256(x["data"].encode()).hexdigest(), name="sleep.tex", page=p)
            for p, k in ((1, 4), (2, 6), (9, 4), (0, 4), (1, 5)):
                ask("page", lambda x: hashlib.sha256(x["data"].encode()).hexdigest(), name="sleep.tex", page=p, sharp=k)
            for l in (6, 15, 40, 60, 90, 9999):
                for b in ask("to_page", name="sleep.tex", line=l).get("boxes", [])[:1]:
                    ask("to_line", name="sleep.tex", page=b["page"], x=b["x"] + 1, y=b["y"] + 1.5)
            ask("save_pdf", lambda x: x, name="sleep.tex")
        with open(os.path.join(root, "sleep.pdf"), "ab") as f:
            f.write(b"%")
        ask("save_pdf", name="sleep.tex"); ask("save_pdf", name="sleep.tex")
        ask("picture", lambda x: hashlib.sha256(x["data"].encode()).hexdigest(), name="sleep.tex", image="sleep-recall.pdf")
        ask("poll", name="sleep.tex"); ask("page", name="fall.tex", page=1); ask("save_pdf", name="fall.tex"); ask("run", name="sleep.tex", text=read("sleep.tex"), programs="skip")
    if lane == "others":
        for n in ("fall.tex", "pendulum.tex", "sleep-broken.tex", "plain.tex"):
            run(n); run(n, draft=True)
    if lane == "programs":
        for n in ("prog/main.tex", "prog/main.tex", "prog/venv.tex", "prog/sub/p.tex"):
            run(n)
            ask("open", name=n)
        # another result than before stays beside the new one until the author has seen it
        with open(os.path.join(root, "prog/a_lines.py"), "w", newline="") as f:
            f.write("print('mean speed = 7.1'); print('n: 13'); print('gone = 0')\n")
        t = read("prog/main.tex"); call("save", dict(name="prog/main.tex", text=t.replace("Speed was", "It was 6.6 and 12 of them, 1,234,567. Speed was"), base="force"))
        for _ in range(2):
            run("prog/main.tex"); ask("numbers", name="prog/main.tex", text=read("prog/main.tex"))
        log.append(("kept", {k: v.get("before") for k, v in json.loads(disk("prog/.ronri/main/code.json")).items()}))
        ask("numbers_seen", name="prog/main.tex", text=read("prog/main.tex")); ask("numbers", name="prog/main.tex", text=read("prog/main.tex")); ask("numbers_seen", name="prog/main.tex", text=t)
        for t in (read("prog/main.tex").replace("two words", "three words"), read("prog/venv.tex")):
            ask("run", name="prog/main.tex", text=t)
        t, got = read("prog/slow.tex"), []
        ask("run", name="prog/slow.tex", text=t)
        go = threading.Thread(target=lambda: got.append(call("run", dict(name="prog/slow.tex", text=t, programs="allow", commands=["python3 e_slow.py"]))))
        go.start(); time.sleep(1.5); ask("run", name="prog/slow.tex", text=t); ask("progress", lambda x: [x["running"], 0 < x["seconds"] < 4], name="prog/slow.tex")
        ask("progress", lambda x: x["running"], name="prog/slow.tex", stop=True); go.join(); log.append(("stopped", got)); ask("progress", name="prog/slow.tex"); ask("open", name="prog/slow.tex")
    if lane == "latex":
        for n in ("errors", "bib", "parts", "fatal", "japanese", "lua"):
            run(f"latex/{n}.tex", draft=True)
        ask("to_page", name="latex/parts.tex", line=9)
    if lane == "files":
        ask("list", lambda x: sorted(f["name"] for f in x["files"]))
        for n in ("crlf.tex", "latin.tex", "link.tex", "away/x.tex", "../up.tex", ".hid.tex", "a\\b.tex", "none.tex", "notes.tex", "x.txt", "deep/a/b/four.tex", "old.ronri"):
            ask("open", name=n)
        r = call("open", dict(name="crlf.tex")); ask("save", name="crlf.tex", text=r["text"].replace("Two", "Three"), base=r["hash"]); ask("save", name="crlf.tex", text="x", base=r["hash"])
        ask("new", name="made/here", title="A & B"); ask("new", name="made/here"); ask("convert", name="old.ronri"); ask("convert", name="old.ronri")
        r = call("open", dict(name="latex/parts.tex")); ask("save", name="latex/parts.tex", text=r["text"].replace("First.", "Second.").replace("Words.", "More words."), base=r["hash"])
        ask("scripts", name="prog/main.tex"); ask("scripts", name="crlf.tex")
        for f in ("new one", "../out.py", "prog/z.sh", "x.txt", "away/x.py", "sleep.py"):
            ask("new_script", name="crlf.tex", file=f)
        for f, d in (("my pic.png", "aGk="), ("my pic.png", "aGk="), ("my pic.png", "aG8="), ("x.svg", "aG8="), ("a/../b.pdf", "aG8=")):
            ask("add_file", name="deep/a/b/four.tex", file=f, data=d)
        ask("picture", name="crlf.tex", image="nothing"); ask("reveal", file="../../etc/passwd"); ask("open_script", name="crlf.tex", file="../x.py"); ask("open_script", name="crlf.tex", file="gone.py")
        ask("save_version", lambda x: [v["label"] for v in x["versions"]], name="crlf.tex", text="One", label=" "); v = call("versions", dict(name="crlf.tex"))["versions"][0]
        ask("version", name="crlf.tex", id="nope", text="One\nTwo"); call("version", dict(name="crlf.tex", id=v["id"], text="One\nTwo"))
    if lane == "git":
        for n in ("repo/in/p.tex", "crlf.tex"):
            r = ask("versions", lambda x: [x["versions"], x["commits"]], name=n)
            for c in r["commits"] + [dict(id="git:--all"), dict(id="git:HEAD~9"), dict(id="git:HEAD")]:
                ask("version", name=n, id=c["id"], text=read(n))
    if lane == "claude":
        t, n = read("sleep.tex"), "sleep.tex"
        ask("claude", lambda x: x["cli"])
        ask("ask", name=n, text=t, instruction="Be brief", focus=["C1"], how="copy"); ask("adopt_ask", name="plain.tex", text=read("plain.tex"), how="copy"); ask("ask", name=n, text=t, instruction=" ", focus=[], how="cli"); ask("story_ask", name=n, text=t, how="copy"); ask("story_ask", name="plain.tex", text=read("plain.tex"), how="cli"); ask("story", name=n, text=t)
        for what, name, more in (("ask", n, dict(instruction="Do it", focus=[])), ("ask", n, dict(instruction="FAIL", focus=[])), ("ask", n, dict(instruction="NONE", focus=[])), ("ask", n, dict(instruction="WAIT", focus=[])), ("adopt_ask", "plain.tex", {}), ("story_ask", n, {})):
            r = ask(what, lambda x: list(x), name=name, text=read(name), how="cli", **more)
            if more.get("instruction") == "WAIT":
                time.sleep(.3); call("job", dict(name=name, id=r["job"], stop=True))
            for _ in range(200):
                s = call("job", dict(name=name, id=r["job"]))
                if s.get("state") != "running":
                    break
                time.sleep(.05)
            log.append((f"job {more}", s)); ask("job", name=name, id=r["job"])
        ask("proposals", name=n, text=t); ask("adopt", name="plain.tex", text=read("plain.tex"))
        p = call("proposals", dict(name=n, text=t))["proposals"][0]; ask("accept", name=n, id=p["id"], text=t, picks=[0]); ask("proposals", name=n, text=t)
        ask("poll", name=n); ask("story", name=n, text=t); log.append(("draft", json.loads(disk(".ronri/sleep/story.json"))["given"])); ask("story_drop", name=n); ask("poll", name=n)
        log.append(("suggestion", json.loads(disk(".ronri/plain/suggestion.json"))["given"]))
    return log


VARIES = {"time", "seconds", "id", "job", "suggestion", "draft", "since", "github", "folder", "program"}


def tidy(x, root, key=""):
    if isinstance(x, dict):
        return {k: ("*" if k in VARIES and not isinstance(v, (dict, list)) and not (k == "id" and not re.match(r"\d{8}-|[0-9a-f]{8}$", str(v))) and v != "" else tidy(v, root, k)) for k, v in x.items() if k != "github"}
    if isinstance(x, (list, tuple)):
        return [tidy(v, root) for v in x]
    if isinstance(x, str):
        if WIN:
            own = root.replace("\\", "/")
            x = x.replace("/" + own, root).replace(own, root)
        x = re.sub(r'(?<=t = )\d{19}|\d{19}', "<ns>", x.replace(root, "ROOT"))
        x = x.replace("\r\n", "\n") if WIN and key == "log" else x
        return re.sub(r"\S*/ronri-build-\w+", "BUILD", x)
    return re.sub(r"\d{19}", "0", str(x)) if isinstance(x, int) and x > 1 << 58 else x


def differ(a, b, at=""):
    if isinstance(a, dict) and isinstance(b, dict):
        return [x for k in sorted({*a, *b}) for x in (differ(a[k], b[k], f"{at}.{k}") if k in a and k in b else [f"{at}.{k}: only in {'Python' if k in a else 'Rust'}: {str(a.get(k, b.get(k)))[:200]}"])]
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return [x for i, (v, w) in enumerate(zip(a, b)) for x in differ(v, w, f"{at}[{i}]")]
    if isinstance(a, str) and isinstance(b, str) and a != b and len(a) > 200:
        k = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
        return [f"{at} from {k}: {a[max(0, k - 40):k + 120]!r} | {b[max(0, k - 40):k + 120]!r}"]
    return [] if a == b else [f"{at}: {str(a)[:300]!r} | {str(b)[:300]!r}"]


def elsewhere(x, key=""):
    """Without what cannot be the same on another system: the exact picture and size of a page, and links to programs."""
    if isinstance(x, dict):
        return {k: elsewhere(v, k) for k, v in x.items() if "/.venv/" not in k}
    if isinstance(x, list):
        if key == "boxes":  # the synctex of MiKTeX names a box twice, and some without a height
            x = [b for i, b in enumerate(x) if b.get("h") and b not in x[:i]]
        return len(x) if key == "pages" else [elsewhere(v) for v in x]
    return "picture" if isinstance(x, str) and re.fullmatch("[0-9a-f]{64}", x) and key != "hash" else x


def left(root):
    """What lies in the folder at the end."""
    out = {}
    for d, subs, files in os.walk(root):
        subs[:] = [s for s in subs if s != ".git" and not os.path.islink(os.path.join(d, s))]
        for f in files:
            p = os.path.join(d, f)
            rel = re.sub(r"\d{8}-\d{6}-[0-9a-f]{4}", "ID", os.path.relpath(p, root)).replace(os.sep, "/")
            if os.path.islink(p) or rel.endswith(".pdf"):
                out[rel] = "file"; continue
            data = open(p, "rb").read()
            out.setdefault(rel, []).append(tidy(json.loads(data), root) if f.endswith(".json") and f != "exports.json" else hashlib.sha256(data).hexdigest() if f != "exports.json" else sorted(json.loads(data)))
    return {k: sorted(v, key=str) if isinstance(v, list) else v for k, v in out.items()}


def main():
    more = dict(zip(sys.argv[3::2], sys.argv[4::2])); known = more.get("--against")
    if known:
        known = json.load(open(os.path.abspath(known)))
    shutil.rmtree(WORK, ignore_errors=True); os.makedirs(WORK)
    fake = os.path.join(WORK, "claude"); open(fake, "w").write(FAKE); os.chmod(fake, 0o755); open(os.path.join(WORK, "outside.tex"), "w").write(paper())
    lanes = ["sleep", "others", "programs", "latex", "files", "git", "claude"][:-1 if known else None]  # the stand-in for claude is a script for a Mac
    os.environ.update(RONRI_CLAUDE=fake, PYTHONDONTWRITEBYTECODE="1", RONRI_STATE=os.path.join(WORK, "state-py"), RONRI_CLAUDE_CONFIG=os.path.join(WORK, "none.json"))
    if not known:
        Python(os.path.join(WORK, "x"))
    make(os.path.join(WORK, "start")); got, work = {}, []
    for lane in lanes:
        for side in ("rs",) if known else ("py", "rs"):
            root = os.path.join(WORK, f"{side}-{lane}"); shutil.copytree(os.path.join(WORK, "start"), root, symlinks=True)
            env = {**os.environ, "RONRI_STATE": os.path.join(WORK, f"state-rs-{lane}")}

            def one(lane=lane, side=side, root=root, env=env):
                call = Python(root) if side == "py" else Rust(root, env)
                try:
                    got[side, lane] = tidy(scenario(call, root, lane), root), left(root)
                except Exception as e:
                    got[side, lane] = [["crash", repr(e)]], {}
                if side == "rs":
                    call.p.stdin.close(); call.p.wait(10)
                else:
                    call.app.clean()
            work.append(threading.Thread(target=one))
    gate = threading.Semaphore(5)

    def gated(t):
        with gate:
            t.run()
    ts = [threading.Thread(target=gated, args=(t,)) for t in work]; [t.start() for t in ts]; [t.join() for t in ts]
    if known:
        for k in lanes:
            for side, (a, x) in (("py", known[k]), ("rs", json.loads(json.dumps(got["rs", k])))):
                got[side, k] = elsewhere(a), {f: v for f, v in x.items() if "/.venv/" not in f}
    if "--write" in more:
        json.dump({k: got["rs", k] for k in lanes}, open(more["--write"], "w"), ensure_ascii=False, separators=(",", ":"))
    n = bad = 0
    for lane in lanes:
        (a, x), (b, y) = got["py", lane], got["rs", lane]
        if len(a) != len(b):
            bad += 1; print(lane, len(a), "and", len(b), "answers", a[-1:], b[-1:])
        for (k, v), (j, w) in zip(a, b):
            k, j = (re.sub(r"\d{8}-\d{6}-[0-9a-f]{4}|[0-9a-f]{16}", "ID", x) for x in (k, j))
            if k != j:
                print("  from here on, the two were asked different things"); break
            n += 1; d = differ(v, w)
            if d:
                bad += 1; print("*", k[:170]); [print("     ", z[:900]) for z in d[:8]]
        d = differ(x, y); n += len(x)
        if d:
            bad += 1; print(f"* what {lane} left behind"); [print("     ", z[:420]) for z in d[:8]]
    print(f"{n} answers and files, {bad} differ")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())

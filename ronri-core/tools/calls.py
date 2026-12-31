"""What the editor of the Python version answers, request by request: calls.py RONRI OUT COUNT SEED PAPERS.jsonl ...
Every paper is opened in a folder of its own, edited at random, saved, compared, marked up. Clock and random digits are replaced."""
import base64
import json
import os
import random
import re
import shutil
import sys
import tempfile
import types
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, sys.argv[1])
VIEW = {"nodes", "rules", "diags"}


def app(root, clock):
    from ronri import github, library, studio
    now = types.SimpleNamespace(strftime=lambda f: clock["now"].replace("-", "").replace(":", "").replace("T", "-") + "-", isoformat=lambda timespec: clock["now"])
    library.datetime = types.SimpleNamespace(datetime=types.SimpleNamespace(now=lambda: now))
    library.secrets = types.SimpleNamespace(token_hex=lambda n: clock["rand"][:2 * n])
    github.commits, github.status = lambda p: [], lambda p: dict(root="", on=False, stale=False)
    return studio.App(root, "")


def edit(r, v):
    """One edit such as the page sends."""
    ids = list(v["nodes"]) or ["C1"]
    ours = [i for i, n in v["nodes"].items() if n["editable"]] or ids
    pick = lambda k=None: r.choice([i for i, n in v["nodes"].items() if n["kind"] == k] or ids) if k else r.choice(ids + ["C9"] if r.random() < .1 else ids)
    some = lambda n=2: list(dict.fromkeys(pick() for _ in range(r.randrange(1, n + 1))))
    lines = [x["line"] for x in v["rules"]] + [a["line"] for a in v["attacks"]] or [3]
    line = lambda: r.choice(lines) if r.random() < .93 else r.randrange(1, 60)
    prose = lambda: r.choice(["A shorter text.", "Recall is 12\\% higher, $p<.01$", "睡眠は記憶を助ける。", "Two\nlines % with a comment", "", " 𝒳 is large. ", "It holds {here}"])
    fix = [f["ops"] for d in v["diags"] for f in d["fixes"]]
    if fix and r.random() < .3:
        return r.choice(fix)
    kinds = ["question", "given", "assume", "evidence", "claim", "hypothesis", "rebuttal", "conclusion", "figure", "table", "equation"]
    attrs = lambda: r.choice([lambda: {"answers": some(1)}, lambda: {"under": some(3)}, lambda: {"cite": ["smith2020", "lee99"][:r.randrange(3)]}, lambda: {"concede": r.choice([["yes"], []])}, lambda: {"source": some(2)},
                              lambda: {"judged": ["true"], "by": ["A. Author"], "why": ["50% sure, see [2]"], "on": ["2026-01-02"]}, lambda: {"test": ['stats["p"] < 0.05']}, lambda: {"short": ["Sleep, briefly"]}, lambda: {"negates": some(1)}, lambda: {"nonsense": ["x"]}])()
    state = lambda: r.choice([dict(op="state", id=pick()), dict(op="state", id=pick(), text=prose() or "x")] + [dict(op="state", id=pick(), start=x["start"], end=x["end"]) for x in v["loose"][:4]])
    tale = v.get("story") or {}
    beats, ties = len(tale.get("beats", [])), lambda: r.choice([some(1), some(3), [], ["not " + pick()], ["Z9"]])
    told = lambda: r.choice([prose(), prose(), "Costs & 5% of it #1", "It is $5 & $6$", "a } b", "\\section{x}", "It \\val{}{24} \\% is."])
    if r.random() < (.45 if tale else .06):
        return [r.choice([
            lambda: dict(op="story_new", one=r.choice([None, dict(text=told(), ties=ties())]), beats=[dict(text=told(), ties=ties(), **r.choice([{}, {"why": told()}])) for _ in range(r.randrange(5))], asides=r.choice([[], [dict(what="Methods", reason=told())]])),
            lambda: dict(op="story_new", one=dict(text="Sleep matters.", ties=some(1)), beats=[dict(text="A sentence.", ties=some(1)) for _ in range(r.randrange(1, 6))], asides=[]),
            lambda: dict(op="story_set", n=r.randrange(0, beats + 2), text=told()), lambda: dict(op="story_set", n=r.randrange(0, beats + 1), ties=ties()), lambda: dict(op="story_set", n=r.randrange(1, beats + 2), why=told()),
            lambda: dict(op="story_add", ties=ties()), lambda: dict(op="story_add", ties=ties(), text=told()), lambda: dict(op="story_drop", n=r.randrange(0, beats + 2)), lambda: dict(op="story_aside", what=r.choice(["Methods", "methods", pick(), "a { b"]), reason=told()),
            lambda: dict(op="story_agree", by=r.choice(["A. B.", " Me  Too ", "{x}"]), on="2026-01-02", seen=tale.get("seen", ""), held=tale.get("held", "")), lambda: dict(op="story_agree", by="A. B.", on="2026-01-02", seen=tale.get("seen", ""), held=tale.get("held", "")), lambda: dict(op="story_agree"),
        ])()]
    n = len(v["text"])
    a = r.randrange(n + 1)
    return [r.choice([
        lambda: dict(op="add_node", kind=r.choice(kinds), after=pick()), lambda: dict(op="add_node", kind=r.choice(kinds), text=prose()), lambda: dict(op="add_node", kind=r.choice(kinds), id=r.choice(["N1", pick()]), text=prose(), after=pick()),
        lambda: dict(op="add_node", kind="figure", id="fig:new", file="plot"),
        lambda: dict(op="set_node", id=r.choice(ours), body=prose()), lambda: dict(op="set_node", id=r.choice(ours), attrs=attrs()), lambda: dict(op="set_node", id=pick(), attrs=attrs()), lambda: dict(op="set_node", id=r.choice(ours), strength=r.choice([None, 1, 2, 3])),
        lambda: dict(op="set_node", id=r.choice(ours), kind=r.choice(kinds)), lambda: dict(op="set_node", id=r.choice(ours), name=r.choice(["New", "C1", "x y"]), body=prose()),
        lambda: dict(op="hide", id=pick(), on=r.random() < .6, say=r.choice(["", "see  the\nsupplement"])), lambda: dict(op="match", table=pick("table"), program=pick("code")),
        lambda: dict(op="add_code", id=r.choice(["run1", pick()]), file="an a.py", args=r.choice(["", "--n 3"]), reads=r.choice(["", "d.csv", "a.csv, b.csv"]), makes=r.choice(["", "x.png"])),
        lambda: dict(op="rename", id=pick(), name=r.choice(["Renamed", "fig:z", "D2", "9x", pick()])), lambda: dict(op="rename", id=pick(), name="Renamed"), lambda: dict(op="delete_node", id=pick()), lambda: dict(op="delete_node", id=pick()),
        lambda: dict(op="add_rule", premises=some(3), target=pick(), strength=r.choice([1, 2, 3])), lambda: dict(op="add_rule", premises=some(3), target=pick()), lambda: dict(op="add_rule", premises=(p := some(3)), target=pick(), strength=2, labels=p[-1:], discharge=r.choice([[], p[:1]])),
        lambda: dict(op="set_rule", line=line(), strength=r.choice([1, 2, 3])), lambda: dict(op="set_rule", line=line(), premises=some(3)), lambda: dict(op="set_rule", line=line(), when=r.choice(["", 'tab:x["A"] > 5'])), lambda: dict(op="set_rule", line=line(), discharge=some(1)),
        lambda: dict(op="set_rule", line=line(), labels=[], premises=[]), lambda: dict(op="add_premise", line=line(), id=pick(), label=r.random() < .5), lambda: dict(op="delete_line", line=line()), lambda: dict(op="add_relation", a=pick(), b=pick(), how=r.choice(["same", "exclusive", "other"])),
        lambda: dict(op="add_unit", value=r.choice(['stats["speed"]', "$v$"]), unit=r.choice(["m/s", "%", "1", "blob"]), line=line()), lambda: dict(op="add_attack", src=pick(), dst=pick()),
        lambda: dict(op="apply_pattern", name=(p := r.choice(v["patterns"]))["name"], target=pick(), std=p["std"], args={q["name"]: r.choice([pick(), pick(), ""]) for q in p["params"]}),
        lambda: dict(op="replace", start=a, end=min(n, a + r.randrange(30)), text=prose()), state, state])()]


def some_ids(r, v):
    return [r.choice([*v["nodes"], "not H1", "Z9"]) for _ in range(r.randrange(3))]


def rewrite(r, t):
    """Another text, as an author or an assistant may send it back."""
    ls = t.split("\n")
    for _ in range(r.randrange(1, 6)):
        k = r.randrange(len(ls))
        r.choice([lambda: ls.pop(k) if len(ls) > 3 else None, lambda: ls.insert(k, "A new line with 17 of 23 and \\cite{new99}."), lambda: ls.__setitem__(k, re.sub(r"\d", "8", ls[k])), lambda: ls.__setitem__(k, ls[k].replace("=>", "->").replace("->", "~>")),
                  lambda: ls.__setitem__(k, " ".join(ls[k].split(" ")[::-1])), lambda: ls.insert(k, ls[r.randrange(len(ls))]), lambda: ls.__setitem__(k, re.sub(r"([A-Z])(\d)", r"\1\g<2>x", ls[k], count=1))])()
    return "\n".join(ls)


def play(job):
    """All requests for one paper, with the answers."""
    from ronri import adopt, claude, edit as E, github, library, run, story
    paper, seed, big = job
    r = random.Random(seed)
    root = os.path.realpath(tempfile.mkdtemp(prefix="calls-"))
    clock, steps = {"now": "2026-01-02T03:04:05", "rand": "00000000"}, []
    try:
        name = os.path.basename(paper["path"])
        if not re.search(r"\.(tex|ronri)$", name) or name.startswith("."):
            name = "paper.tex"
        files = {k: v for k, v in (paper.get("files") or {}).items() if v is None or isinstance(v, str)}
        files = {k: "" if v is None else v for k, v in files.items() if ".." not in k and not k.startswith("/")}
        text = paper["text"] if paper["text"] is not None else files.get(name) or open(paper["path"], encoding="utf-8-sig").read()
        windows = r.random() < .1
        files[name] = text.replace("\r\n", "\n").replace("\n", "\r\n") if windows else text
        for k, x in files.items():
            os.makedirs(os.path.dirname(os.path.join(root, k)), exist_ok=True)
            with open(os.path.join(root, k), "w", encoding="utf-8", newline="") as f:
                f.write(x)
        a = app(root, clock)

        def call(what, /, **body):
            k = len(steps)
            clock.update(now=f"2026-01-02T03:{k // 60:02}:{k % 60:02}", rand=f"{r.randrange(16 ** 8):08x}")
            step = dict(call=what, body=body, **clock)
            try:
                out = json.loads(json.dumps(getattr(a, "do_" + what)(**body)))
            except (library.LibraryError, E.EditError, adopt.AdoptError, story.StoryError, github.GitError, run.RunError) as e:
                steps.append(dict(step, error=str(e)))
                return None
            except Exception as e:
                steps.append(dict(step, crash=repr(e)))
                return None
            slim = VIEW <= set(out) and what not in ("open", "new", "convert")
            steps.append(dict(step, out={k: v for k, v in out.items() if k in ("text", "focus", "errors", "warnings", "title", "story", "changed")} if slim else out, slim=slim))
            return out
        v = call("open", name=name)
        if v is None:
            return json.dumps(dict(root=root, files=files, steps=steps))
        t, base = v["text"], v["hash"]
        call("list")
        if name.endswith(".ronri"):
            got = call("convert", name=name)
            if got:
                name, v, t, base = got["name"], got, got["text"], got["hash"]
        if name.endswith(".tex"):
            now = v
            for _ in range(30 if big else 12):
                ops = [o for _ in range(r.choice([1, 1, 1, 2])) for o in edit(r, now)]
                got = call("op", name=name, text=now["text"], ops=ops)
                if got and len(got["text"]) < 60000:
                    now = got if r.random() < .6 else v
            new = now["text"]
            for t2, v2 in ((new, now), (t, v)):
                call("numbers", name=name, text=t2)
                call("aside_all", name=name, text=t2) if len(v2["nodes"]) < 30 else None
                sources = [k for x in v2["nodes"].values() for k in x["attrs"].get("cite", [])]
                call("aside", name=name, text=t2, what=r.choice(list(v2["nodes"]) + sources + ["Z9"]))
                for k in (1, 2, 3, 5):
                    call("level", name=name, text=t2, level=k, open=[i for i in [*v2["nodes"], "§0", "§1", "§2"] if r.random() < .3])
                call("story", name=name, text=t2)
                call("story_ask", name=name, text=t2, how="copy")
            draft = dict(one=dict(text="It is so.", ties=some_ids(r, now)), beats=[dict(text=r.choice(["This is 5% of it.", "", "a { b", "それは\nこうだ。"]), ties=some_ids(r, now)) for _ in range(5)], asides=[dict(what=r.choice(["Methods", "Results", *now["nodes"]]), reason="No need.")])
            call("story_paste", name=name, reply=r.choice(["Here it is:\n```json\n{}\n```\nDone.", "{}", "Well {}"]).replace("{}", json.dumps(draft, ensure_ascii=False, indent=1)))
            call("poll", name=name)
            call("story", name=name, text=new)
            call("story_paste", name=name, reply=r.choice(["nothing", "{\"items\": []}", "{x"]))
            if r.random() < .5:
                call("story_drop", name=name)
            call("numbers_seen", name=name, text=new)
            call("save_version", name=name, text=new, label=r.choice(["", " first ", "図"]))
            call("save", name=name, text=new, base=r.choice([base, base, base, "0" * 16, "force"]))
            call("poll", name=name)
            seen = call("versions", name=name)
            other = rewrite(r, new)
            for x in seen["versions"]:
                call("version", name=name, id=x["id"], text=other)
            call("version", name=name, id="none", text=other)
            for body in (rewrite(r, new), rewrite(r, t)):
                call("paste", name=name, reply=r.choice(["I changed a few lines.\n\n```latex\n{}\n```\nDone.", "{}", "```\nx\n```\n```tex\n{}\n```"]).replace("{}", body))
            for x in (call("proposals", name=name, text=new) or {}).get("proposals", []):
                if r.random() < .7:
                    call("accept", name=name, id=x["id"], text=new, picks=[c["i"] for c in x["changes"] if r.random() < .6])
                else:
                    call("reject", name=name, id=x["id"])
            call("versions", name=name)
            call("ask", name=name, text=new, instruction="Shorten it.", focus=list(v["nodes"])[:2], how="copy")
            for src in {t, new}:
                got = call("adopt", name=name, text=src)
                if got and (got["items"] or got["links"]):
                    items = [x for x in got["items"] if r.random() < .8]
                    call("adopt_apply", name=name, text=src, items=items, links=got["links"], abstract=got["abstract"])
            call("adopt_ask", name=name, text=t, how="copy")
            sents = [s for s in re.split(r"(?<=[.。?])\s+", t[t.find("\\begin{document}") + 16:]) if 20 < len(s) < 400]
            if sents:
                items = [dict(id=f"{r.choice('QGAECHRKX')}{k}", kind=r.choice(["question", "given", "assumption", "evidence", "claim", "hypothesis", "rebuttal", "conclusion", "figure", "thing"]), quote=" ".join(r.choice(sents).split()), why="it does", cite=r.choice(["", "a1", "a, b"]), concede=r.random() < .3) for k in range(1, 9)]
                ids = [x["id"] for x in items] + list(v["nodes"])[:4]
                links = [{"from": [r.choice(ids) for _ in range(r.randrange(1, 4))], "to": r.choice(ids), "how": r.choice(["strict", "empirical", "conjecture", "attacks", "so"]), "assuming": [r.choice(ids)] if r.random() < .4 else []} for _ in range(5)]
                call("adopt_paste", name=name, reply="Here:\n```json\n" + json.dumps(dict(items=items, links=links, abstract=[dict(quote=x["text"], id=r.choice(ids + [""])) for x in v["loose"][:4]]), ensure_ascii=False, indent=1) + "\n```")
                got = call("adopt", name=name, text=t)
                if got:
                    call("adopt_apply", name=name, text=t, items=got["items"], links=got["links"], abstract=got["abstract"])
                call("poll", name=name)
                call("adopt_drop", name=name)
            call("adopt_paste", name=name, reply=r.choice(["no", "{\"items\": 3}", "{bad}"]))
            for n in v["nodes"].values():
                if n["kind"] == "figure" and n["attrs"].get("image"):
                    if not any(f.startswith(n["attrs"]["image"][0]) and f.endswith(".pdf") for f in files):
                        call("picture", name=name, image=n["attrs"]["image"][0])
            call("add_file", name=name, file=r.choice(["a b.png", "x.gif", "p.jpg"]), data=base64.b64encode(bytes(r.randrange(256) for _ in range(20))).decode())
            call("new_script", name=name, file=r.choice(["calc", "sub/run.R", "../x.py", "a.txt"]))
            call("scripts", name=name)
        call("new", name=r.choice(["Fresh", "deep/Paper two.tex", "../no", "図表", name]), title=r.choice(["", "Costs & 5% of {it}", "睡眠と記憶"]))
        call("list")
        kept = {}
        for folder, _, fs in os.walk(root):
            for f in fs:
                p = os.path.join(folder, f)
                with open(p, "rb") as h:
                    d = h.read()
                rel = os.path.relpath(p, root)
                kept[rel] = json.loads(d) if rel.startswith(".ronri") else d.hex() if b"\0" in d or not d.isascii() and rel.endswith((".png", ".jpg")) else d.decode("utf-8", "replace") if not rel.endswith("ronri.sty") else len(d)
        return json.dumps(dict(root=root, files=files, steps=steps, kept=kept))
    finally:
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    out, count, seed, sources = sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), sys.argv[5:]
    r, papers, seen = random.Random(seed), [], set()
    for s in sources:
        with open(s, encoding="utf-8") as f:
            for l in f:
                p = json.loads(l)
                key = (os.path.basename(p["path"]), p["text"] or json.dumps(p.get("files")) or p["path"])
                if key not in seen and len(key[1]) < 40000:
                    seen.add(key)
                    p.pop("want", None)
                    papers.append(p)
    r.shuffle(papers)
    papers = papers[:count]
    crashes = {}
    with ProcessPoolExecutor(5) as ex, open(out, "w", encoding="utf-8") as f:
        for x in ex.map(play, [(p, seed * 100003 + k, count <= 60) for k, p in enumerate(papers)], chunksize=4):
            f.write(x + "\n")
            for s in json.loads(x)["steps"]:
                if "crash" in s:
                    crashes.setdefault((s["call"], (s["body"].get("ops") or [{}])[0].get("op"), s["crash"][:90]), []).append(s["body"].get("ops"))
    print(len(papers), "papers")
    for k, v in sorted(crashes.items(), key=str):
        print("CRASH", len(v), k, json.dumps(v[0], ensure_ascii=False)[:200])

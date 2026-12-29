import os, sys, json, zlib
try:
    import ronri.parser as P, ronri.units as U
    sys.path.append(os.environ["RONRI_TOOLS"])
    import dump
    out = open(os.path.join(os.environ["RONRI_REC"], f"{os.getpid()}.jsonl"), "a", encoding="utf-8")
    seen, orig = set(), P.parse
    def files(path):
        base = os.path.dirname(os.path.abspath(path)); got = {}
        if not os.path.isdir(base) or base in ("/", os.path.expanduser("~")): return got
        real = os.path.realpath(base)
        for a, ds, fs in os.walk(base):
            ds[:] = [d for d in ds if not d.startswith(".")][:20]
            for f in fs:
                full = os.path.join(a, f); rel = os.path.relpath(full, base)
                if len(got) > 60 or not os.path.realpath(full).startswith(real + os.sep) or not os.path.isfile(full): continue
                data = open(full, "rb").read(300000)
                try: got[rel] = data.decode("utf-8")
                except UnicodeDecodeError: got[rel] = None
        return got
    count = [0]
    def parse(path, text=None, stack=()):
        k = None
        if not stack:
            k = zlib.crc32(repr((os.path.basename(path), text)).encode("utf-8", "surrogatepass")) if text is not None else None
            if k in seen: k = "skip"
            else:
                count[0] += 1; seen.add(k)
                if count[0] > int(os.environ.get("RONRI_MOST", 1200)) or text is not None and len(text) > 20000: k = "skip"
        fs = files(path) if not stack and k != "skip" else None
        p = orig(path, text, stack)
        p.nested = bool(stack)
        if not stack and k != "skip":
            want = {rel: d for rel, d in fs.items() if rel.rsplit(".", 1)[-1] in ("tex", "ronri", "bib", "txt", "sty") and (d is None or len(d) < 60000)}
            for rel in fs: want.setdefault(rel, None)
            c = json.dumps({"path": path, "text": text, "files": want}, ensure_ascii=True, sort_keys=True)
            if c not in seen:
                seen.add(c); out.write(json.dumps(["paper", c, dump.paper(p)]) + "\n"); out.flush()
        return p
    P.parse = parse
    import ronri.check as K
    plain_check, times, known = K.check, [0], set()
    def check(paper):
        if getattr(paper, "nested", False): return plain_check(paper)
        key = zlib.crc32(repr((os.path.basename(paper.path), paper.text)).encode("utf-8", "surrogatepass"))
        moves = bool(paper.programs) or "import" in paper.text or "\\input" in paper.text or "includegraphics" in paper.text
        times[0] += 1
        if len(paper.text) > 20000 or not moves and key in known or times[0] > (400 if moves else 4000):
            return plain_check(paper)
        known.add(key)
        fs = dump.files(paper.path) if moves else {}
        if not paper.programs:  # the content only matters where a program or another paper reads it
            fs = {k: v if k.rsplit(".", 1)[-1] in ("ronri", "tex", "sty") else None for k, v in fs.items()}
        r = plain_check(paper)
        c = json.dumps({"path": paper.path, "text": paper.text, "files": fs}, sort_keys=True)
        if c not in known:
            known.add(c); out.write(json.dumps(["check", c, dump.check(r)]) + "\n"); out.flush()
        return r
    K.check = check
    def wrap(name, show):
        f = getattr(U.Units, name)
        def g(self, *a):
            key = (name, a, tuple(self.own))
            new = not self.own and key not in seen
            try: r = f(self, *a)
            except U.UnitProblem as e:
                if new: seen.add(key); out.write(json.dumps([name, list(a), {"error": str(e), "hint": e.hint}]) + "\n")
                raise
            if new: seen.add(key); out.write(json.dumps([name, list(a), show(r)]) + "\n")
            return r
        setattr(U.Units, name, g)
    wrap("read", dump.plain); wrap("read_label", dump.plain); wrap("of_cell", dump.plain); wrap("in_prose", dump.plain)
    # what the editor does with a text: the arguments, the answer, and the files around the paper
    import ronri.revise as R, ronri.convert as V, ronri.adopt as A, ronri.edit as E, ronri.library as L
    done, deep = set(), [0]
    around = lambda path: dump.files(path) if path.startswith("/") else {}  # a bare name stands for a paper with nothing beside it
    def note(what, path, args, want, fs):
        c = json.dumps({"what": what, "path": path, "args": args, "files": fs})
        if len(c) >= 200000: out.write(json.dumps(["dropped", what, len(c)]) + "\n")
        elif c not in done:
            done.add(c); out.write(json.dumps(["direct", c, want]) + "\n"); out.flush()
    def direct(home, name, args, show=lambda r: r, fails=()):
        f = getattr(home, name)
        def g(*a, **k):
            if deep[0]: return f(*a, **k)
            path, xs = args(*a, **k)
            xs, fs = json.loads(json.dumps(xs)), around(path)
            deep[0] += 1
            try: r = f(*a, **k)
            except fails as e: note(name, path, xs, {"error": str(e)}, fs); raise
            finally: deep[0] -= 1
            note(name, path, xs, json.loads(json.dumps(show(r))), fs)
            return r
        setattr(home, name, g)
    direct(V, "to_tex", lambda p: (p.path, [p.text]))
    direct(V, "template", lambda t: ("/x/p.tex", [t]))
    # without the position, which only sorts, and with the two fields that are left out when they say nothing
    direct(A, "guess", lambda path, t: (path, [t]), lambda r: {**r, "items": [{"cite": "", "concede": False, **{k: v for k, v in x.items() if k != "at"}} for x in r["items"]]})
    direct(A, "settle", lambda path, t, got: (path, [t, got]))
    direct(A, "adopt", lambda path, t, i, l, a: (path, [t, i, l, a]), fails=A.AdoptError)
    direct(L, "cautions", lambda path, a, b: (path, [a, b]))
    direct(E, "merge", lambda a, b, k: ("/x/p.tex", [a, b, list(k)]))
    init = R.Comparison.__init__
    def compare(self, old, new):
        init(self, old, new)
        note("compare", new.paper.path, [old.paper.path, old.paper.text, new.paper.text], [self.weaker, self.unsure, self.stronger, self.verdict], {**around(old.paper.path), **around(new.paper.path)})
    R.Comparison.__init__ = compare
    apply = E.Editor.apply
    def edited(self, op):
        was, fs, o = self.text, around(self.path), json.loads(json.dumps(op))
        try: r = apply(self, op)
        except E.EditError as e: note("apply", self.path, [was, o], {"error": str(e)}, fs); raise
        note("apply", self.path, [was, o], [r, self.text], fs)
        return r
    E.Editor.apply = edited
except Exception as e:
    print("HOOK", repr(e), file=sys.stderr)

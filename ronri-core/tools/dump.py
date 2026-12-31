"""What the Python version makes of a paper, as plain JSON: the reference the Rust version is compared with."""
import dataclasses
import zlib
from fractions import Fraction


def plain(x):
    from ronri.units import Unit, Units
    if isinstance(x, Unit):
        return {"unit": str(x), "factor": x.factor, "zero": x.zero, "dims": {k: str(v) for k, v in sorted(x.dims.items())}}
    if isinstance(x, Units):
        return {"own": {k: [f, {a: str(b) for a, b in sorted(d.items())}] for k, (f, d) in x.own.items()}, "names": dict(x.names)}
    if dataclasses.is_dataclass(x):
        return {f.name: plain(getattr(x, f.name)) for f in dataclasses.fields(x)}
    if isinstance(x, dict):
        return [[plain(k), plain(v)] for k, v in x.items()]
    if isinstance(x, (set, frozenset)):
        return sorted(x)
    if isinstance(x, (list, tuple)):
        return [plain(y) for y in x]
    if isinstance(x, Fraction):
        return str(x)
    return x


def paper(p):
    out = plain(p)
    del out["source"]
    out["text"] = [len(p.text), zlib.crc32(p.text.encode("utf-8", "surrogatepass"))]
    return out


def check(r):
    """The result of the checker."""
    truth = lambda ts: {i: {"value": t.value, "basis": t.basis, "note": t.note, "grounds": [[k, sorted(v)] for k, v in sorted(t.grounds.items())]} for i, t in ts.items()}
    short = lambda x: x and [x.premises, x.target, x.strength, x.line, x.via]
    return plain({
        "diags": r.diags, "nodes": list(r.nodes), "rules": r.rules, "grades": r.grades, "chosen": r.chosen, "cycles": r.cycles,
        "rebuttals": r.open_rebuttals, "conceded": r.conceded, "direct": truth(r.direct), "truth": truth(r.truth),
        "states": {i: [s.status, s.note] for i, s in r.states.items()}, "extern": r.paper.extern,
        "why": [[i, g, short(rule), src] for (i, g), (rule, src) in r.why.items()],
        "text": [r.rests(i) for i in r.nodes],
        "overview": r.overview(),
    }) + [[k, v] for k, v in more(r).items()]


def more(r):
    """The story, the numbers, the map with less on it, and what falls with a statement."""
    from ronri import digits, levels, story, whatif

    def said(f, *a):
        try:
            return f(r, *a)
        except ValueError as e:
            return str(e)
    ids = list(r.nodes)
    small, few = len(ids) <= 40, list(dict.fromkeys(ids[k] for k in (0, len(ids) // 2, len(ids) - 1))) if ids else []
    maps = [said(levels.chart, k, ids[::3] + ["§0", "§1", "§4"]) for k in (1, 2, 3)]
    return {
        "story": story.as_data(r, lambda i: i), "numbers": digits.listing(r),
        "levels": maps, "boxes": [list(m["boxes"]) for m in maps if isinstance(m, dict)],
        "aside": [said(whatif.aside, x) for x in few] if small else [], "aside_all": whatif.all_aside(r) if small else [],
    }


def files(path, most=100_000):
    """What lies around a paper, with the records of its programs, so that it can be read again without the disk."""
    import os
    base, got = os.path.dirname(os.path.abspath(path)), {}
    if not os.path.isdir(base) or base in ("/", os.path.expanduser("~")):
        return got
    for a, ds, fs in os.walk(base):
        ds[:] = sorted(d for d in ds if not d.startswith(".") or d == ".ronri")[:20]
        for f in fs:
            full = os.path.join(a, f)
            if len(got) < 60 and os.path.isfile(full) and not os.path.islink(full):
                with open(full, "rb") as h:
                    data = h.read(most + 1)
                try:
                    got[os.path.relpath(full, base)] = data.decode("utf-8") if len(data) <= most else None
                except UnicodeDecodeError:
                    got[os.path.relpath(full, base)] = {"hex": data.hex()} if len(data) < 20000 else None
    return got

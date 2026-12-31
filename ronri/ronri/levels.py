"""The argument map at four levels: one sentence, the story, the claims, everything.

What a level hides is merged, never dropped: an arrow through hidden boxes has the strength and the assumptions
that the full calculation gives, and trouble in a hidden box is shown on the box or the arrow that contains it."""
from __future__ import annotations

from types import SimpleNamespace
from typing import Callable, Dict, FrozenSet, List, Optional, Set, Tuple

from .check import add_grade
from .model import EMPIRICAL, STRICT
from .story import target as tied_to

SHOW = ("claim", "hypothesis", "rebuttal", "conclusion", "question", "formula")
WIDE, SLIM, GAP, STEP, MANY, APART = 360, 208, 46, 60, 400, 6
Way = Tuple[Tuple[str, Tuple[str, ...]], ...]  # visible premises, each with the assumptions that are discharged on the way


def beginning(result, n) -> list:
    """What a statement holds by itself, as in the full calculation."""
    if n.imported is not None:
        return list(n.imported)
    if n.kind == "given" or n.kind == "equation" and result.starts(n):
        return [(n.strength or STRICT, frozenset())]
    if n.kind in ("figure", "table", "evidence", "code") and result.starts(n):
        return [(n.strength or EMPIRICAL, frozenset())]
    return [(STRICT, frozenset({n.id}))] if n.kind == "assume" else []


def fold(result, visible) -> Optional[Dict[str, Dict[Way, list]]]:
    """For every statement the ways it follows from visible ones: strength and assumptions of all that is hidden on the way.

    A hidden statement that nothing supports carries the mark !id, so that the way is drawn but never counted.
    None if there are too many ways to tell apart."""
    limits = {i: frozenset(f"¬{x}" for x in xs) for i, xs in result.conceded.items()}
    ways: Dict[str, Dict[Way, list]] = {i: {} for i in result.nodes}

    def put(i: str, way: Way, s: int, h: FrozenSet[str]) -> bool:
        return add_grade(ways[i].setdefault(way, []), (s, h | limits.get(i, frozenset())))

    def join(a: Way, b: Way) -> Way:
        return tuple(sorted(set(a) | set(b)))

    def settle() -> bool:
        changed = True
        while changed:
            changed = False
            for r in result.rules:
                sofar = [((), r.strength, frozenset({f"?{r.target}"}) if r.hole else frozenset())]
                for p in r.premises:
                    more = [(((p, ()),), STRICT, frozenset())] if p in visible else [(w, s, h) for w, gs in ways[p].items() for s, h in gs]
                    if len(sofar) * len(more) > MANY * 10:
                        return False
                    sofar = list(dict.fromkeys((join(w, w2), min(s, s2), h | h2) for w, s, h in sofar for w2, s2, h2 in more))
                    if len(sofar) > MANY:
                        return False
                off = set(r.discharge)
                for w, s, h in sofar:
                    changed |= put(r.target, tuple(sorted({(x, tuple(sorted(set(d) | off))) for x, d in w})), s, h - off)
            if any(len(w) > MANY for w in ways.values()):
                return False
        return True

    for n in result.nodes.values():
        for s, h in beginning(result, n):
            put(n.id, (), s, h)
    if not settle():
        return None
    ruled = {r.target for r in result.rules}
    for last in (False, True):  # first what has no support at all, then what only supports itself
        dead = [i for i in result.nodes if i not in visible and not ways[i] and (last or i not in ruled)]
        for i in dead:
            put(i, (), STRICT, frozenset({f"!{i}"}))
        if dead and not settle():
            return None
    return ways


def recompute(result, visible, ways) -> Dict[str, list]:
    """The grades of the visible statements from the merged arrows alone. They have to be those of the full calculation."""
    got: Dict[str, list] = {i: [] for i in visible}
    limits = {i: frozenset(f"¬{x}" for x in xs) for i, xs in result.conceded.items()}
    changed = True
    while changed:
        changed = False
        for i in visible:
            for way, grades in ways[i].items():
                sofar = [(s, h) for s, h in grades if not any(a[0] == "!" for a in h)]
                for x, off in way:
                    sofar = [(min(s, a), h | (b - set(off))) for s, h in sofar for a, b in got[x]]
                for s, h in sofar:
                    changed |= add_grade(got[i], (s, h | limits.get(i, frozenset())))
    return got


def trouble(result) -> Dict[str, dict]:
    """The statements that must not look fine from above."""
    out: Dict[str, dict] = {}
    for d in result.errors:
        for i in d.nodes:
            if i in result.nodes:
                out.setdefault(i, dict(id=i, what="error", text=d.msg))
    for n in result.nodes.values():
        value = result.truth[n.id].value if n.id in result.truth else ""
        if n.id in result.open_rebuttals:
            out.setdefault(n.id, dict(id=n.id, what="rebuttal", text=f"{n.id} is not answered"))
        elif value == "false" and n.kind not in ("hypothesis", "rebuttal", "question", "formula"):
            out.setdefault(n.id, dict(id=n.id, what="false", text=f"{n.id} is false"))
        elif value == "unknown" and n.kind not in ("rebuttal", "question", "formula"):
            out.setdefault(n.id, dict(id=n.id, what="undecided", text=f"{n.id} is undecided"))
    return out


class Chart:
    def __init__(self, result, level: int, opened=(), room: Callable[[str], int] = lambda i: 0):
        self.result, self.level, self.opened, self.room = result, level, set(opened), room
        self.nodes, self.order = result.nodes, {i: k for k, i in enumerate(result.nodes)}
        self.tale = result.paper.story
        self.trouble = trouble(result)
        self.rests: Dict[str, List[str]] = {i: [] for i in self.nodes}   # by inference
        self.behind: Dict[str, List[str]] = {i: [] for i in self.nodes}  # and by attacks, answers and formulas
        for r in result.rules:
            self.rests[r.target] += r.premises
        for i in self.nodes:
            self.behind[i] += self.rests[i]
        for a in result.paper.attacks:
            if a.src in self.nodes and a.dst in self.nodes:
                self.behind[a.dst].append(a.src)
        for k in self.nodes.values():
            for q in k.attrs.get("answers", []):
                if q in self.nodes:
                    self.behind[q].append(k.id)
        for name, f in result.paper.formulas.items():
            if name in self.nodes:
                self.behind[name] += [p for p in map(result.name, f[1:]) if p in self.nodes]
        self.ahead: Dict[str, List[str]] = {i: [] for i in self.nodes}
        for i, xs in self.behind.items():
            for x in xs:
                self.ahead[x].append(i)
        beats = self.tale.beats if self.tale else []
        self.ties = [self.tied(b) for b in beats]
        if level == 1:
            self.visible = {n.id for n in self.nodes.values() if n.kind in ("question", "conclusion")}
        elif level == 2:
            self.visible = {i for t in self.ties for i in t} | {n.id for n in self.nodes.values() if n.kind == "conclusion"}
        else:
            self.visible = {n.id for n in self.nodes.values() if level > 3 or n.kind in SHOW}
        self.base = set(self.visible)
        if level == 3:
            for i in [i for i in self.nodes if i in self.opened and i in self.base]:
                self.visible |= self.inside(i, self.base)

    def tied(self, beat) -> List[str]:
        out = []
        for x in beat.ties:
            neg, i = tied_to(x)
            name = self.result.name(("not", i)) if neg else i
            i = name if name in self.nodes else i
            if i in self.nodes and i not in out:
                out.append(i)
        return out

    def walk(self, i: str, links: Dict[str, List[str]], stop) -> Set[str]:
        """Everything that leads to i without passing one of these."""
        seen, todo = set(), [i]
        while todo:
            for x in links[todo.pop()]:
                if x not in seen and x not in stop and x != i:
                    seen.add(x)
                    todo.append(x)
        return seen

    def inside(self, i: str, stop=None) -> Set[str]:
        return self.walk(i, self.behind, self.visible if stop is None else stop)

    def marks(self, ids) -> List[dict]:
        return [self.trouble[i] for i in sorted(ids, key=self.order.get) if i in self.trouble]

    # ---- arrows ----
    def merged(self) -> List[dict]:
        """One arrow for every set of visible premises, with what the full calculation gives for all that it hides."""
        result, ways, out = self.result, fold(self.result, self.visible), []
        plain = {}
        for k, r in enumerate(result.rules):
            if all(p in self.visible for p in r.premises):
                plain.setdefault((frozenset(r.premises), r.target), []).append(k)
        for y in sorted(self.visible, key=self.order.get):
            hidden = self.walk(y, self.rests, self.visible)
            front = {x for h in hidden | {y} for x in self.rests[h] if x in self.visible and x != y}
            if not front:
                continue
            found: Dict[Tuple[str, ...], dict] = {}
            for way, grades in (ways[y] if ways is not None else {}).items():
                ids = tuple(sorted({x for x, _ in way}, key=self.order.get))
                if not ids or y in ids:
                    continue
                for s, h in grades:
                    broken = any(a[0] == "!" for a in h)
                    new = dict(premises=list(ids), target=y, strength=s, hole=any(a[0] == "?" for a in h), broken=broken, together=False,
                               assumptions=sorted(a for a in h if a[0] not in "?!"), discharge=sorted({a for _, d in way for a in d}))
                    old = found.get(ids)
                    rank = lambda m: (m["broken"], m["hole"], -m["strength"], len(m["assumptions"]))
                    if old is None or rank(new) < rank(old):
                        found[ids] = new
            if ways is None or len(found) > APART:
                grade = result.chosen.get(y)
                found = {(): dict(premises=sorted(front, key=self.order.get), target=y, strength=grade[0] if grade else min(r.strength for r in result.rules if r.target == y), hole=False,
                                  broken=not grade, together=True, assumptions=[], discharge=[])}
            for m in found.values():
                same = [k for k in plain.get((frozenset(m["premises"]), y), []) if result.rules[k].strength == m["strength"]]
                m["rule"] = same[0] if same and not m["together"] else None
                passed = {h for h in hidden if self.walk(h, self.rests, self.visible) | set(self.rests[h]) and any(x in m["premises"] for g in self.walk(h, self.rests, self.visible) | {h} for x in self.rests[g])}
                m["through"] = [] if m["rule"] is not None else sorted(passed, key=self.order.get)
                m["with"] = [] if m["rule"] is not None else sorted((hidden - passed), key=self.order.get)
                m["marks"] = self.marks(m["through"])
                out.append(m)
        return out

    def attacks(self) -> List[Tuple[str, str, int]]:
        out: Dict[Tuple[str, str], int] = {}
        for a in self.result.paper.attacks:
            if a.src not in self.nodes or a.dst not in self.nodes:
                continue
            up = [a.src] if a.src in self.visible else sorted({x for h in self.walk(a.src, self.rests, self.visible) | {a.src} for x in self.rests[h] if x in self.visible}, key=self.order.get)
            down = [a.dst] if a.dst in self.visible else self.reached(a.dst)
            for s in up:
                for d in down:
                    if s != d:
                        out.setdefault((s, d), a.line)
        return [(s, d, line) for (s, d), line in out.items()]

    def reached(self, i: str, links=None) -> List[str]:
        """The visible statements that something hidden leads to first."""
        links = links or self.ahead
        return sorted({x for h in self.walk(i, links, self.visible) | {i} for x in links[h] if x in self.visible}, key=self.order.get)

    # ---- the whole ----
    def draw(self) -> dict:
        arrows = self.merged()
        passed = {m["target"]: set() for m in arrows}
        for m in arrows:
            passed[m["target"]] |= set(m["through"])
        got = self.claims(arrows, passed) if self.level == 3 else self.column(arrows, passed)
        known = set()
        for i in self.visible:
            known |= self.inside(i)
        home = {}
        for i in self.nodes:
            boxes = self.boxes_of(i) if i in self.visible else [b for x in self.reached(i) or self.reached(i, self.behind) for b in self.boxes_of(x)]
            home[i] = [i] if i in got["boxes"] else [b for b in dict.fromkeys(boxes) if b in got["boxes"]]
        got.update(level=self.level, merged=arrows, home=home, marks=self.marks(i for i in self.nodes if i not in self.visible and i not in known), together=any(m["together"] for m in arrows))
        return got

    def boxes_of(self, i: str) -> List[str]:
        if self.level != 2:
            return [i]
        return [f"§{k + 1}" for k, t in enumerate(self.ties) if i in t] or [i]

    def height(self, text: str, per_line: int, more: int = 0) -> int:
        from .graph import LINE, room
        return 46 + LINE * min(4, max(1, -(-room(text) // per_line) + ("$" in text))) + more

    def claims(self, arrows: List[dict], passed: Dict[str, Set[str]]) -> dict:
        from .graph import layout
        result, nodes = self.result, {i: n for i, n in self.nodes.items() if i in self.visible}
        rules = [SimpleNamespace(premises=m["premises"], target=m["target"], strength=m["strength"], discharge=m["discharge"], when=m["rule"] is not None and result.rules[m["rule"]].when,
                                 via=result.rules[m["rule"]].via if m["rule"] is not None else None, number=k) for k, m in enumerate(arrows)]
        attacks = [SimpleNamespace(src=s, dst=d, line=line) for s, d, line in self.attacks()]
        loops = [c for c in result.cycles if all(i in self.visible for i in c)]
        view = SimpleNamespace(nodes=nodes, rules=rules, cycles=loops, open_rebuttals=result.open_rebuttals, name=result.name, opposite=lambda i: (lambda x: x if x in nodes else None)(result.opposite(i)),
                               paper=SimpleNamespace(attacks=attacks, formulas=result.paper.formulas))
        shown = {i: [q for q in n.attrs.get("answers", []) if q in nodes] for i, n in nodes.items()}
        pos, edges, width, height = layout(view, extra=self.room, answers=shown)
        boxes = {}
        for i, (x, y, h) in pos.items():
            inner = self.inside(i, self.base) if i in self.base else set()
            boxes[i] = dict(id=i, kind=self.nodes[i].kind, x=x, y=y, w=SLIM, h=h, holds=len(inner), open=i in self.opened and bool(inner), marks=self.marks(self.inside(i) - passed.get(i, set())))
        return dict(boxes=boxes, edges=[self.told(e, arrows) for e in edges], width=width, height=height)

    @staticmethod
    def told(e: dict, arrows: List[dict]) -> dict:
        """An arrow that hides nothing is the inference itself."""
        k = e.pop("rule", None)
        if k is not None:
            m = arrows[k]
            e.update(dict(rule=m["rule"]) if m["rule"] is not None else dict(merged=k), broken=m["broken"])
            e["bad"] = e["bad"] or any(x["what"] == "error" for x in m["marks"])
        return e

    # ---- the two upper levels: one below the other, in order ----
    def parts(self, box: str, top: bool) -> List[str]:
        """What is inside a box, one level down."""
        if box[0] == "§":
            k = box[1:]
            return self.ties[int(k) - 1] if k.isdigit() and int(k) else []
        kind = self.nodes[box].kind
        if top and self.level == 1 and self.tale and self.tale.beats:
            below = self.walk(box, self.rests, ()) | {box}
            return [f"§{k + 1}" for k, t in enumerate(self.ties) if any(i in below for i in t)]
        if kind == "question":
            return []
        shown = {i for i, n in self.nodes.items() if n.kind in SHOW}
        inner = self.walk(box, self.behind, shown)
        front = {x for h in inner | {box} for x in self.rests[h] if x in shown and x != box} if top else set()
        return sorted(front or inner, key=self.order.get)

    def box(self, i: str, top: bool, passed) -> dict:
        wide = WIDE if top else SLIM
        if i[0] != "§":
            n = self.nodes[i]
            return dict(id=i, kind=n.kind, w=wide, h=32 if n.kind == "formula" else self.height(n.text, 45 if top else 25, self.room(i)), marks=self.marks(self.inside(i) - passed.get(i, set())) if top else self.marks(self.walk(i, self.behind, {x for x, m in self.nodes.items() if m.kind in SHOW})),
                        outside=top and self.level == 2)
        k = i[1:]
        if k == "t":
            return dict(id=i, kind="title", text=self.result.paper.meta.get("title", ""), w=WIDE, h=self.height(self.result.paper.meta.get("title", ""), 45), marks=[], outside=False)
        beat = self.tale.beats[int(k) - 1] if int(k) else self.tale.one
        ties = self.tied(beat)
        grades = [self.result.chosen[x] for x in ties if x in self.result.chosen]
        own = set(ties)
        if int(k) and self.level == 2:
            for x in ties:
                own |= self.inside(x) - passed.get(x, set())
        grade = None
        if grades and len(grades) == len([x for x in ties if self.nodes[x].kind not in ("question", "rebuttal")]):
            both = set().union(*(h for _, h in grades))
            grade = dict(strength=min(s for s, _ in grades), hole=any(a[0] == "?" for a in both), assumptions=sorted(a for a in both if a[0] != "?"))
        return dict(id=i, kind="beat", number=int(k), text=beat.text, line=beat.line, ties=ties, grade=grade, w=wide, h=self.height(beat.text, 45 if top else 25, 26 if grade and grade["assumptions"] else 0), marks=self.marks(own), outside=False)

    def column(self, arrows: List[dict], passed: Dict[str, Set[str]]) -> dict:
        first = ["§0"] if self.tale and self.tale.one else []
        if self.level == 1:
            row = (["§t"] if self.result.paper.meta.get("title") else []) + first
            asked = [n.id for n in self.nodes.values() if n.kind == "question"]
            ends = [n for n in self.nodes.values() if n.kind == "conclusion"]
            for q in asked:
                row += [q] + [k.id for k in ends if q in k.attrs.get("answers", []) and k.id not in row]
            row += [k.id for k in ends if k.id not in row]
        else:
            told = {i for t in self.ties for i in t}
            row = [f"§{k + 1}" for k in range(len(self.ties))] + [n.id for n in self.nodes.values() if n.kind == "conclusion" and n.id not in told]
        links = self.between(arrows, row)
        at = {b: k for k, b in enumerate(row)}
        far = max([1] + [abs(at[a] - at[l["b"]]) for l in links for a in l["from"]])
        left = 40 + 26 + 15 * min(far, 8) + (24 if any(len(l["from"]) > 1 for l in links) else 0)
        boxes: Dict[str, dict] = {}
        held: List[Tuple[str, str]] = []
        right = [0.0]

        def place(i: str, x: float, y: float, top: bool, above: tuple) -> float:
            b = self.box(i, top, passed)
            parts = [p for p in self.parts(i, top) if p not in above]
            b.update(x=x + b["w"] / 2, y=y, holds=len(parts), open=i in self.opened and bool(parts))
            boxes[i] = b
            right[0] = max(right[0], x + b["w"])
            down = y
            if b["open"]:
                for p in parts:
                    held.append((p, i))
                    if p not in boxes and p not in at:
                        down = place(p, x + b["w"] + STEP, down, False, above + (i,)) + 16
            return max(y + b["h"], down - 16)

        y = 40.0
        for i in row:
            y = place(i, left, y, True, ()) + GAP
        edges = []
        for p, i in held:
            a, b = boxes[p], boxes[i]
            x1, y1, x2, y2 = a["x"] - a["w"] / 2, a["y"] + min(a["h"] / 2, 24), b["x"] + b["w"] / 2, b["y"] + min(b["h"] / 2, 24)
            m = (x1 + x2) / 2
            edges.append(dict(a=p, b=i, d=f"M{x1:.1f},{y1:.1f} C{m:.1f},{y1:.1f} {m:.1f},{y2:.1f} {x2:.1f},{y2:.1f}", cls="member", bad=False, arrow=False))
        into: Dict[str, int] = {}
        for l in links:
            into[l["b"]] = into.get(l["b"], 0) + 1
        seen: Dict[str, int] = {}
        for l in links:
            j, b = l["b"], boxes[l["b"]]
            k = seen[j] = seen.get(j, 0) + 1
            spot, more = b["y"] + b["h"] * k / (into[j] + 1), {x: l[x] for x in ("rule", "merged", "broken", "line") if x in l}
            joint = len(l["from"]) > 1
            end = left - 24 if joint else left
            for i in l["from"]:
                a, gap = boxes[i], at[j] - at[i]
                if abs(gap) == 1 and not joint and not a["open"] and not b["open"]:
                    x = a["x"] + (60 if l["cls"] in ("attack", "answers") else 0)
                    y1, y2 = (a["y"] + a["h"], b["y"]) if gap > 0 else (a["y"], b["y"] + b["h"])
                    d = f"M{x:.1f},{y1:.1f} L{x:.1f},{y2:.1f}"
                else:
                    y1, out = a["y"] + a["h"] * (.7 if gap > 0 else .3), left - 26 - 15 * min(abs(gap), 8) - (24 if joint else 0)
                    d = f"M{left:.1f},{y1:.1f} C{out:.1f},{y1:.1f} {out:.1f},{spot:.1f} {end:.1f},{spot:.1f}"
                edges.append(dict(a=i, b=j, d=d, cls=l["cls"], bad=l["bad"], arrow=not joint, **more))
            if joint:
                edges.append(dict(a="", b=j, all=l["from"], d=f"M{end:.1f},{spot:.1f} L{left:.1f},{spot:.1f}", cls=l["cls"], bad=l["bad"], arrow=True, dot=[end, spot], **more))
        return dict(boxes=boxes, edges=edges, width=right[0] + 40, height=y - GAP + 40)

    def between(self, arrows: List[dict], row: List[str]) -> List[dict]:
        """The arrows of the statements, drawn between the boxes that tell them."""
        at = {b: k for k, b in enumerate(row)}

        def near(i: str, j: str) -> Optional[str]:
            """The box that told i last before j."""
            have = [b for b in self.boxes_of(i) if b in at]
            return None if j in have or not have else max((b for b in have if at[b] < at[j]), key=at.get, default=min(have, key=at.get))

        out: List[dict] = []
        found: Dict[tuple, dict] = {}
        for k, m in enumerate(arrows):
            for j in self.boxes_of(m["target"]):
                src = sorted({b for b in (near(p, j) for p in m["premises"]) if b}, key=at.get)
                if j not in at or not src:
                    continue
                new = dict(b=j, cls={3: "strict", 2: "empirical", 1: "conjecture"}[m["strength"]], bad=any(x["what"] == "error" for x in m["marks"]), broken=m["broken"], **({"from": src}))
                new.update(dict(rule=m["rule"]) if m["rule"] is not None and self.level != 2 else dict(merged=k))
                old = found.get((tuple(src), j))
                if old is None:
                    found[(tuple(src), j)] = new
                    out.append(new)
                elif (new["broken"], -m["strength"]) < (old["broken"], -{"strict": 3, "empirical": 2, "conjecture": 1}[old["cls"]]):
                    old.pop("rule", None)
                    old.pop("merged", None)
                    old.update(new)
        for s, d, line in self.attacks():
            for j in self.boxes_of(d):
                i = near(s, j)
                if i and j in at:
                    out.append(dict(b=j, cls="attack", bad=s in self.result.open_rebuttals, line=line, **({"from": [i]})))
        for k in self.nodes.values():
            for q in k.attrs.get("answers", []) if k.kind == "conclusion" else ():
                for j in self.boxes_of(q) if q in self.visible else ():
                    i = near(k.id, j)
                    if i and j in at and not any(o["cls"] == "answers" and o["from"] == [i] and o["b"] == j for o in out):
                        out.append(dict(b=j, cls="answers", bad=False, **({"from": [i]})))
        return out


def chart(result, level: int, opened=(), room: Callable[[str], int] = lambda i: 0) -> dict:
    """The map at one level: 1 one sentence, 2 the story, 3 the claims. The fourth is the whole map."""
    if level not in (1, 2, 3) or level == 2 and not (result.paper.story and result.paper.story.beats):
        raise ValueError("this paper has no story yet" if level == 2 else "there is no such level")
    return Chart(result, level, opened, room).draw()

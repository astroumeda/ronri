"""The argument map: support on top, conclusions at the bottom."""
from __future__ import annotations

import html
import json
import re
from collections import defaultdict
from typing import Dict, List, Tuple

from .check import Result, grade_text
from .cli import explain
from .model import KINDS

W, GAPX, GAPY, LINE, PER_LINE = 208, 28, 74, 19, 25


def layout(result: Result, extra=lambda nid: 0, per_line: int = PER_LINE) -> Tuple[Dict[str, Tuple[float, float, float]], List[dict], float, float]:
    nodes = result.nodes
    links: List[Tuple[str, str, str]] = []  # (upper, lower, kind)
    for r in result.rules:
        links += [(p, r.target, "support") for p in r.premises]
    lines = {(a.dst, a.src): a.line for a in result.paper.attacks}
    links += [(a.dst, a.src, "attack") for a in result.paper.attacks]  # a rebuttal sits below what it attacks
    joined = {(a, b) for a, b, _ in links} | {(b, a) for a, b, _ in links}
    for name, f in result.paper.formulas.items():  # a formula hangs together with the statements it is about
        for part in map(result.name, f[1:]) if name in nodes else ():
            if part in nodes and (part, name) not in joined and (f[0] == "not" or result.opposite(part) is None or (result.opposite(part), name) not in joined and not any(name in r.premises and result.opposite(part) in r.premises for r in result.rules)):
                links.append((part, name, "member"))
    links += [(k.id, q, "answers") for k in nodes.values() for q in k.attrs.get("answers", [])]

    # levels, leaving out the edges that close a circle
    down: Dict[str, List[str]] = defaultdict(list)
    for a, b, _ in links:
        down[a].append(b)
    state, back, post = {}, set(), []
    for root in nodes:
        if root in state:
            continue
        state[root] = 1
        work = [(root, iter(down[root]))]
        while work:
            v, it = work[-1]
            for w in it:
                if state.get(w) == 1:
                    back.add((v, w))
                elif w not in state:
                    state[w] = 1
                    work.append((w, iter(down[w])))
                    break
            else:
                state[v] = 2
                post.append(v)
                work.pop()
    dag = [(a, b) for a, b, _ in links if (a, b) not in back]
    level = {n: 0 for n in nodes}
    for v in reversed(post):
        for a, b in dag:
            if a == v:
                level[b] = max(level[b], level[a] + 1)
    for v in post:  # pull support down to just above where it is used
        below = [level[b] for a, b in dag if a == v]
        if below and not any(b == v for _, b in dag):
            level[v] = min(below) - 1

    # edges that span levels get waypoints so that they do not cross boxes
    layers: List[List[str]] = [[] for _ in range(max(level.values(), default=0) + 1)]
    linked = {n for a, b, _ in links for n in (a, b)}
    for n in nodes:
        if n in linked:
            layers[level[n]].append(n)
    loose = [n for n in nodes if n not in linked]  # unconnected boxes go below the map
    chains: Dict[Tuple[str, str], List[str]] = {}
    near: Dict[str, List[str]] = defaultdict(list)
    for a, b in dict.fromkeys(dag):
        chain = [a]
        for lv in range(level[a] + 1, level[b]):
            d = f"|{a}|{b}|{lv}"
            layers[lv].append(d)
            chain.append(d)
        chain.append(b)
        chains[(a, b)] = chain
        for x, y in zip(chain, chain[1:]):
            near[x].append(y)
            near[y].append(x)
    width = lambda n: 24 if n[0] == "|" else W
    where = {n: i for layer in layers for i, n in enumerate(layer)}
    for sweep in range(24):
        for lv in (range(len(layers)) if sweep % 2 == 0 else reversed(range(len(layers)))):
            other = {n for k in ([lv - 1] if sweep % 2 == 0 else [lv + 1]) if 0 <= k < len(layers) for n in layers[k]}
            key = {}
            for n in layers[lv]:
                pos = [where[m] / max(1, len(other)) for m in near[n] if m in other]
                key[n] = sum(pos) / len(pos) if pos else where[n] / max(1, len(layers[lv]))
            layers[lv].sort(key=key.get)
            where.update({n: i for i, n in enumerate(layers[lv])})
    x: Dict[str, float] = {}
    for layer in layers:
        total = sum(width(n) + GAPX for n in layer)
        cur = -total / 2
        for n in layer:
            x[n] = cur + width(n) / 2
            cur += width(n) + GAPX
    for sweep in range(30):
        for layer in (layers if sweep % 2 else layers[::-1]):
            want = [sum(x[m] for m in near[n]) / len(near[n]) if near[n] else x[n] for n in layer]
            left, right = [], []
            for i, n in enumerate(layer):
                lo = left[-1] + (width(layer[i - 1]) + width(n)) / 2 + GAPX if left else want[i]
                left.append(max(want[i], lo))
            for i in reversed(range(len(layer))):
                hi = right[-1] - (width(layer[i + 1]) + width(layer[i])) / 2 - GAPX if right else want[i]
                right.append(min(want[i], hi))
            for i, n in enumerate(layer):
                x[n] = (left[i] + right[::-1][i]) / 2
    shift = min((x[n] - width(n) / 2 for n in x), default=0) - 40
    room = lambda t: sum(2 if ord(c) > 0x2E80 else 1 for c in re.sub(r"\\[a-zA-Z]+", "x", re.sub(r"[${}]", "", t)))
    box = lambda n: 32 if nodes[n].kind == "formula" else 46 + LINE * min(4, -(-room(nodes[n].text) // per_line) + ("$" in nodes[n].text)) + extra(n)
    pos, y = {}, 40.0
    for layer in layers:
        h = {n: box(n) for n in layer if n[0] != "|"}
        tall = max(h.values(), default=40)
        for n in layer:
            pos[n] = (x[n] - shift, y, h.get(n, tall))
        y += tall + GAPY
    for i in range(0, len(loose), 4):
        for j, n in enumerate(loose[i:i + 4]):
            pos[n] = (40 + W / 2 + j * (W + GAPX), y, box(n))
        y += max(box(n) for n in loose[i:i + 4]) + GAPX
    right_edge = max((pos[n][0] + width(n) / 2 for n in pos), default=0) + 40

    def curve(points):
        d = f"M{points[0][0]:.1f},{points[0][1]:.1f}"
        for (x1, y1), (x2, y2) in zip(points, points[1:]):
            m = (y1 + y2) / 2
            d += f" C{x1:.1f},{m:.1f} {x2:.1f},{m:.1f} {x2:.1f},{y2:.1f}"
        return d

    def track(a, b, end=None, spread=0.0):
        """From the bottom of a to the top of b, or to the joint."""
        chain = chains[(a, b)]
        pts = [(pos[a][0], pos[a][1] + pos[a][2])]
        for c in chain[1:-1]:
            pts += [(pos[c][0], pos[c][1]), (pos[c][0], pos[c][1] + pos[c][2])]
        return pts + [end or (pos[b][0] + spread, pos[b][1])]

    def around(a, b):
        """An edge that closes a circle goes back around the right side."""
        (ax, ay, ah), (bx, by, bh) = pos[a], pos[b]
        x1, x2 = ax + W / 2, bx + W / 2
        out = max(x1, x2) + 46
        return f"M{x1:.1f},{ay + ah / 2:.1f} C{out:.1f},{ay + ah / 2:.1f} {out:.1f},{by + bh / 2:.1f} {x2:.1f},{by + bh / 2:.1f}"

    loops = {(p, path[(i + 1) % len(path)]) for path in result.cycles for i, p in enumerate(path)}
    edges: List[dict] = []
    into: Dict[str, List] = defaultdict(list)
    for r in result.rules:
        if r.premises:
            into[r.target].append(r)
    for target, rules in into.items():
        named = sum(bool(r.via and r.via not in ("declared", "gate", "part") or r.when or r.discharge) for r in rules) > 1
        step = min(96, 190 / (len(rules) - 1)) if named else 34  # room for their labels
        for i, r in enumerate(rules):
            spread = (i - (len(rules) - 1) / 2) * step
            rid = result.rules.index(r)
            forward = [p for p in r.premises if (p, target) not in back]
            joint = len(forward) > 1
            jx, jy = pos[target][0] + spread, pos[target][1] - 24
            for p in r.premises:
                bad = (p, target) in loops
                kind = {3: "strict", 2: "empirical", 1: "conjecture"}[r.strength]
                if p not in forward:
                    edges.append(dict(a=p, b=target, d=around(p, target), cls=kind, bad=bad, arrow=True, rule=rid))
                else:
                    pts = track(p, target, (jx, jy) if joint else None, spread)
                    edges.append(dict(a=p, b=target, d=curve(pts), cls=kind, bad=bad, arrow=not joint, rule=rid))
            if joint:
                edges.append(dict(a="", b=target, all=forward, d=f"M{jx:.1f},{jy:.1f} L{jx:.1f},{pos[target][1]:.1f}",
                                  cls=kind, bad=False, arrow=True, dot=[jx, jy], rule=rid))
    for a, b, kind in links:
        if kind == "support":
            continue
        if (a, b) in back:
            d = around(a, b)
        else:
            pts = track(a, b)
            if kind == "attack":  # keep clear of the support arrows
                pts = [(px + 44, py) if k in (0, len(pts) - 1) else (px, py) for k, (px, py) in enumerate(pts)]
            d = curve(pts[::-1] if kind == "attack" else pts)
        src, dst = (b, a) if kind == "attack" else (a, b)
        live = kind == "attack" and src in result.open_rebuttals
        edges.append(dict(a=src, b=dst, d=d, cls=kind, bad=live, arrow=kind != "member", line=lines.get((a, b))))
    return {n: pos[n] for n in nodes}, edges, right_edge, y


CSS = """
:root{--bg:#f7f8f7;--panel:#fff;--ink:#1d2522;--sub:#5c6863;--line:#d5dbd8;--edge:#6d7a75;--bad:#c2331f;--badbg:#fdeeeb;--accent:#1f6b57;
--question:#6a4c9c;--given:#5c6863;--assume:#a86a00;--evidence:#1f6fa8;--claim:#1f6b57;--rebuttal:#b0416a;--conclusion:#1d2522;--figure:#1f6fa8;--table:#1f6fa8;--equation:#5c6863;--code:#5b6600;--hypothesis:#0b7d8a;--formula:#5c6863}
@media(prefers-color-scheme:dark){:root{--bg:#141917;--panel:#1d2421;--ink:#e6ece9;--sub:#9aa7a1;--line:#35403b;--edge:#84928c;--bad:#ff8069;--badbg:#3a201b;--accent:#6fcbb0;
--question:#b79be6;--given:#9aa7a1;--assume:#e2a94a;--evidence:#76b7e6;--claim:#6fcbb0;--rebuttal:#ec8fb1;--conclusion:#e6ece9;--figure:#76b7e6;--table:#76b7e6;--equation:#9aa7a1;--code:#bccb5a;--hypothesis:#5fc7d2;--formula:#9aa7a1}}
*{box-sizing:border-box}body{margin:0;height:100vh;display:grid;grid-template:auto 1fr/1fr 340px;background:var(--bg);color:var(--ink);font:14px/1.6 "Hiragino Sans","Noto Sans JP","Yu Gothic UI",sans-serif}
header{grid-column:1/-1;display:flex;flex-wrap:wrap;gap:6px 24px;align-items:center;padding:12px 20px;background:var(--panel);border-bottom:1px solid var(--line)}
h1{font-size:16px;margin:0}.verdict{font-weight:600;color:var(--accent)}.verdict.ng{color:var(--bad)}
.legend{display:flex;flex-wrap:wrap;gap:4px 16px;margin-left:auto;font-size:12px;color:var(--sub)}.legend span{display:flex;align-items:center;gap:6px}
#view{overflow:auto;position:relative}#stage{position:relative;margin:0 auto}svg{position:absolute;inset:0;overflow:visible}
.node{position:absolute;width:208px;display:flex;flex-direction:column;justify-content:flex-start;padding:8px 11px;text-align:left;font:inherit;color:inherit;background:var(--panel);border:1px solid var(--line);border-top:3px solid var(--c);border-radius:4px;cursor:pointer}
.node b{display:flex;justify-content:space-between;font-size:12px;font-weight:600;color:var(--c)}.node b i{font-style:normal;color:var(--sub);font-weight:400}
.node p{margin:2px 0 0;font-size:13px;line-height:19px;display:-webkit-box;-webkit-line-clamp:4;-webkit-box-orient:vertical;overflow:hidden}
.node.bad{border-color:var(--bad);background:var(--badbg)}.node.conclusion{border-width:2px;border-top-width:3px}
.node.on{outline:2px solid var(--accent);outline-offset:2px}.node:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.edge{fill:none;stroke:var(--edge);stroke-width:1.5}.edge.strict{stroke-width:3}.edge.conjecture{stroke-dasharray:7 5}.edge.member{stroke-dasharray:1 4}.node.formula p{display:none}.edge.attack{stroke:var(--rebuttal);stroke-dasharray:2 4;stroke-width:2}
.edge.answers{stroke:var(--question);stroke-width:1.5}.edge.bad{stroke:var(--bad);stroke-width:3}.dim{opacity:.18}
aside{background:var(--panel);border-left:1px solid var(--line);overflow:auto;padding:16px 18px}h2{font-size:14px;margin:0 0 8px}h2~h2{margin-top:22px}
.diag{display:block;width:100%;text-align:left;font:inherit;color:inherit;background:none;border:0;border-top:1px solid var(--line);padding:9px 0;cursor:pointer}.diag b{color:var(--assume)}.diag.error b{color:var(--bad)}.diag small{display:block;color:var(--sub)}
pre{white-space:pre;overflow:auto;font:12px/1.7 Menlo,Consolas,"Hiragino Sans",monospace;margin:0}#detail{margin-bottom:24px}#detail p{margin:0 0 10px;white-space:pre-wrap}
@media(max-width:760px){body{grid-template:auto 1fr 38vh/1fr}aside{border-left:0;border-top:1px solid var(--line)}.legend{margin-left:0}}
"""
JS = """
const $=s=>document.querySelector(s),nodes=[...document.querySelectorAll('.node')],edges=[...document.querySelectorAll('#stage .edge,#stage .dot')];
function walk(id,up){const s=new Set([id]),q=[id];while(q.length){const c=q.pop();for(const e of D.edges){const[f,t]=up?[e.b,e.a]:[e.a,e.b];if(f===c&&t&&!s.has(t)){s.add(t);q.push(t)}}}return s}
function pick(id){const n=D.nodes[id];if(!n)return clear();const s=new Set([...walk(id,true),...walk(id,false)]);
nodes.forEach(e=>{e.classList.toggle('dim',!s.has(e.dataset.id));e.classList.toggle('on',e.dataset.id===id)});
edges.forEach(e=>{const d=D.edges[e.dataset.i];e.classList.toggle('dim',!(s.has(d.b)&&(d.a?s.has(d.a):d.all.some(x=>s.has(x)))))});
$('#detail').hidden=false;$('#name').textContent=id+' '+n.kind;$('#text').textContent=n.body||n.text;$('#why').textContent=n.why}
function clear(){[...nodes,...edges].forEach(e=>e.classList.remove('dim','on'));$('#detail').hidden=true}
const st=$('#stage'),fit=()=>{st.style.zoom=Math.max(.55,Math.min(1,$('#view').clientWidth/parseFloat(st.style.width)))};fit();addEventListener('resize',fit);
nodes.forEach(e=>e.onclick=ev=>{ev.stopPropagation();pick(e.dataset.id)});$('#view').onclick=clear;
document.querySelectorAll('.diag').forEach(e=>e.onclick=()=>{const id=e.dataset.id;if(!id)return;pick(id);nodes.find(n=>n.dataset.id===id).scrollIntoView({block:'center',inline:'center',behavior:'smooth'})});
"""


def render(result: Result) -> str:
    pos, edges, width, height = layout(result)
    esc = html.escape
    bad = {n for d in result.errors for n in d.nodes}
    boxes, data = [], {}
    for n in result.nodes.values():
        cx, top, h = pos[n.id]
        grade = result.chosen.get(n.id)
        tag = grade_text((grade[0], frozenset(a for a in grade[1] if a[0] == "?"))) if grade else ""
        boxes.append(f'<button class="node {n.kind}{" bad" if n.id in bad else ""}" data-id="{esc(n.id)}" title="{esc(n.text)}" '
                     f'style="--c:var(--{n.kind});left:{cx - W / 2:.1f}px;top:{top:.1f}px;height:{h}px"><b>{esc(n.id)} {KINDS[n.kind]}<i>{tag}</i></b><p>{esc(n.text)}</p></button>')
        data[n.id] = dict(kind=KINDS[n.kind], text=n.text, body=n.body, why=explain(result, n.id))
    paths = []
    for i, e in enumerate(edges):
        mark = f' marker-end="url(#{"m-bad" if e["bad"] else "m-" + ("attack" if e["cls"] == "attack" else "answers" if e["cls"] == "answers" else "edge")})"' if e["arrow"] else ""
        paths.append(f'<path class="edge {e["cls"]}{" bad" if e["bad"] else ""}" data-i="{i}" d="{e["d"]}"{mark}/>')
        if e.get("dot"):
            paths.append(f'<circle class="dot" data-i="{i}" cx="{e["dot"][0]:.1f}" cy="{e["dot"][1]:.1f}" r="4" fill="var(--edge)"/>')
    markers = "".join(f'<marker id="m-{k}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="9" markerHeight="9" markerUnits="userSpaceOnUse" orient="auto"><path d="M0,0L10,5L0,10z" fill="var(--{c})"/></marker>'
                      for k, c in [("edge", "edge"), ("bad", "bad"), ("attack", "rebuttal"), ("answers", "question")])
    diags = "".join(f'<button class="diag {d.level}" data-id="{esc(d.nodes[0]) if d.nodes else ""}"><b>{esc(d.code)}</b>{f" (line {d.line})" if d.line else ""} {esc(d.msg)}'
                    + "".join(f"<small>{esc(x)}</small>" for x in d.notes) + "</button>" for d in result.diags) or "<p>No problems found.</p>"
    n_err = len(result.errors)
    key = lambda cls, text: f'<span><svg width="30" height="8" style="position:static"><path class="edge {cls}" d="M0,4H30"/></svg>{text}</span>'
    legend = key("strict", "strict =&gt;") + key("empirical", "empirical -&gt;") + key("conjecture", "conjecture ~&gt;") + key("attack", "attacks -x") + key("answers", "answers") + key("bad", "error")
    title = esc(result.paper.meta.get("title", "Untitled"))
    blob = json.dumps(dict(nodes=data, edges=[{k: e.get(k) for k in ("a", "b", "all")} for e in edges]), ensure_ascii=False).replace("</", "<\\/")
    return f"""<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><style>{CSS}</style></head>
<body><header><h1>{title}</h1><span class="verdict{' ng' if n_err else ''}">{f'failed: {n_err} errors' if n_err else 'no errors in form'}</span><div class="legend">{legend}</div></header>
<div id="view"><div id="stage" style="width:{width:.0f}px;height:{height:.0f}px"><svg width="{width:.0f}" height="{height:.0f}"><defs>{markers}</defs>{''.join(paths)}</svg>{''.join(boxes)}</div></div>
<aside><div id="detail" hidden><h2 id="name"></h2><p id="text"></p><h2>Derivation</h2><pre id="why"></pre></div><h2>Findings</h2>{diags}</aside>
<script>const D={blob};{JS}</script></body></html>
"""

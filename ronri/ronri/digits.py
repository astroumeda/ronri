"""The numbers of the text that no result stands behind, and what became of the others when the programs ran again.

    \\val{stats["p"]}{0.01}      computed: compared with the program or the table
    \\val{}{24}                  not computed: a definition, a setting of the experiment
    \\val{cite=rasch2013}{12}    taken from the literature

That a result has the same value as a number may be a coincidence, so nothing is ever tied from here.
Numbers in words (forty), in pictures and in macros of the paper are not found.
"""
from __future__ import annotations

import bisect
import json
import re
from dataclasses import dataclass, field
from typing import Any, Dict, List, Optional, Tuple

from .stats import bare
from .table import Env, Output, Printed, Table, ValueProblem, agrees, corrected, evaluate, in_text
from .table import number as cell_number
from .tex import mask, opened

ARG = r"\{(?:[^{}]|\{[^{}]*\})*\}"
OPT = r"\[(?:[^\[\]{}]|\{(?:[^{}]|\{[^{}]*\})*\}|\[[^\]]*\])*\]"
STRUCTURE = [re.compile(x) for x in (  # what only looks like a number of the text
    r"\\begin\s*\{(tabular[xy]?|tabulary|longtable|equation|align|alignat|flalign|gather|multline|eqnarray|displaymath|thebibliography|tikzpicture|algorithm|algorithmic)(\*?)\}[\s\S]*?\\end\s*\{\1\2\}",
    r"(?<!\\)\\\[[\s\S]*?(?<!\\)\\\]|(?<!\\)\$\$[\s\S]*?\$\$",
    rf"\\begin\s*\{{[^{{}}]*\}}(?:{OPT})?(?:{ARG})*|\\end\s*\{{[^{{}}]*\}}",
    rf"\\(?:setlength|addtolength|setcounter|addtocounter|fontsize|rule|newcommand|renewcommand|providecommand|definecolor|textcolor|parbox|multicolumn)\*?\s*(?:{OPT})*(?:{ARG})?(?:{OPT})*(?:{ARG})?",
    rf"\\(?:label|[a-zA-Z]*ref|[a-zA-Z]*cite[a-zA-Z]*|includegraphics|input|include|bibliography|bibliographystyle|usepackage|[hv]space|color|url|href|path|pagestyle|thispagestyle|states|date|raisebox)\*?\s*(?:{OPT})*(?:\s*{ARG})?",
    rf"\\[a-zA-Z]+\*?{OPT}|\\\\\s*\[[^\]]*\]")]
VAL = re.compile(r"\\val\s*\{[^{}]*\}")
MATH = re.compile(r"(?<!\\)\$((?:[^$\\\n]|\\.|\n(?!\s*\n))+)\$|\\\(((?:[^\\\n]|\\[^)\n]|\n(?!\s*\n))+)\\\)")
NUMBER = re.compile(r"(?<![\w.\\])(?<![A-Za-z]-)(?:[0-9]{1,3}(?:,[0-9]{3})+(?![0-9])|[0-9]+)(?:\.[0-9]+)?|(?<![\w.\\])\.[0-9]+")
TENS = re.compile(r"\s*\\(?:times|cdot)\s*10\s*\^\s*(?:\{\s*([-−]?[0-9]+)\s*\}|([0-9]))")
RELATION = re.compile(r"(?:^|[=<>≤≥≈~]|\\(?:leq?|geq?|leqslant|geqslant|approx|sim|simeq|lt|gt|pm))[\s{+\-−]*$")
GOES_ON = re.compile(r"\s*(?:[A-Za-z_/(]|\^(?!\s*\{?\s*\\circ)|\\(?!times|cdot|pm|[%,;:! )]|mathrm|text|si|unit|mbox|ldots|dots|quad|qquad|leq?\b|geq?\b|approx|sim|lt|gt|right|circ))")
POINTER = re.compile(r"(?:\b(?:Figures?|Figs?\.?|Tables?|Tabs?\.?|Sections?|Secs?\.?|Eqs?\.?|Equations?|Chapters?|Chap\.|Appendix|Appendices|Theorems?|Lemmas?|Corollary|Propositions?|Definitions?|Algorithms?|Steps?|Phases?|Versions?|Experiments?|Study|Studies|Panels?|Pages?|pp?\.|Refs?\.?|Nos?\.|Vol\.|version)|図|表|式|第|付録|手順)[\s~]*\(?(?:[0-9]+[a-z]?\)?(?:\s*(?:,|and|or|to|-+|–|、|と)\s*)+\(?)*$", re.I)
ORDINAL = re.compile(r"(?:st|nd|rd|th|D)\b|\s*(?:章|節|年|月|日)")
YEAR = re.compile(r"(?:\b(?:in|since|until|before|after|from|during|between|by|of|early|late|mid|January|February|March|April|May|June|July|August|September|October|November|December|spring|summer|autumn|fall|winter)|\()[\s~]*(?:(?:19|20)[0-9][0-9]\s*(?:and|to|-+|–)\s*)?$", re.I)
COUNTED = re.compile(r"[\s~]+(?!(?:was|is|has|this|its|as|across|various)\b)[a-z]+s\b")
CITE = re.compile(r"\\[a-zA-Z]*cite[a-zA-Z]*\*?(?:\[[^\]]*\])*\s*\{([^}]*)\}")
END = re.compile(r"\n\s*\n|(?<=[.。?!])\s+(?=[A-Z\\])|(?<=。)")
HEADING = re.compile(rf"\\(?:part|chapter|(?:sub)*section|(?:sub)?paragraph)\*?\s*(?:{OPT})?\s*{ARG}|\\(?:begin|end)\s*\{{[^{{}}]*\}}")
PERCENT = re.compile(r"(?:\\[,;! ]|\s|~|\})*\\?[%％]")
WHERE = ["title", "abstract", "conclusion", "story", "caption", "text"]
IN = {"title": "the title", "abstract": "the abstract", "conclusion": "the conclusion", "story": "the story", "caption": "a caption", "text": "the text"}
MOST = 600  # how many results are looked at for one of the same value


@dataclass
class Loose:
    start: int
    end: int
    text: str
    line: int
    where: str
    before: str = ""
    after: str = ""
    cites: List[str] = field(default_factory=list)
    tens: Optional[int] = None


# ---- the text ----
def blanked(paper) -> Tuple[str, str]:
    """The text of the same length without what is no prose; and the same without the numbers that are tied."""
    m, blank = opened(paper), lambda x: re.sub(r"[^\n]", " ", x)
    if not paper.full:
        for h in paper.hides:
            m = m[:h.start] + blank(m[h.start:h.end]) + m[h.end:]
    for x in STRUCTURE:
        m = x.sub(lambda y: blank(y[0]), m)
    bare_ = VAL.sub(lambda y: blank(y[0]), m)
    for a, b in [(v[3], v[4]) for v in paper.values] + [(v[3], v[4]) for v in paper.free]:
        bare_ = bare_[:a] + blank(bare_[a:b]) + bare_[b:]
    return m, bare_


def captions(m: str) -> List[Tuple[int, int]]:
    from .tex import group
    out = []
    for x in re.finditer(r"\\caption(?:of\s*\{[^}]*\})?\*?\s*(?:\[[^\]]*\])?\s*(?=\{)", m):
        end = group(m, x.end())
        out.append((x.end(), end if end > 0 else x.end()))
    return out


def scan(paper) -> List[Loose]:
    """Every number of the text that is tied to nothing and is not the number of a section, a figure or a year."""
    if not paper.path.endswith(".tex"):
        return []
    soft, m = blanked(paper)
    whole = opened(paper)
    begin, stop = re.search(r"\\begin\s*\{document\}", whole), re.search(r"\\end\s*\{document\}", whole)
    spans = [(begin.end() if begin else 0, stop.start() if stop else len(m))]
    if paper.meta.get("title_span"):
        a, b = map(int, paper.meta["title_span"].split(","))
        if a < spans[0][0]:
            spans.insert(0, (a, b))
        title = (a, b)
    else:
        title = (-1, -1)
    maths = [x.span(1) if x[1] is not None else x.span(2) for x in MATH.finditer(m)]
    starts, heads = [x[0] for x in maths], [s.start for s in paper.outline]
    tale = [b.inner for b in ([paper.story.one] * bool(paper.story.one) + paper.story.beats if paper.story else [])]
    caps, lines = captions(whole), [0] + [i + 1 for i, c in enumerate(paper.text) if c == "\n"]
    inside = lambda i, s: s[0] <= i < s[1]
    out: List[Loose] = []
    for lo, hi in spans:
        done = lo
        for x in NUMBER.finditer(m, lo, hi):
            i, j = x.span()
            if i < done:
                continue
            k = bisect.bisect_right(starts, i) - 1
            tens = None
            if k >= 0 and i < maths[k][1]:
                a, b = maths[k]
                t = TENS.match(m, j, b)
                if t:
                    tens = int((t[1] or t[2]).replace("−", "-"))
                before, end = m[a:i], t.end() if t else j
                plain = re.sub(r"\\[,;:! %]", " ", before)
                if not RELATION.search(plain) and re.search(r"[A-Za-z^_/]", plain) or GOES_ON.match(m, end, b) or re.search(r"[\^_/]\s*\{?\s*[-−]?\s*$", plain):
                    done = j
                    continue
                j = end
            else:
                before, rest = " ".join(m[max(lo, i - 60):i].split("\n")), m[j:j + 40]
                digits = re.fullmatch(r"[0-9]+", x[0])
                if POINTER.search(before) or ORDINAL.match(rest) or digits and len(x[0]) < 3 and before[-1:] == "(" and rest[:1] == ")":
                    continue
                if digits and re.fullmatch(r"(?:19|20)[0-9][0-9]", x[0]) and YEAR.search(before) and not COUNTED.match(rest):
                    continue
            if i > lo and m[i - 1] in "-−" and (i - 1 == lo or m[i - 2] in " \n\t($[=<>~{,"):
                i -= 1
            done = j
            sec = bisect.bisect_right(heads, i) - 1
            where = "title" if inside(i, title) else "story" if any(inside(i, b) for b in tale) else "abstract" if paper.abstract and inside(i, paper.abstract) else "caption" if any(inside(i, c) for c in caps) else \
                "conclusion" if sec >= 0 and paper.outline[sec].role == "conclusion" else "text"
            out.append(Loose(i, j, " ".join(m[i:j].split()), bisect.bisect_right(lines, i), where, tens=tens))
    around(paper, soft, out)
    return sorted(out, key=lambda n: (WHERE.index(n.where), n.start))


def cited(paper) -> set:
    """Every source the paper names."""
    return {y.strip() for x in CITE.finditer(mask(paper.text)) for y in x[1].split(",")} | {y for n in paper.nodes.values() for y in n.attrs.get("cite", [])}


def around(paper, soft: str, out: List[Loose]) -> None:
    """The words next to each number, and the sources that its sentence cites."""
    if not out:
        return
    clean, s = opened(paper), paper.story
    cuts = sorted({0, len(clean), *(i for b in ([s.one] * bool(s.one) + s.beats if s else []) for i in b.inner), *(x.end() for x in END.finditer(clean)), *(i for x in HEADING.finditer(clean) for i in x.span())})
    given = [n for n in paper.nodes.values() if n.start >= 0 and n.attrs.get("cite")]
    for n in out:
        k = bisect.bisect_right(cuts, n.start)
        a, b = cuts[k - 1], cuts[k]
        text, at = bare(soft, a, b)
        i, j = bisect.bisect_left(at, n.start), bisect.bisect_left(at, n.end)
        left, right = " ".join(text[:i].split()), " ".join(text[j:].split())
        n.before = left if len(left) <= 44 else "…" + left[-44:].partition(" ")[2]
        n.after = right if len(right) <= 36 else right[:36].rpartition(" ")[0] + "…"
        keys = [y.strip() for x in CITE.finditer(clean, a, b) for y in x[1].split(",")] + [y for g in given if g.start <= n.start < g.end for y in g.attrs["cite"]]
        n.cites = [y for y in dict.fromkeys(keys) if y]


# ---- results ----
def leaves(value: Any, path: Tuple = ()) -> List[Tuple[Tuple, Any]]:
    """Every single value a program reported. A long list, and one of plain values, counts as one."""
    if isinstance(value, dict):
        return [x for k, v in value.items() for x in leaves(v, path + (str(k),))]
    if isinstance(value, list) and len(value) <= 12 and any(isinstance(x, (dict, list)) for x in value):
        return [x for k, v in enumerate(value, 1) for x in leaves(v, path + (k,))]
    return [(path, value)] if path else []


def refer(name: str, path: Tuple) -> str:
    keys = ", ".join(str(k) if isinstance(k, int) else '"' + k + '"' for k in path)
    return f"{name}[{keys}]"


def show(value: Any) -> str:
    if isinstance(value, list) and len(value) > 12:
        return f"{len(value)} values"
    return f"{value:.6g}" if isinstance(value, float) else value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)


def as_dict(grid: Optional[List[List[str]]]) -> dict:
    return {r[0]: dict(zip(grid[0][1:], r[1:])) for r in grid[1:] if r} if grid else {}


def reported(values: Any, grid) -> List[Tuple[Tuple, Any]]:
    return [x for x in leaves(values if values else as_dict(grid)) if x[0][0] != "units"]


def is_number(x: Any) -> bool:
    return isinstance(x, (int, float)) and not isinstance(x, bool)


def fits(result, n: Loose, value: Any) -> bool:
    """Is this number of the text what that value looks like in print?"""
    text = n.text.replace("−", "-")
    if n.tens is None and len(re.sub(r"\D", "", text).lstrip("0")) < 2 and float(value) != float(text.replace(",", "").replace(" ", "")):
        return False  # too many things round to one digit
    rest = result.paper.text[n.end:n.end + 200]
    if n.tens is not None:
        m = re.match(r"-?\s?[0-9.,]+", text)
        x, places = float(re.sub(r"[\s,]", "", m[0])) * 10.0 ** n.tens, len(m[0].partition(".")[2])
        return abs(float(value) - x) <= .5 * 10.0 ** (n.tens - places) * (1 + 1e-9)
    try:
        if in_text(value, text, rest, result.paper.units)[0]:
            return True
    except ValueProblem:
        return False
    return bool(PERCENT.match(rest)) and not getattr(getattr(value, "unit", None), "atoms", None) and agrees(float(value) * 100, text)


def results(result) -> List[Tuple[str, Any]]:
    """What a number could be tied to: the results of the programs, then the cells of the tables."""
    exprs = [refer(i, path) for i, s in result.states.items() if s.status == "fresh" for path, v in reported(s.values, s.grid) if is_number(v) or s.grid is not None and not s.values]
    for name, grid in result.paper.tables.items():
        for row in grid[1:]:
            exprs += [refer(name, (row[0], head)) for head, cell in zip(grid[0][1:], row[1:]) if row[0] and head and isinstance(cell_number(cell), Printed)]
    out = []
    for expr in exprs[:MOST]:
        if expr.count('"') > 2 * expr.count('", "') + 2:
            continue
        try:
            value = evaluate(expr, result.env)[0]
        except ValueProblem:
            continue
        if is_number(value):
            out.append((expr, value))
    return out


def plain_number(value: Any) -> str:
    return f"{float(value):.6g}" if isinstance(value, float) else str(value)


def listing(result) -> dict:
    """All of it, for a person to go through."""
    p, known = result.paper, results(result)
    wide, rows = [i for i, c in enumerate(p.text) if ord(c) > 0xFFFF], []  # the page counts in UTF-16
    u16 = lambda i: i + bisect.bisect_left(wide, i)
    for n in scan(p):
        hits = [(e, v) for e, v in known if fits(result, n, v)]
        rows.append(dict(start=u16(n.start), end=u16(n.end), text=n.text, line=n.line, where=n.where, before=n.before, after=n.after, cites=n.cites,
                         hits=[dict(expr=e, value=plain_number(v)) for e, v in hits[:5]], more=max(0, len(hits) - 5)))
    tables = [dict(id=i, line=p.nodes[i].line) for i, g in p.tables.items() if i in p.nodes and i not in p.matches and any(isinstance(cell_number(c), Printed) for r in g[1:] for c in r[1:])]
    return dict(numbers=rows, tables=tables, tied=len(p.values), free=len(p.free), programs=len(p.programs), changes=[dict(c, items=[dict(x, loose=[dict(y, start=u16(y["start"]), end=u16(y["end"])) for y in x["loose"]]) for x in c["items"]]) for c in changed(result)])


# ---- what a new run changed ----
def uses(paper) -> List[Tuple[str, int, str, Optional[tuple]]]:
    """Every place that a result decides or that prints it: what it is, its line, the expression, the printed number."""
    out = [("text", v[0], v[1], v) for v in paper.values]
    out += [(f"the test of {n.id}", n.line, e, None) for n in paper.nodes.values() for e in n.attrs.get("test", [])]
    whole = {e: i for i, e in paper.matches.items()}
    out += [(f"the numbers of {whole[e]}" if e in whole else "an assertion", line, e, None) for line, e in paper.asserts]
    seen = set()
    for r in paper.rules:
        for e in (r.when if r.via != "test" else "", r.guard):
            if e and not r.made and (r.line, e) not in seen:
                seen.add((r.line, e))
                out.append((f"the condition for {r.target}", r.line, e, None))
    return out


def said(value: Any) -> str:
    return "true" if value is True else "false" if value is False else plain_number(value) if is_number(value) else ""


def touches(read: Tuple, path: Tuple) -> bool:
    """Does reading one thing depend on the other? None stands for any row."""
    return all(a is None or str(a) == str(b) for a, b in zip(read, path))


def changes(result) -> List[dict]:
    """Program by program: what it reported before, what it reports now, and where the paper uses it."""
    p, out = result.paper, []
    todo = [(i, s) for i, s in result.states.items() if s.status == "fresh" and isinstance(s.record.get("before"), dict)]
    if not todo:
        return out
    loose, known, places = scan(p), results(result), uses(p)
    for i, s in todo:
        was = s.record["before"]
        old, new = reported(was.get("values"), was.get("grid")), dict(reported(s.values, s.grid))
        same = lambda a, b: type(a) is type(b) and a == b or is_number(a) and is_number(b) and (a == b or a != a and b != b)
        moved = [(path, v) for path, v in old if path not in new or not same(v, new[path])]
        env = Env(result.env)
        env.paper = p
        env[i] = was["grid"] if was.get("grid") and not was.get("values") else Output(i, was.get("values"))
        near = []
        for what, line, expr, printed in places:
            if i not in p.words(expr):
                continue
            read, seen = [], []
            for e in (env, result.env):
                mine = Env(e)
                mine.paper = p
                mine[i] = Table(i, e[i]) if isinstance(e[i], list) else Output(i, e[i].values)
                mine[i].log = read
                try:
                    seen.append(evaluate(expr, mine)[0])
                except ValueProblem:
                    seen.append(None)
            fine = True
            if printed:
                try:
                    fine = seen[1] is not None and bool(in_text(seen[1], printed[2], p.text[printed[4] + 1:printed[4] + 200], p.units)[0])
                except ValueProblem:
                    fine = False
            elif seen[1] is not True:
                fine = False
            near.append((read, dict(what=what, line=line, text=printed[2] if printed else "", was=said(seen[0]), now=said(seen[1]), fine=fine)))
        items = []
        for path, v in moved:
            expr = refer(i, path)
            left = []
            if is_number(v) or was.get("grid") and not was.get("values"):
                try:
                    old_value = evaluate(expr, env)[0]
                    left = [n for n in loose if fits(result, n, old_value) and not any(fits(result, n, x) for _, x in known)] if is_number(old_value) else []
                except ValueProblem:
                    pass
            items.append(dict(expr=expr, old=show(v), new=show(new[path]) if path in new else None, places=[x for read, x in near if any(touches(r, path) for r in read)],
                              loose=[dict(line=n.line, text=n.text, where=n.where, start=n.start, end=n.end, before=n.before, after=n.after) for n in left]))
        out.append(dict(id=i, since=was.get("time", ""), time=s.record.get("time", ""), items=items))
    return out


def changed(result) -> List[dict]:
    if result.changed is None:
        result.changed = changes(result)
    return result.changed


def warn(result) -> None:
    """After a new run, a number that is tied to nothing and still says what a program said before."""
    told = set()
    for c in changed(result):
        for x in c["items"]:
            for n in x["loose"]:
                if n["start"] in told:
                    continue
                told.add(n["start"])
                good = corrected(evaluate(x["expr"], result.env)[0], n["text"]) if x["new"] is not None else ""
                tie = "\\val{" + re.sub(r"([%#&])", r"\\\1", x["expr"]) + "}{" + good + "}"
                result.warn("stale-number", f"{n['text']} in {IN[n['where']]} is tied to nothing, and it is what {x['expr']} was before the last run; now it is {x['new'] or 'gone'}", n["line"],
                            ["if it is that result, tie it; if it only happens to be the same, write  \\val{}{" + n["text"] + "}"])
                if good:
                    result.diags[-1].fix = (n["start"], n["end"], tie)

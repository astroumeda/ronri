"""An existing LaTeX paper becomes one with an argument: its own sentences are marked, and none of its words change.

A suggestion says which sentence plays which part, and what follows from what. It comes from the wording alone, or from
Claude. The author picks; then this module puts the marks around the sentences and checks that the text is still the same.
"""
from __future__ import annotations

import functools
import json
import os
import re
import subprocess
from typing import Dict, List, Optional, Tuple

from .edit import PREFIX, EditError, Editor, rule_line, written
from .model import KINDS, STRENGTH_WORD
from .parser import ID, parse
from .run import find_tex
from .tex import ENV_OF, OURS, REFS, SENTENCE, group, mask, plain

MARKS = ["question", "given", "assume", "evidence", "claim", "hypothesis", "rebuttal", "conclusion"]
FLOATS = ["figure", "table"]
WORD = {**{k: k for k in MARKS + FLOATS}, "assumption": "assume"}

SCHEMA = {
    "type": "object", "additionalProperties": False, "required": ["items", "links", "abstract"],
    "properties": {
        "items": {"type": "array", "items": {"type": "object", "additionalProperties": False, "required": ["id", "kind", "quote", "why"], "properties": {
            "id": {"type": "string", "description": "Q1, G1, A1, E1, C1, H1, R1, K1 and so on"},
            "kind": {"type": "string", "enum": ["question", "given", "assumption", "evidence", "claim", "hypothesis", "rebuttal", "conclusion"]},
            "quote": {"type": "string", "description": "One or more whole sentences, copied from the source character for character, LaTeX included"},
            "why": {"type": "string", "description": "In a few words, why it plays this part"},
            "cite": {"type": "string", "description": "For a given: the citation key in the sentence"},
            "concede": {"type": "boolean", "description": "For a rebuttal: the paper accepts it as a limitation"}}}},
        "links": {"type": "array", "items": {"type": "object", "additionalProperties": False, "required": ["from", "to", "how"], "properties": {
            "from": {"type": "array", "items": {"type": "string"}, "description": "ids from items, or labels of figures, tables, equations and theorems in the paper"},
            "to": {"type": "string"},
            "how": {"type": "string", "enum": ["strict", "empirical", "conjecture", "attacks"]},
            "assuming": {"type": "array", "items": {"type": "string"}, "description": "ids of the assumptions this step needs"}}}},
        "abstract": {"type": "array", "items": {"type": "object", "additionalProperties": False, "required": ["quote", "id"], "properties": {
            "quote": {"type": "string", "description": "A whole sentence of the abstract, character for character"},
            "id": {"type": "string", "description": "The item it states, or an empty string if it is only background"}}}},
    },
}
TASK = """You read a LaTeX paper and say how its argument is built. You change nothing. The author reviews what you suggest.

Kinds: question (what the paper asks), given (a known fact, usually cited), assumption (taken for granted), evidence (an observation), claim (inferred from something else), hypothesis (a possibility that is examined, not asserted), rebuttal (an objection or a limitation), conclusion (an answer to a question).

- `quote` is copied from the source character for character, with its LaTeX commands. Whole sentences only. No quote overlaps another, runs across a blank line, or comes from the abstract, a heading, a caption or a displayed formula.
- Figures, tables, equations and theorems that have a \\label take part in `links` under that label. Do not list them in `items`.
- `links` say what the paper itself presents as following from what: strict for a proof or derivation, empirical for support by data, conjecture for a guess, attacks for a rebuttal against a claim, or a claim that answers a rebuttal.
- Give only what the text says. Where a claim has no support in the paper, leave it without a link; the author has to see the gap. Leave out what you are unsure of.
- Mark what carries the argument, not every sentence: about 5 to 25 items.
"""
HOW = """
# How to reply

Reply with one JSON object in a single code block that starts with ```json, and nothing else. Its schema:

"""


class AdoptError(ValueError):
    pass


# ---- finding a sentence in the source ----
def blocked(text: str, clean: str) -> List[Tuple[int, int]]:
    """Where no statement can begin or end: formulas, floats, headings, what is marked already."""
    out = [m.span() for m in re.finditer(r"\\begin\s*\{(figure|table|wrapfigure|wraptable|sidewaysfigure|sidewaystable|longtable|tabular\w?|equation|align|gather|multline|eqnarray|alignat|flalign|logic|ronristory|story|verbatim|lstlisting|minted|thebibliography|abstract|hidden|tikzpicture|algorithm|algorithmic)(\*?)\}[\s\S]*?\\end\s*\{\1\2\}|(?<!\\)\\\[[\s\S]*?(?<!\\)\\\]|(?<!\\)\$\$[\s\S]*?\$\$", clean)]
    own = "|".join(OURS)
    out += [m.span() for m in re.finditer(rf"\\begin\s*\{{({own})\}}[\s\S]*?\\end\s*\{{\1\}}", clean)]
    for m in re.finditer(r"\\(?:chapter|section|subsection|subsubsection|paragraph|subparagraph|title|author|date|thanks|footnote|caption|abstract|keywords|affiliation|address|email|institute)\*?\s*(?:\[[^\]]*\]\s*)?(?=\{)", clean):
        end = group(clean, m.end())
        out.append((m.start(), end if end > 0 else m.end()))
    return sorted(out)


def body(clean: str) -> Tuple[int, int]:
    a = re.search(r"\\begin\s*\{document\}", clean)
    start = a.end() if a else 0
    b = re.compile(r"\\(?:bibliographystyle|bibliography|printbibliography|begin\s*\{thebibliography\}|appendix\b)").search(clean, start)
    end = next(reversed(list(re.finditer(r"\\end\s*\{document\}", clean))), None)
    return start, min(b.start() if b else len(clean), end.start() if end and end.start() > start else len(clean))


def whole(part: str) -> bool:
    """Nothing is opened inside that is closed outside."""
    depth = 0
    for m in re.finditer(r"\\[\s\S]|[{}$]", part):
        depth += (m[0] == "{") - (m[0] == "}")
        if depth < 0:
            return False
    names = re.findall(r"\\(begin|end)\s*\{([^{}]*)\}", part)
    return depth == 0 and len(re.findall(r"(?<!\\)\$", part)) % 2 == 0 and sum(a == "begin" for a, _ in names) * 2 == len(names) and not re.search(r"\n[ \t]*\n|\\item\b|\\par\b", part)


def locate(text: str, clean: str, quote: str, inside: Optional[Tuple[int, int]] = None, taken=()) -> Optional[Tuple[int, int]]:
    """The place of a quoted passage. Only line breaks and spaces may differ."""
    words = quote.split()
    if not words or len(quote) > 5000:
        return None
    a, b = inside or body(clean)
    stop = [] if inside else blocked(text, clean)
    for m in re.compile(r"(?:\s|(?<!\\)%[^\n]*\n)+".join(map(re.escape, words))).finditer(text, a, b):
        s, e = m.span()
        if whole(clean[s:e]) and not any(x < e and s < y and not (s <= x and y <= e) for x, y in stop) and not any(x < e and s < y for x, y in taken) and clean[s:e].strip() and "%%% " not in text[s:e]:
            return s, e
    return None


# ---- a suggestion, checked against the paper ----
def read(reply) -> dict:
    """The JSON of a reply, as an object or as pasted text."""
    if isinstance(reply, str):
        found = re.search(r"```(?:json)?[^\n]*\n([\s\S]*?)\n```", reply)
        raw = found[1] if found else reply[reply.find("{"):reply.rfind("}") + 1]
        try:
            reply = json.loads(raw)
        except ValueError:
            raise AdoptError("this reply holds no suggestion that can be read. It has to be the JSON that the request asks for")
    if not isinstance(reply, dict) or not isinstance(reply.get("items"), list):
        raise AdoptError("this reply holds no suggestion that can be read: \"items\" is missing")
    return reply


def settle(path: str, text: str, got: dict) -> dict:
    """What of a suggestion fits this paper, with the place of every passage. The rest is counted as lost."""
    paper, clean = parse(path, text), mask(text)
    used, items, taken, lost, renamed = set(paper.nodes) | set(re.findall(r"\\label\s*\{([^}]*)\}", clean)), [], [], 0, {}
    text_of = lambda x, k: x.get(k) if isinstance(x.get(k), str) else ""
    for x in got["items"][:200]:
        kind = WORD.get(text_of(x, "kind")) if isinstance(x, dict) else None
        if not kind:
            lost += 1
            continue
        at = caption(clean, text_of(x, "quote"), taken) if kind in FLOATS else locate(text, clean, text_of(x, "quote"), taken=taken)
        if at is None:
            lost += 1
            continue
        name = text_of(x, "id").strip()
        if not re.fullmatch(ID, name) or name in used or not name.startswith(PREFIX[kind]):
            k = 1
            while f"{PREFIX[kind]}{k}" in used or any(f"{PREFIX[kind]}{k}" == text_of(y, "id") for y in got["items"] if isinstance(y, dict)):
                k += 1
            name = f"{PREFIX[kind]}{k}"
        renamed.setdefault(text_of(x, "id"), name)
        used.add(name)
        taken.append(at)
        cite = [c.strip() for c in text_of(x, "cite").split(",") if re.fullmatch(r"[^\s{}\\,]+", c.strip())]
        items.append(dict(id=name, kind=kind, quote=" ".join(text[at[0]:at[1]].split()), text=plain(clean[at[0]:at[1]]), line=text.count("\n", 0, at[0]) + 1, why=text_of(x, "why")[:200],
                          cite=", ".join(cite) if kind == "given" else "", concede=kind == "rebuttal" and x.get("concede") is True))
    items.sort(key=lambda x: x["line"])
    known = {x["id"] for x in items} | {n.id for n in paper.nodes.values()}
    name = lambda i: renamed.get(i, i) if isinstance(i, str) else ""
    links = []
    for x in got.get("links") or []:
        if not isinstance(x, dict) or not isinstance(x.get("from"), list):
            continue
        to, start = name(x.get("to")), list(dict.fromkeys(i for i in map(name, x["from"]) if i in known))
        need = [i for i in map(name, x.get("assuming") or []) if i in known and i not in start]
        if to in known and to not in start and start and x.get("how") in ("strict", "empirical", "conjecture", "attacks"):
            links.append({"from": start, "to": to, "how": x["how"], "assuming": need})
    says = []
    if paper.abstract:
        spot = []
        for x in got.get("abstract") or []:
            at = locate(text, clean, text_of(x, "quote"), paper.abstract[:2], [*spot, *((s.start, s.end) for s in paper.states)]) if isinstance(x, dict) else None
            if at and (name(x.get("id")) in known or not x.get("id")):
                spot.append(at)
                says.append(dict(id=name(x.get("id")), quote=" ".join(text[at[0]:at[1]].split()), line=text.count("\n", 0, at[0]) + 1))
    return dict(items=items, links=links, abstract=says, lost=lost)


def caption(clean: str, quote: str, taken=()) -> Optional[Tuple[int, int]]:
    """The caption of a figure or table that has no label yet."""
    for a, b, said in unlabelled(clean):
        if " ".join(quote.split()) == " ".join(said.split()) and (a, b) not in taken:
            return a, b
    return None


def unlabelled(clean: str) -> List[Tuple[int, int, str]]:
    out = []
    for m in re.finditer(r"\\begin\s*\{((?:figure|table)\*?)\}[\s\S]*?\\end\s*\{\1\}", clean):
        c = re.search(r"\\caption\s*(?:\[[^\]]*\]\s*)?(?=\{)", m[0])
        if c and "\\label" not in m[0]:
            a = m.start() + c.end()
            b = group(clean, a)
            if b > 0:
                out.append((a + 1, b - 1, clean[a + 1:b - 1]))
    return out


# ---- marking ----
def same_words(old: str, new: str, breaks: bool = False) -> bool:
    """Is the text the same once every mark is taken away? With breaks, the paragraphs have to be the same too."""
    own = "|".join(OURS)

    def strip(t: str) -> str:
        t = re.sub(r"\\begin\{logic\}[\s\S]*?\\end\{logic\}|\\usepackage\{ronri\}\n?|\\label\{(?:fig|tab):\d+\}", "", t)
        t = re.sub(rf"\\begin\{{(?:{own})\}}(?:\[(?:[^\[\]{{}}]|\{{[^{{}}]*\}})*\])?\{{[^{{}}]*\}}\n?|\n?\\end\{{(?:{own})\}}", "", t)
        t = re.sub(r"\\states\{[^{}]*\}(?=\{)", "\\\\states", t)
        out, k = [], 0
        for m in re.finditer(r"\\states(?=\{)", t):
            if m.start() < k:
                continue
            e = group(t, m.end())
            out += [t[k:m.start()], t[m.end() + 1:e - 1]]
            k = e
        t = "".join(out) + t[k:]
        if breaks:
            t = re.sub(r"\n[ \t]*\n\s*", "\x00", re.sub(r"(?<!\\)%[ \t]*\n[ \t]*", "", t))
        return re.sub(r"(?<!\\)%(?=\s|$)|\s+", "", t)
    return strip(old) == strip(new)


@functools.lru_cache(maxsize=64)
def installed(names: Tuple[str, ...]) -> Tuple[str, ...]:
    """Where LaTeX has these files."""
    tool = find_tex("kpsewhich")
    if not tool or not names:
        return ()
    try:
        return tuple(subprocess.run([tool, *names], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=20).stdout.decode("utf-8", "replace").split("\n"))
    except (OSError, subprocess.SubprocessError):
        return ()


def defined(path: str, clean: str) -> set:
    """Environments that the class and the packages of the paper define."""
    names = [f"{m[1]}.cls" for m in re.finditer(r"\\documentclass\s*(?:\[[^\]]*\])?\s*\{\s*([^{},\s]+)\s*\}", clean)]
    names += [f"{x.strip()}.sty" for m in re.finditer(r"\\usepackage\s*(?:\[[^\]]*\])?\s*\{([^{}]+)\}", clean) for x in m[1].split(",") if x.strip() != "ronri"]
    home = os.path.dirname(os.path.abspath(path))
    near = [os.path.join(home, x) for x in names]
    files = [x for x in near if os.path.isfile(x)]
    rest = [x for x, y in zip(names, near) if y not in files and re.fullmatch(r"[\w.+][\w.+-]*", x)]
    files += installed(tuple(rest))
    out = set()
    for x in files:
        try:
            with open(x, encoding="utf-8", errors="replace") as f:
                out |= set(re.findall(r"\\(?:(?:sp)?newtheorem|declaretheorem|newenvironment|newproof|newdefinition|NewDocumentEnvironment)\*?\s*(?:\[[^\]]*\])?\s*\{(\w+)\}", f.read()))
        except OSError:
            pass
    return out


def adopt(path: str, text: str, items: List[dict], links: List[dict], says: List[dict]) -> str:
    """Put the marks into the source."""
    got = settle(path, text, dict(items=items, links=links, abstract=says))
    if got["lost"] or len(got["items"]) != len(items):
        raise AdoptError("the source has changed since these passages were found. Look for them again")
    if not got["items"] and not got["links"] and not got["abstract"]:
        raise AdoptError("nothing is selected")
    clean, paper = mask(text), parse(path, text)
    if not any(n.env in OURS for n in paper.nodes.values()) and any(k in ENV_OF.values() for k in paper.taken | defined(path, clean)):
        paper.taken |= set(ENV_OF.values())  # all of them get the longer name, so that they look alike
    asks = next((x["id"] for x in got["items"] if x["kind"] == "question"), next((n.id for n in paper.nodes.values() if n.kind == "question"), ""))
    under: Dict[str, List[str]] = {}
    for x in got["links"]:
        under.setdefault(x["to"], []).extend(x["assuming"])
    edits, taken = [], []
    for x in got["items"]:
        if x["kind"] in FLOATS:
            a, b = caption(clean, x["quote"], taken)
            taken.append((a, b))
            edits.append((b + 1, b + 1, f"\\label{{{x['id']}}}"))
            continue
        a, b = locate(text, clean, x["quote"], taken=taken)
        taken.append((a, b))
        env = paper.env_for(ENV_OF[x["kind"]])
        opts = {}
        if x["kind"] == "conclusion" and asks:
            opts["answers"] = asks
        if x["kind"] == "conclusion" and under.get(x["id"]):
            opts["under"] = ", ".join(dict.fromkeys(under[x["id"]]))
        if x["cite"]:
            opts["cite"] = x["cite"]
        if x["concede"]:
            opts["concede"] = ""
        lead = "" if not text[text.rfind("\n", 0, a) + 1:a].strip() else "\n" if text[a - 1].isspace() else "%\n"
        tail = "" if text[b:b + 1] in ("\n", "") else "\n" if text[b].isspace() else "%\n"
        edits.append((a, b, f"{lead}\\begin{{{env}}}{f'[{written(opts)}]' if opts else ''}{{{x['id']}}}\n{text[a:b]}\n\\end{{{env}}}{tail}"))
    spot = []
    for x in got["abstract"]:
        a, b = locate(text, clean, x["quote"], paper.abstract[:2], [*spot, *((s.start, s.end) for s in paper.states)])
        spot.append((a, b))
        edits.append((a, b, f"\\states{{{x['id']}}}{{{text[a:b]}}}"))
    new = text
    for a, b, put in sorted(edits, reverse=True):
        rest = new[b:]
        if put.endswith("\n") and not put.endswith("%\n"):
            rest = rest.lstrip(" \t")
            put = put[:-1] if rest.startswith("\n") else put  # two line ends would begin a paragraph
        new = new[:a] + put + rest
    head = re.search(r"\\begin\s*\{document\}", mask(new))
    if head and not re.search(r"\\usepackage\s*(?:\[[^\]]*\])?\s*\{[^}]*\bronri\b", mask(new)[:head.start()]):
        new = new[:head.start()] + ("" if new[:head.start()].endswith("\n") or not head.start() else "\n") + "\\usepackage{ronri}\n" + new[head.start():]
    if not same_words(text, new, breaks=True):
        raise AdoptError("marking these passages would change the text, so nothing was done")
    lines = [f"{x['from'][0]} -x {x['to']}" if x["how"] == "attacks" else rule_line(x["from"] + x["assuming"], x["to"], STRENGTH_WORD[x["how"]], x["assuming"]) for x in got["links"]]
    if lines:
        ed = Editor(path, new)
        ed.insert_block(ed.tail(), "\\begin{logic}\n" + "\n".join("  " + x for x in dict.fromkeys(lines)) + "\n\\end{logic}")
        new = ed.text
    if not same_words(text, new):
        raise AdoptError("marking these passages would change the text, so nothing was done")
    made = parse(path, new)
    lost = [x["id"] for x in got["items"] if x["id"] not in made.nodes]
    if lost:
        raise AdoptError(f"{', '.join(lost)} cannot be marked where it stands. Leave it out and try again")
    return new


# ---- guessing from the wording ----
RULES = [
    ("question", ("introduction", "related", ""), r"\?\s*$|\b(?:we|this (?:paper|study|article|work)|the present study) (?:therefore |here |thus )?(?:asks?|investigates?|examines?|tests?|stud(?:y|ies)|explores?) (?:whether|how|why|if)\b|\b(?:remains|is) (?:still )?(?:unclear|unknown|an open question) (?:whether|how|why|if)\b|(?:だろうか|であろうか|かどうかを(?:調べ|検討))", "it asks something", 2),
    ("assume", None, r"\b(?:we|let us) (?:therefore |also |further )?(?:assume|suppose|presume)\b|\bassuming (?:that|the|a)\b|\bunder the assumption\b|\b(?:is|are) assumed (?:to|that)\b|\bfor simplicity\b|(?:と仮定|とみなす|と仮定し)", "it says that something is assumed", 6),
    ("rebuttal", None, r"\blimitations?\b|\bone (?:might|may|could) (?:object|argue)\b|\balternative explanation\b|\bcannot (?:rule out|exclude|be ruled out|be excluded)\b|\bcaveats?\b|\bmay not (?:generali[sz]e|hold|extend)\b|(?:限界(?:は|が|として)|可能性を(?:排除|否定)できない)", "it speaks of a limitation or an objection", 4),
    ("conclusion", ("conclusion", "discussion"), r"\bwe (?:therefore |thus )?conclude\b|\bin (?:conclusion|summary)\b|\btaken together\b|\b(?:these|our|the present) (?:results|findings|data|observations) (?:therefore |thus |together |strongly )?(?:suggest|show|indicate|demonstrate|support|imply|establish)\b|(?:と結論|結論として|以上(?:の結果)?から)", "it draws a conclusion", 2),
    ("claim", ("results", "discussion", ""), r"\bsignificant(?:ly)?\b|\bwe (?:find|found|show|showed|observe|observed|demonstrate|demonstrated|prove|proved)\b|\b(?:increas|decreas|improv|reduc|outperform)\w*\b|\b(?:higher|lower|faster|slower|larger|smaller|greater|fewer|better|worse) than\b|(?:有意|示した|示された|高かった|低かった|増加した|減少した)", "it reports a result", 8),
    ("given", ("introduction", "related", "methods"), r"\b(?:has|have) been (?:shown|reported|established|demonstrated|found)\b|\b(?:is|are) (?:well[- ])?known\b|\b(?:previous|prior|earlier) (?:work|studies|research)\b|\b(?:showed|reported|demonstrated|established|found) that\b|(?:知られている|報告されている|先行研究)", "it reports what is known, with a citation", 5),
]
SMALL = set("the a an of in on to and or is are was were be been that this these those with for by at from as it its we our not than which between under into".split())


def sentences(text: str, clean: str) -> List[Tuple[int, int]]:
    """The whole sentences of the running text."""
    a, b = body(clean)
    rest = list(clean)
    for x, y in blocked(text, clean):
        for i in range(x, y):
            if rest[i] != "\n":
                rest[i] = "\x00"
    flat, out = "".join(rest), []
    for m in re.compile(r"(?:(?!\n[ \t]*\n|\\(?:item|begin|end|input|include|maketitle|tableofcontents|newpage|clearpage|label|noindent|centering)\b)[^\x00])+").finditer(flat, a, b):
        cuts = [m.start()] + [m.start() + s.end() for s in SENTENCE.finditer(m[0])] + [m.end()]
        for i, j in zip(cuts, cuts[1:]):
            part = clean[i:j]
            i, j = i + len(part) - len(part.lstrip()), i + len(part.rstrip())
            part = clean[i:j]
            if len(part) > 24 and re.search(r"[.!?。！？][}\"')\]]*$", part) and re.match(r"[A-Z\\$\"`(\u3040-\u9fff]", part) and whole(part) and re.search(r"[A-Za-z\u3040-\u9fff]{3}", plain(part)) and "%%% " not in text[i:j]:
                if not text[i:j].lstrip().startswith("%"):
                    out.append((i, j))
    return out


def content(t: str) -> set:
    return {w for w in re.findall(r"[a-z]{3,}|[\u3040-\u9fff]{2}", t.lower()) if w not in SMALL}


def guess(path: str, text: str) -> dict:
    """A first suggestion from the wording alone. It finds the phrases papers use, not what they mean."""
    paper, clean = parse(path, text), mask(text)
    role = lambda i: next((s.role for s in reversed(paper.outline) if s.start < i), "introduction" if paper.outline else "")
    items, count = [], {}
    ours = {n.id for n in paper.nodes.values()}

    def add(kind: str, a: int, b: int, why: str, **more) -> dict:
        n = count[kind] = count.get(kind, 0) + 1
        while f"{PREFIX[kind]}{n}" in ours:
            n = count[kind] = n + 1
        x = dict(id=f"{PREFIX[kind]}{n}", kind=WORD.get(kind, kind), quote=text[a:b], why=why, at=a, **more)
        items.append(x)
        return x
    found = sentences(text, clean)
    pool: Dict[str, List[Tuple[int, int, int]]] = {}
    for a, b in found:
        here, said = role(a), plain(clean[a:b])
        for kind, where, pattern, _, _ in RULES:
            if where is not None and here not in where or not re.search(pattern, said, re.I):
                continue
            if kind == "given" and "\\cite" not in clean[a:b] or kind == "claim" and re.search(r"\\\w*cite", clean[a:b]):
                continue
            refs = [x for m in REFS.finditer(clean[a:b]) for x in m[1].split(",") if x.strip() in paper.nodes]
            pool.setdefault(kind, []).append((-2 * bool(refs) - bool(re.search(r"\bp\s*[<=>]|[=<>]\s*\\?\d", said)) - (here == "conclusion"), a, b))
            break
    if "conclusion" not in pool:
        last = next((x for x in found if role(x[0]) == "conclusion"), None)
        if last and not any(last[0] == a for v in pool.values() for _, a, _ in v):
            pool["conclusion"] = [(0, *last)]
    for kind, _, _, why, most in RULES:
        for _, a, b in sorted(sorted(pool.get(kind, []))[:most], key=lambda x: x[1]):
            more = {}
            if kind == "given":
                more["cite"] = ", ".join(dict.fromkeys(k.strip() for m in re.finditer(r"\\\w*cite\w*\*?(?:\[[^\]]*\])*\{([^}]*)\}", clean[a:b]) for k in m[1].split(",")))
            if kind == "rebuttal":
                more["concede"] = bool(re.search(r"limitation|caveat|may not|限界", plain(clean[a:b]), re.I))
            add(kind, a, b, why, **more)
    for a, b, said in unlabelled(clean):
        kind = "table" if clean.rfind("\\begin{table", 0, a) > clean.rfind("\\begin{figure", 0, a) else "figure"
        add(kind, a, b, "it has no label yet, so nothing can rest on it")
    links = []
    for x in items:
        if x["kind"] in ("claim", "conclusion"):
            refs = [y.strip() for m in REFS.finditer(x["quote"]) for y in m[1].split(",")]
            refs = [y for y in dict.fromkeys(refs) if y in paper.nodes and paper.nodes[y].kind in ("figure", "table", "equation", "claim", "given")]
            if refs:
                links.append({"from": refs, "to": x["id"], "how": "empirical", "assuming": []})
    claims = [x["id"] for x in items if x["kind"] == "claim"]
    for k in (x for x in items if x["kind"] == "conclusion"):
        if claims:
            links.append({"from": claims, "to": k["id"], "how": "empirical", "assuming": []})
    says = []
    for _, _, a, b in paper.loose:
        mine = content(plain(clean[a:b]))
        score, best = max(((len(mine & c) / max(1, min(len(mine), len(c))), x["id"]) for x in items if x["kind"] in ("question", "claim", "conclusion") for c in [content(plain(x["quote"]))]), default=(0, ""))
        if score >= .5:
            says.append(dict(quote=text[a:b], id=best))
    return dict(items=sorted(items, key=lambda x: x["at"]), links=links, abstract=says)


def bare_paper(paper) -> bool:
    """Has nobody marked anything yet?"""
    return not paper.logic and not any(n.env in OURS for n in paper.nodes.values())


def request(name: str, text: str, paper) -> str:
    labels = "\n".join(f"- {n.id}: {n.kind}, {n.text}" for n in paper.nodes.values()) or "None."
    return f"# Objects that are there already\n\n{labels}\n\n# Paper ({name})\n\n<manuscript>\n{text}</manuscript>\n"


def standalone(prompt: str) -> str:
    return TASK + "\n" + prompt + HOW + json.dumps(SCHEMA, ensure_ascii=False) + "\n"

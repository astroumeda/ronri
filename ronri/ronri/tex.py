"""Reading a LaTeX paper as a program.

The .tex file is the only source. Every object keeps its exact span in the file, so the argument map
and the paper are two views of the same text:

    \\begin{claim}[options]{C1} ... \\end{claim}      a statement
    \\label{fig:x} in a figure, table or equation   an object that can stand in logic
    \\label{thm:x} in a theorem, lemma, definition  a claim or a given
    \\begin{logic} fig:x ->[A1] C1 \\end{logic}       the inferences
"""
from __future__ import annotations

import bisect
import os
import re
from typing import Dict, List, Optional, Tuple

from .model import STRENGTH_WORD, Hidden, Node, Paper, Section, State
from .parser import ATTRS, GROUNDS, ID, Reader, names, suggest
from .table import grid

OURS = {"question": "question", "given": "given", "assumption": "assume", "evidence": "evidence",
        "claim": "claim", "hypothesis": "hypothesis", "rebuttal": "rebuttal", "conclusion": "conclusion"}
ENV_OF = {v: k for k, v in OURS.items()}
OURS.update({"ronri" + k: v for k, v in OURS.items()})  # the same under a name that no class or preamble has taken
FLOATS = {"figure": "figure", "wrapfigure": "figure", "sidewaysfigure": "figure", "subfigure": "figure",
          "table": "table", "wraptable": "table", "sidewaystable": "table", "subtable": "table", "longtable": "table"}
EQUATIONS = {"equation", "align", "gather", "multline", "eqnarray", "alignat", "flalign"}
THEOREMS = {"theorem": "claim", "lemma": "claim", "proposition": "claim", "corollary": "claim", "claim": "claim", "conjecture": "claim",
            "fact": "given", "definition": "given", "axiom": "given", "assumption": "assume", "hypothesis": "hypothesis", "postulate": "assume"}
LEVEL = {"chapter": 0, "section": 1, "subsection": 2, "subsubsection": 3, "paragraph": 4}
ROLES = [("introduction", r"introduction|motivation|序論|はじめに|緒言"), ("related", r"related|previous work|background|先行研究|背景"),
         ("methods", r"method|material|approach|procedure|experimental (?:setup|design)|方法|手法"),
         ("results", r"result|experiment|evaluation|finding|結果|実験"),
         ("discussion", r"discussion|limitation|考察|議論"), ("conclusion", r"conclusion|concluding|summary|結論|まとめ|おわりに")]
SKIP = re.compile(r"\\begin\{(verbatim\*?|Verbatim|lstlisting|minted|comment|logic|ronristory|story)\}([\s\S]*?)\\end\{\1\}|\\verb\*?([^\sa-zA-Z*])[^\n]*?\3|\\[\s\S]|%[^\n]*")
CONFLICT = re.compile(r"^<{7}(?: (.*))?\n([\s\S]*?)(?:^\|{7}[^\n]*\n[\s\S]*?)?^={7}\n([\s\S]*?)^>{7}(?: (.*))?(?:\n|\Z)", re.M)  # what git leaves of a merge it could not make
REFS = re.compile(r"\\(?:[cC]|auto|name|eq|page|sub|v|V)?ref\*?\s*\{([^}]*)\}")
SENTENCE = re.compile(r"(?<![A-Z]\.)(?<!\be\.g\.)(?<!\bi\.e\.)(?<!\bFig\.)(?<!\bEq\.)(?<!\bal\.)(?<!\bvs\.)(?<!\bcf\.)(?<!\bSec\.)(?<!\bNo\.)(?<=[.!?])[}\"')\]]*\s+(?=[A-Z0-9\\$\"(])|(?<=[。！？])[}」』）]*\s*")
STEP = re.compile(r"\\(begin|end)\s*\{([^{}]*)\}|\\(chapter|section|subsection|subsubsection|paragraph)(\*?)(?![a-zA-Z])|\\(label|states|val|title|abstract)\s*(?=\{)|\\(appendix)\b|\\(input|include|subfile|(?:sub)?import)(?![a-zA-Z@])(?:\s*\{([^}]*)\}|[ \t]+([\w./\-]+))|\\(hide)(?![a-zA-Z])\s*(?=[\[{])")


def ours_story(text: str, env: str, inner: str) -> bool:
    """A class or a preamble may have a story of its own, which is a part of the text."""
    return env != "story" or (not inner.strip() or re.search(r"\\(?:beat|aside)(?![a-zA-Z])|\A\s*\[\s*(?:one|agreed)\s*=", inner) is not None) and not re.search(r"\\(?:(?:sp)?newtheorem|declaretheorem|newenvironment|NewDocumentEnvironment)\*?\s*(?:\[[^\]]*\])?\s*\{story\}", text)


def opened(paper) -> str:
    """The masked text with the sentences of the story in it."""
    m, s = mask(paper.text), paper.story
    for b in [s.one] * bool(s.one) + s.beats if s else []:
        m = m[:b.inner[0]] + mask(paper.text[b.inner[0]:b.inner[1]]) + m[b.inner[1]:]
    return m


def mask(text: str) -> str:
    """The same length, with comments, verbatim material and logic blanked out."""
    blank = lambda x: re.sub(r"[^\n]", " ", x)

    def hide(m):
        if m[1]:
            head = len(m[1]) + 8
            if m[1] == "story" and not ours_story(text, m[1], m[2]):
                return m[0][:head] + SKIP.sub(hide, m[2]) + m[0][head + len(m[2]):]
            return m[0][:head] + blank(m[2]) + m[0][head + len(m[2]):]
        return blank(m[0]) if m[3] or m[0][0] == "%" else m[0]
    return SKIP.sub(hide, text)


def group(text: str, i: int, pair: str = "{}") -> int:
    """Position after the bracket that closes the one at i, or -1."""
    depth, k = 0, i
    while k < len(text):
        c = text[k]
        if c == "\\":
            k += 2
            continue
        if pair == "[]" and c == "{":
            k = group(text, k)
            if k < 0:
                return -1
            continue
        depth += (c == pair[0]) - (c == pair[1])
        k += 1
        if depth == 0:
            return k
    return -1


def plain(t: str) -> str:
    """Readable text: commands gone, their content and the mathematics kept."""
    t = re.sub(r"\\(?:label|cite\w*|index|vspace|hspace|footnote|includegraphics)\*?(?:\[[^\]]*\])*\s*\{[^{}]*\}", "", t)
    t = REFS.sub(lambda m: m[1], t)
    t = re.sub(r"\\(?:begin|end)\s*\{hidden\}(?:\[[^\]]*\])?|\\hide\s*(?:\[[^\]]*\])?(?=\s*\{)", " ", t)
    for _ in range(4):
        t = re.sub(r"\\(?:states|val)\s*\{[^{}]*\}\s*\{((?:[^{}]|\{[^{}]*\})*)\}", r"\1", t)
        t = re.sub(r"\\(?:emph|text\w*|uline|underline|mbox)\s*\{([^{}]*)\}", r"\1", t)
    parts = re.split(r"(\$[^$]*\$)", t)
    for i in range(0, len(parts), 2):
        x = re.sub(r"\\([%&#_$])", r"\1", parts[i]).replace("~", " ").replace("``", "“").replace("''", "”").replace("---", "—").replace("--", "–")
        parts[i] = re.sub(r"\\[a-zA-Z]+\*?|\\\\|[{}]", " ", x)
    return re.sub(r"\s+([.,;:])", r"\1", " ".join("".join(parts).split())).strip()


def first(t: str) -> str:
    return SENTENCE.split(t.strip(), maxsplit=1)[0].strip().rstrip(".。").strip()


def options(t: str) -> List[Tuple[str, str]]:
    """key=value pairs, split at the commas outside braces."""
    out, depth, cur = [], 0, ""
    for c in t + ",":
        depth += (c in "{[") - (c in "}]")
        if c == "," and depth == 0:
            if cur.strip():
                key, _, val = cur.partition("=")
                val = val.strip()
                out.append((key.strip(), val[1:-1] if val.startswith("{") and val.endswith("}") else val))
            cur = ""
        else:
            cur += c
    return out


class TexReader(Reader):
    def read(self) -> Paper:
        t = self.p.text
        m = self.m = mask(t)
        self.lines = [0] + [i + 1 for i, c in enumerate(t) if c == "\n"]
        begin = re.search(r"\\begin\s*\{document\}", m)
        stop = next(reversed(list(re.finditer(r"\\end\s*\{document\}", m))), None)  # an earlier one is behind a condition
        self.head, self.stop = begin.end() if begin else 0, stop.start() if stop else len(t)
        self.theorem = {k: (v, k) for k, v in THEOREMS.items()}
        for x in re.finditer(r"\\(?:newtheorem|declaretheorem)\*?\s*(?:\[[^\]]*\])?\s*\{(\w+)\}\s*(?:\[\w+\])?\s*(?:\{([^}]*)\})?", m[:self.head]):
            word = (x[2] or x[1]).strip().lower()
            if word in THEOREMS:
                self.theorem[x[1]] = (THEOREMS[word], word)
        self.redefined = self.p.taken = {x[1] for x in re.finditer(r"\\(?:(?:sp)?newtheorem|declaretheorem|newenvironment|newproof|newdefinition|NewDocumentEnvironment)\*?\s*(?:\[[^\]]*\])?\s*\{(\w+)\}", m[:self.head])}
        if begin and not re.search(r"\\(?:usepackage|RequirePackage)\s*(?:\[[^\]]*\])?\s*\{[^}]*\bronri\b", m[:self.head]):
            uses = re.search(r"\\begin\s*\{(?:logic|question|evidence|rebuttal|conclusion)\}|\\states\s*\{", m)
            if uses:
                self.error("latex", "the preamble does not load ronri", self.at(begin.start()), "add  \\usepackage{ronri}")
        for x in CONFLICT.finditer(t):
            self.error("conflict", f"two versions of this passage were left by git: {x[1] or 'one side'} and {x[4] or 'the other'}", self.at(x.start()), "keep one of them, or write a third, and take the marks away")
        from .parts import PartsError, split
        try:
            split(t)
        except PartsError as e:
            self.error("parts", str(e), e.line, "undo the change, or restore the two lines that mark this file")
        self.scan()
        from .story import read
        read(self)
        self.logic_blocks()
        self.resolve()
        self.p.nodes = dict(sorted(self.p.nodes.items(), key=lambda kv: (kv[1].start < 0, kv[1].start)))
        return self.p

    def at(self, i: int) -> int:
        return bisect.bisect_right(self.lines, i)

    def arg(self, i: int, pair: str = "{}") -> Tuple[int, int]:
        """Span of the content of the bracket group that starts at or right after i; (-1, -1) if there is none."""
        while i < len(self.m) and self.m[i] in " \t\n":
            i += 1
        if i >= len(self.m) or self.m[i] != pair[0]:
            return -1, -1
        k = group(self.m, i, pair)
        return (i + 1, k - 1) if k > 0 else (-1, -1)

    # ---- structure ----
    def state(self, i: int, k: int, section: Optional[int], abstract: bool) -> None:
        """\\states at i, whose arguments begin at k."""
        a, b = self.arg(k)
        c, d = self.arg(b + 1) if b >= 0 else (-1, -1)
        if c < 0:
            self.error("latex", "\\states takes two arguments: \\states{C1}{text}", self.at(i))
            return
        self.p.states.append(State(self.p.text[a:b].strip(), plain(self.m[c:d]), self.at(i), i, d + 1, section, abstract))

    def value(self, i: int, k: int) -> None:
        """\\val at i, whose arguments begin at k."""
        t = self.p.text
        a, b = self.arg(k)
        c, d = self.arg(b + 1) if b >= 0 else (-1, -1)
        if c < 0:
            self.error("latex", "\\val takes two arguments: \\val{expression}{number}", self.at(i))
            return
        expr = t[a:b].strip()
        source = re.fullmatch(r"cite\s*=(?!=)\s*(.*)", expr, re.S)
        (self.p.free if source or not expr else self.p.values).append((self.at(i), source[1].strip() if source else expr, t[c:d].strip(), c, d))

    def scan(self) -> None:
        p, t, m = self.p, self.p.text, self.m
        stack: List[dict] = []
        labels: Dict[str, int] = {}
        spots: Dict[str, int] = {}
        p.full = any("full" in names(x[1]) for x in re.finditer(r"\\usepackage\s*\[([^\]]*)\]\s*\{ronri\}", m[:self.head]))
        counters, appendix, included = [0] * 5, False, False
        top = ""
        title = re.search(r"\\title\s*(?:\[[^\]]*\])?\s*(?=\{)", m)
        if title:
            a, b = span = self.arg(title.end())
            p.meta["title"] = plain(m[a:b])
            p.meta["title_span"] = f"{a},{b}"
            if a < self.head:  # usually it stands in the preamble, where nothing else is read
                for x in re.finditer(r"\\states\s*(?=\{)", m[a:b]):
                    self.state(a + x.start(), a + x.end(), None, False)
        bib = re.search(r"\\(?:bibliography|addbibresource)\s*\{([^}]*)\}", m)
        if bib:
            p.meta["bibliography"] = bib[1]
        for x in STEP.finditer(m, self.head, self.stop):
            i = x.start()
            here = len(p.outline) - 1 if p.outline else None
            if x[1] == "begin":
                env = x[2].strip()
                e = dict(env=env, base=env.rstrip("*"), start=i, body=x.end(), id="", section=here, labels=[], opts=(-1, -1))
                self.open(e, stack)
                stack.append(e)
            elif x[1] == "end":
                env = x[2].strip()
                k = next((k for k in reversed(range(len(stack))) if stack[k]["env"] == env), None)
                if k is None:
                    self.error("latex", f"\\end{{{env}}} has no \\begin", self.at(i))
                    continue
                for lost in stack[k + 1:]:
                    self.error("latex", f"\\begin{{{lost['env']}}} is not closed before \\end{{{env}}}", self.at(lost["start"]))
                e = stack[k]
                del stack[k:]
                e["inner_end"], e["end"] = i, x.end()
                self.close(e)
            elif x[3]:
                k = x.end()
                short = self.arg(k, "[]")
                a, b = self.arg(short[1] + 1 if short[0] >= 0 else k)
                if a < 0:
                    continue
                level = LEVEL[x[3]]
                if not x[4] and level < 4:
                    counters[level] += 1
                    counters[level + 1:] = [0] * (4 - level)
                num = [str(c) for c in counters[(0 if counters[0] else 1):level + 1]]
                if appendix and num:
                    num[0] = chr(64 + int(num[0] or 0)) if num[0].isdigit() and 0 < int(num[0]) < 27 else num[0]
                name = plain(m[a:b])
                role = next((r for r, w in ROLES if re.search(w, name, re.I)), "")
                if level <= 1:
                    top = "" if appendix else role
                lab = re.match(r"\s*\\label\s*\{([^}]*)\}", m[b + 1:b + 200])
                p.outline.append(Section(level, name, self.at(i), i, role or top, lab[1] if lab else "", "" if x[4] or level > 3 else ".".join(num)))
            elif x[5] == "label":
                a, b = self.arg(x.end())
                name = t[a:b].strip()
                if name in labels:
                    self.error("duplicate", f"the label {name} is already used on line {labels[name]}", self.at(i))
                labels.setdefault(name, self.at(i))
                spots.setdefault(name, i)
                e = next((e for e in reversed(stack) if e["kind"] or e["base"] in EQUATIONS), None)
                if e and (not e["labels"] or e["base"] in EQUATIONS):
                    e["labels"].append((name, i))
            elif x[5] == "states":
                self.state(i, x.end(), here, any(e["env"] == "abstract" for e in stack))
            elif x[5] == "val":
                self.value(i, x.end())
            elif x[5] == "abstract":
                a, b = self.arg(x.end())
                p.abstract = (a, b, self.at(i))
            elif x[6]:
                appendix, counters = True, [0] * 5
            elif x[10]:
                opts = self.arg(x.end(), "[]")
                a, b = self.arg(opts[1] + 1 if opts[0] >= 0 else x.end())
                if a < 0:
                    self.error("latex", "\\hide takes an argument: \\hide{text}", self.at(i))
                    continue
                p.hides.append(Hidden(i, b + 1, plain(m[opts[0]:opts[1]]) if opts[0] >= 0 else "", (a, b), "word"))
            elif x[7]:
                included |= self.unopened(x[7], x[8] or x[9], i)
        for lost in stack:
            self.error("latex", f"\\begin{{{lost['env']}}} is never closed", self.at(lost["start"]))
        veil = lambda i: any(h.start <= i < h.end for h in p.hides)
        for s in p.states:
            s.hidden = veil(s.start)
            s.title = bool(title) and span[0] <= s.start < span[1]
            s.abstract = s.abstract or bool(p.abstract) and p.abstract[0] <= s.start < p.abstract[1]
        for n in p.nodes.values():
            around = [h for h in p.hides if h.start <= n.start and n.end <= h.end]
            if around:
                n.hidden = "self" if any(h.how == "option" and h.start == n.start or h.how == "block" and t[h.inner[0]:h.inner[1]].strip() == t[n.start:n.end] for h in around) else "inside"
        if p.abstract:
            a, b, _ = p.abstract
            self.sentences(a, b)
        if not included:
            for x in REFS.finditer(m, self.head, self.stop):
                for name in names(x[1]):
                    if name not in labels:
                        self.error("undefined", f"there is no \\label{{{name}}} to refer to", self.at(x.start()), suggest(name, labels))
                    elif veil(spots[name]) and not veil(x.start()):
                        p.lost.append((self.at(x.start()), name))

    def unopened(self, how: str, name: str, i: int) -> bool:
        """An \\input whose text is not here. Is anything missing because of it?"""
        from .parts import BEGIN, INPUT, trouble
        line = self.at(i)
        if BEGIN in self.p.source[line - 1]:
            return False
        file, why = trouble(self.path, self.p.text, INPUT.match(self.m, i)) if how in ("input", "include") else ("", f"\\{how} is not supported; use \\input")
        if why == "missing":
            self.warn("input", f"there is no file {name} next to the paper", line)
        elif why and why != "other":
            self.warn("input", f"\\{how}{{{name}}} is typeset but not checked", line, why)
        return bool(why)

    def open(self, e: dict, stack: List[dict]) -> None:
        """What is this environment, and does it carry its own name?"""
        env, base, k = e["env"], e["base"], e["body"]
        e["kind"], e["declared"] = "", None
        if env == "hidden":
            opts = self.arg(k, "[]") if self.m[k:k + 1] == "[" else (-1, -1)
            e.update(say=plain(self.m[opts[0]:opts[1]]) if opts[0] >= 0 else "", body=opts[1] + 1 if opts[0] >= 0 else k)
            return
        if env in OURS and env not in self.redefined:
            opts = self.arg(k, "[]")
            a, b = self.arg(opts[1] + 1 if opts[0] >= 0 else k)
            if a >= 0:
                e.update(kind=OURS[env], id=self.p.text[a:b].strip(), opts=opts, body=b + 1, ours=True)
                return
            if env not in THEOREMS or env == "claim":
                self.error("latex", f"\\begin{{{env}}} needs a name: \\begin{{{env}}}{{{env[0].upper()}1}}", self.at(e["start"]))
                return
        if base in FLOATS:
            e["kind"] = FLOATS[base]
        elif env in self.theorem:
            e["kind"], word = self.theorem[env]
            e["declared"] = {"claim": 1 if word == "conjecture" else 3}.get(e["kind"])
            opts = self.arg(k, "[]")
            if opts[0] >= 0:
                e.update(title=self.m[opts[0]:opts[1]], body=opts[1] + 1)

    def close(self, e: dict) -> None:
        a, b = e["body"], e["inner_end"]
        if e["env"] == "hidden":
            self.p.hides.append(Hidden(e["start"], e["end"], e["say"], (a, b), "block"))
            return
        if e["env"] == "abstract":
            self.p.abstract = (a, b, self.at(e["start"]))
            return
        raw, clean = self.p.text[a:b], self.m[a:b]
        if e["base"] in EQUATIONS:
            for name, i in e["labels"]:
                rows = [0] + [x.end() for x in re.finditer(r"\\\\", clean)] + [len(clean)] if e["base"] not in ("equation", "multline") else [0, len(clean)]
                k = next(k for k in range(len(rows) - 1) if rows[k] <= i - a < rows[k + 1] or k == len(rows) - 2)
                row = re.sub(r"\\label\s*\{[^}]*\}|\\(?:nonumber|notag)|\\\\$|(?<!\\)&", "", clean[rows[k]:rows[k + 1]])
                self.add(e, name, "equation", "$" + " ".join(row.split()).rstrip(".,; ") + "$", raw)
            return
        if not e["kind"]:
            return
        name = e["id"] or (e["labels"][0][0] if e["labels"] else "")
        if not name:
            return
        text = first(plain(clean))
        if e["base"] in FLOATS:
            cap = re.search(r"\\caption\*?\s*", clean)
            short = self.arg(a + cap.end(), "[]") if cap else (-1, -1)
            c, d = self.arg(short[1] + 1 if short[0] >= 0 else a + cap.end()) if cap else (-1, -1)
            raw = self.p.text[c:d] if c >= 0 else ""
            text = first(plain(self.m[c:d])) if c >= 0 else name
        elif e.get("title"):
            text = plain(e["title"]) + ": " + text
        node = self.add(e, name, e["kind"], text, raw)
        if node is None:
            return
        node.strength = e["declared"]
        image = re.search(r"\\includegraphics\*?\s*(?:\[[^\]]*\])?\s*\{([^}]*)\}", clean)
        if image:
            node.attrs["image"] = [image[1].strip()]
            if not self.image(image[1].strip()):
                self.error("missing-file", f"there is no image file {image[1].strip()}", self.at(a + image.start()))
        if node.kind == "table":
            self.p.tables[name] = grid(clean)
        if e["opts"][0] >= 0:
            self.read_options(node, self.p.text[e["opts"][0]:e["opts"][1]])
        if not node.text:
            self.error("latex", f"{name} is empty", node.line)

    def image(self, name: str) -> str:
        """The file that \\includegraphics{name} will find, or ""."""
        base, more = os.path.dirname(self.path), re.search(r"\\graphicspath\s*\{((?:\s*\{[^{}]*\})+)\s*\}", self.m)
        for folder in ["", *re.findall(r"\{([^{}]*)\}", more[1] if more else "")]:
            for ext in ("", ".pdf", ".png", ".jpg", ".jpeg", ".eps"):
                full = os.path.join(base, folder, name + ext)
                if os.path.isfile(full):
                    return full
        return name if name.startswith("example-image") else ""

    def add(self, e: dict, name: str, kind: str, text: str, raw: str) -> Optional[Node]:
        line = self.at(e["start"])
        if not re.fullmatch(ID, name):
            self.warn("syntax", f"\"{name}\" cannot be used in logic", line, "names consist of letters, digits, _ : . and -, and start with a letter")
            return None
        if name in self.p.nodes:
            if e["id"]:
                self.error("duplicate", f"{name} is already defined on line {self.p.nodes[name].line}", line)
            return None
        n = Node(name, kind, text, line, body=raw.strip(), section=e["section"], env=e["env"], start=e["start"], end=e["end"], inner=(e["body"], e["inner_end"]))
        found = [x for m in REFS.finditer(raw) for x in names(m[1])] + re.findall(r"\\states\s*\{([^}]+)\}", raw)
        found += [x for m in re.findall(r"\\val\s*\{([^}]*)\}", raw) for x in re.findall(rf"({ID})\s*\[", m)]
        n.mentions = [x for x in dict.fromkeys(found) if x != name]
        self.p.nodes[name] = n
        return n

    def read_options(self, node: Node, text: str) -> None:
        for key, val in options(text):
            if key == "strength":
                node.strength = STRENGTH_WORD.get(val)
                if node.strength is None:
                    self.error("syntax", f"there is no strength \"{val}\"", node.line, "use strict, empirical or conjecture")
            elif key == "short":
                node.text = plain(val) or node.text
                node.attrs["short"] = [val]
            elif key == "concede":
                if val.lower() not in ("no", "false"):
                    node.attrs["concede"] = ["yes"]
            elif key == "hide":
                if val.lower() not in ("no", "false"):
                    node.attrs["hide"] = [val]
                    self.p.hides.append(Hidden(node.start, node.end, plain(val), node.inner, "option"))
            elif key in GROUNDS and key != "cite":
                self.grounds(node, key, val)
            elif key in ATTRS:
                node.attrs[key] = names(val)
            else:
                self.error("syntax", f"{node.env} has no option \"{key}\"", node.line, suggest(key, [*ATTRS, *GROUNDS, "strength", "short", "hide"]))

    def sentences(self, a: int, b: int) -> None:
        cuts = [a] + [a + x.end() for x in SENTENCE.finditer(self.m[a:b])] + [b]
        for i, j in zip(cuts, cuts[1:]):
            text = plain(self.m[i:j])
            if re.search(r"\w", text) and not any(s.start < j and s.end > i for s in self.p.states):
                k = i + len(self.m[i:j]) - len(self.m[i:j].lstrip())
                end = i + len(self.m[i:j].rstrip())
                self.p.loose.append((self.at(k), text if len(text) < 80 else text[:79] + "…", k, end))

    # ---- logic ----
    def logic_blocks(self) -> None:
        t, lines = self.p.text, []
        for x in re.finditer(r"\\begin\{logic\}", self.m[:self.stop]):
            end = self.m.find("\\end{logic}", x.end())
            if end < 0 or x.start() < self.head:
                continue
            self.p.logic.append((x.end(), end, self.at(x.end())))
            no = self.at(x.end())
            block = t[x.end():end].split("\n")
            lines += [(no + k, y) for k, y in enumerate(block)]
        self.logic(lines, list(OURS))
        for n in self.p.nodes.values():  # a program is written on one line of a logic block
            if n.kind == "code":
                n.start = self.lines[n.line - 1]
                n.end = n.start + len(t[n.start:].split("\n", 1)[0])
                n.inner = (n.start + t[n.start:n.end].index("code") + 5, n.end)
                n.section = next((k for k in reversed(range(len(self.p.outline))) if self.p.outline[k].start < n.start), None)

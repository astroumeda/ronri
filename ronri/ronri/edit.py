"""Edits made from the map, applied to the LaTeX source. Everything outside the touched span stays byte for byte."""
from __future__ import annotations

import difflib
import re
from typing import Callable, List, Optional, Tuple

from . import story
from .define import MEASURE
from .logic import is_formula
from .model import ARROW, ARROW_OF, STRENGTH_NAME, Node, Paper
from .parts import BEGIN, END
from .parser import ATTACK, ATTRS, BASIS, CALL, GROUNDS, ID, RULE, names, parse, strip_comment
from .tex import ENV_OF, OURS, REFS, group, mask, options

PREFIX = {"question": "Q", "given": "G", "assume": "A", "evidence": "E", "claim": "C", "hypothesis": "H", "rebuttal": "R", "conclusion": "K",
          "figure": "fig:", "table": "tab:", "equation": "eq:"}
HOME = {"question": ["introduction"], "given": ["methods", "related", "introduction"], "assume": ["methods", "results"], "evidence": ["results"], "figure": ["results"],
        "table": ["results"], "equation": ["methods", "results"], "claim": ["results", "discussion"], "hypothesis": ["introduction", "methods"], "rebuttal": ["discussion", "results"], "conclusion": ["conclusion", "discussion"]}


class EditError(Exception):
    pass


def snippet(kind: str, name: str, text: str, file: str = "", env: str = "") -> str:
    if kind == "figure":
        return f"\\begin{{figure}}[t]\n  \\centering\n  \\includegraphics[width=.8\\linewidth]{{{file or name.split(':')[-1]}}}\n  \\caption{{{text}}}\n  \\label{{{name}}}\n\\end{{figure}}"
    if kind == "table":
        return (f"\\begin{{table}}[t]\n  \\centering\n  \\begin{{tabular}}{{lr}}\n"
                f"    \\hline\n    Group & Value \\\\\n    \\hline\n    A & 0 \\\\\n    B & 0 \\\\\n    \\hline\n  \\end{{tabular}}\n  \\caption{{{text}}}\n  \\label{{{name}}}\n\\end{{table}}")
    if kind == "equation":
        return f"\\begin{{equation}}\n  {text}\n  \\label{{{name}}}\n\\end{{equation}}"
    env = env or ENV_OF[kind]
    return f"\\begin{{{env}}}{{{name}}}\n{text}\n\\end{{{env}}}"


def written(now: dict) -> str:
    """Options as they are written in the source. A bare % would start a comment."""
    safe = lambda v: re.sub(r"(?<!\\)%", r"\\%", v)
    return ", ".join(f"{k}={{{safe(v)}}}" if re.search(r"[,\[\]= ]", v) else f"{k}={safe(v)}" if v else k for k, v in now.items())


def rule_line(premises: List[str], target: str, strength: int, labels=(), discharge=(), when: str = "") -> str:
    plain = [p for p in premises if p not in labels]
    left = ", ".join(plain or labels) or "..."
    tag = f"[{', '.join(labels)}] " if labels and plain else " " if not labels or not plain else ""
    head = f"lambda {', '.join(discharge)}: " if discharge else ""
    return f"{head}{left} {ARROW_OF[strength]}{tag}{target}" + (f" when {when}" if when else "")


class Editor:
    def __init__(self, path: str, text: str):
        self.path, self.text = path, text
        self._paper: Optional[Paper] = None

    @property
    def paper(self) -> Paper:
        if self._paper is None:
            self._paper = parse(self.path, self.text)
        return self._paper

    def splice(self, a: int, b: int, new: str) -> None:
        self.text = self.text[:a] + new + self.text[b:]
        self._paper = None

    def node(self, name: str) -> Node:
        n = self.paper.nodes.get(name)
        if n is None or n.start < 0:
            raise EditError(f"{name} is not in this file")
        return n

    def apply(self, op: dict) -> Optional[str]:
        fn = getattr(self, "op_" + str(op.get("op")), None)
        if fn is None:
            raise EditError(f"unknown edit: {op.get('op')}")
        return fn(**{k: v for k, v in op.items() if k != "op"})

    # ---- statements ----
    def fresh(self, kind: str) -> str:
        used = set(self.paper.nodes) | set(re.findall(r"\\label\s*\{([^}]*)\}", self.text))
        k = 1
        while f"{PREFIX[kind]}{k}" in used:
            k += 1
        return f"{PREFIX[kind]}{k}"

    def section_end(self, index: int) -> int:
        p, me = self.paper, self.paper.outline[index]
        after = next((s.start for s in p.outline[index + 1:] if s.level <= me.level), None)
        return after if after is not None else self.tail()

    def tail(self) -> int:
        """The end of the prose: before the bibliography, or before \\end{document}."""
        clean = mask(self.text)
        m = re.search(r"\\(?:bibliographystyle|bibliography|printbibliography|begin\s*\{thebibliography\}|appendix\b|end\s*\{document\})", clean)
        return m.start() if m else len(self.text)

    def insert_block(self, at: int, block: str) -> None:
        while True:  # a section that ends with its file goes on inside that file
            m = re.search(rf"(?:^.* {BEGIN}|^{END}).*\n(?:[ \t]*(?:%(?!%% (?:from|to) here).*)?\n)*\Z", self.text[:at], re.M)
            if not m:
                break
            at = m.start()
        head = self.text[:at].rstrip()
        rest = self.text[at:].lstrip("\n")
        self.text = head + "\n\n" + block + "\n\n" + rest
        self._paper = None

    def op_add_node(self, kind: str, text: str = "", after: str = "", id: str = "", file: str = "") -> str:
        if kind not in PREFIX:
            raise EditError(f"unknown kind: {kind}")
        name = id or self.fresh(kind)
        if name in self.paper.nodes:
            raise EditError(f"{name} is already in use")
        body = text.strip() or {"question": "What do we want to know?", "equation": "a = b"}.get(kind, f"Describe {name} here.")
        block, p = snippet(kind, name, body, file, self.paper.env_for(ENV_OF[kind]) if kind in ENV_OF else ""), self.paper
        near = p.nodes.get(after)
        roles = [r for r in HOME[kind] if any(s.role == r and s.level <= 1 for s in p.outline)]
        if near and near.start >= 0 and (not roles or near.section is not None and p.outline[near.section].role in HOME[kind]):
            at = near.end if near.kind != "code" else self.text.index("\\end{logic}", near.end) + len("\\end{logic}")
            self.splice(at, at, "\n\n" + block)
        elif roles:
            index = next(i for i, s in enumerate(p.outline) if s.role == roles[0] and s.level <= 1)
            end = self.section_end(index)
            logic = [a for a, b, _ in p.logic if p.outline[index].start < a < end]  # keep the logic at the end of the section
            rest = lambda a: re.sub(r"(?m)^.*%%% (?:from|to) here: .*$", "", self.text[a:end].split("\\end{logic}", 1)[-1]).strip()
            stop = self.text.rfind("\\begin", 0, logic[-1]) if logic and not rest(logic[-1]) else end
            self.insert_block(stop, block)
        else:
            self.insert_block(self.tail(), block)
        return name

    def op_set_node(self, id: str, body: Optional[str] = None, strength: Optional[int] = 0, attrs: Optional[dict] = None, kind: str = "", name: str = "") -> str:
        n = self.node(id)
        if n.kind == "code" and (body is not None or attrs or strength or kind):
            raise EditError(f"{id} is a program; change its line in the source")
        if body is not None:
            if n.kind in ("figure", "table"):
                m = re.search(r"\\caption\*?\s*(?:\[[^\]]*\])?\s*\{", self.text[n.inner[0]:n.inner[1]])
                if not m:
                    raise EditError(f"{id} has no \\caption")
                a = n.inner[0] + m.end()
                self.splice(a, a + len(n.body) if self.text[a:].startswith(n.body) else a + self.text[a:].index("}"), body.strip())
            else:
                raw = self.text[n.inner[0]:n.inner[1]]
                lead, trail = raw[:len(raw) - len(raw.lstrip())] or "\n", raw[len(raw.rstrip()):] or "\n"
                self.splice(n.inner[0], n.inner[1], lead + body.strip() + trail)
            n = self.node(id)
        if attrs and n.env not in OURS and set(attrs) <= GROUNDS:
            self.op_ground(id, attrs)
            n = self.node(id)
        elif attrs or strength != 0:
            if n.env not in OURS:
                raise EditError(f"{id} is a {n.env} environment, which takes no options")
            m = re.match(r"\\begin\s*\{\w+\}\s*(\[)?", self.text[n.start:])
            a = b = n.start + m.end()
            if m[1]:
                a, b = a - 1, self.text.index("{", self.text.rindex("]", a, n.inner[0])) if "]" in self.text[a:n.inner[0]] else a
                b = self.text.rindex("]", a, b) + 1
            now = dict(options(self.text[a + 1:b - 1])) if m[1] else {}
            for key, val in (attrs or {}).items():
                if key not in ATTRS | GROUNDS | {"short", "hide"}:
                    raise EditError(f"unknown option: {key}")
                val = [val] if isinstance(val, str) else val
                now.pop(key, None)
                if val:
                    now[key] = "" if key == "concede" else ", ".join(val)
            if strength != 0:
                now.pop("strength", None)
                if strength:
                    now["strength"] = STRENGTH_NAME[strength]
            made = written(now)
            self.splice(a, b, f"[{made}]" if made else "")
        if kind and kind != n.kind:
            n = self.node(id)
            if n.env not in OURS or kind not in ENV_OF:
                raise EditError("only statements can change their kind")
            close, env = self.text.rindex("{", n.start, n.end), self.paper.env_for(ENV_OF[kind])
            self.splice(close, n.end, f"{{{env}}}")
            head = self.text.index("{", n.start)
            self.splice(head, self.text.index("}", head) + 1, f"{{{env}}}")
        if name and name != id:
            self.op_rename(id, name)
            return name
        return id

    def op_ground(self, id: str, attrs: dict) -> str:
        """What makes a labelled figure, table or equation true is said in a line of logic:  basis eq:a: cite=key"""
        found = next(((no, m[2]) for a, b, first in self.paper.logic for no, x in enumerate(self.text[a:b].split("\n"), first)
                      for m in [BASIS.match(strip_comment(x.strip()))] if m and m[1] == id), None)
        now = dict(options(found[1])) if found else {}
        for key, val in attrs.items():
            now.pop(key, None)
            if val:
                now[key] = val if isinstance(val, str) else ", ".join(val)
        line = f"basis {id}: {written(now)}"
        if found:
            a, b, old = self.logic_line(found[0])
            self.splice(a, b, self.relined(old, line)) if now else self.op_delete_line(found[0])
        elif now:
            self.add_logic(line, id)
        return id

    def op_hide(self, id: str, on: bool = True, say: str = "") -> str:
        """Keep it in the source, but out of the printed paper. In its place stands say, if anything."""
        n, say = self.node(id), " ".join(say.split())
        if n.kind == "code":
            raise EditError(f"{id} is a program, which is never printed")
        own = next((h for h in self.paper.hides if h.how == "block" and self.text[h.inner[0]:h.inner[1]].strip() == self.text[n.start:n.end]), None)
        if not on and n.hidden != "self":
            raise EditError(f"{id} lies in a hidden passage; show the passage instead" if n.hidden else f"{id} is not hidden")
        if n.env in OURS and not own:
            return self.op_set_node(id, attrs=dict(hide=[say] if on else []))
        a, b = (own.start, own.end) if own else (n.start, n.end)
        body = self.text[n.start:n.end]
        self.splice(a, b, f"\\begin{{hidden}}{f'[{say}]' if say else ''}\n{body}\n\\end{{hidden}}" if on else body)
        return id

    def op_match(self, table: str, program: str) -> None:
        """Every number of the table has to be what the program reports."""
        self.node(table), self.node(program)
        self.add_logic(f"assert {table} == {program}", table)

    def op_add_code(self, id: str, file: str, args: str = "", reads: str = "", makes: str = "") -> str:
        """code id = run("file", ...) at the top of the first logic block."""
        if not re.fullmatch(ID, id) or id in self.paper.nodes:
            raise EditError(f"{id} cannot be used as a name here")
        quote = lambda x: '"' + x.replace('"', "") + '"'
        many = lambda key, v: [f"{key}={quote(v[0])}" if len(v) == 1 else f"{key}=[{', '.join(map(quote, v))}]"] if v else []
        line = f"code {id} = run({', '.join([quote(file), *map(quote, args.split()), *many('reads', names(reads)), *many('makes', names(makes))])})"
        if self.paper.logic:
            a = self.paper.logic[0][0]
            self.splice(a, a, f"\n  {line}")
        else:
            self.add_logic(line, "")
        return id

    def places(self) -> List[Tuple[int, int]]:
        """Every span in which names of objects occur."""
        clean, out = mask(self.text), [(a, b) for a, b, _ in self.paper.logic]
        for m in re.finditer(r"\\(?:label|states|val)\s*\{([^}]*)\}", clean):
            out.append(m.span(1))
        out += [m.span(1) for m in REFS.finditer(clean)]
        for n in self.paper.nodes.values():
            if n.env in OURS and n.start >= 0:
                out.append((n.start, n.inner[0]))
        s = self.paper.story
        if s:
            out += [b.tied for b in s.beats] + [a.name for a in s.asides if a.what in self.paper.nodes]
            if s.one:
                out += [(s.one.start + x.start(1), s.one.start + x.end(1)) for x in story.TIED.finditer(self.text[s.one.start:s.one.end])]
            out += [(s.opts[0] + a, s.opts[0] + b) for key, _, a, b in story.pieces(self.text[s.opts[0]:s.opts[1]]) if key == "held"] if s.opts[0] >= 0 else []
        return sorted(set(out))

    def op_rename(self, id: str, name: str) -> str:
        self.node(id)
        if not re.fullmatch(ID, name):
            raise EditError(f"\"{name}\" cannot be a name: use letters, digits, _ : . and -, starting with a letter")
        if name in self.paper.nodes:
            raise EditError(f"{name} is already in use")
        s = self.paper.story
        agreed = s is not None and story.status(self.text, s) == "agreed"
        word = re.compile(rf"\"[^\"\n]*\"|\$[^$\n]*\$|(?<=\d)\[[^\]\n]*\]|(?<![\w:.\-\\]){re.escape(id)}(?!\w|[:.\-]\w)")  # quoted names of rows, columns and files stay
        swap = lambda text: word.sub(lambda m: name if m[0] == id else m[0], text)

        def line(text: str) -> str:  # the unit in  unit s: s  is not the program s
            m = MEASURE.match(text.strip())
            at = text.rindex(m[2]) if m else 0
            return swap(text[:at]) + text[at:] if m else text if re.match(r"\s*unit\s", text) else swap(text)
        for a, b in reversed(self.places()):
            part = self.text[a:b]
            new = "\n".join(map(line, part.split("\n")))
            if new != part:
                self.text = self.text[:a] + new + self.text[b:]
        self._paper = None
        if agreed:  # another name is no other sentence
            self.story_head(seen=story.seen(self.text, self.paper.story))
        return name

    def op_delete_node(self, id: str) -> None:
        self.node(id)
        for other in list(self.paper.nodes.values()):
            if other.env in OURS and other.start >= 0:
                hit = {k: [x for x in v if x != id] for k, v in other.attrs.items() if k in ("source", "answers", "under", "negates") and id in v}
                if hit:
                    self.op_set_node(other.id, attrs=hit)
        n = self.node(id)
        a, b = n.start, n.end
        if self.text[b:b + 1] == "\n":
            b += 1
        while self.text[max(0, a - 2):a] == "\n\n" and self.text[b:b + 1] in ("\n", ""):
            a -= 1
        self.splice(a, b, "")

        whole = re.compile(rf"\"[^\"]*\"|\$[^$\n]*\$|(?<![\w:.\-])({re.escape(id)})(?![\w]|[:.\-]\w)")
        about = lambda text: any(m[1] for m in whole.finditer(text))

        def drop(line: str) -> Optional[str]:
            core = strip_comment(line.strip())
            m = RULE.match(core)
            if m:
                labels, away = names(m[4] or ""), names(m[1] or "")
                left = [] if m[2] == "..." else names(m[2])
                if about(m[5]):
                    return None
                left = [x for x in left if not (is_formula(x) and about(x))]  # a formula without one of its parts says something else
                if len(left) == len(names(m[2])) - (m[2] == "...") and id not in left + labels + away and not re.search(rf"(?<![\w:.\-]){re.escape(id)}(?=\s*\[)", m[6] or ""):
                    return line
                keep = lambda xs: [x for x in xs if x != id]
                when = "" if m[6] and re.search(rf"(?<![\w:.\-]){re.escape(id)}(?=\s*\[)", m[6]) else m[6] or ""
                return self.relined(line, rule_line(keep(left) + keep(labels), m[5], ARROW[m[3]], keep(labels), keep(away), when))
            m = ATTACK.match(core)
            if m:
                return None if id in m.groups() else line
            m = BASIS.match(core)
            if m:
                return None if m[1] == id else line
            m = MEASURE.match(core)
            if m:
                left = [x for x in names(m[1]) if not about(x)]
                return None if not left else line if len(left) == len(names(m[1])) else self.relined(line, f"unit {', '.join(left)}: {m[2]}")
            if is_formula(core) and about(core):  # C1 <=> C2 on a line of its own
                return None
            m = CALL.match(core)
            if m and (m[1] == id or id in [x.split("=")[-1].strip() for x in names(m[3])]):
                return None
            return line
        self.each_logic(drop)
        self.untie(id)
        for _ in range(200):  # unwrap \states{id}{text}
            s = next((s for s in self.paper.states if s.id == id), None)
            if not s:
                break
            whole = self.text[s.start:s.end]
            self.splice(s.start, s.end, whole[whole.index("{", whole.index("}")) + 1:-1])

    # ---- the story ----
    def tale(self):
        if self.paper.story is None:
            raise EditError("the paper has no story yet")
        return self.paper.story

    def beat(self, n: int):
        s = self.tale()
        if not 1 <= n <= len(s.beats):
            raise EditError(f"the story has no sentence {n}")
        return s.beats[n - 1]

    def story_head(self, **new: str) -> None:
        """Set or clear options of the story, and keep the others as they are."""
        s = self.tale()
        now = {k: self.text[s.opts[0] + a:s.opts[0] + b] for k, _, a, b in story.pieces(self.text[s.opts[0]:s.opts[1]])} if s.opts[0] >= 0 else {}
        now.update(new)
        a, b = (s.opts[0] - 1, s.opts[1] + 1) if s.opts[0] >= 0 else (s.inner[0], s.inner[0])
        self.splice(a, b, story.head(now))

    def untie(self, id: str) -> None:
        """A statement that is gone is told by no sentence. The sentences stay."""
        s = self.paper.story
        if s is None:
            return
        gone = lambda x: story.target(x)[1] == id
        for a in reversed(s.asides):
            if a.what == id:
                self.cut(a.start, a.end)
        for k in range(len(s.beats), 0, -1):
            b = self.beat(k)
            if any(map(gone, b.ties)):
                self.splice(*b.tied, ", ".join(x for x in b.ties if not gone(x)))
        one = self.tale().one
        if one and any(map(gone, one.ties)):
            raw = self.text[one.start:one.end]
            for x in reversed(list(story.TIED.finditer(raw))):
                left, end = [y for y in map(story.tie, names(x[1])) if not gone(y)], group(raw, x.end())
                if end > 0:
                    raw = raw[:x.start()] + (f"\\states{{{', '.join(left)}}}" + raw[x.end():end] if left else raw[x.end() + 1:end - 1]) + raw[end:]
            self.splice(one.start, one.end, raw)

    def cut(self, a: int, b: int) -> None:
        """Take something out, with its line if nothing else stands on it."""
        i, j = self.text.rfind("\n", 0, a) + 1, self.text.find("\n", b)
        if j >= 0 and not self.text[i:a].strip() and not self.text[b:j].strip():
            a, b = i, j + 1
        self.splice(a, b, "")

    def clean(self, *texts: str) -> None:
        if any(not story.sound(x) for x in texts):
            raise EditError("this text cannot stand in the story: its braces do not match, or it holds a command that does not belong there")

    def op_story_new(self, one: Optional[dict] = None, beats: Optional[List[dict]] = None, asides: Optional[List[dict]] = None) -> None:
        """Write the story, or put another in its place. Nobody has agreed to it yet."""
        beats, asides, p = beats or [], asides or [], self.paper
        self.clean(*([one["text"]] if one else []), *(x for b in beats for x in (b["text"], b.get("why") or "")), *(x for a in asides for x in (a["what"], a["reason"])))
        block = story.written(one, beats, asides, p.story.env if p.story else "ronristory" if "story" in p.taken else "story")
        if p.story:
            return self.splice(p.story.start, p.story.end, block)
        clean = mask(self.text)
        begin, make = re.search(r"\\begin\s*\{document\}", clean), re.search(r"\\maketitle(?![a-zA-Z])", clean)
        first = begin.end() if begin else 0
        front = [x.start() for x in re.finditer(r"\\begin\s*\{abstract\}|\\abstract(?![a-zA-Z])", clean) if x.start() >= first]
        self.insert_block(front[0] if front else make.end() if make and make.end() >= first else first, block)

    def op_story_set(self, n: int, text: Optional[str] = None, ties: Optional[List[str]] = None, why: Optional[str] = None) -> None:
        """Change one sentence, what it is tied to, or the reason beside it. 0 is the one sentence."""
        self.clean(text or "", why or "")
        if n == 0:
            old = self.tale().one
            ties, text = old.ties if old and ties is None else ties or [], text if text is not None else re.sub(r"^\\states\s*\{[^{}]*\}\s*\{([\s\S]*)\}$", r"\1", self.text[old.start:old.end].strip()) if old else ""
            return self.story_head(one=("\\states{" + ", ".join(ties) + "}{" + story.safe(text) + "}" if ties else story.safe(text)) if text.strip() else "")
        b = self.beat(n)
        why = b.why if why is None else why
        text = self.text[b.inner[0]:b.inner[1]] if text is None else story.safe(text)
        self.splice(b.start, b.end, "\\beat" + (f"[why={{{story.safe(why)}}}]" if why else "") + "{" + ", ".join(b.ties if ties is None else ties) + "}{" + text + "}")

    def op_story_add(self, ties: List[str], text: str = "") -> None:
        """A new sentence where its statement stands in the text, compared with the others."""
        p, s = self.paper, self.tale()
        nodes = [p.nodes[i] for x in ties for i in [story.target(x)[1]] if i in p.nodes]
        text = text or (nodes[0].text.rstrip(".。") + ("" if nodes[0].text[-1:] in "?？" else ".") if nodes else "")
        self.clean(text)
        at = min((n.start for n in nodes if n.start >= 0), default=len(self.text))
        place = lambda b: min((p.nodes[i].start for x in b.ties for neg, i in [story.target(x)] if not neg and i in p.nodes and p.nodes[i].start >= 0), default=-1)
        after = next((b for b in reversed(s.beats) if 0 <= place(b) <= at), None)
        row = "\\beat{" + ", ".join(ties) + "}{" + story.safe(text) + "}"
        before = s.beats[0] if s.beats else s.asides[0] if s.asides else None
        if after or not before:
            i = after.end if after else s.opts[1] + 1 if s.opts[0] >= 0 else s.inner[0]
            return self.splice(i, i, "\n  " + row + ("" if after or self.text[i:i + 1] == "\n" else "\n"))
        self.splice(before.start, before.start, row + "\n  ")

    def op_story_drop(self, n: int) -> None:
        if n == 0:
            return self.story_head(one="")
        b = self.beat(n)
        self.cut(b.start, b.end)

    def op_story_aside(self, what: str, reason: str) -> None:
        s = self.tale()
        self.clean(what, reason)
        old = next((a for a in s.asides if a.what.lower() == what.lower()), None)
        row = "\\aside{" + what + "}{" + story.safe(reason) + "}"
        if old:
            return self.splice(old.start, old.end, row)
        last = (s.asides or s.beats or [None])[-1]
        i = last.end if last else s.opts[1] + 1 if s.opts[0] >= 0 else s.inner[0]
        self.splice(i, i, "\n  " + row + ("" if last or self.text[i:i + 1] == "\n" else "\n"))

    def op_story_agree(self, by: str = "", on: str = "", seen: str = "", held: str = "") -> None:
        """The mark of a person. Without a name it is taken away."""
        by = " ".join(by.split())
        self.clean(by)
        if by and re.search(r"[{}]", by):
            raise EditError("a name has no braces")
        self.story_head(agreed=by, on=on if by else "", seen=seen if by else "", held=held if by else "")

    # ---- logic ----
    @staticmethod
    def relined(line: str, new: str) -> str:
        """The new statement with the indentation and the comment of the old line."""
        core = strip_comment(line)
        return line[:len(line) - len(line.lstrip())] + new + line[len(core):]

    def each_logic(self, change: Callable[[str], Optional[str]]) -> None:
        for a, b, _ in reversed(self.paper.logic):
            lines = self.text[a:b].split("\n")
            kept = [x for x in (change(y) if strip_comment(y.strip()) else y for y in lines) if x is not None]
            if kept != lines:
                self.text = self.text[:a] + "\n".join(kept) + self.text[b:]
        self._paper = None

    def add_logic(self, line: str, target: str) -> None:
        """Into the first logic block after the target, or the last one, or a new one right after the target."""
        p, n = self.paper, self.paper.nodes.get(target)
        blocks = p.logic
        if not blocks:
            block = f"\\begin{{logic}}\n  {line}\n\\end{{logic}}"
            if n and n.start >= 0:
                self.splice(n.end, n.end, "\n\n" + block)
            else:
                self.insert_block(self.tail(), block)
            return
        a, b, _ = next((x for x in blocks if n and x[0] > n.end), blocks[-1])
        body = self.text[a:b]
        old = [x for x in body.split("\n") if x.strip()]
        indent = old[-1][:len(old[-1]) - len(old[-1].lstrip())] if old and "\n" in body else "  "
        self.splice(a, b, body.rstrip() + f"\n{indent}{line}\n")

    def logic_line(self, no: int) -> Tuple[int, int, str]:
        for a, b, first in self.paper.logic:
            lines = self.text[a:b].split("\n")
            if first <= no < first + len(lines):
                at = a + sum(len(x) + 1 for x in lines[:no - first])
                return at, at + len(lines[no - first]), lines[no - first]
        raise EditError("this line is not in a logic block")

    def op_add_rule(self, premises: List[str], target: str, strength: int = 2, labels: Optional[List[str]] = None, discharge: Optional[List[str]] = None) -> str:
        holes = [r for r in self.paper.rules if r.target == target and r.hole and not r.silent]
        line = rule_line(premises, target, strength, labels or [], discharge or [])
        if holes and premises:
            a, b, old = self.logic_line(holes[0].line)
            self.splice(a, b, self.relined(old, line))
        else:
            self.add_logic(line, target)
        return target

    def op_set_rule(self, line: int, premises: Optional[List[str]] = None, strength: int = 0, labels: Optional[List[str]] = None,
                    discharge: Optional[List[str]] = None, when: Optional[str] = None) -> None:
        a, b, old = self.logic_line(line)
        m = RULE.match(strip_comment(old.strip()))
        if not m:
            raise EditError("this inference comes from a pattern; edit the line itself")
        lab = names(m[4] or "") if labels is None else labels
        left = ([] if m[2] == "..." else names(m[2])) if premises is None else premises
        new = rule_line([x for x in left if x not in lab] + lab, m[5], strength or ARROW[m[3]], lab,
                        names(m[1] or "") if discharge is None else discharge, (m[6] or "") if when is None else when)
        self.splice(a, b, self.relined(old, new))

    def op_add_premise(self, line: int, id: str, label: bool = False) -> None:
        m = RULE.match(strip_comment(self.logic_line(line)[2].strip()))
        if not m:
            raise EditError("this inference comes from a pattern; edit the line itself")
        left, lab = [] if m[2] == "..." else names(m[2]), names(m[4] or "")
        self.op_set_rule(line, left + ([] if label else [id]), labels=lab + ([id] if label else []))

    def op_delete_line(self, line: int) -> None:
        a, b, _ = self.logic_line(line)
        self.splice(a, min(b + 1, len(self.text)), "")

    def op_add_relation(self, a: str, b: str, how: str) -> None:
        """a <=> b, or exclusive(a, b)"""
        if how not in ("same", "exclusive"):
            raise EditError(f"unknown relation: {how}")
        self.node(a), self.node(b)
        self.add_logic(f"{a} <=> {b}" if how == "same" else f"exclusive({a}, {b})", b)

    def op_add_unit(self, value: str, unit: str, line: int = 0) -> None:
        """unit stats["speed"]: m/s, after the programs and units above the line that needs it."""
        self.paper.units.read(unit)
        new = f"unit {value}: {unit.replace('%', chr(92) + '%')}"
        for a, b, first in self.paper.logic:
            if first <= line <= first + self.text.count("\n", a, b):
                lines = self.text[a:b].split("\n")
                at = next((i for i, x in enumerate(lines) if strip_comment(x.strip())), len(lines) - 1)
                pad = re.match(r"\s*", lines[at])[0]
                for i in range(at, max(at, line - first)):
                    core = strip_comment(lines[i])
                    if re.match(rf"{pad}(?:code|unit)\s", core) and core.count("(") == core.count(")"):
                        at = i + 1
                self.splice(a, b, "\n".join(lines[:at] + [pad + new] + lines[at:]))
                return
        self.add_logic(new, "")

    def op_add_attack(self, src: str, dst: str) -> None:
        self.add_logic(f"{src} -x {dst}", src)

    def op_apply_pattern(self, name: str, target: str, args: dict, std: bool = False) -> str:
        if std and name not in self.paper.patterns:
            spot = next((r for a, b, no in self.paper.logic for r in range(no, no + self.text[a:b].count("\n") + 1)
                         if strip_comment(self.logic_line(r)[2]).strip().startswith("from std import")), None)
            if spot:
                a, b, old = self.logic_line(spot)
                self.splice(a, b, self.relined(old, strip_comment(old.strip()) + f", {name}"))
            else:
                line = f"from std import {name}"
                if self.paper.logic:
                    a = self.paper.logic[0][0]
                    self.splice(a, a, f"\n  {line}")
                else:
                    self.add_logic(line, target)
        self.add_logic(f"{target} = {name}({', '.join(f'{k}={v}' for k, v in args.items() if v)})", target)
        return target

    def op_replace(self, start: int, end: int, text: str) -> None:
        self.splice(start, end, text)

    # ---- abstract ----
    def op_state(self, id: str, text: str = "", start: int = -1, end: int = -1) -> None:
        """Tie the abstract to a statement: wrap an existing sentence, or add one."""
        p = self.paper
        if start >= 0:
            self.splice(start, end, f"\\states{{{id}}}{{{self.text[start:end]}}}")
            return
        said = f"\\states{{{id}}}{{{(text or p.nodes[id].text).strip().rstrip('.')}.}}"
        if p.abstract:
            a, b, _ = p.abstract
            self.splice(a, b, self.text[a:b].rstrip() + "\n" + said + "\n")
            return
        clean = mask(self.text)
        m = re.search(r"\\maketitle", clean) or re.search(r"\\begin\s*\{document\}", clean)
        at = m.end() if m else 0
        self.splice(at, at, f"\n\n\\begin{{abstract}}\n{said}\n\\end{{abstract}}")


# ---- comparing two texts ----
def hunks(old: str, new: str) -> List[dict]:
    a, b = old.splitlines(True), new.splitlines(True)
    return [dict(i=k, a0=i1, a1=i2, b0=j1, b1=j2, line=i1 + 1, old="".join(a[i1:i2]), new="".join(b[j1:j2]))
            for k, (tag, i1, i2, j1, j2) in enumerate(x for x in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes() if x[0] != "equal")]


def merge(old: str, new: str, picks: List[int]) -> str:
    a, out, at = old.splitlines(True), [], 0
    for h in hunks(old, new):
        out += a[at:h["a0"]] + [h["new"] if h["i"] in picks else h["old"]]
        at = h["a1"]
    return "".join(out + a[at:])

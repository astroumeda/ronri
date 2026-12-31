"""Parts of the language. Statements are nodes; an inference is an arrow from several premises to one target."""
from __future__ import annotations

import os
import re
from dataclasses import dataclass, field
from typing import Dict, FrozenSet, List, Optional, Tuple

from .units import Unit, Units

STRICT, EMPIRICAL, CONJECTURE = 3, 2, 1
STRENGTH_NAME = {STRICT: "strict", EMPIRICAL: "empirical", CONJECTURE: "conjecture"}
STRENGTH_WORD = {**{v: k for k, v in STRENGTH_NAME.items()}, "厳密": STRICT, "実証": EMPIRICAL, "予想": CONJECTURE}
ARROW = {"=>": STRICT, "->": EMPIRICAL, "~>": CONJECTURE}
ARROW_OF = {v: k for k, v in ARROW.items()}

KINDS = {
    "question": "question", "given": "given", "assume": "assumption", "evidence": "evidence",
    "claim": "claim", "hypothesis": "hypothesis", "rebuttal": "rebuttal", "conclusion": "conclusion",
    "figure": "figure", "table": "table", "equation": "equation", "code": "program", "formula": "formula",
}
WRITTEN = [k for k in KINDS if k != "formula"]  # a formula is not declared, only used
KIND_WORD = {**{k: k for k in WRITTEN}, "assumption": "assume", "program": "code", "仮説": "hypothesis",
             "問い": "question", "前提": "given", "仮定": "assume", "証拠": "evidence", "主張": "claim", "反論": "rebuttal", "結論": "conclusion"}
IS_A = {"figure": "evidence", "table": "evidence", "code": "evidence", "equation": "given"}  # a figure can be passed wherever evidence is expected

# Members of an assumption set: "A1" is the assumption itself, "¬R1" a conceded rebuttal, "?C1" an open hole.
Grade = Tuple[int, FrozenSet[str]]


@dataclass
class Node:
    id: str
    kind: str
    text: str
    line: int
    strength: Optional[int] = None
    attrs: Dict[str, List[str]] = field(default_factory=dict)
    body: str = ""
    section: Optional[int] = None              # index into Paper.outline
    imported: Optional[List[Grade]] = None     # grades brought in from another paper
    env: str = ""                              # the LaTeX environment it is written in
    start: int = -1                            # span of the whole environment in the source
    end: int = -1
    inner: Tuple[int, int] = (-1, -1)          # span of the prose inside it
    mentions: List[str] = field(default_factory=list)
    hidden: str = ""                           # not printed: "self" if it is hidden by itself, "inside" if it lies in a hidden passage


@dataclass
class Rule:
    premises: List[str]
    target: str
    strength: int
    line: int
    discharge: List[str] = field(default_factory=list)  # assumptions removed by lambda
    via: Optional[str] = None                           # the argument pattern it came from
    hole: bool = False                                  # ... -> C1
    silent: bool = False                                # already reported; stands in so that later checks can go on
    labels: List[str] = field(default_factory=list)     # assumptions written in [ ]
    when: str = ""                                      # condition over table values
    fixed: bool = False                                 # comes from an option such as source= or test=, not from a logic line
    made: bool = False                                  # follows from the meaning of a formula
    guard: str = ""                                     # the case of a def it belongs to; dropped if that case does not apply
    needs: List[str] = field(default_factory=list)      # what the object it was called on has to satisfy
    why: str = ""                                       # the question behind its condition
    call: str = ""                                      # the line of logic it came from


@dataclass
class Attack:
    src: str
    dst: str
    line: int


@dataclass
class Param:
    name: str
    kind: str
    question: str = ""
    default: Optional[str] = None
    unit: str = ""      # speed: number[m/s]


@dataclass
class Pattern:
    name: str
    params: List[Param]
    steps: List[tuple]          # ("let", name, expression, line), ("assert", expression, message, line), ("rule", rules, line), ("call", pattern, arguments, line), ("if", [(condition, steps)], line)
    line: int
    needs: List[str] = field(default_factory=list)            # what its object has to satisfy
    scope: Dict[str, str] = field(default_factory=dict)       # the fields of its object


@dataclass
class Function:
    """def with a value: its result is an expression over its parameters."""
    name: str
    params: List[Param]
    body: str
    line: int = 0


@dataclass
class Class:
    name: str
    fields: List[Param]
    asserts: List[Tuple[str, str, int]]     # condition, message, line
    methods: Dict[str, object]              # Pattern or Function
    line: int = 0
    bases: List[str] = field(default_factory=list)
    units: List[Tuple[int, str, str]] = field(default_factory=list)  # line, value, unit


@dataclass
class Program:
    """code stats = run("recall.py", ...): a program whose results the paper relies on."""
    id: str
    file: str
    line: int
    args: List[str] = field(default_factory=list)
    reads: List[str] = field(default_factory=list)   # files whose change makes the results stale
    makes: List[str] = field(default_factory=list)   # files it writes, such as a figure of the paper
    out: str = ""                                    # a JSON or CSV file with the results, instead of what it prints
    timeout: float = 600
    keep: bool = False                               # do not run again while code and data are unchanged


@dataclass
class Section:
    level: int
    title: str
    line: int
    start: int
    role: str = ""
    label: str = ""
    number: str = ""


@dataclass
class State:
    """\\states{id}{text}: a stretch of prose that expresses a node somewhere else in the paper."""
    id: str
    text: str
    line: int
    start: int
    end: int
    section: Optional[int] = None
    abstract: bool = False
    hidden: bool = False
    title: bool = False


@dataclass
class Hidden:
    """A stretch of the source that is kept but not printed."""
    start: int
    end: int
    say: str                     # printed in its place
    inner: Tuple[int, int]
    how: str                     # option, block or word


@dataclass
class Beat:
    """A sentence of the story, and the statements it tells."""
    ties: List[str]              # C1, or  not H2  for a hypothesis that is excluded
    text: str
    line: int
    start: int
    end: int
    inner: Tuple[int, int]       # span of the sentence
    tied: Tuple[int, int]        # span of the names
    why: str = ""                # why it is out of order, or tied to nothing


@dataclass
class Aside:
    """A section, a question or a conclusion that the story can do without."""
    what: str
    reason: str
    line: int
    start: int
    end: int
    name: Tuple[int, int]        # span of what


@dataclass
class Story:
    start: int
    end: int
    line: int
    inner: Tuple[int, int]       # everything between begin and end
    env: str
    opts: Tuple[int, int] = (-1, -1)
    one: Optional[Beat] = None   # the whole paper in one sentence
    beats: List[Beat] = field(default_factory=list)
    asides: List[Aside] = field(default_factory=list)
    agreed: str = ""             # the person who agreed, when, to which sentences, and how the statements stood then
    on: str = ""
    seen: str = ""
    held: str = ""


@dataclass
class Diag:
    level: str  # error / warning
    code: str
    msg: str
    line: int = 0
    notes: List[str] = field(default_factory=list)
    nodes: List[str] = field(default_factory=list)
    fix: Optional[Tuple[int, int, str]] = None  # a span of the source and what should stand there


@dataclass
class Measure:
    """unit stats["speed"]: m/s"""
    line: int
    name: str
    path: List[str]
    unit: Unit
    text: str



@dataclass
class Paper:
    path: str
    source: List[str]
    text: str = ""
    meta: Dict[str, str] = field(default_factory=dict)
    nodes: Dict[str, Node] = field(default_factory=dict)
    rules: List[Rule] = field(default_factory=list)
    attacks: List[Attack] = field(default_factory=list)
    patterns: Dict[str, Pattern] = field(default_factory=dict)
    functions: Dict[str, Function] = field(default_factory=dict)
    classes: Dict[str, Class] = field(default_factory=dict)
    objects: Dict[str, str] = field(default_factory=dict)          # name -> class
    values_of: Dict[str, str] = field(default_factory=dict)        # exp1.data -> stats
    formulas: Dict[str, object] = field(default_factory=dict)      # "not C1" -> ("not", "C1")
    reasons: Dict[int, str] = field(default_factory=dict)          # line of an assertion -> its message
    outline: List[Section] = field(default_factory=list)
    taken: set = field(default_factory=set)               # environments that the preamble defines itself
    states: List[State] = field(default_factory=list)
    abstract: Optional[Tuple[int, int, int]] = None        # start, end, line
    loose: List[Tuple[int, str, int, int]] = field(default_factory=list)  # sentences of the abstract tied to nothing: line, text, span
    values: List[Tuple[int, str, str, int, int]] = field(default_factory=list)  # \val: line, expression, printed text and its span
    free: List[Tuple[int, str, str, int, int]] = field(default_factory=list)  # \val{}{24}, \val{cite=key}{12}: line, key or "", printed text and its span
    asserts: List[Tuple[int, str]] = field(default_factory=list)
    programs: Dict[str, Program] = field(default_factory=dict)
    matches: Dict[str, str] = field(default_factory=dict)  # table -> the assertion that compares it with a program
    tables: Dict[str, List[List[str]]] = field(default_factory=dict)
    logic: List[Tuple[int, int, int]] = field(default_factory=list)  # logic blocks: start, end of the content, first line
    extern: Dict[str, str] = field(default_factory=dict)   # wording of imported assumptions
    mentioned: set = field(default_factory=set)            # names on lines that already have an error
    hides: List[Hidden] = field(default_factory=list)
    story: Optional[Story] = None
    lost: List[Tuple[int, str]] = field(default_factory=list)  # references of the printed text to something hidden: line, label
    full: bool = False                                     # the source itself asks for the hidden parts to be printed
    units: Units = field(default_factory=Units)
    measures: List[Measure] = field(default_factory=list)
    symbols: Dict[str, Unit] = field(default_factory=dict)  # of the formulas in the text: unit $v$: m/s
    diags: List[Diag] = field(default_factory=list)

    def place(self, line: int) -> Tuple[str, int]:
        """The file and the line in it, for a paper in several files."""
        from .parts import place
        file, no = place(self.text, line)
        return (os.path.join(os.path.dirname(self.path), file) if file else self.path), no

    def env_for(self, name: str) -> str:
        """claim, or ronriclaim where the paper has its own claim."""
        return "ronri" + name if name in self.taken or any(n.env.startswith("ronri") for n in self.nodes.values()) else name

    def local(self, text: str) -> str:
        """A message with its line numbers as they are on disk."""
        def at(m):
            file, no = self.place(int(m[2]))
            return f"{m[1]} {no}" + (f" of {os.path.relpath(file, os.path.dirname(self.path) or '.')}" if file != self.path else "")
        return re.sub(r"\b(line) (\d+)", at, text) if "%%% from here: " in self.text else text

    def plain(self, expr: str) -> str:
        """An expression with every def and every field of an object replaced by its content."""
        from .define import unfold
        return unfold(expr, self.functions, self.values_of) if self.functions or self.values_of else expr

    def unit_said(self, name: str, path: List[str]) -> Optional[Unit]:
        """The unit declared for a value. A declaration holds for everything with these names on its way; the longest one counts."""
        best, size = None, -1
        plain = lambda x: re.sub(r"\s*[(\[（].*$", "", x).strip().lower() or x.lower()
        way = [{x.lower(), plain(x)} for x in path]
        for m in self.measures:
            if m.name != name or len(m.path) < size:
                continue
            rest = iter(way)
            if all(any(k.lower() in w for w in rest) for k in m.path):
                best, size = m, len(m.path)
        return best.unit if best else None

    def words(self, expr: str) -> List[str]:
        """The names an expression refers to."""
        from .define import DefineError
        from .table import words
        try:
            return words(self.plain(expr))
        except DefineError:
            return words(expr)

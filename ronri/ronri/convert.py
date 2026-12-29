"""From the plain .ronri notation to a LaTeX paper."""
from __future__ import annotations

import re

from .model import STRENGTH_NAME, Paper
from .parser import ATTRS, DECL, META
from .tex import ENV_OF

JA = re.compile(r"[ぁ-んァ-ヶ一-龥]")


def escape(text: str) -> str:
    """Escape prose, leaving $...$ alone."""
    parts = re.split(r"(\$[^$]+\$)", text)
    for i in range(0, len(parts), 2):
        parts[i] = re.sub(r"[&%#_{}]", lambda m: "\\" + m[0], parts[i].replace("\\", "\\textbackslash ")).replace("~", "\\textasciitilde ").replace("^", "\\textasciicircum ").replace("$", "\\$")
    return "".join(parts)


def preamble(title: str, ja: bool, bib: str = "") -> str:
    kind = "ltjsarticle" if ja else "article"
    return (f"\\documentclass{'' if ja else '[11pt]'}{{{kind}}}\n\\usepackage{{amsmath,amssymb,graphicx,booktabs}}\n\\usepackage{{ronri}}\n\n"
            f"\\title{{{title}}}\n\\author{{}}\n\\date{{}}\n\n\\begin{{document}}\n\\maketitle\n")


def to_tex(p: Paper) -> str:
    ja = bool(JA.search(p.text))
    end = "。" if ja else "."
    prose = lambda t: "".join(escape(x) if i % 2 == 0 else f"\\states{{{x}}}{{{escape(p.nodes[x].text) if x in p.nodes else x}}}"
                              for i, x in enumerate(re.split(r"@\{([\w:.\-]+)\}", t)))
    out = [preamble(escape(p.meta.get("title", "")), ja)]
    ends = [n for n in p.nodes.values() if n.kind == "conclusion"]
    if ends:
        out += ["\\begin{abstract}", *[f"\\states{{{k.id}}}{{{escape(k.text)}{end}}}" for k in ends], "\\end{abstract}\n"]
    section = None
    for n in p.nodes.values():
        if n.imported is not None or n.kind in ("formula", "code"):
            continue
        if n.section is not None and n.section != section:
            section = n.section
            out.append(f"\\section{{{escape(p.outline[section].title)}}}\n")
        opts = [f"strength={STRENGTH_NAME[n.strength]}"] if n.strength else []
        for k, v in n.attrs.items():
            if k in ATTRS:
                opts.append("concede" if k == "concede" else f"{k}={{{', '.join(v)}}}" if len(v) > 1 else f"{k}={v[0]}" if v else "")
        env = ENV_OF.get(n.kind, "evidence")
        head = f"\\begin{{{env}}}" + (f"[{', '.join(x for x in opts if x)}]" if opts else "") + f"{{{n.id}}}"
        body = prose(n.body) if n.body else escape(n.text) + end
        cite = "".join(f"~\\cite{{{', '.join(n.attrs['cite'])}}}" for _ in [0] if n.attrs.get("cite") and "\\cite" not in body)
        out.append(f"{head}\n{body}{cite}\n\\end{{{env}}}\n")
    logic, keep = [], False
    for raw in p.source:
        if raw.startswith(("def ", "class ")):
            keep = True
        elif raw.strip() and not raw[0].isspace():
            keep = False
        if keep or raw.strip() and not raw[0].isspace() and not raw.startswith("#") and not DECL.match(raw) and not META.match(raw.rstrip()):
            logic.append("  " + raw)
    if logic:
        out += ["\\begin{logic}", *logic, "\\end{logic}\n"]
    bib = p.meta.get("bibliography", "")
    if bib:
        out.append(f"\\bibliographystyle{{plain}}\n\\bibliography{{{re.sub(r'[.]bib$', '', bib)}}}\n")
    return "\n".join(out) + "\n\\end{document}\n"


TEMPLATE = r"""
\begin{abstract}
\states{K1}{State your answer to the question in one sentence.}
\end{abstract}

\section{Introduction}

\begin{question}{Q1}
What does this paper find out?
\end{question}

\section{Methods}

\begin{assumption}{A1}
Something the argument takes for granted.
\end{assumption}

\section{Results}

\begin{evidence}[source=self]{E1}
What was observed.
\end{evidence}

\begin{claim}{C1}
What the observation means.
\end{claim}

\section{Conclusion}

\begin{conclusion}[answers=Q1, under=A1]{K1}
The answer to the question.
\end{conclusion}

\begin{logic}
  E1 ->[A1] C1
  C1 -> K1
\end{logic}

\end{document}
"""


def template(title: str) -> str:
    return preamble(escape(title), bool(JA.search(title))) + TEMPLATE

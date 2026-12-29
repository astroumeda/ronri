"""Papers with random damage, and what the Python version makes of them: fuzz.py RONRI OUT COUNT SEED"""
import json
import os
import random
import re
import sys
from concurrent.futures import ProcessPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
LOGIC = r'''
unit words
unit session = 45 min, x
unit trial = 2 session
from std import controlled_experiment as ce, significant, significance_test, interval_test
code stats = run("a.py", "--seed", 1, reads=["d.csv", "e.csv"], makes="plot.pdf", out="r.json", timeout=60, keep=true)
code more = run("b.py", 2.50, -3, strength="strict")
unit stats["speed"], stats["low"]: m/s
unit $v_{\mathrm{t}}$: km/h
assert stats["p"] < 0.05, "Is it significant?"
def small(data, key: text = "p", alpha: number = 0.05):
    limit = alpha * 2
    if data[key] > 1: return False
    elif data[key] < 0:
        return all(x < limit for x in data[key])
    else:
        return data[key] < limit and not significant(data, "q", alpha=alpha)
def shows(data: program, fair: assumption "Were the groups alike?", speed: number[m/s] = 5) -> claim:
    assert data["n"] >= 20, "Is the sample large enough?"
    if small(data):
        data ->[fair] return
    elif data["speed"] > speed:
        lambda fair: data, fair => return when data["n"] > 30
    else:
        data ~> not return
class Experiment:
    data: program
    fair: assumption "Were the groups alike?"
    n: number = 20
    unit data["speed"]: m/s
    assert data["n"] >= n, "Is the sample large enough?"
    def good(key, alpha=0.05): return small(data, key, alpha)
    def lowers(key: text) -> claim:
        if good(key):
            data ->[fair] return
        else: pass
class Trial(Experiment):
    blind: assumption "Did nobody know?"
    def doubly(key: text) -> claim:
        return = lowers(key)
def through(e: Trial, key: text) -> claim:
    return = e.lowers(key)
exp1 = Experiment(stats, fair=A1)
exp2 = Trial(more, A1, n=30, blind=A2)
C1 = exp1.lowers("p")
C2 = exp2.doubly("p")
C3 = shows(stats, fair=A2, speed=7[km/h])
C4 = through(exp2, "q")
C5 = ce(E1, E2, A2)
E1, E2 ->[A1, exp1.fair] C1 and C2 when exp1.good("p") and small(stats)
C1 or C2 => C3
one_of(H1, H2, not C4)
C1 <=>[A1] C2 when stats["p"] < 0.1
exclusive(H1, H2)
not (C1 and C2) -> H1
lambda A1: C1, A1 => C5
... -> C4
C5 -x R1
R1 -x C3
tab:x == stats
assert tab:x["A", "Time (ms)"] == stats["speed"]
basis C2: judged=true, on={because, of}, why=it is so
'''
STATEMENTS = [("question", "Q1"), ("evidence", "E1"), ("evidence", "E2"), ("assumption", "A1"), ("assumption", "A2"), ("claim", "C1"), ("claim", "C2"), ("claim", "C3"), ("claim", "C4"), ("claim", "C5"), ("hypothesis", "H1"),
              ("hypothesis", "H2"), ("rebuttal", "R1"), ("conclusion", "K1")]
OPTIONS = ["", "[strength=strict]", "[source=fig:a]", "[answers=Q1]", "[negates=H1]", "[test={stats[\"p\"] < 0.05}]", "[short={So it is}, judged=true]", "[hide=later]", "[cite=a21, under=A1]", "[concede]"]


def paper(rnd):
    logic = LOGIC.strip().split("\n")
    body = "".join(f"\\begin{{{k}}}{rnd.choice(OPTIONS)}{{{i}}}\nThe words {rnd.choice(['rise by 5~ms', 'fall, i.e. less. More'])} \\ref{{fig:a}} of \\val{{stats[\"p\"]}}{{0.03}}.\n\\end{{{k}}}\n" for k, i in STATEMENTS)
    tex = r"""\documentclass{article}
\usepackage[full]{ronri}
\title{On \emph{things}}
\newtheorem{thm}{Theorem}
\begin{document}
\begin{abstract}
We ask. \states{C1}{Things fall.} Others, e.g. stones, do not. あれ。これ。
\end{abstract}
\section{Introduction}\label{sec:i}
% a comment \label{x}
""" + body + r"""\section*{Results}
\begin{figure}\includegraphics{plot.pdf}\caption[s]{A plot. Of it.}\label{fig:a}\end{figure}
\begin{table}\caption{Means}\label{tab:x}\begin{tabular}[t]{l|r}\toprule Group & Time (ms) \\ \midrule A & $5 \pm 1$ \\ B & \textbf{7}\,\si{\milli\second} \\\end{tabular}\end{table}
\begin{align}a &= b \label{eq:a} \\ c &= d_{\mathrm{t}} \label{eq:b}\end{align}
\begin{thm}[Main]\label{thm:m} It is \hide[gone]{very} so. \end{thm}
\begin{hidden}[left out] \begin{claim}{X1} Hidden \end{claim} \end{hidden}
\appendix\section{More} \input{none} See \cref{fig:a,tab:x}. \verb|\begin{claim}|
\begin{logic}
""" + "\n".join(logic) + "\n\\end{logic}\n\\end{document}\n"
    if rnd.random() < .5:
        return "p.tex", tex
    kinds = {"assumption": "assume"}
    return "p.ronri", "title: Things\nsection: One\n" + "".join(f"{kinds.get(k, k)} {i}{rnd.choice(['', ' [strict]', '[予想]'])}: words of {i}\n    {rnd.choice(['source: E1', 'text @{C1}', 'sorce: x', 'test: stats[1] > 2', 'answers: Q1'])}\n" for k, i in STATEMENTS) + "\n".join(logic) + "\n"


BITS = ["(", ")", "[", "]", "{", "}", ":", ",", '"', "'", "=", "<", ">", "->", "=>", "~>", " ", "  ", "%", "#", "\\", ".", "、", "：", "not ", " and ", " or ", "xor", "1", "x", "\\end{claim}", "\n", " when ", "<=>", "-x", "é", "5[ms]", "return", "$", "\\\\", "if ", "else:", "\t"]


def damage(t, rnd):
    for _ in range(rnd.choice([0, 1, 1, 2, 3, 5, 9])):
        how, lines = rnd.random(), t.split("\n")
        i, k = rnd.randrange(len(lines)), rnd.randrange(len(t) + 1)
        if how < .12:
            del lines[i]
            t = "\n".join(lines)
        elif how < .2:
            j = rnd.randrange(len(lines))
            lines[i], lines[j] = lines[j], lines[i]
            t = "\n".join(lines)
        elif how < .26:
            lines[i] = rnd.choice(["", "    ", "  ", "\t"]) + lines[i].strip()
            t = "\n".join(lines)
        elif how < .5:
            t = t[:k] + rnd.choice(BITS) + t[k:]
        elif how < .7:
            t = t[:k] + t[k + rnd.choice([1, 1, 2, 6]):]
        else:
            words = list(re.finditer(r"[\w:.]+", t))
            a, b = rnd.choice(words), rnd.choice(words)
            t = t[:a.start()] + (b[0] if rnd.random() < .7 else a[0][:-1]) + t[a.end():]
        t = t or "x"
    return t


def one(job):
    import dump
    from ronri.parser import parse
    seed, n = job
    rnd, out = random.Random(seed), []
    for _ in range(n):
        name, t = paper(rnd)
        t = damage(t, rnd)
        path = "/nowhere/" + name
        try:
            out.append(json.dumps({"path": path, "text": t, "files": {}, "want": dump.paper(parse(path, t))}, ensure_ascii=False))
        except Exception as e:
            out.append(json.dumps({"crash": repr(e), "text": t}))
    return out


if __name__ == "__main__":
    ronri, to, count, seed = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    sys.path[:0] = [ronri, HERE]
    os.environ["PYTHONPATH"] = ronri + ":" + HERE
    crashed = {}
    with ProcessPoolExecutor(6) as ex, open(to, "w") as f:
        for out in ex.map(one, [(seed * 1000 + i, 25) for i in range(count // 25)]):
            for x in out:
                if x.startswith('{"crash"'):
                    e = json.loads(x)
                    crashed.setdefault(e["crash"][:60], []).append(e["text"])
                else:
                    f.write(x + "\n")
    print("crashes of the Python version:", {k: len(v) for k, v in crashed.items()})
    json.dump(crashed, open(to + ".crashes", "w"))

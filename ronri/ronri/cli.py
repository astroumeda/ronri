"""Commands: check, compare, test, run, watch, explain, numbers, whatif, graph, adopt, ci, github, new, convert, studio, mcp"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
import tempfile
import time
from dataclasses import asdict
from typing import List, Optional

from . import code
from .check import Result, check, grade_text
from .model import ARROW_OF, KINDS, STRENGTH_NAME, STRENGTH_WORD, Diag
from .parser import parse
from .parts import BEGIN, join, segments
from .story import words

# Normal in a paper that is still being written; --draft turns these into warnings.
UNFINISHED = {"unsupported", "hole", "open-rebuttal", "standoff", "no-question", "no-conclusion", "unanswered", "aimless", "missing-file"}


def style(text: str, code: str) -> str:
    return f"\033[{code}m{text}\033[0m" if sys.stdout.isatty() and "NO_COLOR" not in os.environ else text


def show(d: Diag, result: Result) -> str:
    color = "31;1" if d.level == "error" else "33;1"
    tell = result.paper.local
    out = [style(f"{d.level}[{d.code}]", color) + f": {tell(d.msg)}"]
    if d.line:
        file, no = result.paper.place(d.line)
        out.append(f"  --> {file}:{no}")
        out.append(style(f"  {no:>4} | ", "2") + result.paper.source[d.line - 1].split(BEGIN)[0].strip())
    out += [f"       = {tell(n)}" for n in d.notes]
    return "\n".join(out)


def explain(result: Result, nid: str) -> str:
    node = result.nodes[nid]
    grades = result.grades.get(nid)
    if not grades:
        return f"{nid} [{KINDS[node.kind]}] {node.text}"
    lines: List[str] = []

    def walk(name, grade, prefix, tail):
        n = result.nodes[name]
        mark = "" if grade[1] == {name} else f": {grade_text(grade)}"
        lines.append(f"{prefix}{tail}{name} [{KINDS[n.kind]}{mark}] {n.text}")
        rule, src = result.why[(name, grade)]
        deeper = prefix + {"": "", "├─ ": "│  ", "└─ ": "   "}[tail]
        if rule is None:
            if name in result.truth and result.truth[name].note:
                lines.append(f"{deeper}   {result.truth[name].value}: {result.truth[name].note}")
            return
        if rule.hole:
            lines.append(f"{deeper}└─ ... (support still missing)")
            return
        how = f"{ARROW_OF[rule.strength]} {STRENGTH_NAME[rule.strength]}"
        how += f", {rule.via}" if rule.via else ""
        how += f", lambda discharges {', '.join(rule.discharge)}" if rule.discharge else ""
        lines.append(f"{deeper}│ {how}  (line {rule.line})")
        for i, (p, g) in enumerate(src):
            walk(p, g, deeper, "└─ " if i == len(src) - 1 else "├─ ")

    walk(nid, result.chosen.get(nid) or max(grades, key=lambda g: (g[0], -len(g[1]))), "", "")
    if nid in result.truth:
        lines.append(result.rests(nid))
    routes = result.routes(nid)
    if routes > 1:
        lines.append(f"\n{routes} routes lead to {nid} (whether they are independent is not checked)")
    for a in sorted(result.chosen.get(nid, (0, frozenset()))[1]):
        if a[0] != "?":
            lines.append(f"assuming {a}: {result.describe(a)}")
    return "\n".join(lines)


def finish(result: Result, draft: bool, typeset: Optional[List[Diag]] = None) -> int:
    """Print the findings and the verdict."""
    diags = result.diags + (typeset or [])
    for d in diags:
        if draft and d.code in UNFINISHED:
            d.level = "warning"
        print(show(d, result) + "\n")
    errors = sum(d.level == "error" for d in diags)
    warnings = f"{len(diags) - errors} warning{'s' * (len(diags) - errors != 1)}"
    if errors:
        print(style("failed", "31;1") + f": {errors} error{'s' * (errors != 1)}, {warnings}")
    else:
        print(f"form: no errors, {warnings}")
        print("\n".join(says(result)))
    return errors


def says(result: Result) -> List[str]:
    """What the paper says, to be read by a person. That there are no errors in its form does not make it right."""
    o = result.overview()
    out = [style(f"not checked: {o['unchecked']}", "2"), "", f"title  {o['title'] or '(none)'}"]
    if result.paper.path.endswith(".tex"):
        out.append("       tied to: " + (", ".join(f"{x['id']} ({x['standing']})" for x in o["tied"]) or "nothing"))
    out += words(result)
    ends, told = {k["id"]: k for k in o["ends"]}, set()

    def end(k: dict) -> List[str]:
        told.add(k["id"])
        why = result.rests(k["id"])
        return [f"  {k['id']}  {k['text']}", f"      {k['standing']}; judged by: {k['judged']}", style(f"      {why[6:] if why.startswith('true; ') else why}", "2")]
    for q in o["questions"]:
        out += [f"{q['id']}  {q['text']}"] + [x for i in q["ends"] for x in (end(ends[i]) if i not in told else [f"  {i}  (above)"])]
    return out + [x for k in o["ends"] if k["id"] not in told for x in end(k)]


def run_code(paper, mode: str, stale_only: bool = False) -> None:
    """Run the programs of the paper, after asking the first time."""
    if not paper.programs or mode == "no":
        return
    ask = code.unapproved(paper) if mode == "ask" else []
    if ask:
        print("This paper runs programs on your computer:" if len(ask) == len(paper.programs) else "This paper runs programs that you have not allowed yet:")
        for p in ask:
            print(f"  {p.id}: {code.command(p)}")
        if not sys.stdin.isatty():
            print("They were not run. Allow them with --allow-code.\n")
            return
        if input("Allow them for this paper? [y/N] ").strip().lower() not in ("y", "yes"):
            print()
            return
        code.approve(paper, [code.command(p) for p in ask])
    session = code.Session()
    try:
        session.run(paper, stale_only, lambda p: print(style(f"running {p.id}: {code.command(p)}", "2"), flush=True))
    except BaseException:
        session.stop()
        raise


WHERE = {"abstract": "abstract", "conclusion": "conclusion", "caption": "captions", "story": "story", "text": "text"}


def numbers(result: Result) -> int:
    from .digits import listing
    got, before = listing(result), ""
    for c in got["changes"]:
        print(f"{c['id']} gave other results on {c['time']} than on {c['since']}:")
        for x in c["items"]:
            print(f"  {x['expr']}: {x['old']} -> {'gone' if x['new'] is None else x['new']}")
            for p in x["places"]:
                print(f"    line {p['line']}: {p['what']}{' ' + p['text'] if p['text'] else ''}{'' if p['fine'] else '  <- ' + p['now'] if p['now'] else '  <- check this'}")
            for n in x["loose"]:
                print(f"    line {n['line']}: {n['text']} is tied to nothing, but it is what this result was before")
    print(f"{len(got['numbers'])} numbers are tied to nothing")
    for n in got["numbers"]:
        if n["where"] != before:
            before = n["where"]
            print(f"  in the {WHERE.get(before, before)}")
        same = ", ".join(h["expr"] for h in n["hits"])
        print(f"    line {n['line']}: {n['before']} [{n['text']}] {n['after']}" + (f"  (the same value: {same})" if same else ""))
    print("Not looked at: numbers in words, in pictures, and inside commands of your own.")
    return 0


def whatif(result: Result, what: str) -> int:
    from .whatif import all_aside, aside
    says = lambda e: {"undecided": "would be undecided", "weaker": f"would be weaker: {e['after']} instead of {e['before']}", "assumes": f"would also assume {', '.join(e['more'])}", "same": "would stay as it is", "open": "is not established now either"}[e["change"]]
    if what:
        try:
            got = aside(result, what)
        except ValueError as e:
            print(e, file=sys.stderr)
            return 2
        print(f"If {what} could not be relied on ({', '.join(got['ids'])}):" if got["source"] else f"If {what} were not known to hold:")
        for e in got["ends"]:
            print(f"  {e['id']} {says(e)}" + (f", through {', '.join(e['way'][1:])}" if len(e["way"]) > 1 else ""))
    else:
        for x in all_aside(result):
            print(f"{x['what']} [{x['kind']}] {x['text']}" + ("" if x["checked"] else "  (nothing checks it here)") if not x["source"] else f"{x['what']}, the source of {', '.join(x['ids'])}")
            for e in x["ends"] or ():
                print(f"  {e['id']} {says(e)}")
            if not x["ends"]:
                print("  no conclusion would change")
    print("Set aside means undecided, not false. This holds as the arrows are written.")
    return 0


def run_paper(path: str, draft: bool, out: str, mode: str = "ask", stale_only: bool = False, full: bool = False) -> int:
    from .run import RunError, compile
    run_code(parse(path), mode, stale_only)
    result = check(parse(path))
    if full:  # everything is printed, so nothing is missing for the reader
        result.diags = [d for d in result.diags if d.code != "hidden"]
    if any(d.level == "error" and not (draft and d.code in UNFINISHED) for d in result.diags):
        finish(result, draft)
        return 1
    with tempfile.TemporaryDirectory(prefix="ronri-") as tmp:
        try:
            pdf, diags = compile(path, result.paper.text, tmp, full)
        except RunError as e:
            print(e, file=sys.stderr)
            return 1
        errors = finish(result, draft, diags)
        if pdf:
            shutil.copyfile(pdf, out)
            print(f"  {out}" + (" (typeset despite the errors)" if errors else ""))
    return 1 if errors or not pdf else 0


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(prog="ronri", description="Write a LaTeX paper as a program: check its argument, run it, see it.")
    sub = ap.add_subparsers(dest="cmd", required=True, metavar="command")
    draft = "treat what is merely unfinished as warnings"
    for name, text in [("check", "check the argument"), ("test", "run the code and check the paper against its results"), ("run", "run the code, check, then typeset to PDF"), ("watch", "run again whenever the file changes"),
                       ("explain", "show how a statement is derived"), ("numbers", "list the numbers that are tied to nothing, and what the last run changed"),
                       ("whatif", "what the conclusions would lose if a statement or a source did not hold"), ("graph", "write the argument map as HTML"), ("convert", "turn a .ronri file into a LaTeX paper")]:
        p = sub.add_parser(name, help=text)
        p.add_argument("file")
        if name == "explain":
            p.add_argument("id")
        if name == "whatif":
            p.add_argument("id", nargs="?", default="", help="a statement such as A1, or the key of a source; without it, each in turn")
        if name in ("check", "test", "run", "watch"):
            p.add_argument("--draft", action="store_true", help=draft)
        if name in ("test", "run", "watch"):
            p.add_argument("--allow-code", dest="code", action="store_const", const="yes", default="ask", help="run the programs of the paper without asking")
            p.add_argument("--no-code", dest="code", action="store_const", const="no", help="do not run them; use the results of the last run")
        if name in ("run", "watch"):
            p.add_argument("--full", action="store_true", help="also typeset what is hidden from the paper")
        if name == "check":
            p.add_argument("--json", action="store_true", help="findings as JSON, for editors")
        if name in ("graph", "convert", "run", "watch"):
            p.add_argument("-o", "--output")
    p = sub.add_parser("compare", help="did a revision weaken a conclusion or make it assume more?")
    p.add_argument("old")
    p.add_argument("new")
    p = sub.add_parser("ci", help="check a paper on GitHub, and compare its conclusions with an earlier commit")
    p.add_argument("file")
    p.add_argument("--base", default="", help="the commit to compare with")
    p.add_argument("--strict", action="store_true", help="fail when a conclusion got weaker")
    p.add_argument("--draft", action="store_true", help=draft)
    p = sub.add_parser("github", help="write the files that let GitHub check this paper at every push")
    p.add_argument("file")
    p = sub.add_parser("adopt", help="find the argument of an ordinary LaTeX paper and mark it, without changing its words")
    p.add_argument("file")
    p.add_argument("--prompt", action="store_true", help="print a request to paste into an assistant")
    p.add_argument("--reply", help="file with the assistant's reply; without it, only the wording is looked at")
    p.add_argument("--only", help="names to mark, such as C1,C2,K1; all of them if it is left out")
    p.add_argument("-o", "--output", help="write the marked paper here")
    p = sub.add_parser("new", help="start a paper from a template")
    p.add_argument("file")
    p.add_argument("--title", default="Untitled")
    p = sub.add_parser("studio", help="open the editor")
    p.add_argument("path", nargs="?", default=os.environ.get("RONRI_HOME", "~/Ronri"), help="folder of papers, or one paper")
    p.add_argument("--port", type=int, default=0)
    p.add_argument("--no-open", action="store_true", help="print the address instead of opening the browser")
    p = sub.add_parser("mcp", help="MCP server for Claude and other assistants")
    p.add_argument("--library", required=True)
    args = ap.parse_args(argv)
    if args.cmd == "studio":
        from .studio import serve
        path = os.path.expanduser(args.path)
        folder, name = (os.path.dirname(os.path.abspath(path)), os.path.basename(path)) if path.endswith(".tex") else (path, "")
        return serve(folder, args.port, not args.no_open, name)
    if args.cmd == "mcp":
        from .mcp import serve
        return serve(args.library)
    if args.cmd == "compare":
        return compare(args.old, args.new)
    base = os.path.splitext(args.file)[0]
    if args.cmd == "new":
        from .convert import template
        return create(args.file if args.file.endswith(".tex") else args.file + ".tex", template(args.title))
    if not os.path.isfile(args.file):
        print(f"no such file: {args.file}", file=sys.stderr)
        return 2
    if args.cmd == "ci":
        from .github import ci
        return ci(args.file, args.base, args.strict, args.draft)
    if args.cmd == "github":
        from .github import GitError, setup
        try:
            made = setup(args.file)
        except GitError as e:
            print(e, file=sys.stderr)
            return 1
        print("\n".join(f"wrote {x}" for x in made) + "\nCommit and push these files. The check then runs at every push." if made else "nothing to do: the files are up to date")
        return 0
    if args.cmd == "adopt":
        return adopt_paper(args)
    if args.cmd == "convert":
        from .convert import to_tex
        return create(args.output or base + ".tex", to_tex(parse(args.file)))
    if args.cmd == "run":
        return run_paper(args.file, args.draft, args.output or base + ("-full.pdf" if args.full else ".pdf"), args.code, full=args.full)
    if args.cmd == "test":
        run_code(parse(args.file), args.code)
    if args.cmd == "watch":
        last = None
        try:
            while True:
                now = last
                if os.path.exists(args.file):
                    paper, near = parse(args.file), code.folder_of(args.file)
                    files = [args.file] + [os.path.join(near, s[0]) for s in segments(paper.text) if s[0]] + [x for p in paper.programs.values() for x in [os.path.join(near, p.file), *code.reads(p, near)[0]]]
                    now = [os.path.getmtime(x) for x in files if os.path.exists(x)]
                if now != last:
                    last = now
                    print(style(time.strftime("---- %H:%M:%S"), "2"))
                    run_paper(args.file, args.draft, args.output or base + ("-full.pdf" if args.full else ".pdf"), args.code, stale_only=True, full=args.full)
                time.sleep(0.5)
        except KeyboardInterrupt:
            return 0
    result = check(parse(args.file))
    if args.cmd == "explain":
        if args.id not in result.nodes:
            print(f"there is no {args.id}", file=sys.stderr)
            return 2
        print(result.paper.local(explain(result, args.id)))
        return 0
    if args.cmd == "numbers":
        return numbers(result)
    if args.cmd == "whatif":
        return whatif(result, args.id)
    if args.cmd == "graph":
        from .graph import render
        out = args.output or base + ".html"
        with open(out, "w", encoding="utf-8") as f:
            f.write(render(result))
        print(out)
        return 0
    if args.cmd == "check" and args.json:
        for d in result.diags:
            d.level = "warning" if args.draft and d.code in UNFINISHED else d.level
        print(json.dumps({"ok": not result.errors, "diagnostics": [located(result.paper, d) for d in result.diags]}, ensure_ascii=False, indent=2))
        return 1 if result.errors else 0
    return 1 if finish(result, args.draft) else 0


def located(paper, d: Diag) -> dict:
    file, line = paper.place(d.line)
    return {**asdict(d), "msg": paper.local(d.msg), "notes": [paper.local(n) for n in d.notes], "file": file, "line": line, "fix": d.fix and d.fix[2]}


def compare(old: str, new: str) -> int:
    from .revise import Comparison, lines
    for f in (old, new):
        if not os.path.isfile(f):
            print(f"no such file: {f}", file=sys.stderr)
            return 2
    with open(old, encoding="utf-8-sig") as f:  # read as if it lay where the new one is, beside the same programs
        c = Comparison(check(parse(new, join(old, f.read()))), check(parse(new)))
    print(c.new.paper.local(lines(c)) or "There was no complete argument for a conclusion that could have become weaker.")
    return 1 if c.weaker else 0


def adopt_paper(args) -> int:
    from .adopt import AdoptError, adopt, guess, read, request, settle, standalone
    paper = parse(args.file)
    if args.prompt:
        print(standalone(request(os.path.basename(args.file), paper.text, paper)))
        return 0
    try:
        if args.reply:
            with open(args.reply, encoding="utf-8") as f:
                got = settle(args.file, paper.text, read(f.read()))
        else:
            got = settle(args.file, paper.text, guess(args.file, paper.text))
        only = {x.strip() for x in args.only.split(",")} if args.only else None
        if only is not None:
            known = only | set(paper.nodes)
            got["items"] = [x for x in got["items"] if x["id"] in only]
            got["links"] = [dict(x, assuming=[a for a in x["assuming"] if a in known]) for x in ({**y, "from": [a for a in y["from"] if a in known]} for y in got["links"]) if x["from"] and x["to"] in known]
            got["abstract"] = [x for x in got["abstract"] if not x["id"] or x["id"] in known]
        for x in got["items"]:
            (file, line), why = paper.place(x["line"]), x["why"]
            print(f"{x['id']:<6} {KINDS[x['kind']]}  {style(f'{file}:{line}, {why}', '2')}\n       {x['text']}")
        for x in got["links"]:
            print(f"  {', '.join(x['from'])} {'-x' if x['how'] == 'attacks' else ARROW_OF[STRENGTH_WORD[x['how']]]}{'[' + ', '.join(x['assuming']) + ']' if x['assuming'] else ''} {x['to']}")
        if got["lost"]:
            print(f"{got['lost']} passages of the reply are not in the paper and were left out")
        if not args.output:
            return 0
        return create(args.output, adopt(args.file, paper.text, got["items"], got["links"], got["abstract"]))
    except AdoptError as e:
        print(e, file=sys.stderr)
        return 1


def create(path: str, text: str) -> int:
    from .run import place_style
    if os.path.exists(path):
        print(f"{path} already exists", file=sys.stderr)
        return 1
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)
    place_style(os.path.dirname(os.path.abspath(path)))
    print(path)
    return 0

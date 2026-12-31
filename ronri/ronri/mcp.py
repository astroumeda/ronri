"""MCP server over stdio: read papers, check them, propose revisions.

There is deliberately no tool that changes a paper. The author decides in the app.
Speaks both the stateless protocol (2026-07-28) and the earlier one with initialize.
"""
from __future__ import annotations

import json
import sys

from . import __version__
from .adopt import SCHEMA, TASK, AdoptError, bare_paper, read, request, settle
from .claude import compose, guide
from . import story
from .check import check
from .library import Library, LibraryError, report, review
from .parser import parse
from .revise import Comparison, lines

MODERN = ["2026-07-28"]
LEGACY = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
INFO = {"name": "ronri", "title": "Ronri paper editor", "version": __version__}
HOW = ("Tools for reading the LaTeX papers an author writes in Ronri and proposing revisions. When asked to handle a request, start with get_request; "
       "otherwise with list_papers and read_paper. Check a revised source with check_text before sending it with propose_revision. To mark up an ordinary LaTeX paper, use suggest_argument, which leaves its words alone. To draft the story of a paper, use suggest_story.")
TEXT = {"type": "string"}


def tool(name, title, description, props, required, read=True):
    return dict(name=name, title=title, description=description,
                inputSchema=dict(type="object", properties=props, required=required, additionalProperties=False),
                annotations=dict(readOnlyHint=read, destructiveHint=False, openWorldHint=False))


PAPER = {**TEXT, "description": "File name as returned by list_papers, e.g. paper.tex"}
TOOLS = [
    tool("list_papers", "List papers", "The author's papers, with any request waiting to be handled.", {}, []),
    tool("get_request", "Read the request", "The request the author wrote in the app, with the language guide, the checker's findings and the whole source.", {"paper": PAPER}, ["paper"]),
    tool("read_paper", "Read a paper", "The whole source, with the language guide and the checker's findings.", {"paper": PAPER}, ["paper"]),
    tool("check_text", "Check a source", "Check a whole revised source without saving it, and see whether its conclusions are weaker than in the present paper.", {"paper": PAPER, "text": {**TEXT, "description": "The whole LaTeX source"}}, ["paper", "text"]),
    tool("suggest_argument", "Say how a paper argues", "For an ordinary LaTeX paper that has no ronri markup yet: say which of its sentences are claims, assumptions, evidence and so on, and what follows from what. The author picks from it in the app. No word of the paper changes.",
         {"paper": PAPER, **SCHEMA["properties"]}, ["paper", "items", "links", "abstract"], read=False),
    tool("suggest_story", "Draft the story of a paper", "Tell a paper that has ronri markup in one sentence and then in five to seven, each tied to the statements it tells. It is a draft: the author reads it in the app and decides. No word of the paper changes.",
         {"paper": PAPER, **story.SCHEMA["properties"]}, ["paper", "one", "beats", "asides"], read=False),
    tool("propose_revision", "Propose a revision", "Send a whole revised source as a proposal. The author sees the differences in the app and decides. The paper itself does not change.",
         {"paper": PAPER, "text": {**TEXT, "description": "The whole revised LaTeX source"},
          "summary": {**TEXT, "description": "What was changed and why, and what the author has to verify"}}, ["paper", "text", "summary"], read=False),
]


def markup(name: str, text: str) -> str:
    return request(name, text, parse(name, text))


def call(lib: Library, name: str, args: dict, client: str) -> str:
    spec = next(t for t in TOOLS if t["name"] == name)["inputSchema"]
    for key in spec["required"]:
        kind, said = {"array": (list, "a list"), "object": (dict, "an object")}.get(spec["properties"][key]["type"], (str, "a string"))
        if not isinstance(args.get(key), kind):
            raise LibraryError(f"{key} must be {said}")
    paper = args.get("paper", "")
    if name == "list_papers":
        rows = []
        for x in [y for y in lib.names() if y["name"].endswith(".tex")]:
            req = lib.request(x["name"])
            rows.append(f"- {x['name']}" + (f" (waiting request: {req['instruction']})" if req else ""))
        return "\n".join(rows) or "There are no papers yet."
    if name == "read_paper":
        return f"{guide()}\n{compose(lib, paper, lib.read(paper), 'No written request. Follow what the author asks for in the conversation.', [])}" + (
            f"\n# If the author wants this paper marked up\n\nIt has no ronri markup yet. Do not rewrite it for that. Send what you find with suggest_argument.\n\n{TASK}" if bare_paper(parse(lib.path(paper))) else "")
    if name == "get_request":
        req = lib.request(paper)
        if not req:
            return f"{paper} has no waiting request."
        if req.get("markup"):
            return f"{TASK}\n{markup(paper, lib.read(paper))}\n# How to reply\n\nSend what you find with suggest_argument.\n"
        if req.get("story"):
            return f"{story.TASK}\n{story.request(paper, check(parse(lib.path(paper), lib.read(paper))))}\n# How to reply\n\nSend the draft with suggest_story.\n"
        return f"{guide()}\n{compose(lib, paper, lib.read(paper), req['instruction'], req.get('focus', []))}"
    if name == "suggest_story":
        result = check(parse(lib.path(paper), lib.read(paper)))
        story.request(paper, result)
        got = story.settle(result, story.reply(args))
        lib.suggest(paper, {k: args[k] for k in ("one", "beats", "asides")}, client or "MCP", "story")
        lib.set_request(paper, None)
        return f"The draft was sent: {len(got['beats'])} sentences. The author reads it in the app and decides." + (f" {got['lost']} ties or passages did not fit the paper and were left out; if they matter, use the names of the statements exactly and send everything again." if got["lost"] else "")
    if name == "suggest_argument":
        got = settle(lib.path(paper), lib.read(paper), read(args))
        if not got["items"] and not got["links"]:
            raise LibraryError("none of these quotes is in the paper. Copy whole sentences character for character, with their LaTeX commands")
        lib.suggest(paper, {k: args[k] for k in ("items", "links", "abstract")}, client or "MCP")
        lib.set_request(paper, None)
        return f"The suggestion was sent: {len(got['items'])} passages and {len(got['links'])} steps. The author picks from it in the app." + (f" {got['lost']} passages were not found in the source; if they matter, copy them exactly and send everything again." if got["lost"] else "")
    if name == "check_text":
        new = lib.check(paper, args["text"])
        return "\n\n".join(x for x in (report(new), lines(Comparison(lib.check(paper), new))) if x)
    old = lib.read(paper)
    lib.propose(paper, args["text"], args["summary"], client or "MCP")
    lib.set_request(paper, None)
    r = review(old, args["text"], lib.path(paper))
    note = "\nErrors that are new:\n" + "\n".join("- " + x for x in r["fresh"]) + "\nIf you can fix them, send the whole source again." if r["fresh"] else ""
    if r["weaker"]:
        note += "\nWeaker than before, which the author will see:\n" + "\n".join("- " + x for x in r["weaker"]) + "\nIf you did not intend this, send the whole source again."
    return f"The proposal was sent. The author reviews it under Claude in the app. Errors go from {r['before']} to {r['after']}.{note}"


def handle(lib: Library, msg: dict, state: dict):
    method, mid, params = msg.get("method"), msg.get("id"), msg.get("params") or {}
    if mid is None:
        return None
    meta = params.get("_meta") or {}
    version = meta.get("io.modelcontextprotocol/protocolVersion")
    client = (meta.get("io.modelcontextprotocol/clientInfo") or {}).get("name") or state.get("client", "")
    ok = lambda result: dict(jsonrpc="2.0", id=mid, result=result)
    fail = lambda code, text, **more: dict(jsonrpc="2.0", id=mid, error=dict(code=code, message=text, **more))
    if version and version not in MODERN:
        return fail(-32022, "Unsupported protocol version", data=dict(supported=MODERN + LEGACY, requested=version))
    done = dict(resultType="complete") if version else {}
    cache = dict(ttlMs=3600000, cacheScope="private") if version else {}
    if method == "initialize":
        state["client"] = (params.get("clientInfo") or {}).get("name", "")
        want = params.get("protocolVersion")
        return ok(dict(protocolVersion=want if want in LEGACY else LEGACY[0], capabilities=dict(tools={}), serverInfo=INFO, instructions=HOW))
    if method == "server/discover":
        return ok(dict(resultType="complete", supportedVersions=MODERN, capabilities=dict(tools={}), instructions=HOW,
                       _meta={"io.modelcontextprotocol/serverInfo": INFO}, ttlMs=3600000, cacheScope="private"))
    if method == "ping":
        return ok({})
    if method == "tools/list":
        return ok(dict(tools=TOOLS, **done, **cache))
    if method == "tools/call":
        if params.get("name") not in [t["name"] for t in TOOLS]:
            return fail(-32602, f"Unknown tool: {params.get('name')}")
        try:
            text, bad = call(lib, params["name"], params.get("arguments") or {}, client), False
        except (LibraryError, AdoptError, story.StoryError, OSError, ValueError) as e:
            text, bad = str(e), True
        return ok(dict(content=[dict(type="text", text=text)], isError=bad, **done))
    return fail(-32601, f"Method not found: {method}")


def serve(root: str) -> int:
    lib, state = Library(root), {}
    for raw in sys.stdin.buffer:
        if not raw.strip():
            continue
        try:
            msg = json.loads(raw)
            out = handle(lib, msg, state) if isinstance(msg, dict) else dict(jsonrpc="2.0", id=None, error=dict(code=-32600, message="Invalid Request"))
        except ValueError:
            out = dict(jsonrpc="2.0", id=None, error=dict(code=-32700, message="Parse error"))
        except Exception as e:
            print(repr(e), file=sys.stderr)
            out = dict(jsonrpc="2.0", id=msg.get("id"), error=dict(code=-32603, message="Internal error"))
        if out is not None:
            sys.stdout.buffer.write(json.dumps(out, ensure_ascii=False).encode("utf-8") + b"\n")
            sys.stdout.buffer.flush()
    return 0

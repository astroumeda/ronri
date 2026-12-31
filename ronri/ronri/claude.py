"""Asking Claude. What comes back is always a proposal; the paper itself is never changed from here.

1. MCP: the Claude app reads the request and sends a proposal through the server in mcp.py.
2. The claude command, if it is installed, is called from the app.
3. Copy the request and paste the reply: works with any assistant.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
import threading
from typing import Dict, List, Optional

from .code import command
from .library import LibraryError, Library, report

GUIDE = os.path.join(os.path.dirname(__file__), "guide.md")
SCHEMA = {
    "type": "object", "additionalProperties": False, "required": ["summary", "text"],
    "properties": {
        "summary": {"type": "string", "description": "What was changed and why, and anything the author has to verify"},
        "text": {"type": "string", "description": "The whole revised LaTeX source"},
    },
}


def guide() -> str:
    with open(GUIDE, encoding="utf-8") as f:
        return f.read()


def standing(result) -> str:
    """What is true and on what grounds, and what the programs reported at their last run."""
    out = [f"- {i}: {result.rests(i)}" for i in result.nodes if i in result.truth]
    for i, p in result.paper.programs.items():
        s = result.states[i]
        got = json.dumps(s.values if s.values else s.grid, ensure_ascii=False) if s.status == "fresh" else s.note
        out.append(f"- {i} ran `{command(p)}` and reported: {got[:3000]}" if s.status == "fresh" else f"- {i} (`{command(p)}`): {got}")
    return "\n".join(out) or "Nothing yet."


def compose(lib: Library, name: str, text: str, instruction: str, focus: List[str]) -> str:
    result = lib.check(name, text)
    target = f"\nAbout: {', '.join(focus)}" if focus else ""
    return f"# Request\n\n{instruction}{target}\n\n# Findings of the checker\n\n{report(result)}\n\n# What holds, and on what grounds\n\n{standing(result)}\n\n# Paper ({name})\n\n<manuscript>\n{text}</manuscript>\n"


def standalone(prompt: str) -> str:
    """A request that explains itself, to be pasted into any assistant."""
    return f"{guide()}\n{prompt}\n# How to reply\n\nFirst say briefly what you changed and why. Then give the whole revised source in a single code block that starts with ```latex.\n"


def read_reply(reply: str) -> dict:
    """The explanation and the source from a pasted reply."""
    blocks = list(re.finditer(r"^```[^\n]*\n(.*?)^```", reply + "\n", re.S | re.M))
    if not blocks:
        return dict(summary="Pasted text", text=reply.strip() + "\n")
    best = max(blocks, key=lambda m: len(m[1]))
    return dict(summary=(reply[:best.start()] + reply[best.end():]).strip() or "Pasted text", text=best[1])


def find_cli() -> Optional[str]:
    home = os.path.expanduser("~")
    for p in [os.environ.get("RONRI_CLAUDE"), shutil.which("claude"), f"{home}/.local/bin/claude", f"{home}/.claude/local/claude",
              "/opt/homebrew/bin/claude", "/usr/local/bin/claude"]:
        if p and os.access(p, os.X_OK):
            return p
    return None


class Job:
    """One run of the claude command. It gets no tools and returns only text."""

    def __init__(self, cli: str, prompt: str, system: str = "", schema: Optional[dict] = None, what: str = ""):
        """what is empty for a revision, suggestion for marking a paper up, or story."""
        self.state, self.error, self.reply, self.stopped, self.what = "running", "", None, False, what
        env = {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDECODE", "CLAUDE_CODE_"))}
        self.dir = tempfile.TemporaryDirectory(prefix="ronri-")
        self.proc = subprocess.Popen(
            [cli, "-p", "--safe-mode", "--tools", "", "--no-session-persistence", "--output-format", "json",
             "--json-schema", json.dumps(schema or SCHEMA, ensure_ascii=False), "--system-prompt", system or guide()],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=self.dir.name, env=env)
        threading.Thread(target=self._wait, args=(prompt,), daemon=True).start()

    def _wait(self, prompt: str) -> None:
        out, err = self.proc.communicate(prompt.encode("utf-8"))
        self.dir.cleanup()
        try:
            data = json.loads(out.decode("utf-8", "replace") or "{}")
            if isinstance(data, list):
                data = next((x for x in reversed(data) if x.get("type") == "result"), {})
            got = data.get("structured_output")
            if self.stopped:
                self.state = "stopped"
            elif self.what and isinstance(got, dict) and isinstance(got.get("beats" if self.what == "story" else "items"), list) and not data.get("is_error"):
                self.reply, self.state = got, "done"
            elif not self.what and isinstance(got, dict) and isinstance(got.get("text"), str) and not data.get("is_error"):
                self.reply = dict(summary=str(got.get("summary", "")), text=got["text"])
                self.state = "done"
            else:
                raise ValueError(str(data.get("result") or err.decode("utf-8", "replace")[-600:] or "the reply was empty"))
        except ValueError as e:
            self.state, self.error = ("stopped", "") if self.stopped else ("failed", str(e))

    def stop(self) -> None:
        self.stopped = True
        if self.proc.poll() is None:
            self.proc.terminate()


# ---- connecting the Claude app ----
def config_path() -> str:
    return os.environ.get("RONRI_CLAUDE_CONFIG") or os.path.expanduser("~/Library/Application Support/Claude/claude_desktop_config.json")


def server_entry(lib: Library, python: str) -> dict:
    package = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    return dict(command=python, args=["-m", "ronri", "mcp", "--library", lib.root], env=dict(PYTHONPATH=package, PYTHONDONTWRITEBYTECODE="1"))


def connection(lib: Library, python: str) -> dict:
    path, entry = config_path(), server_entry(lib, python)
    now: Dict = {}
    if os.path.exists(path):
        try:
            with open(path, encoding="utf-8") as f:
                now = json.load(f)
        except ValueError:
            return dict(path=path, entry=entry, app=True, connected=False, broken=True)
    return dict(path=path, entry=entry, app=os.path.isdir(os.path.dirname(path)), broken=False,
                connected=(now.get("mcpServers") or {}).get("ronri") == entry)


def connect(lib: Library, python: str) -> dict:
    """Add only the ronri entry to the settings, keep the rest, and leave a backup."""
    state = connection(lib, python)
    if state["broken"] or not state["app"]:
        raise LibraryError("the settings file of the Claude app cannot be read, so it was left alone")
    path, now = state["path"], {}
    if os.path.exists(path):
        shutil.copy2(path, path + ".ronri-backup")
        with open(path, encoding="utf-8") as f:
            now = json.load(f)
    now.setdefault("mcpServers", {})["ronri"] = state["entry"]
    tmp = path + ".ronri-tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(now, f, ensure_ascii=False, indent=2)
    if os.path.exists(path):
        shutil.copymode(path, tmp)
    os.replace(tmp, path)
    return connection(lib, python)

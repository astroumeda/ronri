"""A paper in several files, read and edited as one text.

    \\input{sections/intro} %%% from here: sections/intro.tex
    ...
    %%% to here: sections/intro.tex

The two marks exist only while the paper is open. On disk every file stays as it is, and only files that changed are written.
"""
from __future__ import annotations

import os
import posixpath
import re
from typing import Callable, Dict, List, Optional, Tuple

from .tex import mask

BEGIN, END = "%%% from here: ", "%%% to here: "
FROM = re.compile(r"^(.*?) ?" + BEGIN + r"(\S.*)$")
TO = re.compile(r"^\s*" + END + r"(\S.*?)\s*$")
INPUT = re.compile(r"\\(input|include)(?![a-zA-Z@])(?:\s*\{([^{}]*)\}|[ \t]+([\w./\-]+))")
MOST = 10_000_000
Read = Callable[[str], Optional[bytes]]


class PartsError(Exception):
    def __init__(self, msg: str, line: int = 0):
        super().__init__(msg)
        self.line = line


def tidy(name: str) -> str:
    """The name of a file next to the paper or below it, or "" for any other."""
    rel = posixpath.normpath(name.strip().strip('"'))
    return "" if not name.strip() or rel.startswith(("/", "~")) or any(x.startswith(".") for x in rel.split("/")) or re.search(r"[\\\0:]", rel) else rel


def disk(path: str) -> Read:
    folder = os.path.dirname(os.path.abspath(path))

    def read(rel: str) -> Optional[bytes]:
        full = os.path.realpath(os.path.join(folder, rel))
        if not full.startswith(os.path.realpath(folder) + os.sep) or not os.path.isfile(full):
            return None
        with open(full, "rb") as f:
            return f.read(MOST + 1)
    return read


def find(name: str, read: Read) -> Tuple[str, Optional[str], str]:
    """The file that \\input{name} reads, its text, and why it cannot be opened as a part of the paper."""
    rel = tidy(name)
    if not rel:
        return "", None, "it lies outside the folder of the paper"
    for file in dict.fromkeys([rel if rel.endswith(".tex") else rel + ".tex", rel]):
        data = read(file)
        if data is None:
            continue
        if not file.endswith(".tex"):
            return file, None, "other"  # a drawing or a list of macros
        try:
            text = data.decode("utf-8-sig").replace("\r\n", "\n")
        except UnicodeDecodeError:
            return file, None, "it is not UTF-8"
        if len(data) > MOST:
            return file, None, "it is too long"
        if BEGIN in text or END in text:
            return file, None, "it holds marks of Ronri itself"
        odd = re.search(r"\\(endinput|documentclass|(?:begin|end)\s*\{document\})", mask(text))
        return file, None if odd else text, f"it contains {odd[0]}" if odd else ""
    return "", None, "missing"


def alone(clean: str, m) -> Tuple[int, int, bool]:
    """The line of an \\input, and whether there is nothing else on it."""
    a = clean.rfind("\n", 0, m.start()) + 1
    b = clean.find("\n", m.end())
    b = len(clean) if b < 0 else b
    return a, b, clean[a:b].strip() == m[0].strip()


def join(path: str, text: str, read: Optional[Read] = None) -> str:
    """Open every \\input and \\include that is not open yet."""
    if not INPUT.search(text):
        return text
    read = read or disk(path)
    seen, size = {f for f, *_ in segments(text)} | {os.path.basename(path)}, [len(text)]

    def unfold(t: str) -> str:
        clean, out, at = mask(t), [], 0
        for m in INPUT.finditer(clean):
            a, b, whole = alone(clean, m)
            if not whole or BEGIN in t[a:b]:
                continue
            file, body, _ = find(m[2] or m[3], read)
            if body is None or file in seen or size[0] + len(body) > MOST:
                continue
            seen.add(file)
            size[0] += len(body)
            body = unfold(body)
            out.append(t[at:b] + f" {BEGIN}{file}\n{body}" + ("\n" if body and body[-1] != "\n" else "") + END + file)
            at = b
        return "".join(out) + t[at:]
    return unfold(text)


def split(text: str) -> Tuple[str, Dict[str, str]]:
    """The main file and its parts, as they are written on disk."""
    if BEGIN not in text and END not in text:
        return text, {}
    parts: Dict[str, str] = {}
    stack: List[Tuple[str, List[str], int]] = [("", [], 0)]
    for no, line in enumerate(text.split("\n"), 1):
        m, e = FROM.match(line), TO.match(line)
        if m:
            file, asked = m[2].strip(), INPUT.search(mask(m[1]))
            if not asked:
                raise PartsError(f"the \\input that reads {file} is gone, but its text is still here", no)
            if not tidy(file) or not file.endswith(".tex"):
                raise PartsError(f"{file} cannot be a part of this paper", no)
            name = tidy(asked[2] or asked[3])
            if file not in (name, name + ".tex"):
                raise PartsError(f"this line now asks for {asked[2] or asked[3]}, but the text below it belongs to {file}", no)
            if file in parts or any(file == s[0] for s in stack):
                raise PartsError(f"{file} is open twice", no)
            stack[-1][1].append(m[1])
            stack.append((file, [], no))
        elif e:
            file, lines, _ = stack[-1]
            if e[1] != file:
                raise PartsError(f"this line ends {e[1]}, but {'the open part is ' + file if file else 'the line that begins it is gone'}", no)
            stack.pop()
            parts[file] = "\n".join(lines) + ("\n" if lines else "")
        else:
            stack[-1][1].append(line)
    if len(stack) > 1:
        raise PartsError(f"the line that ends {stack[-1][0]} is gone", stack[-1][2])
    return "\n".join(stack[0][1]), parts


def segments(text: str) -> List[Tuple[str, int, int, int]]:
    """Stretches of lines that come from one file: file ("" is the main one), first and last line here, first line there."""
    if BEGIN not in text:
        return []
    out, stack, a = [], [["", 1]], 1

    def close(last: int) -> None:
        nonlocal a
        if last >= a:
            out.append((stack[-1][0], a, last, stack[-1][1]))
            stack[-1][1] += last - a + 1
        a = last + 1
    no = 0
    for no, line in enumerate(text.split("\n"), 1):
        m = FROM.match(line)
        if m:
            close(no)
            stack.append([m[2].strip(), 1])
        elif len(stack) > 1 and TO.match(line):
            close(no - 1)
            out.append((stack[-1][0], no, no, max(1, stack[-1][1] - 1)))  # the mark itself counts as the end of its file
            stack.pop()
            a = no + 1
    close(no)
    return out


def place(text: str, line: int) -> Tuple[str, int]:
    """Where a line of the whole text is on disk: the file, "" for the main one, and the line in it."""
    return next(((f, line - a + first) for f, a, b, first in segments(text) if a <= line <= b), ("", line))


def printable(text: str) -> str:
    """The text for LaTeX: the parts are in place already, so nothing is read again. No line moves."""
    if BEGIN not in text:
        return text
    out, stack = [], []
    for line in text.split("\n"):
        m = FROM.match(line)
        if m:
            how = INPUT.search(mask(m[1]))
            stack.append(bool(how) and how[1] == "include")
            line = "\\clearpage" if stack[-1] else "%"
        elif stack and TO.match(line):
            line = "\\clearpage" if stack.pop() else "%"
        out.append(line)
    return "\n".join(out)


def trouble(path: str, text: str, m, read: Optional[Read] = None) -> Tuple[str, str]:
    """Why an \\input in this text is not open: the file and the reason. Both are empty if it will be opened."""
    if not m:  # its bracket is not closed yet
        return "", ""
    file, body, why = find(m[2] or m[3], read or disk(path))
    if body is None:
        return file, why
    if file == os.path.basename(path) or any(f == file for f, *_ in segments(text)):
        return file, "it is read more than once"
    return ("", "") if alone(mask(text), m)[2] else (file, "it shares its line with other text")

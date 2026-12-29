"""Writes src/tables.rs: the classes of characters as Python sees them, and what NFKC needs."""
import sys
import unicodedata as u

MAX = 0x110000


def ranges(test):
    out, start = [], None
    for c in range(MAX + 1):
        ok = c < MAX and test(chr(c))
        if ok and start is None:
            start = c
        elif not ok and start is not None:
            out.append((start, c - 1))
            start = None
    return out


def show(name, rs):
    return f"pub static {name}: &[(u32, u32)] = &[{','.join(f'({a},{b})' for a, b in rs)}];\n"


hangul = lambda c: 0xAC00 <= c <= 0xD7A3
full, both, order = [], [], []
for c in range(MAX):
    ch = chr(c)
    if 0xD800 <= c < 0xE000 or hangul(c):
        continue
    d = u.normalize("NFKD", ch)
    if d != ch:
        full.append((c, d))
    raw = u.decomposition(ch)
    if raw and raw[0] != "<" and len(raw.split()) == 2:
        a, b = (int(x, 16) for x in raw.split())
        if u.normalize("NFC", chr(a) + chr(b)) == ch:
            both.append((a, b, c))
    if u.combining(ch):
        order.append((c, u.combining(ch)))
lit = lambda s: '"' + "".join(f"\\u{{{ord(x):x}}}" for x in s) + '"'
with open(sys.argv[1], "w", encoding="utf-8") as f:
    f.write(f"//! Made by tools/tables.py from Unicode {u.unidata_version}. Do not edit.\n")
    f.write(show("WORD", ranges(lambda c: c.isalnum() or c == "_")) + show("DIGIT", ranges(str.isdecimal)) + show("SPACE", ranges(str.isspace)))
    f.write(show("ALPHA", ranges(str.isalpha)))
    f.write("pub static FULL: &[(u32, &str)] = &[" + ",".join(f"({c},{lit(d)})" for c, d in full) + "];\n")
    f.write("pub static BOTH: &[(u32, u32, u32)] = &[" + ",".join(map(str, sorted(both))).replace(" ", "") + "];\n")
    f.write("pub static ORDER: &[(u32, u8)] = &[" + ",".join(map(str, order)).replace(" ", "") + "];\n")

"""Collects the licence texts of everything that ends up in the app, into licences.txt,
and of what ends up in the page for the browser, into ../ronri-core/web/licences.txt.

    python3 tools/licences.py            after a change of Cargo.lock or of the version of Rust
    python3 tools/licences.py --check    only says whether licences.txt names what the app is made of now

The folder licences/ has the texts that a package forgot to bring along, from the repository of that same version.
"""
import html, json, os, re, subprocess, sys
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(HERE, "licences.txt")
WEB = os.path.join(HERE, "..", "ronri-core", "web", "licences.txt")
TARGETS = {"x86_64-pc-windows-msvc": "Windows", "aarch64-apple-darwin": "Mac"}
NAME = re.compile(r"(?i)(licen[sc]e|copying|copyright|notice|unlicense)")
LINE = "=" * 78
read = lambda *p: open(os.path.join(*p), encoding="utf-8", errors="replace").read()
run = lambda *a: subprocess.run(a, cwd=HERE, stdout=subprocess.PIPE, check=True, encoding="utf-8").stdout


def packages():
    """What is linked into the program, not what only helps to build it."""
    found = {}
    for target, system in TARGETS.items():
        m = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target))
        by, nodes = {p["id"]: p for p in m["packages"]}, {n["id"]: n for n in m["resolve"]["nodes"]}
        got, todo = set(), [m["resolve"]["root"]]
        while todo:
            for d in nodes[todo.pop()]["deps"]:
                if d["pkg"] not in got and any(k["kind"] is None for k in d["dep_kinds"]):
                    got.add(d["pkg"]); todo.append(d["pkg"])
        for i in got:
            if by[i]["source"]:
                found.setdefault((by[i]["name"], by[i]["version"]), (by[i], []))[1].append(system)
    return dict(sorted(found.items()))


def texts(p, all_):
    """The licence files of a package: name and text."""
    home, out = os.path.dirname(p["manifest_path"]), []
    for d, subs, files in os.walk(home):
        subs.sort()
        out += [(os.path.relpath(os.path.join(d, f), home).replace(os.sep, "/"), read(d, f)) for f in sorted(files) if NAME.match(f) and not re.search(r"\.(rs|spdx|toml)$", f)]
    if any("/" not in name for name, _ in out):
        return out
    n, other = p["name"], lambda name: next(texts(q, all_) for (m, _), (q, _) in all_.items() if m == name)
    if n.startswith("webview2-com"):
        return out + [("LICENSE", read(HERE, "licences", "webview2-com.txt"))]
    if n in ("block2", "dispatch2") or n.startswith("objc2"):
        return out + [("LICENSE.md", read(HERE, "licences", "objc2.txt")), ("MIT", "Copyright (c) " + ", ".join(re.sub(r"\s*<.*?>", "", a) for a in p["authors"]) + "\n\n" + standard("MIT"))]
    if n == "alloc-stdlib":  # from the same repository
        return out + other("alloc-no-stdlib")
    if n == "selectors":  # MPL-2.0, whose text is the same everywhere
        return out + other("cssparser")
    raise SystemExit(f"{n} {p['version']} ({p['license']}) brings no licence text. Take it from {p['repository']} and add it here")


DOC = lambda: os.path.join(run("rustc", "--print", "sysroot").strip(), "share", "doc", "rust")
standard = lambda name: read(DOC(), "licenses", name + ".txt")
plain = lambda x: html.unescape(re.sub(r"<[^>]+>", "", x))


def library():
    """The standard library of Rust, which is in every program: its own words, and the texts of what it is made of."""
    t = read(DOC(), "COPYRIGHT-library.html")
    own, parts = t[t.index('id="longer-version"'):].split('<h2 id="out-of-tree-dependencies">')
    own = re.sub(r"\n\s*\n+", "\n\n", "\n".join(x.strip() for x in plain(own[own.index(">") + 1:]).splitlines())).strip()
    out = []
    for part in parts.split("<h3>")[1:]:
        name = plain(part.split("</h3>")[0]).strip().lstrip("📦").strip()
        notes = re.findall(r"<summary>(.*?)</summary>\s*<pre>(.*?)</pre>", part, re.S)
        licence = re.search(r"License:\s*(.*?)</p>", part, re.S)
        out.append((name, plain(licence[1]).strip(), [(plain(a).strip(), plain(b)) for a, b in notes]))
    return own, out


def make(app=True):
    """The core depends on no package, so in the browser there is only the standard library."""
    all_, same, order = packages() if app else {}, {}, []

    def add(who, text):
        key = re.sub(r"\W+", "", text).lower()
        if key not in same:
            same[key] = (text.strip("\n").replace("\r\n", "\n"), []); order.append(key)
        if who not in same[key][1]:
            same[key][1].append(who)
    rust = run("rustc", "--version").split()[1]
    out = ["Ronri", "", read(HERE, "..", "LICENSE").strip(), "", LINE, ""]
    out += [] if not app else ["The app also contains the packages below, unchanged, each under its own licence. Their texts follow.",
           "The source of each is at https://crates.io/crates/NAME/VERSION, also of those under the Mozilla Public License (MPL-2.0).", ""]
    for (name, version), (p, systems) in all_.items():
        out.append(f"{name} {version}  {p['license']}" + ("" if len(systems) == 2 else f"  ({systems[0]} only)"))
        for _, text in texts(p, all_):
            add(f"{name} {version}", text)
    if app:
        add("Microsoft Edge WebView2 Loader (Windows only)", read(HERE, "licences", "WebView2Loader.txt"))
        out += ["Microsoft Edge WebView2 Loader  BSD-3-Clause  (Windows only)", "", LINE, ""]
    else:
        out += ["The checker of this page is a program in Rust. The only work of others in it is the standard library of Rust. The texts of its licences follow.", ""]
    own, parts = library()
    out += [f"The standard library of Rust {rust}", "", own, "", "It is made with these packages, not all of which are in the program:", ""]
    for name in ("MIT", "Apache-2.0", "Unicode-3.0", "BSD-2-Clause"):
        add("The standard library of Rust", standard(name))
    for name, licence, notes in parts:
        out.append(f"{name}  {licence}")
        for _, text in notes:
            add(f"{name} (standard library of Rust)", text)
    for key in order:
        text, who = same[key]
        out += ["", LINE, "", *([f"For {who[0]}:"] if len(who) == 1 else ["For these:", *("  " + w for w in who)]), "", text]
    return "\n".join("\n".join(out).splitlines()).replace("\t", "    ") + "\n"


if __name__ == "__main__":
    if "--check" in sys.argv:
        now = read(OUT)
        wrong = [f"{n} {v}" for n, v in packages() if f"\n{n} {v}  " not in now]
        listed = now.split("(MPL-2.0).\n\n")[1].split("\n\n")[0].count("\n")
        wrong += ["what is not used any more"] * (listed != len(packages())) + ["another version of Rust"] * (f"library of Rust {run('rustc', '--version').split()[1]}\n" not in now)
        wrong += ["another version of Rust, in the page for the browser"] * (f"library of Rust {run('rustc', '--version').split()[1]}\n" not in read(WEB))
        sys.exit("licences.txt is not of this app: " + ", ".join(wrong) + ". Run tools/licences.py" if wrong else 0)
    for file, text in ((OUT, make()), (WEB, make(app=False))):
        open(file, "w", encoding="utf-8", newline="\n").write(text)
        print(f"{os.path.relpath(file, HERE)}: {len(text) // 1024} KB")

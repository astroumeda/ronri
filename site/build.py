"""Puts the website together from what the repository has. Usage: python3 site/build.py OUTPUT_FOLDER [PAGE_FOLDER]

PAGE_FOLDER is the result of ronri-core/web/build.sh. Needs the package Markdown, for the notation.
"""
import pathlib
import re
import shutil
import sys

import markdown

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
PAGE = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Ronri: the notation</title>
<link rel="icon" href="../icon.png"><link rel="stylesheet" href="../site.css">
</head>
<body>
<div class="page">
<nav aria-label="Contents"><b>Contents</b><div>{nav}</div></nav>
<main>
<p><a href="../">Ronri</a></p>
{body}
</main>
</div>
</body>
</html>
"""


def once(text, old, new):
    assert text.count(old) == 1, f"{old!r} stands {text.count(old)} times"
    return text.replace(old, new)


def tutorial(source, out, home):
    shutil.copytree(source, out, dirs_exist_ok=True)
    page = out / "index.html"
    page.write_text(once(page.read_text("utf-8"), "<main>\n", f'<main>\n<p><a href="{home}">Ronri</a></p>\n'), "utf-8")


def guide(out):
    out.mkdir()
    md = markdown.Markdown(extensions=["tables", "fenced_code", "toc", "sane_lists"])
    body = md.convert((ROOT / "ronri/ronri/guide.md").read_text("utf-8"))
    body = re.sub(r"<table>.*?</table>", lambda m: f'<div class="scroll">{m[0]}</div>', body, flags=re.S)
    heads = [h for top in md.toc_tokens for h in top["children"]]
    assert len(heads) > 5
    nav = "".join(f'<a href="#{h["id"]}">{h["name"]}</a>' for h in heads)
    (out / "index.html").write_text(PAGE.replace("{nav}", nav).replace("{body}", body), "utf-8")


def main(out, page=None):
    out = pathlib.Path(out)
    if out.exists() and any(out.iterdir()):
        sys.exit(f"{out} is not empty")
    shutil.copytree(HERE, out, dirs_exist_ok=True, ignore=shutil.ignore_patterns("build.py", "__pycache__", ".DS_Store"))
    tutorial(ROOT / "ronri/ronri/tutorial", out / "tutorial", "../")
    tutorial(ROOT / "ronri/tutorial-ja", out / "tutorial/ja", "../../ja/")
    guide(out / "guide")
    if page:
        # the page brings the tutorial along, which is here already
        shutil.copytree(page, out / "try", ignore=shutil.ignore_patterns("*.jpg"))
        (out / "try/tutorial/index.html").write_text(
            '<!DOCTYPE html><meta charset="utf-8"><title>Ronri Tutorial</title>'
            '<meta http-equiv="refresh" content="0;url=../../tutorial/"><a href="../../tutorial/">Tutorial</a>\n', "utf-8")


main(*sys.argv[1:])

"""Starts the app as a person would find it on the first day, operates it, and closes it. Nothing of the user is touched.

    cargo build --release --features selftest && python3 tools/test.py WORK_FOLDER [APP]
"""
import json, os, shutil, subprocess, sys, time
WIN = os.name == "nt"
if WIN:
    sys.stdout.reconfigure(encoding="utf-8")
here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
work = os.path.realpath(sys.argv[1]); shutil.rmtree(work, ignore_errors=True); os.makedirs(work)
at = lambda *x: os.path.join(work, *x)
write = lambda f, t: open(f, "w", encoding="utf-8", newline="").write(t)
read = lambda f: open(f, encoding="utf-8", errors="replace").read() if os.path.exists(f) else ""
for d in ("second", "tmp", "state"):
    os.makedirs(at(d))
if shutil.which("node") and subprocess.run(["node", "--check", os.path.join(here, "tools", "test.js")]).returncode:
    sys.exit("test.js cannot be read")  # the app would only stay silent
claude = at("claude.cmd" if WIN else "claude")
write(claude, "@exit /b 1\r\n" if WIN else "#!/bin/sh\nexit 1\n"); os.chmod(claude, 0o755)
write(at("test.js"), read(os.path.join(here, "tools", "test.js")).replace("@SECOND@", at("second").replace("\\", "/")))
if WIN:
    write(at("state", "app.json"), '{"window": {"width": 1000, "height": 700}}')  # the screen of a server is small
env = {**os.environ, "RONRI_HOME": at("first"), "RONRI_STATE": at("state"), "RONRI_CLAUDE": claude, "RONRI_TEST": at("test.js"), "RONRI_TEST_OUT": at("out"), **{k: at("tmp") for k in (("TEMP", "TMP") if WIN else ("TMPDIR",))}}
app = sys.argv[2] if len(sys.argv) > 2 else os.path.join(here, "target", "release", "Ronri" + ".exe" * WIN)
p = subprocess.Popen([app], env=env, stdout=open(at("log"), "w"), stderr=subprocess.STDOUT)
end, peak = time.time() + (360 if WIN else 150), 0
while p.poll() is None and time.time() < end and '["the test itself"' not in read(at("out")):
    if not WIN:
        size = subprocess.run(["ps", "-o", "rss=", "-p", str(p.pid)], capture_output=True, text=True).stdout.strip()
        peak = max(peak, int(size or 0))
    time.sleep(.2)
rows = [json.loads(x) for x in read(at("out")).splitlines()]
if p.poll() is None:
    p.kill(); rows.append(["closes by itself", False, ""])
else:
    rows.append(["closes by itself", p.returncode == 0, f"code {p.returncode}"])
rows.append(["the first folder kept the last words", "typed before the folder" in read(at("first", "sleep.tex")), ""])
new = [f for f in os.listdir(at("second")) if f.endswith(".tex")]
rows.append(["the second folder kept the last words", bool(new) and "最後の行" in read(at("second", new[0])), str(new)])
rows.append(["nothing temporary is left", not [x for x in os.listdir(at("tmp")) if x.startswith("ronri")], str(os.listdir(at("tmp")))])
rows.append(["remembers", str(json.loads(read(at("state", "app.json")) or "{}").get("folder")).endswith(at("second").replace("\\", "/")), read(at("state", "app.json"))])
for name, ok, more in rows:
    print("ok  " if ok else "BAD ", name, "|", str(more)[:900 if not ok else 230])
print(f"{sum(not r[1] for r in rows)} of {len(rows)} went wrong; most memory of the app itself {peak // 1024} MB", read(at("log"))[-600:])
sys.exit(any(not r[1] for r in rows))

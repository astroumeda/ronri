"""Draws sleep-recall.pdf from sleep.csv. Usually a plotting library would do this; here a few lines of PDF are enough."""
import csv
from statistics import mean

groups = {"Control": [], "Deprived": []}
with open("sleep.csv") as f:
    for row in csv.DictReader(f):
        groups[row["group"]].append(float(row["recall"]))

W, H, LEFT, LOW, UNIT = 300, 210, 46, 34, 6.6
draw = ["0.8 w 0.3 G", f"{LEFT} {LOW} m {LEFT} {H - 12} l S {LEFT} {LOW} m {W - 10} {LOW} l S"]


def text(x, y, s):
    draw.append(f"0.15 g BT /F 10 Tf {x:.1f} {y:.1f} Td ({s}) Tj ET")


for v in range(0, 25, 6):
    draw.append(f"{LEFT - 4} {LOW + v * UNIT:.1f} m {LEFT} {LOW + v * UNIT:.1f} l S")
    text(LEFT - 18, LOW + v * UNIT - 3.5, v)
draw.append("q 0 1 -1 0 16 74 cm 0.15 g BT /F 10 Tf 0 0 Td (Recalled words) Tj ET Q")
for k, (name, values) in enumerate(groups.items()):
    x = LEFT + 28 + 116 * k
    draw.append(f"{'0.62 0.79 0.72' if k == 0 else '0.93 0.76 0.55'} rg {x} {LOW} 74 {mean(values) * UNIT:.1f} re f")
    for i, v in enumerate(values):
        draw.append(f"0.15 g {x + 6 + (i * 29) % 60} {LOW + v * UNIT - 1.5:.1f} 3 3 re f")
    text(x + 37 - 2.6 * len(name), LOW - 16, name)

body = "\n".join(draw).encode()
parts = [b"<</Type/Catalog/Pages 2 0 R>>", b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
         b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 %d %d]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>" % (W, H),
         b"<</Length %d>>stream\n%s\nendstream" % (len(body), body), b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"]
out, at = b"%PDF-1.4\n", []
for i, p in enumerate(parts, 1):
    at.append(len(out))
    out += b"%d 0 obj%s\nendobj\n" % (i, p)
start = len(out)
out += b"xref\n0 6\n0000000000 65535 f \n" + b"".join(b"%010d 00000 n \n" % a for a in at)
out += b"trailer<</Size 6/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n" % start
with open("sleep-recall.pdf", "wb") as f:
    f.write(out)
print("participants =", sum(map(len, groups.values())))

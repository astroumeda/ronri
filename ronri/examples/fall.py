"""How does terminal speed grow with mass? The slope of log(speed) against log(mass), with a 95 % interval from resampling."""
import csv
import json
import math
import random
import sys

rows = [r for r in csv.DictReader(open("fall.csv")) if r["shape"] == sys.argv[1]]
points = [(math.log(float(r["mass_g"])), math.log(float(r["speed_m_s"]))) for r in rows]


def slope(ps):
    mx, my = sum(x for x, _ in ps) / len(ps), sum(y for _, y in ps) / len(ps)
    return sum((x - mx) * (y - my) for x, y in ps) / sum((x - mx) ** 2 for x, _ in ps)


rng = random.Random(1)
again = sorted(slope([rng.choice(points) for _ in points]) for _ in range(2000))
print(json.dumps({"slope": round(slope(points), 3), "low": round(again[49], 3), "high": round(again[1949], 3), "n": len(points), "fastest": max(float(r["speed_m_s"]) for r in rows)}))

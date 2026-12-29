"""Group means and a permutation test for sleep.tex. The data in sleep.csv are invented."""
import csv
import json
import random
from statistics import mean

groups = {"Control": [], "Deprived": []}
with open("sleep.csv") as f:
    for row in csv.DictReader(f):
        groups[row["group"]].append((float(row["recall"]), float(row["reaction"])))


def permutation(column, times=5000):
    """How often a random split of the participants differs at least as much as the two groups do."""
    a, b = ([x[column] for x in g] for g in groups.values())
    seen, everyone, rng = abs(mean(a) - mean(b)), a + b, random.Random(1)
    hits = 0
    for _ in range(times):
        rng.shuffle(everyone)
        hits += abs(mean(everyone[:len(a)]) - mean(everyone[len(a):])) >= seen
    return (hits + 1) / (times + 1)


recall = {name: mean(x[0] for x in g) for name, g in groups.items()}
print(json.dumps({
    **{name: {"n": len(g), "Recall": recall[name], "Reaction time": mean(x[1] for x in g)} for name, g in groups.items()},
    "difference": recall["Control"] - recall["Deprived"],
    "p": {"Recall": permutation(0), "Reaction time": permutation(1)},
}))

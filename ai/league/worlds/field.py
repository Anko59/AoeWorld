"""The field, and what the smaller games predicted before anybody played on the world."""

import itertools
import statistics

from .. import pick, rating


def standings(rows, field):
    """Fit the league model separately to each size. Leave out AIs without evidence at that size."""
    out = {}
    for size in (20, 50):
        played = [row for row in rating.counted(rows) if row["stage"] == f"ffa{size}" and row["purpose"] == "league" and "example" not in row["seats"]
                  and len(set(row["seats"]) - {pick.STRANGER}) > 1]
        names = sorted({name for row in played for name in row["seats"]} - {pick.STRANGER})
        estimate = pick.Estimate(played, names, weight=pick.weight)
        out[str(size)] = {"games": len(played), "strength": {n: estimate.mean[estimate.at[n]] for n in field if n in names}}
    return out


def compare(row, forecasts, names):
    """A pair is one judgement of the ordering, however many seats the two programs held."""
    scores = {}
    for name, value in zip(row["seats"], row["fitness"]):
        scores.setdefault(name, []).append(value)
    means = {name: statistics.mean(values) for name, values in scores.items()}
    best = max(means, key=means.get)
    text = [f"{names[best]} had the highest mean fitness, {means[best]:.4f} over {len(scores[best])} starts."]
    checks = {}
    for size, forecast in forecasts.items():
        before = forecast["strength"]
        ordered = [(a, b) for a, b in itertools.combinations(before, 2)
                   if before[a] != before[b] and means[a] != means[b]]
        right = sum((before[a] > before[b]) == (means[a] > means[b]) for a, b in ordered)
        checks[size] = dict(right=right, pairs=len(ordered), games=forecast["games"], ais=len(before))
        outcome = f"{right} of {len(ordered)} pairs in the right order" if ordered else "no comparable pairs"
        text.append(f"{size} realms ({forecast['games']} games, {len(before)} AIs here) predicted {outcome}.")
    return {"world_means": means, "prediction": checks, "notable": " ".join(text)}

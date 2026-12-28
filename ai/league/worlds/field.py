"""The field, and what the smaller games predicted before anybody played on the world."""

import itertools
import random
import statistics

from .. import games, pick, rating, store


def standings(rows, field):
    """Fit the league model separately to each size. Leave out AIs without evidence at that size."""
    out = {}
    for size in (20, 50):
        played = [row for row in rating.counted(rows) if row["stage"] == f"ffa{size}" and row["purpose"] == "league" and "example" not in row["seats"]
                  and len(set(row["seats"]) - {pick.STRANGER}) > 1]
        names = sorted({name for row in played for name in row["seats"]} - {pick.STRANGER})
        estimate = pick.Estimate(played, names)
        out[str(size)] = {"games": len(played), "strength": {n: estimate.mean[estimate.at[n]] for n in field if n in names}}
    return out


def draw(count, seed, cards):
    """Give ten ranked leaders equal shares of the original starts, including the worst."""
    stage = f"ffa{count}"
    if stage not in pick.WORLDS or not 0 <= seed < 2**64:
        raise ValueError("expected 100 or 200 realms and an unsigned 64-bit seed")
    arenas = store.read(store.ROOT / "worlds.json", [])
    if not arenas or not games.CIVILISATIONS.is_file():
        raise ValueError("worlds.json and the local civilisation catalogue are required")
    chance = random.Random(seed)
    arena = chance.choice(arenas)
    if set(arena) != {"name", "package"}:
        raise ValueError("only a name and a public world package belong in worlds.json")
    package = arena["package"]
    if not isinstance(package, str) or len(package) != 64 or set(package) - set("0123456789abcdef"):
        raise ValueError("invalid world package hash")
    source = store.read(store.MAPS / f"{package}.json")
    if not source or not source.get("source_locks") or source["request"]["requested_side_meters"] < 20_000_000:
        raise ValueError("expected a prepared world package")
    table = store.read(store.RESULTS / "ratings.json")
    control = store.control()
    if not control["pacts"]:
        raise ValueError("the league excludes no-pact games from ratings, wait for pacts before drawing a world")
    if table["round"] != control["round"]:
        raise ValueError("no standings for this round")
    leaders = [r for r in table["rows"] if r["games"] and r["id"] != "example" and cards.get(r["id"], {}).get("state") == "active"]
    field = [r["id"] for r in sorted(leaders, key=lambda r: (r["error"] - r["rating"], r["id"]))[:10]]
    if len(field) < 2:
        raise ValueError("need at least two active ranked AIs")
    seats = [field[i % len(field)] for i in range(count)]
    chance.shuffle(seats)
    rows = [r for r in store.lines(store.ROOT / "games.jsonl") if r["round"] == table["round"]]
    return dict(id=f"world-{count}-{seed}", round=table["round"], seed=seed, stage=stage, seats=seats,
                purpose="league", arena=dict(arena, water=True), minutes=games.STAGES[stage]["minutes"],
                names={n: cards[n]["name"] for n in field}, forecasts=standings(rows, field), began=store.now())


def compare(row, forecasts, names):
    """A pair is one judgement of the ordering, however many seats the two programs held."""
    scores = {}
    for name, value in zip(row["seats"], row["fitness"]):
        scores.setdefault(name, []).append(value)
    means = {name: statistics.mean(values) for name, values in scores.items()}
    best = max(means, key=means.get)
    text = [f"{names[best]} had the highest mean fitness on the world, {means[best]:.4f} over {len(scores[best])} starts."]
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

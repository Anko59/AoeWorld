"""A final proves which AI is the strongest: being the best of many in earlier games is partly luck. Only its own
fixed AIs play its games, each has every start in turn, and only those games count. It runs beside the league's
other games and ends by itself, as soon as its first place is clear."""

from . import games, pick, rating, store

SURE = 0.95  # so likely must the first place be; looked at after each full turn of all starts
MOST = 75  # games, when it never gets clear


def running():
    return store.read(store.ROOT / "final.json")


def start(league, count):
    """The best `count` AIs and today's."""
    # One proven better than today's AI over many starts comes back, also when it plays like another.
    proven = {n for n, row in league.ahead.items() if row["starts"] >= league.KNOWN and (row["range"][0] or 0) > 0}
    able = [n for n, card in league.cards.items() if card["kind"] != "reference" and league.counts.get(n, {"games": 0})["games"] > 2
            and (card["state"] == "active" or (card["state"] == "duplicate" and n in proven))]
    best = sorted(able, key=lambda n: -league.rated(n)[0])[:count]
    row = {"ais": [*best, "reference"], "since": store.now(), "chosen_from": len(able), "round": store.control()["round"],
           "ratings_then": {n: [round(x) for x in league.rated(n)] for n in best}, "of_games": MOST, "series": []}
    store.write(store.ROOT / "final.json", row)
    return row


def played(league, row):
    return [g for g in league.games if g.get("series") in row["series"]]


def standing(league, row, rows):
    """What its games alone say: {id: (chance to be the first, lead over today's AI, range of it)}. The ranges
    hold for all of its AIs together 95 times in 100."""
    estimate = pick.Estimate(rows, row["ais"])
    draws, today = estimate.draws(4000), estimate.at["reference"]
    out, tail = {}, 0.025 / max(1, len(row["ais"]) - 1)
    for name in row["ais"]:
        i = estimate.at[name]
        leads = sorted(d[i] - d[today] for d in draws)
        cut = int(tail * len(leads))
        out[name] = (sum(max(d) == d[i] for d in draws) / len(draws), estimate.mean[i] - estimate.mean[today], (leads[cut], leads[-1 - cut]))
    return out


def settle(league):
    """Ends the final once a full turn of games leaves its first place clear, or it has had all its games. Returns
    a line for the log, or `None`."""
    row = running()
    if not row:
        return None
    rows, turns = played(league, row), len(row["ais"])
    broken = sum(len(s["broken"]) for s in league.open_series() if s["id"] in row["series"])
    if not rows or (len(rows) + broken) % turns or row.get("looked") == len(rows):
        return None
    maps = {arena["name"] for arena in league.arenas.get("final") or league.arenas["ffa20"]}
    if maps - {g["arena"] for g in rows}:
        return None  # one map can suit one AI
    found = standing(league, row, rows)
    first = max(found, key=lambda n: found[n][0])
    store.write(store.ROOT / "final.json", {**row, "looked": len(rows)})
    said = f"final after {len(rows)} games: {league.cards[first]['name']} is the first with {found[first][0]:.0%}"
    if found[first][0] < SURE and len(rows) < row["of_games"]:
        return said
    store.write(store.RESULTS / f"final-round-{row['round']}.json", result(league, row, rows, found))
    (store.ROOT / "final.json").rename(store.ROOT / f"final-{row['round']}.json")
    return f"{said}: it is over"


def result(league, row, rows, found):
    poor = rating.versus(rows, bad=True)
    fits = {n: [g["fitness"][i] for g in rows for i, seat in enumerate(g["seats"]) if seat == n] for n in row["ais"]}
    mean = lambda values: round(sum(values) / len(values), 3) if values else 0.0
    ids = sorted((n for n in row["ais"] if n != "reference"), key=lambda n: -found[n][1])
    line = lambda name: {"id": name, "name": league.cards[name]["name"], "author": league.cards[name]["author"]["model"]}
    sides = sorted({a["cut"][2] for a in league.arenas.get("final", [])})
    return {
        "title": f"Final of round {row['round']}", "since": row["since"], "ended": store.now(), "games": len(rows),
        "measure": "Fitness",
        "chosen": f"The {len(ids)} best rated of the {row['chosen_from']} AIs that could play then; only games after that choice count.",
        "rule": f"It ends when one AI is the strongest with a chance of {SURE:.0%}, looked at after every {len(row['ais'])} games once each map was played, or after "
                f"{row['of_games']} games. Fitness: the conqueror of all has 1; at the time limit it is the square root of a realm's "
                "share of the strength of all realms, 0 for one that is out. Ranges hold for all its AIs together 95 times in 100.",
        "changes": row.get("changes", []),
        "all_starts": [
            {**line(n), "chance_first": round(found[n][0], 3), "own": mean(fits[n]), "today": mean(fits["reference"]),
             "lead": round(found[n][1], 3), "range": [round(x, 3) for x in found[n][2]], "starts": len(fits[n]),
             "series": len(row["series"]), "stronger_than_today": found[n][2][0] > 0} for n in ids],
        "worst_third_of_starts": [
            {**line(n), "own": round(poor[n]["own"], 3), "today": round(poor[n]["anchor"], 3), "lead": round(poor[n]["lead"], 3),
             "range": [None if x is None else round(x, 3) for x in poor[n]["range"]], "starts": poor[n]["starts"],
             "series": poor[n]["maps"], "stronger_than_today": (poor[n]["range"][0] or 0) > 0} for n in ids if n in poor],
        "limits": f"{games.STAGES['ffa20']['seats']} realms on maps of {' or '.join(str(s) for s in sides)} tiles a side for "
                  f"{games.FINAL_MINUTES} minutes: far smaller and shorter than the games the AIs are meant for.",
    }

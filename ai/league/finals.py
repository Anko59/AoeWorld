"""A final proves which AI is the strongest: being the best of many in earlier games is partly luck. Only its own
fixed AIs play its games, each has every start in turn, and only those games count. It runs beside the league's
other games and ends by itself, as soon as its first place is clear."""

from . import games, pick, rating, store

SURE = 0.95  # so likely must the first place be; looked at when a whole series is played: every AI on every start
MOST = 75  # games at most, when it never gets clear


def running():
    return store.read(store.ROOT / "final.json")


def start(league, count):
    """The best `count` AIs and the old one."""
    # One proven better than the old AI over many starts comes back, also when it plays like another.
    proven = {n for n, row in league.ahead.items() if row["starts"] >= league.KNOWN and (row["range"][0] or 0) > 0}
    able = [n for n, card in league.cards.items() if card["kind"] != "reference" and league.counts.get(n, {"games": 0})["games"] > 2
            and (card["state"] == "active" or (card["state"] == "duplicate" and n in proven))]
    best = sorted(able, key=lambda n: -league.rated(n)[0])[:count]
    number = max((int(p.stem.rsplit("-", 1)[1]) for p in store.RESULTS.glob("final-round-*.json")), default=0) + 1
    row = {"ais": [*best, "reference"], "since": store.now(), "chosen_from": len(able), "round": number,
           "ratings_then": {n: [round(x) for x in league.rated(n)] for n in best}, "of_games": MOST - MOST % (len(best) + 1), "series": []}
    store.write(store.ROOT / "final.json", row)
    return row


def turns(row):
    """Games on one map. As many as it has AIs give each of them every start; with fewer (`turns`, a divisor of that) they come
    in groups of so many, and those of a group change places with each other: AIs that far apart in the list that they meet there."""
    return row.get("turns") or len(row.get("order") or row["ais"])


def seats(series, turn, count):
    order = series["order"]
    return [order[(seat + turn * (len(order) // turns(series))) % len(order)] for seat in range(count)]


def played(league, row):
    return [g for g in league.games if g.get("series") in row["series"]]


def due(league, row, running):
    """Whether the next ranked game is the final's: it has at most half of those since it began, and no more than its number."""
    ranked = [spec for spec in running if spec["purpose"] == "league"]
    ranked += [g for g in league.games if g["purpose"] == "league" and g["finished_at"] > row["since"]]
    ours = [game for game in ranked if game.get("series") in row["series"]]
    started = lambda s: len(s["broken"]) + sum(game["series"] == s["id"] for game in ours)
    free = any(started(s) < turns(row) for s in league.open_series() if s["id"] in row["series"])
    return 2 * len(ours) <= len(ranked) and (free or len(row["series"]) * turns(row) < row["of_games"])


def standing(league, row, rows):
    """What its games alone say: {id: (chance to be the first, lead over the old AI, range of it)}. The ranges
    hold for all of its AIs together 95 times in 100."""
    # They are all of one kind, and only this kind is asked: how it differs from bigger games is not part of the answer.
    same = {kind: (*numbers[:3], 0.0) for kind, numbers in pick.SETTINGS.items()}
    estimate = pick.Estimate(rows, row["ais"], settings=same, weight=pick.weight)
    draws, today = estimate.draws(4000), estimate.at["reference"]
    out, tail = {}, 0.025 / max(1, len(row["ais"]) - 1)
    for name in row["ais"]:
        i = estimate.at[name]
        leads = sorted(d[i] - d[today] for d in draws)
        cut = int(tail * len(leads))
        out[name] = (sum(max(d) == d[i] for d in draws) / len(draws), estimate.mean[i] - estimate.mean[today], (leads[cut], leads[-1 - cut]))
    return out


def settle(league):
    """Ends the final once a whole series leaves its first place clear, or it has had all its games. Only whole series
    count, so all its AIs had the same starts. Returns a line for the log, or `None`."""
    row = running()
    if not row:
        return None
    had = lambda s: len(s["broken"]) + sum(g.get("series") == s["id"] for g in league.games)
    partial = {s["id"] for s in league.open_series() if had(s) < turns(row)}
    whole = [name for name in row["series"] if name not in partial]
    rows = [g for g in league.games if g.get("series") in whole]
    if not rows or row.get("looked") == whole:
        return None
    maps = {arena["name"] for arena in league.arenas.get("final") or league.arenas["ffa20"]}
    last = len(whole) * turns(row) >= row["of_games"]
    if maps - {g["arena"] for g in rows} and not last:
        return None  # one map can suit one AI
    found = standing(league, row, rows)
    first = max(found, key=lambda n: found[n][0])
    store.write(store.ROOT / "final.json", {**row, "looked": whole})
    said = f"final after {len(rows)} games: {league.cards[first]['name']} is the first with {found[first][0]:.0%}"
    if found[first][0] < SURE and not last:
        return said
    store.write(store.RESULTS / f"final-round-{row['round']}.json", result(league, row, rows, found))
    (store.ROOT / "final.json").rename(store.ROOT / f"final-{row['round']}.json")
    return f"{said}: it is over"


def result(league, row, rows, found):
    poor = rating.versus(rows, bad=True)
    fits = {n: [g["fitness"][i] for g in rows for i, seat in enumerate(g["seats"]) if seat == n] for n in row["ais"]}
    mean = lambda values: round(sum(values) / len(values), 3) if values else 0.0
    grouped = turns(row) < len(row["ais"])  # most AIs never had a start the old one had: what it would have had there is reckoned
    old = lambda name: round(mean(fits[name]) - found[name][1], 3) if grouped else mean(fits["reference"])
    ids = sorted((n for n in row["ais"] if n != "reference"), key=lambda n: -found[n][1])
    line = lambda name: {"id": name, "name": league.cards[name]["name"], "author": league.cards[name]["author"]["model"]}
    sides = sorted({a["cut"][2] for a in league.arenas.get("final", [])})
    return {
        "title": f"Final {row['round']}", "since": row["since"], "ended": store.now(), "games": len(rows),
        "measure": "Fitness",
        "chosen": row.get("chosen") or f"The {len(ids)} best rated of the {row['chosen_from']} AIs that could play then; only games after that choice count.",
        "rule": f"It ends when one AI is the strongest with a chance of {SURE:.0%}, looked at after every {turns(row)} games, which give each AI {'every start' if turns(row) == len(row['ais']) else f'{turns(row)} starts of a map'}, once each map was played, or after "
                f"{row['of_games']} games. Fitness: the conqueror of all has 1; at the time limit it is the square root of a realm's "
                f"share of the strength of all realms, or {games.LIVED:g} times the average of that over the whole game, if that is more, as for one that is out. Ranges hold for all its AIs together 95 times in 100.",
        "changes": row.get("changes", []),
        "all_starts": [
            {**line(n), "chance_first": round(found[n][0], 3), "own": mean(fits[n]), "today": old(n),
             "lead": round(found[n][1], 3), "range": [round(x, 3) for x in found[n][2]], "starts": len(fits[n]),
             "series": len({g["series"] for g in rows}), "stronger_than_today": found[n][2][0] > 0} for n in ids],
        "worst_third_of_starts": [
            {**line(n), "own": round(poor[n]["own"], 3), "today": round(poor[n]["anchor"], 3), "lead": round(poor[n]["lead"], 3),
             "range": [round(x, 3) for x in poor[n]["range"]], "starts": poor[n]["starts"],
             "series": poor[n]["maps"], "stronger_than_today": poor[n]["range"][0] > 0} for n in ids if n in poor and poor[n]["range"][0] is not None],
        "limits": (f"Only {turns(row)} AIs share a start, so the old AI's fitness from the same starts is an estimate, and poor starts are "
                   "compared only for those that shared them with it. " if grouped else "") + f"{games.STAGES['ffa20']['seats']} realms on maps of {' or '.join(str(s) for s in sides)} tiles a side for "
                  f"{games.FINAL_MINUTES} minutes: far smaller and shorter than the games the AIs are meant for.",
    }

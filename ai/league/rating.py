"""How AIs did from the very same starts, and against today's AI. The strength itself is `pick.Estimate`."""

import math


def starts(games):
    """How each AI does from each start, next to the others that had the very same one.

    The games of one series have the same map and the same seed, and the AIs move round the seats, so a
    seat of a series is one start that several AIs played. A score is its
    fitness (`games.fitness`, 0 to 1). `lead` is that score less the mean of the other AIs from the same start."""
    table = {}
    for game in games:
        if not game.get("series"):
            continue
        for index, name in enumerate(game["seats"]):
            score = game["fitness"][index]
            table.setdefault((game["series"], game["arena"], index), {}).setdefault(name, []).append(score)
    found = {}
    for (_, arena, _), by_name in table.items():
        means = {name: sum(scores) / len(scores) for name, scores in by_name.items()}
        for name, score in means.items():
            rest = [s for other, s in means.items() if other != name]
            if rest:
                found.setdefault(name, []).append((score, score - sum(rest) / len(rest), arena))
    out = {}
    for name, rows in found.items():
        rows.sort()
        leads = sorted(row[1] for row in rows)
        out[name] = {
            "starts": len(rows),
            "best": {"score": round(rows[-1][0], 3), "map": rows[-1][2]},
            "typical": round(rows[len(rows) // 2][0], 3),
            "worst": {"score": round(rows[0][0], 3), "map": rows[0][2]},
            "lead": round(sum(leads) / len(leads), 3),
        }
    return out


# How many standard errors a 95 % range is wide to each side, by the number of maps less one.
WIDE = [12.71, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26, 2.23, 2.20, 2.18, 2.16, 2.14, 2.13]


def versus(games, anchor="reference", bad=False):
    """Each AI against `anchor` from the very same starts: {id: lead, own, anchor, range, starts, maps}.

    A start is a seat of a series, as in `starts`. `lead` is the mean over series of the difference in fitness. Starts of one map hang together, so the 95 % range counts maps, not starts.
    `bad` keeps the third of each series' starts where the *other* AIs did worst: picking them by the
    two that are compared would make one of them look better than it is."""
    series = {}
    for game in games:
        if game.get("series"):
            for index, name in enumerate(game["seats"]):
                seats = series.setdefault(game["series"], {}).setdefault(index, {})
                seats.setdefault(name, []).append(game["fitness"][index])
    mean, out = lambda values: sum(values) / len(values), {}
    for name in sorted({n for seats in series.values() for by in seats.values() for n in by} - {anchor}):
        rows = []
        for seats in series.values():
            both = [{n: mean(s) for n, s in by.items()} for by in seats.values() if name in by and anchor in by]
            if bad:
                others = [(mean([s for n, s in by.items() if n not in (name, anchor)]), i) for i, by in enumerate(both) if len(by) > 2]
                both = [both[i] for _, i in sorted(others)[: math.ceil(len(others) / 3)]]
            if both:
                rows.append((mean([by[name] for by in both]), mean([by[anchor] for by in both]), len(both)))
        if not rows:
            continue
        leads, count = [a - b for a, b, _ in rows], len(rows)
        wide = None
        if count > 2:
            spread = math.sqrt(sum((lead - mean(leads)) ** 2 for lead in leads) / (count - 1) / count)
            wide = (WIDE[count - 2] if count - 2 < len(WIDE) else 2.0) * spread
        out[name] = {
            "lead": mean(leads), "own": mean([a for a, _, _ in rows]), "anchor": mean([b for _, b, _ in rows]),
            "range": (mean(leads) - wide, mean(leads) + wide) if wide is not None else (None, None),
            "starts": sum(n for _, _, n in rows), "maps": len(rows),
        }
    return out

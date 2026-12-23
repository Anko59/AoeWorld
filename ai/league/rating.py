"""One rating for every AI from finished games of any size.

A game of n seats says who finished ahead of whom. Each such pair counts as one Elo result with
weight 2 / n, so a duel counts fully and a 20-seat game counts as about two duels per seat. All
games are fitted together (Bradley-Terry with a broad prior), so the order of play does not matter
and the uncertainty of each rating comes with it.
"""

import math

SCALE = 400 / math.log(10)
CENTRE = 1500.0
PRIOR = 350 / SCALE


def pairs(games):
    """{(a, b): [weight, points of a]} with a < b."""
    table = {}
    for game in games:
        seats, places = game["seats"], game["places"]
        weight = 2 / len(seats)
        for i, first in enumerate(seats):
            for j in range(i + 1, len(seats)):
                second = seats[j]
                if first == second:
                    continue
                points = 0.5 if places[i] == places[j] else float(places[i] < places[j])
                a, b = first, second
                if a > b:
                    a, b, points = b, a, 1 - points
                row = table.setdefault((a, b), [0.0, 0.0])
                row[0] += weight
                row[1] += weight * points
    return table


def rate(games, anchor="reference"):
    """{id: (rating, one standard deviation)}; the anchor stays at 1500."""
    table = pairs(games)
    names = sorted({name for pair in table for name in pair})
    skill = dict.fromkeys(names, 0.0)
    precision = dict.fromkeys(names, 0.0)
    for _ in range(200):
        gradient = {name: -skill[name] / PRIOR**2 for name in names}
        precision = {name: 1 / PRIOR**2 for name in names}
        for (a, b), (weight, points) in table.items():
            chance = 1 / (1 + math.exp(skill[b] - skill[a]))
            gradient[a] += points - weight * chance
            gradient[b] -= points - weight * chance
            spread = weight * chance * (1 - chance)
            precision[a] += spread
            precision[b] += spread
        # Half a diagonal Newton step: both ends of a pair move, a full step overshoots.
        step = max((abs(gradient[n] / precision[n]) for n in names), default=0)
        for name in names:
            skill[name] += 0.5 * gradient[name] / precision[name]
        if step < 1e-4:
            break
    zero = skill.get(anchor, 0.0)
    return {
        name: (CENTRE + SCALE * (skill[name] - zero), SCALE / math.sqrt(precision[name]))
        for name in names
    }


def outlasted(places, index):
    """The share of the other realms that one outlasted, a shared place counting half."""
    others = [p for i, p in enumerate(places) if i != index]
    return sum(1.0 if p > places[index] else 0.5 if p == places[index] else 0.0 for p in others) / len(others)


def starts(games):
    """How each AI does from each start, next to the others that had the very same one.

    The games of one series have the same map and the same seed, and the AIs move round the seats, so a
    seat of a series is one start that several AIs played. A score is the share of the other realms it
    outlasted (0 to 1). `lead` is that score less the mean of the other AIs from the same start."""
    table = {}
    for game in games:
        if not game.get("series"):
            continue
        for index, name in enumerate(game["seats"]):
            score = outlasted(game["places"], index)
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


def clearly_ahead(game, index, last):
    """The second reading of a game that ended at its time limit: of two realms that share a place, one is
    ahead with at least twice the soldiers (by cost) and twice the Villagers. `last` is the state of the
    seats at the end."""
    places, points = game["places"], 0.0
    means = [(seat["features"]["military"], seat["census"].get("Villager", 0)) for seat in last]
    ahead = lambda a, b: all(x >= 2 * y and x > 0 for x, y in zip(means[a], means[b]))
    for other, place in enumerate(places):
        if other != index:
            tied = 1.0 if ahead(index, other) else 0.0 if ahead(other, index) else 0.5
            points += tied if place == places[index] else float(place > places[index])
    return points / (len(places) - 1)


def growth(records, name):
    """Whether an AI still gains when ranked games stop: the mean change of its share of all realms' strength
    (soldiers by cost, 50 a Villager) from minute 60 to 90, and its standard error. The shares of a game add
    up to one, so an AI gains only what others lose; a realm that is out holds nothing."""
    changes = []
    for seats, series in records:
        held = []
        for minute in (60, 90):
            sample = min(series, key=lambda s: abs(s["tick"] - minute * 600))["seats"]
            worth = [s["features"]["military"] + 50 * s["census"].get("Villager", 0) if s.get("alive", True) else 0 for s in sample]
            held.append([w / (sum(worth) or 1) for w in worth])
        changes += [held[1][i] - held[0][i] for i, n in enumerate(seats) if n == name]
    if len(changes) < 20:
        return 0.0, 0.0
    mean = sum(changes) / len(changes)
    return mean, math.sqrt(sum((c - mean) ** 2 for c in changes) / (len(changes) - 1) / len(changes))


# How many standard errors a 95 % range is wide to each side, by the number of maps less one.
WIDE = [12.71, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26, 2.23, 2.20, 2.18, 2.16, 2.14, 2.13]


def versus(games, anchor="reference", bad=False, score=None):
    """Each AI against `anchor` from the very same starts: {id: lead, own, anchor, range, starts, maps}.

    A start is a seat of a series, as in `starts`. `lead` is the mean over series of the difference in the
    share of realms outlasted. Starts of one map hang together, so the 95 % range counts maps, not starts.
    `bad` keeps the third of each series' starts where the *other* AIs did worst: picking them by the
    two that are compared would make one of them look better than it is."""
    series = {}
    for game in games:
        if game.get("series"):
            for index, name in enumerate(game["seats"]):
                seats = series.setdefault(game["series"], {}).setdefault(index, {})
                seats.setdefault(name, []).append(score(game, index) if score else outlasted(game["places"], index))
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

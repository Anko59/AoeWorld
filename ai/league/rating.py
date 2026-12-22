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


def starts(games):
    """How each AI does from each start, next to the others that had the very same one.

    The games of one series have the same map and the same seed, and the AIs move round the seats, so a
    seat of a series is one start that several AIs played. A score is the share of the other realms it
    outlasted (0 to 1). `lead` is that score less the mean of the other AIs from the same start."""
    table = {}
    for game in games:
        if not game.get("series"):
            continue
        for index, (name, place) in enumerate(zip(game["seats"], game["places"])):
            others = [p for i, p in enumerate(game["places"]) if i != index]
            score = sum(1.0 if p > place else 0.5 if p == place else 0.0 for p in others) / len(others)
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

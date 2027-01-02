"""How AIs did from the very same starts, and against the old AI, and what their thinking costs. The strength itself is `pick.Estimate`."""

import math

from . import pick, store


def counted(games):
    """The games as they count. Where relatives were allied with each other, as they could be until 26 December, those AIs (`pacts`
    of its row) are strangers: a family that wins together says nothing of what one is worth. The others still compare.
    A game without any pact (`no_pacts`) counts for its final only: in the others friendship is a strength."""
    masked = lambda game: [pick.STRANGER if name in game["pacts"] else name for name in game["seats"]]
    return [{**game, "seats": masked(game)} if game.get("pacts") else game for game in games if not game.get("no_pacts")]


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
            if name == pick.STRANGER:
                continue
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
                if name == pick.STRANGER:
                    continue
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


# Thinking time never adds to strength, but it counts: each level has its own best AI. The levels are microseconds a decision
# at two decisions a second. A game of 200 realms, one of them a player, must keep its ten ticks a second with one AI in all the
# other seats: 199 light ones think with a quarter of one processor thread, middle ones with half, and the rest belongs to the
# game. Heavy ones are for games with few of them; over HEAVY a duel already ends an AI.
REALMS = 199
# Quick since 2 January 2027: by then nearly all strong AIs were light, so that level no longer asked anybody to think less.
LEVELS = {"quick": 300, "light": 600, "middle": 1_200, "heavy": 25_000}
HEAVY = LEVELS["heavy"]
# How an AI plays costs the game too: microseconds of the server a tick for one realm of it, in the first hour of games of 20
# (`authors.cost.load`). At ten ticks a second 199 light ones take half of a processor thread, middle ones all of it.
LOADS = {"light": 250, "middle": 500, "heavy": math.inf}
LIGHTER, QUIETER = 2 / 3, 4 / 5  # of the thinking, of the server's work: so much less is a reason to keep a copy
SEEN = 8  # starts that show what an AI's play costs the server


def witnessed(game):
    """Whether its clocks and its counts of orders can be believed: it ran here or on GitHub. A guest writes those of their own
    games, and a replay compares the result only."""
    return not game.get("remote") or game.get("lender") == store.GITHUB


def remote(game, seat):
    """What a decision took on another computer, as times what the old AI's took in the same game; `None` where its clock was shut."""
    old = [cost for cost, name in zip(game["cpu_us"], game["seats"]) if name == "reference" and cost > 0]
    return game["cpu_us"][seat] * len(old) / sum(old) if old and game["cpu_us"][seat] > 0 and game["stage"] in pick.GAMES_PER_MAP else None


def thinking(card, large, small, old=None):
    """Writes on the card what its decisions cost: the middle one of its large games, and of its duels only before the first
    large one. A duel says too much: there the winner soon has half of a map. Games of GitHub's computers count by what the
    old AI took in them, `old` being what it takes here."""
    here = [game["cpu_us"][seat] for game, seat in large if not game.get("remote")]
    there = [round(old * times) for game, seat in large if old and game.get("remote") and witnessed(game) and (times := remote(game, seat))]
    costs = sorted(here + there or [game["cpu_us"][seat] for game, seat in small if not game.get("remote")])
    if not costs:
        return
    cost, hz = costs[len(costs) // 2], card.get("decision_hz", 2.0)
    # Beside its server load.
    card["cost"] = {**card.get("cost", {}), "cpu_us_per_decision": cost, "thread_of_199": round(REALMS * hz * cost / 1e6, 3)}
    card["weight"] = next((level for level, most in LEVELS.items() if cost * hz / 2 <= most), "heavy")


def burden(card, large, old=None):
    """Writes on the card what a realm of it takes of the game server, and how many times as much that is as with the old AI (`old`)."""
    rows = [game["load"][seat] for game, seat in large if witnessed(game) and game.get("load") and game["load"][seat][1]]
    if len(rows) < SEEN:
        return
    each = sum(spent for spent, _ in rows) / sum(ticks for _, ticks in rows)
    card["cost"] = {**card.get("cost", {}), "server_us_per_tick": round(each), **({"server_load": round(each / old, 2)} if old else {})}
    card["load"] = next(level for level, most in LOADS.items() if each <= most)


def busy(card):
    """What a realm of this AI takes of the game server in a tick."""
    return card.get("cost", {}).get("server_us_per_tick", 0)


def share(card):
    """The part of one processor thread that 199 realms of this AI think with."""
    return card.get("cost", {}).get("thread_of_199", 0)


# The two ways to be light, and the level of an AI that was not measured yet. One whose play was not measured takes no place from
# those known to be light on the server.
WAYS = {"weight": (LEVELS, "light"), "load": (LOADS, "heavy")}


def level(card, way):
    return card.get(way, WAYS[way][1])


def judged(cards, estimate, draws):
    """({id: its chances to be among the best five and the best}, [the ids] of every group in which that is asked): those that
    think no more than it, and those whose play takes no more of the server. The better chance counts. So the league looks for
    the strongest AI, for the strongest that thinks little and for the strongest that is light to play against."""
    odds, pools = {}, []
    for way, (levels, _) in WAYS.items():
        pool = []
        for name in levels:
            if own := [c["id"] for c in cards if level(c, way) == name]:
                pool = [*pool, *own]
                found = pick.chances(estimate, pool, draws)
                odds |= {n: tuple(map(max, found[n], odds.get(n, found[n]))) for n in own}
                if all(set(pool) != set(other) for other in pools):
                    pools.append(pool)
    return odds, pools


def best(league, way="weight"):
    """{level: the strongest AI of it}; a level that has none is left out."""
    by = {}
    for name in league.living():
        by.setdefault(level(league.cards[name], way), []).append(name)
    return {name: max(by[name], key=lambda n: league.rated(n)[0]) for name in WAYS[way][0] if name in by}


def lighter(card, other):
    """In what it is clearly lighter than the other, as words; only what was measured of both counts, or for the thinking of two
    that were never timed what level they are in."""
    levels = [list(LEVELS).index(level(c, "weight")) for c in (card, other)]
    less = share(card) <= LIGHTER * share(other) if share(card) and share(other) else levels[0] < levels[1]
    return ["thinks less"] * less + ["is lighter on the server"] * (0 < busy(card) <= QUIETER * busy(other))


BEFORE = "and is not clearly better"  # how the rule until 2 January 2027 ended its verdicts: of two alike the newer one went


def copied(original, card):
    """Why a near-copy goes."""
    return f"plays like {original['name']}, which {' and '.join(lighter(original, card) or ['is as strong or stronger'])}"

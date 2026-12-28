"""The games of authors. In one that counts the chooser picks everything but the size: the opponents, the map and the seed
it wants to know more about. It counts for the AIs of the league in it at once, and for the author's own AI when the
program that played is the one that is handed in. A game against a rival the author named counts for nobody."""

import random

from .. import games, pick, store
from . import study

LARGE = "ffa20"
USED = "The game allowance is exhausted."
NONE = "No practice games are available."
LARGE_PLAYS = 3


def version(digest, hz):
    """What plays: the source and how often it decides."""
    return f"{digest} {hz}"


def fair(row):
    """Whether a finished practice game counts: chosen by the league, and no other program than the author's failed."""
    return bool(row.get("counts")) and all(row["seats"][f["seat"]] == row["counts"]["mine"] for f in row["failed"])


def sift(league):
    """The games of a program that was handed in are games like any other from then on."""
    for game in list(league.practice):
        card = league.cards.get(game["counts"]["mine"])
        if card and version(card.get("source_hash"), card["decision_hz"]) == game["counts"]["program"]:
            league.practice.remove(game)
            league.games.append(game)


def others(league):
    """The rest: what they say about the AIs of the league, an unknown one in the author's seat."""
    return [{**g, "seats": [pick.STRANGER if name == g["counts"]["mine"] else name for name in g["seats"]]} for g in league.practice]


def opponent(league):
    """The AI of which the least is known: the one a new program meets in its short proof."""
    doubts = league.estimate.doubts()
    return max(league.living(), key=lambda name: doubts[league.estimate.at[name]])


def refused(league, mutator, stage, asked):
    """Why an author cannot have the game it asks for, or `None`."""
    if any(name not in league.cards for name in asked):
        return f"No such opponent. Opponents are the ids in LESSONS.md, sizes are {', '.join(games.PRACTICE)}."
    if any(not study.playable(name) for name in asked):
        return "Opponent unavailable on this engine. See settings for available opponents."
    if stage == LARGE and mutator.large >= LARGE_PLAYS:
        return f"You have used your {LARGE_PLAYS} large games."
    if len(asked) >= games.STAGES[stage]["seats"]:
        return "Too many opponents for this size."
    return None


def spec(league, mutator, stage, asked, minutes=None, study=None):
    """The next game of an author. `asked`: the rivals it named; `minutes`: a check of its program, no game that counts."""
    league.weigh()
    me, number = mutator.job["id"], mutator.plays
    if minutes:
        return {**league.spec(stage, [me, *asked, opponent(league)][: games.STAGES[stage]["seats"]], number, "practice", minutes), "id": f"{me}-check"}
    chance = random.Random(f"{me}-{number}-{len(league.games)}-{len(league.practice)}")
    free = games.STAGES[stage]["seats"] - 1 - len(asked)
    names = pick.seats(league.estimate, league.living(), league.draws, chance, free, always=["reference"] * (stage == LARGE), pools=league.pools, family=league.family) if free > 0 else []
    out = {**league.spec(stage, [me, *asked, *names][: free + len(asked) + 1], number, "practice"), "id": f"{me}-{number}"}
    if study is not None:
        size, chosen = study
        if "seats" not in chosen:
            others = [name for name in out["seats"] if name != me]
            players = [me, *others[:size - 1]]
            chance.shuffle(players)
            out["seats"] = players
        return {**out, **chosen}
    if asked:
        return out
    out["minutes"] = games.STAGES[stage]["minutes"]
    out["counts"] = {"mine": me, "program": version(mutator.built, mutator.card()["decision_hz"])}
    series = next((s for s in league.open_series() if s["stage"] == stage and not s["order"] and "save" not in s["arena"]), None)
    if series:  # the very starts of the ranked games that are played now, for AIs that had them least
        out |= {"arena": series["arena"], "seed": series["seed"], "minutes": min(series["minutes"], games.STAGES[stage]["minutes"]),
                "seats": pick.seated(out["seats"], list(series["seats"].values()), chance)}
        out["counts"]["beside"] = series["id"]
        return out
    made = store.read(store.ROOT / "jobs.json", {})
    turn = made.get("maps", {}).get(stage, 0)
    store.write(store.ROOT / "jobs.json", {**made, "maps": {**made.get("maps", {}), stage: turn + 1}})
    return {**out, "arena": pick.in_turn(league.arenas[stage], turn)}


def give_back(mutator, spec):
    """A game that was stopped has cost its author nothing. `spec`: `None` for a build."""
    if spec and not spec["id"].endswith("-check"):
        mutator.plays -= 1
        mutator.large -= spec["stage"] == LARGE
        mutator.named -= "counts" not in spec

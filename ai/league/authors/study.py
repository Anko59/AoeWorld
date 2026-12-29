"""Unranked custom starts. Resolve all files and programs against league inventories."""

import json

from .. import games, store


def roster():
    return {entry["name"]: (entry["id"], entry["era"])
            for entry in store.read(games.CIVILISATIONS, {}).get("civilisations", [])}


def settings(league):
    return json.dumps({
        "maps": {stage: [a["name"] for a in league.arenas.get(stage, [])] for stage in games.PRACTICE},
        "saves": {a["save"]["file"]: [stage, a["save"]["realms"]] for stage in games.PRACTICE for a in games.ends(stage)},
        "civilisations": {name: era for name, (_, era) in roster().items()},
        "opponents": sorted(name for name in league.cards if playable(name)),
    }, indent=1)


def playable(name):
    home = store.CANDIDATES / name
    return name == "reference" or ((home / "bot").is_file() and store.read(home / "candidate.json", {}).get("state") != "paused")


def prepare(league, author, text):
    options = json.loads(text)
    allowed = {"stage", "seed", "map", "minutes", "save", "pacts", "seats", "civilisations"}
    if not isinstance(options, dict) or set(options) - allowed:
        raise ValueError(f"Study fields: {sorted(allowed)}")
    stage = options.get("stage", "duel")
    if stage not in games.PRACTICE:
        raise ValueError(f"Sizes: {games.PRACTICE}")
    size = games.STAGES[stage]["seats"]
    chosen = {}
    if "save" in options:
        if set(options) & {"map", "civilisations"}:
            raise ValueError("A save includes the map and civilisations.")
        arena = next((a for a in games.ends(stage) if a["save"]["file"] == options["save"] and games.playable(a)), None)
        if not arena:
            raise ValueError("Unknown or expired save.")
        size = arena["save"]["realms"]
        chosen["arena"] = arena
    elif "map" in options:
        arena = next((a for a in league.arenas[stage] if a["name"] == options["map"]), None)
        if not arena:
            raise ValueError("Unknown map for this size.")
        chosen["arena"] = arena
    for key, low, high in (("seed", 0, 2**64 - 1), ("minutes", 1, games.FINAL_MINUTES)):
        if key in options:
            value = options[key]
            if type(value) is not int or not low <= value <= high:
                raise ValueError(f"{key} must be an integer from {low} through {high}.")
            chosen[key] = value
    if "pacts" in options:
        if type(options["pacts"]) is not bool:
            raise ValueError("pacts must be boolean.")
        chosen["pacts"] = options["pacts"]
    if "civilisations" in options:
        names, known = options["civilisations"], roster()
        if not isinstance(names, list) or len(names) != size or any(not isinstance(n, str) or n not in known for n in names):
            raise ValueError(f"Expected {size} civilisation names.")
        if len({known[n][1] for n in names}) != 1:
            raise ValueError("One era per game.")
        chosen["seat_civilisations"] = [known[n][0] for n in names]
    if "seats" in options:
        seats = options["seats"]
        if not isinstance(seats, list) or len(seats) != size or seats.count("self") != 1:
            raise ValueError(f"Expected {size} seats with self once.")
        if any(not isinstance(n, str) or (n != "self" and (n not in league.cards or not playable(n))) for n in seats):
            raise ValueError("Unknown or unavailable opponent.")
        chosen["seats"] = [author.job["id"] if n == "self" else n for n in seats]
    return stage, size, chosen

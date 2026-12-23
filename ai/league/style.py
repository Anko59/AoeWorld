"""How an AI plays, as a few numbers from the minute-by-minute census of its games, and the
distance between two ways of playing. Style never adds to strength: it decides who gets games and
which AIs are kept as the best of their kind (`keep`)."""

ARMY = {
    "infantry": "Militia ManAtArms LongSwordsman TwoHandedSwordsman Champion Spearman Pikeman Halberdier Eagle",
    "archers": "Archer Crossbow Arbalest Skirmisher CavalryArcher HandCannoneer Slinger",
    "cavalry": "ScoutCavalry LightCavalry Hussar Knight Cavalier Paladin Camel BattleElephant Lancer",
    "siege": "Ram Mangonel Onager Scorpion Trebuchet Bombard SiegeTower Petard",
    "navy": "Galley War Fire Demolition Galleon Longboat Turtle Caravel Carrack",
    "faith": "Monk Missionary",
    "unique": "Imported",  # a civilisation's own units
}
MANAGERS = "Admiral Steward Vassal Governor General Captain Abbot Ranger Marshal Chancellor Merchant".split()
TRAINERS = "Barracks ArcheryRange Stable SiegeWorkshop Dock Monastery Castle".split()
WALLS = ("Wall", "Tower", "Gate", "Outpost")
CIVILIAN = {"Villager", "Scout", "FishingShip", "TransportShip", "TradeCart", "TradeCog", "Pioneer"}
WINDOW = 45.0  # minutes that count: later ones say who won, not how an AI plays
SMALL_GAME = 40.0  # minutes after which a late event counts as "not in this game"


def branch(kind):
    building = kind in TRAINERS or (kind.endswith("Tower") and kind != "SiegeTower")
    if building or kind in CIVILIAN or kind in MANAGERS:
        return None
    if "Archer" in kind and "Cavalry" in kind:
        return "archers"
    for name, words in ARMY.items():
        if any(word in kind for word in words.split()):
            return name
    return None


def measure(series, seat, tick_hz):
    """The style of one seat in one game: every number in 0..1."""
    minutes = [(row["tick"] / tick_hz / 60, row["seats"][seat]) for row in series]
    minutes = [entry for entry in minutes if entry[0] <= WINDOW]
    first, army = {}, dict.fromkeys(ARMY, 0)
    soldiers = villagers = walls = homes = 0
    managers = dict.fromkeys(MANAGERS, 0)
    for minute, row in minutes:
        census, features = row["census"], row["features"]
        for kind in census:
            first.setdefault(kind, minute)
        age = int(features["age"])
        first.setdefault(f"age{age}", minute)
        if features["kills"] + features["losses"] > 0:
            first.setdefault("blood", minute)
        for kind, count in census.items():
            if branch(kind):
                army[branch(kind)] += count
        soldiers = max(soldiers, sum(c for k, c in census.items() if branch(k)))
        villagers = max(villagers, census.get("Villager", 0))
        walls = max(walls, sum(c for k, c in census.items() if any(w in k for w in WALLS)))
        homes = max(homes, census.get("TownCenter", 0) + census.get("Castle", 0))
        for kind in MANAGERS:
            managers[kind] = max(managers[kind], census.get(kind, 0))
    last = minutes[-1][1]["features"]
    length = max(minutes[-1][0], 1)

    def when(name):
        return min(first.get(name, SMALL_GAME), SMALL_GAME) / SMALL_GAME

    total = sum(army.values()) or 1
    out = {f"army_{name}": count / total for name, count in army.items()}
    out |= {f"first_{kind}": when(kind) for kind in TRAINERS + ["Market", "Mill", "LumberCamp"]}
    out |= {f"age_{n}": when(f"age{n}") for n in (1, 2, 3)}
    out |= {f"uses_{kind}": count / (count + 1) for kind, count in managers.items()}
    out["first_blood"] = when("blood")
    out["fighting"] = (last["kills"] + last["losses"]) / (last["kills"] + last["losses"] + 2 * length)
    out["soldiers"] = soldiers / (soldiers + 40)
    out["villagers"] = villagers / (villagers + 40)
    out["towns"] = homes / (homes + 2)
    out["walls"] = walls / (walls + 10)
    return {name: round(value, 4) for name, value in out.items()}


# What is measured now. A stored game that has other numbers is measured again.
NAMES = set(measure([{"tick": 0, "seats": [{"census": {}, "features": {"age": 0, "kills": 0, "losses": 0}}]}], 0, 10))

# Each group weighs the same in the distance, whatever its number of numbers.
GROUPS = {
    "army mix": ("army_",),
    "build order": ("first_", "age_"),
    "aggression": ("first_blood", "fighting", "soldiers"),
    "expansion": ("towns", "villagers", "walls"),
    "managers": ("uses_",),
}


def mean(styles):
    return {k: sum(s[k] for s in styles) / len(styles) for k in styles[0]} if styles else None


def spread(games):
    """How much each number changes from game to game with the same AI. `games`: styles by AI."""
    rows = [styles for styles in games.values() if len(styles) >= 3]
    if not rows:
        return None
    count = sum(len(styles) - 1 for styles in rows)
    middles = [mean(styles) for styles in rows]
    return {
        k: sum((s[k] - m[k]) ** 2 for styles, m in zip(rows, middles) for s in styles) / count
        for k in rows[0][0]
    }


def distance(a, b, spread=None, games=(1, 1)):
    """0 for the same play, about 1 for nothing in common. The same AI plays differently on another
    map: with `spread` and the number of `games` behind each side, that much difference is no style."""
    total, share = 0.0, sum(1 / n for n in games)
    for name, prefixes in GROUPS.items():
        keys = [k for k in a if k.startswith(prefixes)]
        if name == "build order":
            keys = [k for k in keys if k != "first_blood"]
        apart = sum(max(0.0, (a[k] - b[k]) ** 2 - (spread[k] * share if spread else 0)) ** 0.5 for k in keys)
        total += min(1.0, apart / 2 if name == "army mix" else 3 * apart / len(keys))
    return total / len(GROUPS)


def between(one, other, spread):
    """The distance between two candidates."""
    return distance(one["style"], other["style"], spread, (one["style_games"], other["style_games"]))


# Closer than this is the same style: only one of them is kept. Measured on 2026-12-22 with today's
# AI on ten maps: against itself 0.05 to 0.07 in the middle, 0.15 in one of ten draws.
NEAR = 0.10
SURE = 8  # games before an AI can be called a copy


def keep(cards, ratings, size, spread=None):
    """Which AIs live on: the best of each style, the strongest styles first.

    Returns ({id}, {dropped id: the kept id of its style}). A near-copy of an older AI replaces it
    only when it is clearly better: by more than the joint uncertainty of both ratings.
    """
    kept, dropped = [], {}
    order = sorted(cards, key=lambda c: (c["created"], c["id"]))
    for card in order:
        near = [
            k for k in kept
            if min(k["style_games"], card["style_games"]) >= SURE and between(k, card, spread) < NEAR
        ]
        if not near:
            kept.append(card)
            continue
        rival = max(near, key=lambda k: ratings[k["id"]][0])
        mine, theirs = ratings[card["id"]], ratings[rival["id"]]
        if mine[0] - theirs[0] > (mine[1] ** 2 + theirs[1] ** 2) ** 0.5:
            kept.remove(rival)
            kept.append(card)
            dropped[rival["id"]] = card["id"]
        else:
            dropped[card["id"]] = rival["id"]
    # With what is still unknown on its side: a new AI is not dropped before it had its games.
    kept.sort(key=lambda c: -sum(ratings[c["id"]]))
    return {card["id"] for card in kept[:size]}, dropped

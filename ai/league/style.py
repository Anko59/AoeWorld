"""How an AI plays, as a few numbers from the minute-by-minute census of its games, and the
distance between two ways of playing. Style never adds to strength: it decides who gets games and
which AIs are kept as the best of their kind (`keep`)."""

ARMY = {
    "infantry": "Militia ManAtArms LongSwordsman TwoHandedSwordsman Champion Spearman Pikeman Halberdier Eagle",
    "archers": "Archer Crossbow Arbalest Skirmisher CavalryArcher HandCannoneer Slinger",
    "cavalry": "ScoutCavalry LightCavalry Hussar Knight Cavalier Paladin Camel BattleElephant Lancer",
    "siege": "Ram Mangonel Onager Scorpion Trebuchet Bombard SiegeTower Petard",
    "navy": "Galley War Fire Demolition Galleon Longboat Turtle Caravel",
    "faith": "Monk Missionary",
    "unique": "Imported",  # a civilisation's own units
}
MANAGERS = "Steward Vassal Governor General Captain Abbot Ranger Marshal Chancellor Merchant".split()
TRAINERS = "Barracks ArcheryRange Stable SiegeWorkshop Dock Monastery Castle".split()
WALLS = ("Wall", "Tower", "Gate", "Outpost")
CIVILIAN = {"Villager", "Scout", "FishingShip", "TransportShip", "TradeCart", "TradeCog", "Pioneer"}
SMALL_GAME = 40.0  # minutes after which a late event counts as "not in this game"


def branch(kind):
    if kind in CIVILIAN or kind in MANAGERS:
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


def distance(a, b):
    """0 for the same play, about 1 for nothing in common."""
    total = 0.0
    for name, prefixes in GROUPS.items():
        keys = [k for k in a if k.startswith(prefixes)]
        if name == "build order":
            keys = [k for k in keys if k != "first_blood"]
        apart = sum(abs(a[k] - b[k]) for k in keys)
        total += min(1.0, apart / 2 if name == "army mix" else 3 * apart / len(keys))
    return total / len(GROUPS)


NEAR = 0.10  # closer than this is the same style: only one of them is kept


def keep(cards, ratings, size):
    """Which AIs live on: the best of each style, the strongest styles first.

    Returns ({id}, {dropped id: the kept id of its style}). A near-copy of an older AI replaces it
    only when it is clearly better: by more than the joint uncertainty of both ratings.
    """
    kept, dropped = [], {}
    order = sorted(cards, key=lambda c: (c["created"], c["id"]))
    for card in order:
        near = [k for k in kept if distance(k["style"], card["style"]) < NEAR]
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
    kept.sort(key=lambda c: -ratings[c["id"]][0])
    return {card["id"] for card in kept[:size]}, dropped

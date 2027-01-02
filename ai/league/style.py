"""How an AI plays, as a few numbers from the minute-by-minute census of its games, and the
distance between two ways of playing. Style never adds to strength: it decides who gets games and
which AIs are kept as the best of their kind (`keep`)."""

import itertools
import math
import random
import statistics
import sys

from . import rating, store

VERSION = 2  # imported soldiers count even when a game names them by slot
ARMY = {
    "infantry": "Militia ManAtArms LongSwordsman TwoHandedSwordsman Champion Spearman Pikeman Halberdier Eagle",
    "archers": "Archer Crossbow Arbalest Skirmisher CavalryArcher HandCannoneer Slinger",
    "cavalry": "ScoutCavalry LightCavalry Hussar Knight Cavalier Paladin Camel BattleElephant Lancer",
    "siege": "Ram Mangonel Onager Scorpion Trebuchet Bombard SiegeTower Petard",
    "navy": "Galley War Fire Demolition Galleon Longboat Turtle Caravel Carrack",
    "faith": "Monk Missionary",
    "unique": "NativeUnit ImportedLand ImportedNaval",  # a civilisation's own units, which a game names in `own_units`
}
# Finer: what a commander would tell apart. The first line that names a unit has it.
LINES = {
    "horse_archers": "CavalryArcher", "elephants": "Elephant", "archers": "Archer Crossbow Arbalest", "skirmishers": "Skirmisher",
    "guns": "HandCannoneer Slinger", "swords": "Militia ManAtArms LongSwordsman TwoHandedSwordsman Champion",
    "spears": "Spearman Pikeman Halberdier", "eagles": "Eagle", "light_horse": "ScoutCavalry LightCavalry Hussar",
    "knights": "Knight Cavalier Paladin", "camels": "Camel", "lancers": "Lancer", "rams": "Ram",
    "engines": "Mangonel Onager Scorpion Trebuchet Bombard SiegeTower Petard", "ships": ARMY["navy"], "monks": ARMY["faith"], "own": ARMY["unique"],
}
PARTS = ((0, 30), (30, 60), (60, 90))  # minutes, each looked at alone
COUNTED = "Villager Farm TownCenter Castle Market Dock Monastery".split()
MANAGERS = "HighAdmiral Steward Vassal Governor Captain Admiral Abbot Ranger Marshal Chancellor Merchant".split()
TRAINERS = "Barracks ArcheryRange Stable SiegeWorkshop Dock Monastery Castle".split()
WALLS = ("Wall", "Tower", "Gate", "Outpost")
CIVILIAN = {"Villager", "Engineer", "Scout", "FishingShip", "TransportShip", "TradeCart", "TradeCog", "Pioneer"}
WINDOW = 45.0  # minutes that count: later ones say who won, not how an AI plays
SMALL_GAME = 40.0  # minutes after which a late event counts as "not in this game"


def whole(game):
    """Whether a game had all the parts in which `apart` compares AIs: large, and as long or won before."""
    return game["stage"] == "ffa20" and not game.get("from_minute") and (game["game_minutes"] >= PARTS[-1][1] - 1 or game["ended"] == "won")


def branch(kind, own=()):
    if kind in own:
        return "unique"
    building = kind in TRAINERS or (kind.endswith("Tower") and kind != "SiegeTower")
    if building or kind in CIVILIAN or kind in MANAGERS:
        return None
    if "Archer" in kind and "Cavalry" in kind:
        return "archers"
    for name, words in ARMY.items():
        if any(word in kind for word in words.split()):
            return name
    return None


def fine(series, seat, tick_hz, own=()):
    """How one seat played in each part of a game, for `apart`. `distance` does not use it."""
    out = {}
    for start, end in PARTS:
        rows = [row["seats"][seat] for row in series if start < row["tick"] / tick_hz / 60 <= end and row["seats"][seat].get("alive", True)]
        army, most = dict.fromkeys(LINES, 0), dict.fromkeys(COUNTED, 0)
        for row in rows:
            for kind, count in row["census"].items():
                line = "own" if kind in own else branch(kind) and next((n for n, words in LINES.items() if any(w in kind for w in words.split())), None)
                if line:
                    army[line] += count
                if kind in most:
                    most[kind] = max(most[kind], count)
        total = sum(army.values()) or 1
        out |= {f"fine_{start}_{line}": count / total for line, count in army.items()}
        out |= {f"fine_{start}_{kind}": math.log1p(count) for kind, count in most.items()}
        out[f"fine_{start}_kills"] = math.log1p(rows[-1]["features"]["kills"]) if rows else 0
    return out


def measured(row, path, tick_hz):
    """Keep the original version on failure so a repaired archive is retried."""
    try:
        if not path.is_file() or (row.get("style_version") == VERSION and all(set(s) == NAMES for s in row["styles"])):
            return row
        return {**row, **refreshed(path, len(row["seats"]), tick_hz)}
    except store.BROKEN as error:
        print(f"Game {row['id']} style refresh failed ({type(error).__name__}), keeping stored values", file=sys.stderr)
        return row


def refreshed(path, seats, tick_hz):
    """Reuse a remeasured archive until the game is replaced or scoring changes."""
    return store.kept(path, ".styles", [VERSION, seats, tick_hz], lambda line: measures(line["result"], seats, tick_hz))


def measures(result, seats, tick_hz):
    styles = [measure(result["series"], i, tick_hz, result.get("own_units", ())) for i in range(seats)]
    return {"style_version": VERSION, "styles": styles}


def measure(series, seat, tick_hz, own=()):
    """The style of one seat in one game: every number in 0..1, but for the fine ones."""
    minutes = [(row["tick"] / tick_hz / 60, row["seats"][seat]) for row in series]
    minutes = [entry for entry in minutes if entry[0] <= WINDOW] or minutes  # one that goes on from a save has only later ones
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
            if branch(kind, own):
                army[branch(kind, own)] += count
        soldiers = max(soldiers, sum(c for k, c in census.items() if branch(k, own)))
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
    out |= fine(series, seat, tick_hz, own)
    return {name: round(value, 4) for name, value in out.items()}


# What is measured now. A stored game that has other numbers is measured again.
EMPTY = measure([{"tick": 0, "seats": [{"census": {}, "features": {"age": 0, "kills": 0, "losses": 0}}]}], 0, 10)
NAMES = set(EMPTY)


def comparable(numbers):
    """Use empty-game defaults only for absent fields, leaving the archive summary intact."""
    if numbers.keys() == NAMES:
        return numbers
    return {key: numbers.get(key, default) for key, default in EMPTY.items()}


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


def named(rows, count):
    """How often a start is put to the right one of two AIs by the nearer middle, itself left out of its own. The
    first `count` rows are one AI's; both count alike."""
    parts = rows[:count], rows[count:]
    sums = [[sum(column) for column in zip(*part)] for part in parts]
    shares = []
    for part, own, other, others in ((parts[0], sums[0], sums[1], len(parts[1])), (parts[1], sums[1], sums[0], count)):
        far, n = [v / others for v in other], len(part)
        shares.append(sum(sum((v - (w - v) / (n - 1)) ** 2 - (v - o) ** 2 for v, w, o in zip(row, own, far)) < 0 for row in part) / n)
    return sum(shares) / 2


def apart(one, other):
    """Can the play of two AIs be told apart from single starts, better than when the names on them are mixed? With
    too few starts of either nobody can say, and they pass for different."""
    if min(len(one), len(other)) < STARTS:
        return True
    chance = random.Random(f"{len(one)}-{len(other)}")
    keys = [k for k in one[0] if k.startswith("fine_")]
    one, other = chance.sample(one, min(LOOKED, len(one))), chance.sample(other, min(LOOKED, len(other)))
    columns = list(zip(*[[row[k] for k in keys] for row in one + other]))
    middles = [(statistics.fmean(c), statistics.pstdev(c) + 0.05) for c in columns]
    rows = [[(v - m) / s for v, (m, s) in zip(row, middles)] for row in zip(*columns)]
    found = named(rows, len(one))
    mixed = sum(named(chance.sample(rows, len(rows)), len(one)) >= found for _ in range(MIXED))
    return (1 + mixed) / (1 + MIXED) <= 0.05


STARTS, LOOKED, MIXED = 20, 40, 60  # starts of each AI before a verdict, those looked at, and how often names are mixed
# Closer than this may be the same style: only one of them is kept. Measured on 2026-12-22 with today's
# AI on ten maps: against itself 0.05 to 0.07 in the middle, 0.15 in one of ten draws.
NEAR = 0.10
SURE = 8  # games before an AI can be called a copy


SURELY = 0.84  # the chance that makes one of two clearly the stronger: their difference is above its uncertainty


def beats(chance, lean, rest, known):
    """Whether one AI ends another that plays like it. `chance`: that the one is the stronger. `lean`, `rest`: whether the one,
    the other is clearly lighter in something. `known`: whether both had the games that show their strength.

    The lighter one always stays: a weaker one may still be the best of the light ones, and that is for its group to say. The
    heavier one stays only if it is clearly stronger. If neither is lighter the weaker one goes."""
    if rest:
        return False
    return chance > SURELY or (known and chance > (1 - SURELY if lean else 0.5))


def keep(cards, ratings, size, spread=None, told=lambda one, other: False, odds=None, known=lambda name: True):
    """Which AIs live on: the best of each style, the strongest styles first.

    Returns ({id}, {dropped id: the kept id of its style}). Two that play alike answer the same question, so one is enough, and
    it is the better one (`beats`), whichever is older. Only one that stays itself ends another. `told` says of two ids whether
    their play can be told apart (`apart`): then neither is a copy. `odds`: the chance that the first of two ids is the stronger
    one; without it the two `ratings` count as independent. `known`: whether an id had its games."""

    def chance(one, other):
        if odds:
            return odds(one["id"], other["id"])
        (mine, doubt), (theirs, more) = ratings[one["id"]], ratings[other["id"]]
        return statistics.NormalDist().cdf((mine - theirs) / math.hypot(doubt, more))

    left = sorted(cards, key=lambda c: (-ratings[c["id"]][0], c["created"], c["id"]))
    better = {card["id"]: set() for card in left}  # {id: those that would end it}
    for one, other in itertools.combinations(left, 2):
        if min(one["style_games"], other["style_games"]) >= SURE and between(one, other, spread) < NEAR and not told(one["id"], other["id"]):
            lean, rest, both = bool(rating.lighter(one, other)), bool(rating.lighter(other, one)), known(one["id"]) and known(other["id"])
            ahead = chance(one, other)
            ahead += 1e-9 * (ahead == 0.5)  # of two the same the first stays
            if beats(ahead, lean, rest, both):
                better[other["id"]].add(one["id"])
            elif beats(1 - ahead, rest, lean, both):
                better[one["id"]].add(other["id"])
    kept, dropped = [], {}
    while left:
        here = {c["id"] for c in left}
        stay = next((c for c in left if not better[c["id"]] & here), left[0])
        kept.append(stay)
        dropped |= {c["id"]: stay["id"] for c in left if stay["id"] in better[c["id"]]}
        left = [c for c in left if c is not stay and c["id"] not in dropped]
    # With what is still unknown on its side: a new AI is not dropped before it had its games.
    kept.sort(key=lambda c: -sum(ratings[c["id"]]))
    return {card["id"] for card in kept[:size]}, dropped

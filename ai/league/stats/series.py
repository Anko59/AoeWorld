"""What the minute samples of a stored game say: the part every game has."""

from .. import games
from . import names

MINUTE = 600  # ticks
STEP = 5  # minutes between the samples kept of counts that move slowly
LEAD_AT = 30  # minute at which the leader is noted
CIVIL = frozenset(  # as the game counts soldiers (`is_soldier`)
    "Villager Engineer Scout King Steward Vassal Governor Abbot Ranger Captain Merchant Pioneer Chancellor Marshal Admiral Spymaster "
    "HighAdmiral HighChaplain MasterOfCoin Spy FishingShip TransportShip TradeCart TradeCog".split())


def soldiers(census, army):
    return sum(n for kind, n in census.items() if kind in army)


def rename(line, name):
    """Gives every census the names of today, and returns the units that only a civilisation brings."""
    result = line["result"]
    own = set(result.get("own_units", ()))
    for row in result["series"]:
        for seat in row["seats"]:
            census = {}
            for kind, n in seat["census"].items():
                new = name(kind)
                if names.old(kind):
                    own.add(new)
                census[new] = census.get(new, 0) + n
            seat["census"] = census
    return own


def summary(line, finished, own):
    """`own`: the names of the civilisations' own units, the censuses named already."""
    army = names.units() - CIVIL | own
    spec, result, arena = line["spec"], line["result"], line["spec"]["arena"]
    samples, out, places = result["series"], games.fallen(line), games.places(line)
    civilisations = line["programs"].get("civilisations") or []
    realms = line.get("realm_names") or {}
    start = arena.get("save", {}).get("minute", 0)
    minutes = [round(row["tick"] / MINUTE) for row in samples]
    standing = [[s.get("alive", True) and out.get(i, float("inf")) > row["tick"] for i, s in enumerate(row["seats"])] for row in samples]
    kills = [sum(int(s["features"]["kills"]) for s in row["seats"]) for row in samples]
    seats = []
    for i, ai in enumerate(spec["seats"]):
        mine = [row["seats"][i] for row in samples]
        ages = [next((m for m, s in zip(minutes, mine) if s["features"]["age"] >= age), None) for age in (1, 2, 3)]
        player = line["programs"]["seats"][i]["player"]
        last = mine[-1]["features"]
        seats.append({
            "ai": ai, "civ": civilisations[i] if i < len(civilisations) else None, "place": places[i],
            "out": round(out[i] / MINUTE, 1) if i in out else None, "realm": realms.get(str(player), ""), "ages": ages,
            "army": max(soldiers(s["census"], army) for s in mine),
            # Soldiers and those of them only its civilisation brings, added over the minutes.
            "soldier_minutes": sum(soldiers(s["census"], army) for s in mine),
            "own_minutes": sum(soldiers(s["census"], own) for s in mine),
           "kills": int(last["kills"]), "lost": int(last["losses"]),
        })
    kept = [k for k, minute in enumerate(minutes) if minute % STEP == 0]
    census = []
    for k in kept:
        total = {}
        for i, seat in enumerate(samples[k]["seats"]):
            if standing[k][i]:
                for kind, n in seat["census"].items():
                    total[kind] = total.get(kind, 0) + n
        census.append(total)
    hour = [kills[k + 60] - kills[k] for k in range(len(kills) - 60)]
    lead = None
    if LEAD_AT in minutes:
        k = minutes.index(LEAD_AT)
        lead = max(range(len(seats)), key=lambda i: samples[k]["seats"][i]["closeness"] if standing[k][i] else -1)
    return {
        "id": spec["id"], "finished": finished, "stage": spec["stage"], "purpose": spec.get("purpose", "league"),
        "map": {"name": arena["name"], "package": arena.get("package"), "cut": arena.get("cut"), "water": bool(arena.get("water"))},
        "seed": spec["seed"], "from_minute": start, "minutes": round(result["ended_at_tick"] / MINUTE - start, 1),
        "won": places.count(1) == 1, "lead": lead,
        "alive": [sum(row) for row in standing],
        "at": [minutes[k] for k in kept], "census": census,
        "kills": [kills[k] for k in kept], "hour_kills": max(hour, default=None),
        "seats": seats,
    }

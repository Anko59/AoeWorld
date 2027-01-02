"""What an AI's play costs the game server (`load`, which enters selection), and CPU observations for the ratings page and authors,
which do not."""

import sys
from collections import Counter, defaultdict
from math import isfinite

from .. import store


# Microseconds of the server for a soldier or any other unit but a Villager, for a building, each a tick, and for an order. Fitted to
# the measured server time of 540 GitHub games of 1 January 2027, the seats' own thinking left out. A game not used in the fit is
# foretold within 21 %. Villagers and realms by themselves came out as nothing beside these.
UNIT, BUILDING, ORDER = 4.29, 1.08, 1126
HOUR = 60 * 60 * 10  # ticks: games of every length are compared by their first hour, later armies are larger
SITES = ("Barracks ArcheryRange Stable SiegeWorkshop Dock Monastery Castle TownCenter House Farm Mill LumberCamp MiningCamp Market "
         "Blacksmith University Wonder Wall Gate Tower Outpost Keep Donjon Krepost Feitoria FishTrap Folwark Palisade Bridge Road").split()


def site(kind):
    """Whether a census counts buildings under this name: GuardTower and StoneWall do, a SiegeTower rolls."""
    return kind != "SiegeTower" and any(kind.endswith(word) for word in SITES)


def load(spec, line):
    """[[server microseconds, ticks alive] for each seat] over the first hour of a game of 20 from scratch, else nothing."""
    series = [frame for frame in line["result"]["series"] if frame["tick"] <= HOUR]
    if spec.get("stage") != "ffa20" or spec["arena"].get("save") or len(series) < 2 or series[-1]["tick"] < HOUR:
        return []
    rows = []
    for i, seat in enumerate(line["programs"]["seats"]):
        spent, alive = 0, 0
        for before, frame in zip(series, series[1:]):
            if not frame["seats"][i].get("alive", True):
                break
            span, census = frame["tick"] - before["tick"], frame["seats"][i]["census"]
            houses = sum(count for kind, count in census.items() if site(kind))
            spent += span * (BUILDING * houses + UNIT * (sum(census.values()) - houses - census.get("Villager", 0)))
            alive += span
        # Only the orders of its whole life are known: the hour had its part of them, or all when the realm fell in it.
        fell = (f["tick"] for f in line["result"]["series"] if not f["seats"][i].get("alive", True))
        part = min(1, HOUR / next(fell, line["result"]["ended_at_tick"]))
        rows.append([round(spent + ORDER * seat.get("orders", 0) * part), alive])
    return rows


def measured(row, path):
    """A game stored before 2 January 2027 gets its `load` from its recording; one that cannot be read stays without."""
    if "load" in row or row.get("stage") != "ffa20" or not path.is_file():
        return row
    try:
        return {**row, "load": store.kept(path, ".loads", [UNIT, BUILDING, ORDER, HOUR], lambda line: load(line["spec"], line))}
    except store.BROKEN as error:
        print(f"Game {row['id']} has no readable server load ({type(error).__name__})", file=sys.stderr)
        return row


def number(value):
    return type(value) in (float, int) and 0 <= value < 1e20 and isfinite(value)


def calibration():
    data = store.read(store.ROOT / "play-cost.json")
    if not isinstance(data, dict) or data.get("round") != store.control()["round"]:
        return None
    rates = data.get("us")
    if (not isinstance(rates, list) or len(rates) != 5
            or not all(number(rate) for rate in rates)
            or not isinstance(data.get("archive"), dict) or not isinstance(data.get("buildings"), list)
            or not all(isinstance(kind, str) for kind in data["buildings"])):
        return None
    if any(not isinstance(data.get(table, {}), dict) for table in ("march", "study")):
        return None
    return data


def sample(spec, line):
    """Trapezoids over the recorded census. Keep the two seat clocks apart."""
    if spec.get("stage") != "ffa20" or spec.get("purpose", "league") != "league" or spec["arena"].get("save"):
        return {}
    model = calibration()
    series = line["result"]["series"]
    if not model or model["round"] != spec["round"] or len(series) < 2:
        return {}
    sites = set(model["buildings"])
    rows = []
    for i, seat in enumerate(line["programs"]["seats"]):
        units = villagers = buildings = 0
        for j, frame in enumerate(series):
            span = (series[min(j + 1, len(series) - 1)]["tick"] - series[max(0, j - 1)]["tick"]) / 2
            census = frame["seats"][i]["census"]
            houses = sum(n for kind, n in census.items() if kind in sites)
            buildings += houses * span
            units += (sum(census.values()) - houses) * span
            villagers += census.get("Villager", 0) * span
        rows.append(dict(ticks=series[-1]["tick"] - series[0]["tick"], units=units, villagers=villagers,
                         buildings=buildings, orders=seat["orders"], decisions=seat["decisions"], thinking=seat["cpu_micros"]))
    return {"play_sample": rows}


FIELDS = {"ticks", "units", "villagers", "buildings", "orders", "decisions", "thinking"}


def valid(row):
    return (isinstance(row, dict) and row.keys() == FIELDS and all(map(number, row.values()))
            and row["ticks"] > 0 and row["villagers"] <= row["units"])


def report(league):
    """Use one sample per seat. Samples in the round archive carry their own game IDs."""
    model = calibration()
    if not model:
        return {}
    totals, played = defaultdict(Counter), defaultdict(set)
    seen = set()
    for game in league.games:
        if (game.get("round") != model["round"] or game.get("purpose") != "league"
                or game["stage"] != "ffa20" or game.get("from_minute") or game.get("failed")):
            continue
        rows = game.get("play_sample") or model["archive"].get(game["id"], [])
        if (not isinstance(rows, list) or len(rows) != len(game["seats"])
                or game["id"] in seen or not all(map(valid, rows))):
            continue
        seen.add(game["id"])
        for name, row in zip(game["seats"], rows):
            totals[name].update(row)
            totals[name]["seats"] += 1
            played[name].add(game["id"])
    observed = model.get("march", {}).keys() | model.get("study", {}).keys()
    by_name = {
        name: {"march": model.get("march", {}).get(name), "study": model.get("study", {}).get(name)}
        for name in observed
    }
    for name, counts in totals.items():
        ticks, units, think = counts["ticks"], counts["units"], counts["thinking"]
        if not ticks:
            continue
        factors = [ticks, counts["villagers"], units - counts["villagers"], counts["buildings"], counts["orders"]]
        server = sum(x * y for x, y in zip(factors, model["us"], strict=True))
        by_name[name] = {
            "games": len(played[name]), "seats": counts["seats"], "units": round(units / ticks, 2),
            "thinking_us_per_decision": round(think / counts["decisions"], 2) if counts["decisions"] else None,
            "think_us_tick": round(think / ticks, 2), "server_us_tick_est": round(server / ticks, 2),
            "server_us_unit_tick_est": round(server / units, 3) if units else None,
            "total_us_tick_est": round((think + server) / ticks, 2), "orders": counts["orders"],
            "orders_decision": round(counts["orders"] / counts["decisions"], 3) if counts["decisions"] else None,
            "march": model.get("march", {}).get(name), "study": model.get("study", {}).get(name),
        }
    return by_name


def figures(cost):
    if not cost or not cost.get("games"):
        return " | ".join(["—"] * 7)
    per_unit = cost["server_us_unit_tick_est"]
    decision = cost["thinking_us_per_decision"]
    return (f"{decision if decision is not None else '—'} | {cost['games']} | {cost['units']} | {cost['think_us_tick']} | {cost['server_us_tick_est']} | "
            f"{per_unit if per_unit is not None else '—'} | {cost['total_us_tick_est']}")

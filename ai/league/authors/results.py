"""Descriptive results only. These tables never feed the draw or ranking."""

import json
from collections import defaultdict
from statistics import mean

from .. import rating
from . import cost


def measured_class(card, game, index):
    costs = game.get("cpu_us") or []
    if index >= len(costs):
        return "unknown"
    cost = costs[index] * card.get("decision_hz", 2) / 2
    return next((level for level, ceiling in rating.LEVELS.items() if cost <= ceiling), "heavy")


def split(league, name):
    if name not in league.cards:
        return "Unknown candidate."
    # Practice draws may reuse a ranked start. Project that link only for this report.
    rows = [g if g.get("series") else {**g, "series": (g.get("counts") or {}).get("beside")} for g in league.games]
    starts = defaultdict(list)
    for game in rows:
        if game.get("series"):
            for i, other in enumerate(game["seats"]):
                if other != name:
                    starts[game["series"], i].append(game["fitness"][i])
    # The outcome of other programs at the same start is a proxy for start quality.
    boundaries = defaultdict(list)
    for (series, _), scores in starts.items():
        boundaries[series].append(mean(scores))
    typical = {key: mean(values) for key, values in boundaries.items()}
    groups = defaultdict(lambda: defaultdict(list))
    for game in rows:
        for i, ai in enumerate(game["seats"]):
            if ai != name:
                continue
            series = game.get("series")
            quality = "unknown"
            if (series, i) in starts and len(boundaries[series]) > 1:
                quality = "rich" if mean(starts[series, i]) >= typical[series] else "poor"
            civs = game.get("civilisations") or []
            near = game.get("nearest") or []
            dims = {
                "map": game["arena"], "water": game.get("water", "unknown"),
                "civilisation": civs[i] if i < len(civs) else "unknown", "start": quality,
                "size": len(game["seats"]), "minutes": game.get("planned") or game["game_minutes"],
                "nearest AI": game["seats"][near[i]] if i < len(near) and near[i] is not None else "unknown",
                "class": measured_class(league.cards[name], game, i),
            }
            for key, value in dims.items():
                groups[key, str(value)][game["id"]].append(game["fitness"][i])
    out = ["dimension | value | games | mean fitness (seat mean within game)",
           "Rich/poor uses other AIs' mean fitness at the same start relative to this series."]
    for (key, value), samples in sorted(groups.items()):
        out.append(f"{key} | {value} | {len(samples)} | {mean(map(mean, samples.values())):.4f}")
    if figures := cost.report(league).get(name):
        out.append("20-realm CPU estimates and observations | " + json.dumps(figures, sort_keys=True))
    for parent in league.cards[name].get("parents", []):
        pair = rating.versus(rows, anchor=parent).get(name)
        out.append(f"Equal starts vs {parent}: {pair or '0 shared starts'}")
    return "\n".join(out)


def nearest(path, players):
    """Closest other realm by the first recorded Town Centers."""
    import gzip

    centers = {}
    if not path.exists():
        return []
    with gzip.open(path, "rt") as log:
        first = None
        for line in log:
            row = line.split("\t")
            if row[0] != "buildings":
                continue
            first = first or row[1]
            if row[1] != first:
                break
            if row[4] == "TownCenter":
                centers.setdefault(int(row[2]), (int(row[5]), int(row[6])))
    def closest(player):
        if player not in centers:
            return None
        x, y = centers[player]
        return min((j for j, p in enumerate(players) if p != player and p in centers),
                   key=lambda j: (centers[players[j]][0] - x)**2 + (centers[players[j]][1] - y)**2, default=None)
    return [closest(p) for p in players]

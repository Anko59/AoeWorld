"""What the event log of a game says (`ai-games --events`): who trained, killed and took what, what
the Villagers did and how the managers lived. Read once, a row at a time."""

import gzip
from collections import Counter

from . import names
from .series import MINUTE, STEP

MANAGERS = frozenset("Steward Vassal Governor Captain General Abbot Ranger Chancellor Marshal Admiral HighAdmiral Spymaster "
                     "HighChaplain MasterOfCoin Merchant Pioneer".split())


def bucket(minute):
    return str(minute // STEP * STEP)


def summary(path, line, name, own):
    """([where each seat began], the counts of the whole game). `name` gives an old kind its name;
    `own` holds the civilisations' own units and gains those first seen here."""
    seats = [s["player"] for s in line["programs"]["seats"]]
    seat_of = {str(player): i for i, player in enumerate(seats)}
    starts = [None] * len(seats)
    trained, lost, duels, alone, monks, razed = {}, Counter(), Counter(), Counter(), Counter(), Counter()
    changed, towns, first, research, tasks, realms, orders = Counter(), Counter(), Counter(), {}, {}, {}, {}
    managers, officer, born, researched, joined = {}, {}, {}, set(), None
    delivered, gathers, begun = {}, {}, None
    roster, last = names.units(), 0

    def named(kind):
        new = name(kind)
        if names.old(kind):
            own.add(new)
        return new
    with gzip.open(path, "rt") as text:
        for row in text:
            p = row.rstrip("\n").split("\t")
            table = p[0]
            if table == "events":
                tick, player, what, kind, ident = int(p[1]), p[2], p[3], named(p[4]), p[5]
                minute, last = tick // MINUTE, max(last, tick)
                seat = seat_of.get(player)
                if seat is None:
                    continue
                if what == "start":
                    begun = tick
                    if kind == "TownCenter":
                        starts[seat] = [int(p[6]), int(p[7])]
                elif what == "trained":
                    # A soldier may die before the next minute census.
                    if kind not in roster:
                        own.add(kind)
                    trained.setdefault(kind, Counter())[bucket(minute)] += 1
                elif what == "lost":
                    lost[kind] += 1
                    by = named(p[10]) if len(p) > 10 else ""
                    if by:
                        duels[f"{by}>{kind}"] += 1
                    else:
                        alone[kind] += 1
                    if kind not in roster and kind not in own and len(p) > 8 and p[8]:
                        razed[bucket(minute)] += 1
                elif what == "converted":
                    joined = (tick, ident, kind)
                elif what == "taken":
                    if joined and joined[0] == tick and joined[2] == kind:
                        # A Monk's convert goes on under a new id; a conquered realm's units keep theirs.
                        if joined[1] != ident:
                            monks[bucket(minute)] += 1
                        else:
                            changed[bucket(minute)] += 1
                    joined = None
                elif what == "captured" and kind == "TownCenter":
                    towns[bucket(minute)] += 1
                elif what == "researched" and tick != begun:  # held at the start, not researched
                    if player not in researched:
                        researched.add(player)
                        first[kind] += 1
                    n = research.setdefault(kind, [0, 0])
                    n[0], n[1] = n[0] + 1, n[1] + minute
                if kind in MANAGERS:
                    entry = managers.setdefault(kind, {"made": 0, "lost": 0, "lived": 0, "first": {}, "trained": Counter()})
                    if what in ("start", "trained"):
                        entry["made"] += 1
                        entry["first"].setdefault(player, minute)
                        officer[ident], born[ident] = kind, tick
                        if what == "trained":
                            entry["trained"][player] += 1
                    elif what == "lost" and ident in born:
                        entry["lost"] += 1
                        entry["lived"] += (tick - born.pop(ident)) // MINUTE
            elif table == "units":
                if p[4] == "Villager" and int(p[1]) % STEP == 0:
                    tasks.setdefault(p[1], Counter())[p[5]] += 1
                    if len(p) > 12 and p[12]:  # logs since 31 December say what is gathered
                        gathers.setdefault(p[1], Counter())[p[12]] += 1
            elif table == "realms":
                minute = int(p[1])
                if minute % STEP == 0 and p[3] == "1":
                    n = realms.setdefault(p[1], [0] * 6)  # realms, food, wood, gold, stone, delivered
                    for i, value in enumerate((1, p[5], p[6], p[7], p[8], p[15])):
                        n[i] += int(value)
                    if len(p) > 19:
                        n = delivered.setdefault(p[1], [0] * 5)  # realms, food, wood, gold, stone
                        for i, value in enumerate((1, *p[16:20])):
                            n[i] += int(value)
            elif table == "orders" and p[4] == "Accepted" and p[6] in officer:
                orders.setdefault(officer[p[6]], Counter())[p[3]] += 1
    for ident, tick in born.items():  # those still there at the end lived until then at least
        managers[officer[ident]]["lived"] += (last - tick) // MINUTE
    for kind, entry in managers.items():
        entry["first"] = sorted(entry["first"].values())
        entry["orders"] = orders.get(kind, {})
        entry["trainers"], entry["trained"] = len(entry["trained"]), sum(entry["trained"].values())
    return starts, {
        "trained": trained, "lost": lost, "duels": duels, "alone": alone, "monks": monks, "razed": razed, "changed": changed,
        "towns": towns, "first_research": first, "research": research, "tasks": tasks, "realms": realms, "managers": managers,
        "delivered": delivered, "gathers": gathers,
    }

"""A trial of whether authors learn from the last failure. Twelve jobs that have an earlier AI to learn from come in pairs of one
kind; one of each pair, by lot, is told what that AI tried in vain most often and how to look for the same in a practice game.
Its orders are counted from the event log, so nobody chooses the failure by hand. `job["memory"]` keeps what was found for both,
told or not; after the last pair nothing more is added."""

import csv
import gzip
import random
from collections import Counter

from .. import store
from . import events

JOBS = 12  # half of them are told
ENDED = ("dropped", "duplicate")
LEAST = 20  # attempts of one kind of order: fewer say nothing


def earlier(league, title, kind, parents):
    """The AI to learn from: the last one written to the same brief that is out, or the one a job starts from."""
    if kind != "scratch":
        return parents[0]["id"] if parents else None
    same = {store.slug(title), store.slug(title + ", more thought")}
    tried = [c for c in league.cards.values() if c["state"] in ENDED and c["id"].split("_", 2)[-1] in same]
    return max(tried, key=lambda c: c["id"])["id"] if tried else None


def of(league, name):
    """What an AI tried in vain most often in the last game it lost: the order, how often it gave it and how often it was refused."""
    lost = [g for g in league.games if name in g["seats"] and g["stage"] == "ffa20" and g["places"][g["seats"].index(name)] > 1 and events.log(g["id"])]
    if not lost:
        return None
    game = lost[-1]
    seat = game["seats"].index(name)
    realm = str((game.get("players") or range(len(game["seats"])))[seat])
    tried, refused, answers = Counter(), Counter(), Counter()
    with gzip.open(events.log(game["id"]), "rt", newline="") as text:
        rows = (line for line in text if line.startswith("orders\t"))
        for row in csv.reader(rows, delimiter="\t", quoting=csv.QUOTE_NONE):
            if row[2] == realm:
                tried[row[3]] += 1
                if row[4] != "Accepted":
                    refused[row[3]] += 1
                    answers[row[3], row[4]] += 1
    often = [order for order in refused if tried[order] >= LEAST]
    if not often:
        return None
    order = max(often, key=lambda o: (refused[o], o))
    answer = max((a for a in answers if a[0] == order), key=lambda a: (answers[a], a))[1]
    return {"ai": name, "game": game["id"], "realm": int(realm), "order": order, "answer": answer, "tried": tried[order], "refused": refused[order]}


def told(league, found):
    card = league.cards[found["ai"]]
    ask = f"SELECT result, count(*) FROM orders WHERE player = {found['realm']} AND name = '{found['order']}' GROUP BY 1"
    return (f"\n\nLearn from an earlier try: `{found['ai']}` ({card['name']}) lost game {found['game']} as realm {found['realm']}. There {found['refused']} of its "
            f"{found['tried']} orders `{found['order']}` were refused, most often as `{found['answer']}`. See for yourself:\n`tool query {found['game']} \"{ask}\"`\n"
            "Write in NOTES.md what your AI will do otherwise and how large its share of refused ones should be, ask the same of an ordinary practice "
            "game with your own realm's number, and write down what came out. What you do about it, or whether it matters, is yours to find out.")


def note(league, job, made, parents):
    """Adds what was learnt to `job`, while the trial lasts. `made`: the counts of all jobs, where the lots are kept."""
    lots = made.setdefault("memory", [])
    before = earlier(league, job["title"].removesuffix(", more thought"), job["kind"], parents)
    kind = "scratch" if job["kind"] == "scratch" else "child"
    mine = [lot for lot in lots if lot["kind"] == kind]
    first = len(mine) % 2 == 0
    waiting = sum(sum(lot["kind"] == k for lot in lots) % 2 for k in ("scratch", "child"))  # pairs that have one job yet
    if job["trial"] or (first and len(lots) + waiting >= JOBS) or not before or not (found := of(league, before)):
        return
    tell = random.Random(f"memory-{job['id']}").random() < 0.5 if first else not mine[-1]["told"]
    lots.append({"job": job["id"], "kind": kind, "told": tell})
    job["memory"] = {**found, "told": tell}
    if tell:
        job["brief"] += told(league, found)

"""A small summary of every finished game for the site's Game trends page: one file a game under
`results/statistics`, made again only when an event log turns up that the summary did not have.
An event log is read before `events.keep` removes it."""

import gzip
import json
import os
import re
import threading
import time
from pathlib import Path

from .. import store
from . import events, land, names, series

VERSION = 2
COMPLETE = set()  # summaries already seen to be whole, so that the service does not read them again
FAILED = set()  # games that could not be read: told once, and left until the file changes
LOCK = threading.Lock()  # the league's thread and its event logs' removal write the same files
WORKER = None


def folder():
    return store.RESULTS / "statistics"


def current(name, log):
    """Whether the summary of a game has all that can be said of it now. A game played again under
    the same name is read again. What an event log said is kept when the log is gone."""
    path, source = folder() / f"{name}.json", store.GAMES / f"{name}.json.gz"
    have = store.read(path, {})
    if not have or source.stat().st_mtime_ns > path.stat().st_mtime_ns:
        return False
    if not log.exists():
        return "events" in have or have.get("v") == VERSION
    return have.get("v") == VERSION and "events" in have


def summarise(name, finished=None, logs=None, engine=None):
    with LOCK:
        return made(name, finished, logs, engine)


def made(name, finished, logs, engine):
    """Writes the summary of one stored game; nothing when it is there already. `logs` are further
    places an event log may lie."""
    source = store.GAMES / f"{name}.json.gz"
    if not re.fullmatch(r"[\w-]+", name) or not source.exists():
        return False
    log = next((p for d in (store.EVENTS, *(logs or ())) if (p := Path(d) / f"{name}.tsv.gz").exists()), store.EVENTS / f"{name}.tsv.gz")
    if current(name, log):
        return False
    with gzip.open(source, "rt") as text:
        line = json.load(text)
    finished = finished or time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(source.stat().st_mtime))
    seen = {kind for sample in line["result"]["series"] for seat in sample["seats"] for kind in seat["census"]}
    called = names.namer(line["programs"].get("civilisations") or [], seen)
    own = series.rename(line, called)
    # Which build of the game played it: two builds are not the same contest.
    engine = engine or store.read(folder() / f"{name}.json", {}).get("engine")
    row = {"v": VERSION, "engine": engine, **series.summary(line, finished, own)}
    if log.exists():
        try:
            starts, row["events"] = events.summary(log, line, called, own)
            for seat, at in zip(row["seats"], starts):
                seat["start"] = at
        except Exception:
            row["events"] = None  # a log cut short is read once, not every time
    said = {kind for census in row["census"] for kind in census}
    if row.get("events"):
        said |= set(row["events"]["trained"]) | set(row["events"]["lost"])
        said |= {kind for pair in row["events"]["duels"] for kind in pair.split(">")}
    row["own"], row["own_ships"] = sorted(own & said), sorted(own & said & names.navy())
    land.keep(folder() / "maps", line["spec"]["arena"])
    path = folder() / f"{name}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    fresh = path.with_name(path.name + ".new")
    fresh.write_text(json.dumps(row, separators=(",", ":")))
    os.replace(fresh, path)
    return True


def summarise_before_removal(name):
    """For an event log that is about to go; nothing that fails here may keep it or stop the league."""
    try:
        summarise(name)
    except Exception:
        pass


def beside_the_league(rows, note):
    """A few games on a thread of its own: a late game's log takes seconds to read, and nothing
    here may hold up or stop a step of the league."""
    global WORKER
    if WORKER and WORKER.is_alive():
        return

    def work():
        try:
            collect(rows, most=5, note=note)
        except Exception as error:
            note(f"no statistics this time: {error!r}")
    WORKER = threading.Thread(target=work, daemon=True)
    WORKER.start()


def collect(rows=None, most=None, logs=None, note=None):
    """Summarises stored games that have none yet, at most `most` of them. `rows` are the league's
    own, for the time each game ended. A game that cannot be read is told and left."""
    logged = {p.name[: -len(".tsv.gz")] for d in (store.EVENTS, *(logs or ())) for p in Path(d).glob("*.tsv.gz")}
    waiting = []
    for source in store.GAMES.glob("*.json.gz"):
        name = source.name[: -len(".json.gz")]
        key = (str(source), source.stat().st_mtime_ns, name in logged)
        if key in COMPLETE or key[:2] in FAILED:
            continue
        log = next((p for d in (store.EVENTS, *(logs or ())) if (p := Path(d) / f"{name}.tsv.gz").exists()),
                   store.EVENTS / f"{name}.tsv.gz")
        if current(name, log):
            COMPLETE.add(key)
        else:
            waiting.append((name, key))
    if not waiting:
        return 0
    rows = {r["id"]: r for r in (rows if rows is not None else store.lines(store.ROOT / "games.jsonl"))}
    count = 0
    for name, key in sorted(waiting):
        if most is not None and count >= most:
            break
        try:
            row = rows.get(name, {})
            count += summarise(name, row.get("finished_at"), logs, row.get("engine"))
        except Exception as error:
            FAILED.add(key[:2])
            if note:
                note(f"no statistics of {name}: {error!r}")
    return count

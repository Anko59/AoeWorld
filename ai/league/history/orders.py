"""One row per recorded order name and engine. Count seats within games, not AI names."""

import gzip
import re
import threading
from collections import Counter, defaultdict

from .. import store
from ..authors import events
from . import patches

LOCK = threading.Lock()


def catalogue():
    source = store.ENGINE / "src/crates/server/src/gameplay/commands/pending_action.rs"
    if not source.exists():
        return set()
    body = source.read_text().split("enum PendingAction {", 1)[1].split("\n}", 1)[0]
    return set(re.findall(r"^    (\w+)[ ({,]", body, re.M)) - {"Each"}


def count(path):
    realms = defaultdict(set)
    refused = Counter()
    with gzip.open(path, "rb") as rows:
        for line in rows:
            if line.startswith(b"orders\t"):
                _, tick, player, action, result, _ = line.split(b"\t", 5)
                name = action.decode()
                realms[name].add(player)
                refused[name] += result != b"Accepted"
    return {name: [len(seats), refused[name]] for name, seats in realms.items()}


def table(games):
    with LOCK:
        return aggregate(games)


def aggregate(games):
    totals = defaultdict(Counter)
    cache = store.ROOT / "order-counts.json"
    known = store.read(cache, {})
    updated = {}
    names = catalogue()
    current = patches.current()[:12]
    history = patches.summaries()
    for ident, row in {g["id"]: g for g in games}.items():
        path = events.log(ident)
        if not path:
            continue
        try:
            stamp = path.stat().st_mtime_ns
            entry = known.get(ident, {})
            if entry.get("stamp") != stamp:
                entry = dict(stamp=stamp, counts=count(path))
        except (OSError, EOFError):
            continue  # rotated while reading
        updated[ident] = entry
        engine = (row.get("engine") or patches.at(row.get("began_at") or row.get("finished_at", ""), history))
        total = totals[engine[:12] if "+" not in engine else engine]
        for name, (seats, refused) in entry["counts"].items():
            total[name, "games"] += 1
            total[name, "realms"] += seats
            total[name, "refused"] += refused
    if updated != known:
        store.write(cache, updated)
    lines = [f"League games with event logs: {len(updated)}. Realms count once per game. Refused counts orders.",
             "engine | order | games | realms | refused"]
    for engine, total in sorted(totals.items()):
        actions = {name for name, _ in total}
        if engine == current:
            actions |= names
        for name in sorted(actions):
            lines.append(f"{engine} | {name} | {total[name, 'games']} | {total[name, 'realms']} | {total[name, 'refused']}")
    return "\n".join(lines)

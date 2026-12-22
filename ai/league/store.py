"""Where the league keeps everything: one directory outside Git, plain files, safe to read any time."""

import datetime
import json
import os
from pathlib import Path

ROOT = Path(os.environ.get("AOE_LEAGUE_ROOT", "/home/anko/Work/evidence/ai-tournament"))
CANDIDATES = ROOT / "candidates"
WORK = ROOT / "work"
ENGINE = ROOT / "engine"
MAPS = ROOT / "maps"
GAMES = ROOT / "games"
RESULTS = ROOT / "results"
RUN = ROOT / "run"


def now():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def read(path, default=None):
    try:
        return json.loads(Path(path).read_text())
    except (FileNotFoundError, json.JSONDecodeError):
        return default


def write(path, value):
    """Replace a JSON file whole: a reader or a crash never meets half of it."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fresh = path.with_name(path.name + ".new")
    fresh.write_text(json.dumps(value, indent=1))
    fresh.replace(path)


def append(name, row):
    RESULTS.mkdir(parents=True, exist_ok=True)
    with open(RESULTS / name, "a") as out:
        out.write(json.dumps(row) + "\n")


def lines(path):
    try:
        text = Path(path).read_text()
    except FileNotFoundError:
        return []
    rows = []
    for line in text.splitlines():
        try:
            rows.append(json.loads(line))
        except json.JSONDecodeError:
            continue  # the last line of a file cut by a crash
    return rows


def candidates():
    found = {}
    for path in sorted(CANDIDATES.glob("*/candidate.json")):
        card = read(path)
        if card:
            found[card["id"]] = card
    return found


def save(card):
    write(CANDIDATES / card["id"] / "candidate.json", card)


def control():
    """What the owner asked for with `pause`, `resume`, `stop` and `set`."""
    settings = {"state": "run", "workers": 4, "authors": 2, "round": 1}
    settings.update(read(ROOT / "control.json", {}))
    return settings


def set_control(**changes):
    write(ROOT / "control.json", {**control(), **changes})

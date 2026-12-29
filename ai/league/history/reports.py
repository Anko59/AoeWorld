"""Private inbox. Reports are untrusted observations, never commands or ranking inputs."""

import json
import re
import shutil
import uuid
from decimal import Decimal

from .. import store
from . import patches

TRANSFER = 8 << 20  # same transport bound as guest game reports, independent of AI size
KINDS = ("bug", "tournament", "balance")
USAGE = 'report bug|tournament|balance "<text>" [game [minute|tick=N [realm [unit|x,y]]]]'
FIELDS = ("arena", "seed", "stage", "game_minutes", "from_minute", "seats", "players", "places", "ended", "civilisations", "finished_at")


def number(value):
    if not re.fullmatch(r"[0-9]{1,15}", value):
        raise ValueError
    return int(value)


def moment(value):
    if value.startswith("tick="):
        return number(value[5:])
    if not re.fullmatch(r"[0-9]{1,9}(?:\.[0-9]{1,6})?", value):
        raise ValueError
    return round(Decimal(value) * 600)


def parse(words):
    if not isinstance(words, list) or not 2 <= len(words) <= 6 or not all(isinstance(w, str) for w in words):
        raise ValueError
    kind, text, *where = words
    if kind not in KINDS or not text.strip():
        raise ValueError
    if any(not value for value in where):
        raise ValueError
    game, minute, realm, subject = [*where, *([None] * (4 - len(where)))]
    if game is not None and not re.fullmatch(r"[a-zA-Z0-9_-]{1,128}", game):
        raise ValueError
    tile = unit = None
    if subject and "," in subject:
        x, y = subject.split(",")
        tile = [number(x), number(y)]
    elif subject is not None:
        unit = number(subject)
    return dict(kind=kind, text=text.strip(), game=game, tick=moment(minute) if minute else None,
                realm=number(realm) if realm else None, unit=unit, tile=tile)


def append(folder, row):
    folder.mkdir(parents=True, exist_ok=True)
    with (folder / "reports.jsonl").open("a") as out:
        out.write(json.dumps(row) + "\n")


def preserve(folder, game, guest):
    """Checks reuse a name. Keep the actual notes, including after event rotation."""
    files = [(store.GAMES, "json.gz")]
    if not guest:
        files.append((store.EVENTS, "tsv.gz"))
    for root, suffix in files:
        source = root / f"{game}.{suffix}"
        if not source.is_file():
            continue
        stat = source.stat()
        key = f"{game}-{stat.st_mtime_ns}.{suffix}"
        path = folder / "evidence" / key
        path.parent.mkdir(parents=True, exist_ok=True)
        if not path.exists():
            fresh = path.with_suffix(".new")
            if suffix == "tsv.gz":
                # Event logs rotate by rename. Game summaries are overwritten in place.
                try:
                    fresh.hardlink_to(source)
                except OSError:
                    shutil.copyfile(source, fresh)
            else:
                shutil.copyfile(source, fresh)
            fresh.replace(path)
        yield key


def record(words, author, games, folder, *, guest=False, family=None, model=None, engine=None):
    try:
        row = parse(words)
    except ValueError:
        return USAGE
    game = row["game"]
    played = next((g for g in reversed(games) if g["id"] == game), {})
    if game and not played:
        return "Unknown game. See games or omit the game id."
    revision = engine or patches.current()
    if played:
        game_engine = played.get("engine")
        if game_engine:
            revision = game_engine
        elif not guest or not game.startswith("mine-"):
            revision = patches.at(played.get("finished_at", ""))
    notes = {k: played[k] for k in FIELDS if k in played}
    try:
        evidence = list(preserve(folder, game, guest)) if game else []
        append(folder, dict(row, id=uuid.uuid4().hex, author=author, time=store.now(), engine=revision,
                            family=family, model=model, notes=notes, evidence=evidence))
    except OSError:
        return "Report could not be saved."
    return "Recorded for the next public hand-in." if guest else "Recorded for the makers."


def receive(raw, card):
    """Rebuild the envelope from the hand-in. Guest game names never select a league file."""
    if not raw:
        return
    folder = store.ROOT / "bugs"
    login = card["author"]["by"]
    known = {(r.get("guest"), r.get("guest_id")) for r in store.lines(folder / "reports.jsonl")}
    for line in raw.splitlines():
        try:
            claim = json.loads(line)
            key = claim["id"]
            if not isinstance(key, str) or not re.fullmatch("[a-f0-9]{32}", key) or (login, key) in known:
                continue
            row = parse(claim["words"])
            when = claim["time"]
            if not isinstance(when, str) or not re.fullmatch(r"[0-9TZ:-]{20}", when):
                continue
            revision = claim["engine"]
            if not isinstance(revision, str) or not re.fullmatch(r"[a-f0-9]{16}|[a-f0-9]{40}|[a-f0-9]{12}(?:\+[a-f0-9]{8})?|unknown", revision):
                continue
            notes = {k: v for k, v in claim["notes"].items() if k in FIELDS}
            # Nested structures have no place in game notes from a public hand-in.
            if any(item is not None and not isinstance(item, (int, float, str)) for v in notes.values()
                   for item in (v if isinstance(v, list) else [v])):
                continue
        except (ValueError, KeyError, TypeError, RecursionError, AttributeError):
            continue
        append(folder, dict(row, id=uuid.uuid4().hex, author=card["id"], guest=login, guest_id=key, time=when,
                            engine=revision, family=card["family"], model=card["author"]["model"],
                            notes=notes, evidence=[]))
        known.add((login, key))


def hand_in(folder):
    sent = set(store.read(folder / "sent.json", []))
    lines, size = [], 0
    for row in store.lines(folder / "reports.jsonl"):
        if row["id"] in sent:
            continue
        subject = ",".join(map(str, row["tile"])) if row["tile"] else row["unit"]
        tick = f"tick={row['tick']}" if row["tick"] is not None else None
        words = [row["kind"], row["text"], row["game"], tick, row["realm"], subject]
        line = json.dumps(dict(id=row["id"], time=row["time"], engine=row["engine"], notes=row["notes"],
                               words=[str(w) for w in words if w is not None]))
        size += len(line) + 1
        if size > TRANSFER:
            break
        lines.append(line)
    return "\n".join(lines)


def sent(folder, claims):
    known = store.read(folder / "sent.json", [])
    store.write(folder / "sent.json", known + [json.loads(line)["id"] for line in claims.splitlines()])

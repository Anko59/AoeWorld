"""What happened in a game, for its authors to ask: every order with its verdict, every unit and building won or
lost, and each minute's whole state. The game writes a table of rows (`ai-games --events`); a question turns it into
a small database, which is read only, and `keep` throws the oldest away."""

import csv
import gzip
import re
import sqlite3
import threading
import time

from .. import games, store

TABLES = {
    "orders": "tick player name result units unit target x y body",
    "events": "tick player what kind id x y by by_id by_kind",
    "units": "minute player id kind task x y hp max_hp target inside",
    "buildings": "minute player id kind x y hp max_hp done garrison queue",
    "realms": "minute player alive age food wood gold stone population housing villagers idle idle_seconds soldiers income",
    "seen": "minute player owner kind count x y",
}
MADE = """
CREATE INDEX orders_ ON orders(player, tick); CREATE INDEX events_ ON events(player, tick);
CREATE INDEX units_ ON units(minute, player); CREATE INDEX buildings_ ON buildings(minute, player); CREATE INDEX ids_ ON units(id);
CREATE VIEW fights AS SELECT tick / 600 AS minute, x / 24 * 24 AS x, y / 24 * 24 AS y, player, by, count(*) AS lost,
  group_concat(DISTINCT kind) AS kinds FROM events WHERE what = 'lost' GROUP BY 1, 2, 3, 4, 5;
CREATE VIEW refused AS SELECT player, name, result, count(*) AS orders, min(tick) / 600 AS first_minute, max(tick) / 600 AS last_minute
  FROM orders WHERE result <> 'Accepted' GROUP BY 1, 2, 3 ORDER BY 4 DESC;
"""
ROWS, CELL, TEXT = 200, 300, 24_000  # of one answer
SECONDS = 20  # of one question
OPEN = 6  # databases that are kept
MOST_BYTES = 3 << 30  # of all event logs together
ALLOWED = {sqlite3.SQLITE_SELECT, sqlite3.SQLITE_READ, sqlite3.SQLITE_FUNCTION, sqlite3.SQLITE_RECURSIVE}
MAKING = threading.Lock()  # two authors may ask about the same game at once


def log(game):
    """The event log of a game, `None` when there is none. Names come from authors: nothing but a name is let through."""
    path = store.EVENTS / f"{game}.tsv.gz"
    return path if re.fullmatch(r"[\w-]+", game) and path.exists() else None


def database(game):
    """The game's database, made on the first question."""
    with MAKING:
        return made(game)


def made(game):
    folder = store.EVENTS / "databases"
    path = folder / f"{game}.db"
    if path.exists():
        path.touch()
        return path
    folder.mkdir(parents=True, exist_ok=True)
    for old in sorted(folder.glob("*.db"), key=lambda p: p.stat().st_mtime)[: 1 - OPEN]:
        old.unlink()
    fresh = folder / f"{game}.new"
    fresh.unlink(missing_ok=True)
    base = sqlite3.connect(fresh)
    base.execute("PRAGMA synchronous = OFF")
    base.execute("PRAGMA journal_mode = OFF")
    marks = {}
    for name, columns in TABLES.items():
        base.execute(f"CREATE TABLE {name} ({', '.join(f'{c} NUMERIC' for c in columns.split())})")
        marks[name] = f"INSERT INTO {name} VALUES ({', '.join('?' * len(columns.split()))})"
    waiting = {name: [] for name in TABLES}
    with gzip.open(log(game), "rt") as text:
        for row in csv.reader(text, delimiter="\t", quoting=csv.QUOTE_NONE):
            rows = waiting[row[0]]
            rows.append([cell or None for cell in row[1:]])
            if len(rows) == 20_000:
                base.executemany(marks[row[0]], rows)
                rows.clear()
    for name, rows in waiting.items():
        base.executemany(marks[name], rows)
    base.execute("CREATE TABLE realm_of (player INTEGER, ai TEXT, place INTEGER, fitness REAL)")
    line = games.stored(game)
    seats = zip(range(line["seats"]), line["spec"]["seats"], games.places(line), games.fitness(line))
    base.executemany("INSERT INTO realm_of VALUES (?, ?, ?, ?)", seats)
    base.executescript(MADE)
    base.commit()
    base.close()
    fresh.rename(path)
    return path


def ask(game, question):
    """The answer to one SELECT over one game, as text. It can only read, and only for so long."""
    if not log(game):
        return f"No events of a game '{game[:80]}'. `tool games` lists those there are."
    base = sqlite3.connect(f"file:{database(game)}?mode=ro", uri=True)
    try:
        base.setlimit(sqlite3.SQLITE_LIMIT_LENGTH, 1_000_000)
        base.set_authorizer(lambda what, *_: sqlite3.SQLITE_OK if what in ALLOWED else sqlite3.SQLITE_DENY)
        end = time.time() + SECONDS
        base.set_progress_handler(lambda: time.time() > end, 100_000)
        found = base.execute(question)
        rows = found.fetchmany(ROWS + 1)
        names = [column[0] for column in found.description or ()]
    except (sqlite3.Error, sqlite3.Warning) as error:
        return f"The question does not work: {error}"
    finally:
        base.close()
    lines = [" | ".join(names)] + [" | ".join("" if c is None else str(c)[:CELL] for c in row) for row in rows[:ROWS]]
    said = "\n".join(lines)
    more = len(rows) > ROWS or len(said) > TEXT
    return said[:TEXT] + (f"\n(cut: at most {ROWS} rows and {TEXT} characters; ask more precisely)" if more else f"\n({len(rows)} rows)")


def state(game, minute, player):
    """One realm at one minute: what it has, does and sees."""
    if not (minute.isdigit() and player.isdigit()):
        return "Say `tool state <game> <minute> <realm>`, both whole numbers."
    at = f"minute = {minute} AND player = {player}"
    parts = (
        ("The realm", f"SELECT * FROM realms WHERE {at}"),
        ("Its units, by what they do and where (areas of 16 tiles)",
         f"SELECT kind, task, count(*) AS units, x / 16 * 16 AS x, y / 16 * 16 AS y, sum(hp) * 100 / sum(max_hp) AS health FROM units WHERE {at} GROUP BY 1, 2, 4, 5 ORDER BY 3 DESC LIMIT 60"),
        ("Its buildings", f"SELECT kind, x, y, hp * 100 / max_hp AS health, done, garrison, queue FROM buildings WHERE {at} ORDER BY kind LIMIT 80"),
        ("What it sees of others", f"SELECT owner, kind, sum(count) AS units, x / 32 * 32 AS x, y / 32 * 32 AS y FROM seen WHERE {at} GROUP BY 1, 2, 4, 5 ORDER BY 3 DESC LIMIT 40"),
        ("Its orders of that minute", f"SELECT name, result, count(*) AS orders, sum(units) AS units FROM orders WHERE player = {player} AND tick / 600 = {minute} GROUP BY 1, 2 ORDER BY 3 DESC"),
        ("What it lost and won in that minute", f"SELECT what, kind, count(*) AS n, by, by_kind FROM events WHERE player = {player} AND tick / 600 = {minute} GROUP BY 1, 2, 4, 5 ORDER BY 3 DESC LIMIT 40"),
    )
    return "\n\n".join(f"## {title}\n{ask(game, question)}" for title, question in parts)


def known(rows, name=None, most=40):
    """The last games that can be asked, of one AI or of all."""
    out = ["game | size | minutes | map | realm: AI (place, fitness)"]
    for game in reversed(rows):
        if (name and name not in game["seats"]) or not log(game["id"]):
            continue
        seats = [(i, ai) for i, ai in enumerate(game["seats"]) if not name or ai == name or len(game["seats"]) <= 4]
        told = ", ".join(f"{i}: {ai} ({game['places'][i]}, {game['fitness'][i]:.2f})" for i, ai in seats)
        out.append(f"{game['id']} | {len(game['seats'])} | {game['game_minutes']:.0f} | {game['arena']} | {told}")
        if len(out) > most:
            break
    return "\n".join(out) if len(out) > 1 else "No game with events yet."


def keep():
    """The newest logs stay, as many as fit."""
    total = 0
    for path in sorted(store.EVENTS.glob("*.tsv.gz"), key=lambda p: -p.stat().st_mtime):
        total += path.stat().st_size
        if total > MOST_BYTES:
            path.unlink()

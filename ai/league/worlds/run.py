"""One world in recorded legs. Each published leg ends in a complete save or decides the game."""

import fcntl
import gzip
import json
import os
import shutil
import signal
import subprocess
import time

from .. import games, store
from .field import compare, draw

LEG = 15  # game minutes. Even 200 programs at 4 Hz fit the runner's million-decision limit.
HZ = 60 * games.TICK_HZ
SLICE = "worldleague.slice"  # independent of the service's restart cleanup


def prepare(home, spec, cards):
    """Pin the exact executables and seating before starting. Author builds may come and go overnight."""
    fresh = home / "new"
    shutil.rmtree(fresh, ignore_errors=True)
    fresh.mkdir()
    shutil.copy2(store.ENGINE / "aoe-harness", fresh / "aoe-harness")
    shutil.copy2(games.CIVILISATIONS, fresh / "civilisations.json")
    entries = {}
    for name in sorted(set(spec["seats"])):
        card = cards[name]
        bot = store.CANDIDATES / name / "bot"
        if bot.is_file():
            shutil.copy2(bot, fresh / name)
            command = games.sandbox(home / "field" / name)
        elif name == "reference":
            command = games.sandbox(home / "field" / "aoe-harness", "ai-seat")
        else:
            raise FileNotFoundError(f"{name} has no bot")
        entries[name] = dict(command=command, decision_hz=card.get("decision_hz", 2.0), families=games.ancestors(cards, name))
    store.write(fresh / "programs.json", [entries[name] for name in spec["seats"]])
    store.write(fresh / "plan.json", {**spec, "engine": store.read(store.ENGINE / "engine.json")})
    fresh.rename(home / "field")


def combat(sample):
    return [[int(seat["features"][key]) for key in ("kills", "losses")] for seat in sample["seats"]]


def command(home, spec, folder, start, minutes, save, previous):
    """A fresh world or the exact same slots with the civilisations from the save."""
    field = home / "field"
    seats = store.read(field / "programs.json")
    if previous:
        store.write(folder / "combat.json", combat(previous["result"]["series"][-1]))
        for seat, report in zip(seats, previous["programs"]["seats"]):
            if "forfeit" in report:  # no new orders after forfeiting, including after a restart
                seat["command"] = games.sandbox("/usr/bin/false")
    store.write(folder / "seats.json", seats)
    package = store.MAPS / (spec["arena"]["package"] + ".json")
    film = folder / "film"
    args = [field / "aoe-harness", "ai-games", "--games", "1", "--workers", "1", "--seats", str(len(seats)),
            "--seed", str(spec["seed"]), "--cut", "world", "--source-package", package,
            "--programs", folder / "seats.json", "--answer-seconds", "30", "--ticks", str(minutes * HZ),
            "--record", film, "--save-to", film, "--save-every", str((start + minutes) * HZ),
            "--events", folder / "events.tsv.gz", "--out", folder / "game.json"]
    return args + (["--resume-world", save, folder / "combat.json"] if save else ["--civilisations", field / "civilisations.json"])


def run(scope, limits, args, folder):
    """Bound the entire tree including bwrap helpers. Record scope high water and active time."""
    environment = {"PATH": "/usr/bin:/bin", "HOME": "/nonexistent", "RUST_LOG": "warn", "XDG_RUNTIME_DIR": f"/run/user/{os.getuid()}"}
    started, peak = time.monotonic(), 0
    with (folder / "log").open("wb") as log:
        process = subprocess.Popen(games.capped(scope, limits["memory"], SLICE) + args, env=environment,
                                   start_new_session=True, stdout=log, stderr=log)
        try:
            while True:
                try:
                    code = process.wait(timeout=2)
                    break
                except subprocess.TimeoutExpired:
                    peak = max(peak, games.used(scope, SLICE))
                    if os.fstat(log.fileno()).st_size > games.LONGEST_LOG:
                        os.ftruncate(log.fileno(), 0)
                    if time.monotonic() - started > limits["wall"] or store.free_memory() < games.STOPS_MB:
                        raise RuntimeError("world paused for time or memory, repeat the command to continue")
        finally:
            if process.returncode is None:
                games.scoped("kill", scope, "--signal=KILL")
                process.kill()
                process.wait()
    if code:
        raise RuntimeError(f"world exited {code}, see {folder / 'log'}")
    return {"wall_seconds": round(time.monotonic() - started, 2), "memory_mb": peak}


def combine(previous, leg):
    """One start and one judgement per original seat. Count the boundary sample and each fall once."""
    if previous is None:
        return leg
    before, after = previous["result"], leg["result"]
    if previous["programs"]["civilisations"] != leg["programs"]["civilisations"]:
        raise ValueError("the save changed the civilisations")
    if combat(before["series"][-1]) != combat(after["series"][0]):
        raise ValueError("combat totals changed at the world save")
    previous["cap_ticks"] += leg["cap_ticks"]
    after["series"] = before["series"] + after["series"][1:]
    out = {fall["player"] for fall in before["elimination_order"]}
    after["elimination_order"] = before["elimination_order"] + [f for f in after["elimination_order"] if f["player"] not in out]
    previous["result"] = after
    for first, last in zip(previous["programs"]["seats"], leg["programs"]["seats"]):
        for key in ("orders", "decisions", "cpu_micros"):
            first[key] += last[key]
        if "forfeit" in last:
            tick, why = last["forfeit"]
            first.setdefault("forfeit", [max(tick, before["ended_at_tick"]), why])
    for seat, more in zip(previous["programs"]["waste"], leg["programs"]["waste"]):
        for i, count in enumerate(more):
            seat[i] += count
    return previous


def checkpoint(folder, spec, start, minutes):
    """Never advance the cursor past an incomplete recording or a missing save."""
    leg = store.read(folder / "game.json")
    report = leg["result"]
    end = report["ended_at_tick"]
    count = len(spec["seats"])
    programs = leg["programs"]
    players = list(range(count))
    if (leg["map_hash"] != spec["arena"]["package"] or leg["seed"] != spec["seed"]
            or leg["seats"] != count or [s["player"] for s in programs["seats"]] != players
            or any([s["player"] for s in sample["seats"]] != players for sample in report["series"])
            or len(programs["civilisations"]) != count or not all(programs["civilisations"])
            or report["series"][0]["tick"] != start * HZ or report["series"][-1]["tick"] != end
            or not start * HZ < end <= (start + minutes) * HZ):
        raise ValueError("world, seats or ticks do not match the draw")
    with (folder / "film/orders.jsonl").open("rb") as film:
        header = json.loads(film.readline())["header"]
        film.seek(max(0, os.fstat(film.fileno()).st_size - 100), 0)
        if header["start_tick"] != start * HZ or json.loads(film.read().splitlines()[-1]) != {"end": {"tick": end}}:
            raise ValueError("incomplete film")
    finished = report["condition"] != "tick_cap" or end == spec["minutes"] * HZ or len(games.fallen(leg)) >= count - 1
    if not finished:
        if end != (start + minutes) * HZ:
            raise ValueError("short world leg")
        save, = (folder / "film").glob(f"*-t{end}.save")
        # Save cards use reference ticks. Game seconds agree across simulation rates.
        card = store.read(save.with_suffix(".json"))
        if card["bytes"] != save.stat().st_size or card["game_seconds"] * games.TICK_HZ != end or card["map_hash"] != leg["map_hash"]:
            raise ValueError("incomplete world save")
    return leg, None if finished else save.name


def finish(home, spec, line, folders, elapsed, peak):
    """The service imports only the summary. Saves, film chapters and events remain local."""
    row = games.summary(spec, line, round(elapsed, 1), spec["began"])
    row.update(compare(row, spec["forecasts"], spec["names"]), memory_mb=peak)
    store.GAMES.mkdir(parents=True, exist_ok=True)
    store.EVENTS.mkdir(parents=True, exist_ok=True)
    with gzip.open(home / "game.gz", "wt") as out:
        json.dump({"spec": spec, **line}, out)
    (home / "game.gz").replace(store.GAMES / (spec["id"] + ".json.gz"))
    with gzip.open(home / "events.gz", "wb", compresslevel=1) as out:
        for start, folder in folders:
            with gzip.open(folder / "events.tsv.gz", "rb") as source:
                for record in source:
                    # Each new log opens with the initial state, including past conquests.
                    table, at, _ = record.split(b"\t", 2)
                    if not start or table == b"orders" or int(at) > start * (HZ if table == b"events" else 1):
                        out.write(record)
    (home / "events.gz").replace(store.EVENTS / (spec["id"] + ".tsv.gz"))
    store.write(home / "ready.json", row)
    print(row["notable"], flush=True)


def play(count, seed):
    if os.name != "posix" or store.ALONE:
        raise ValueError("world games need the league sandbox and a memory scope")
    root = store.ROOT / "worlds"
    root.mkdir(exist_ok=True)
    with (root / "lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        for stop in (signal.SIGTERM, signal.SIGHUP):
            signal.signal(stop, signal.default_int_handler)
        home = root / f"world-{count}-{seed}"
        home.mkdir(exist_ok=True)
        if (home / "counted.json").exists() or (home / "ready.json").exists():
            return
        if not (home / "field").exists():
            cards = store.candidates()
            prepare(home, draw(count, seed, cards), cards)
        spec = store.read(home / "field/plan.json")
        if spec["round"] != store.control()["round"]:
            raise ValueError("the saved field belongs to another round")
        advance(home, spec)


def advance(home, spec):
    """Renaming a completed leg commits its result, save and recording together."""
    start, elapsed, peak, line, save, folders = 0, 0, 0, None, None, []
    while start < spec["minutes"]:
        minutes = min(LEG, spec["minutes"] - start)
        folder = home / f"minute-{start:03}"
        if folder.exists():
            leg, next_save = checkpoint(folder, spec, start, minutes)
        else:
            if (home / "pause").exists():
                (home / "pause").unlink()
                print(f"Paused at minute {start}. Repeat the command to continue.", flush=True)
                return
            if store.free_memory() < games.GOES_ON_MB or shutil.disk_usage(home).free < 12000 << 20:
                raise RuntimeError("world paused for memory or disk, repeat the command to continue")
            scratch = home / "playing"
            shutil.rmtree(scratch, ignore_errors=True)
            scratch.mkdir()
            args = command(home, spec, scratch, start, minutes, save, line)
            stats = run(spec["id"] + ".scope", games.STAGES[spec["stage"]], args, scratch)
            store.write(scratch / "cost.json", stats)
            leg, next_save = checkpoint(scratch, spec, start, minutes)
            scratch.rename(folder)
            print(folder.name, stats, flush=True)
        stats = store.read(folder / "cost.json")
        elapsed += stats["wall_seconds"]
        peak = max(peak, stats["memory_mb"])
        folders.append((start, folder))
        line = combine(line, leg)
        if next_save is None:
            return finish(home, spec, line, folders, elapsed, peak)
        save = folder / "film" / next_save
        start += minutes

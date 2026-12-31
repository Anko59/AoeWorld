"""One scheduled dev nightly, one matching engine and public kit. The service owns the drain."""
import os
import re
import shutil
import time

from .. import store


def target(run, current):
    if (run.get("event") != "schedule" or run.get("head_branch") != "dev"
            or run.get("head_repository", {}).get("full_name") != "Anko59/AoeWorld"
            or run.get("path") != ".github/workflows/nightly.yml"
            or run.get("status") != "completed" or run.get("conclusion") != "success"):
        return None
    sha = run["head_sha"]
    if re.fullmatch("[0-9a-f]{40}", sha) and sha != current["commit"] and run["created_at"] > current["installed_at"]:
        return sha
    return None


def draining(service, settings):
    """The installer renews a lease until the swap. If it disappears the league continues."""
    lease = store.ROOT / "daily/request.json"
    job = store.read(lease)
    if not job:
        return False
    if job["expires"] < time.time() or settings["state"] != "run":
        lease.with_name("idle.json").unlink(missing_ok=True)
        return False
    settings["mutators"] = 0  # only this iteration, never change the owner's controls
    if service.mutators:
        return False
    service.width(settings)
    service.collect()
    if not (service.games or service.builds or service.looks or service.mutators):
        ready = lease.with_name("idle.json")
        if not ready.exists():
            store.write(ready, {"ticket": job["ticket"], "pid": os.getpid()})
    return True


def latest():
    import json
    from .fetch import gh, REPO

    runs = json.loads(gh("api", f"repos/{REPO}/actions/workflows/nightly.yml/runs?branch=dev&event=schedule&per_page=1"))
    current = store.read(store.ENGINE / "engine.json")
    return target(next(iter(runs["workflow_runs"]), {}), current)


def exact(source):
    import hashlib
    from .. import build

    digest = hashlib.sha256()
    for path in build.sources(source):
        digest.update(str(path.relative_to(source)).encode() + b"\0" + hashlib.sha256(path.read_bytes()).digest())
    return digest.hexdigest()


def compile_one(name, source, destination):
    import subprocess
    from .. import build

    for _ in range(build.TIMES):
        task = build.Build("daily-" + name, source, destination)
        while not task.done():
            time.sleep(0.5)
        if task.late:
            raise subprocess.TimeoutExpired(name, build.LIMIT)
        problem = task.finish()
        if problem == build.STOPPED:
            raise RuntimeError(f"Interrupted while building {name}")
        if problem != build.NO_MEMORY:
            break
    return problem


def set_aside(league, job):
    """Pauses the candidate of a build that found no memory too often: it keeps its place in the queue of no
    build and is tried again on the next engine. That is no failed program."""
    from .. import build

    name = job.removeprefix("aoe-league-")
    card = league.cards.get(name)
    if card and build.SHORT.get(name, 0) >= build.TIMES:
        card.setdefault("before_pause", ["new" if card["state"] == "building" else card["state"], card["why"]])
        league.set(card, "paused", build.SET_ASIDE)


def needs_bot(key, card, home):
    # Authors may name any compiled opponent. A proven duplicate can play in a final.
    return key not in ("example", "reference") and (
        card["state"] in ("active", "trial", "paused") or (home / "bot").is_file()
    )


def prepare(live, sha):
    """Run inside a fresh staging directory with the checkout pinned to the nightly."""
    from .. import build, engine, games
    from ..guest import kit
    from ..league import League

    root = store.ROOT
    if not re.fullmatch("[0-9a-f]{40}", sha) or root != live / "daily" / sha or engine.git("rev-parse", "HEAD").strip() != sha:
        raise ValueError("Expected a fresh staging directory at the nightly revision")
    prune(root.parent, root, stages_only=True)
    if root.exists():
        if (root.parent / "switch.json").exists():
            raise RuntimeError("Interrupted switch needs recovery")
        shutil.rmtree(root)
    if store.guest() or store.free_memory() < 4500:
        raise RuntimeError("No build room")
    store.RUN.mkdir(parents=True)
    (root / "maps").symlink_to(live / "maps")
    for name in ("arenas.json", "civilisations.json", "control.json", "heights.json"):
        if name == "arenas.json" or (live / name).is_file():
            shutil.copy(live / name, root / name)
    os.environ["AOE_GEODATA_CACHE"] = str(live / "geodata")
    engine.install(engine.REPOSITORY / "target/release/aoe-harness", live)
    if store.read(store.ENGINE / "engine.json")["changed"]:
        raise ValueError("Uncommitted engine changes")
    kit.game("HEAD", f"AoeWorld commit {sha}")
    if store.read(root / "kit/matched.json") != [(root / "kit/engine.txt").read_text().split()[0], sha]:
        raise ValueError("Unmatched kit")
    if kit.found(kit.frame(root / "preview")):
        raise ValueError("Kit failed public file checks")
    if len(engine.probes()) != 2:
        raise ValueError("Missing new-engine order probes")
    league = League()
    example = store.CANDIDATES / "example"
    shutil.copytree(build.TEMPLATE / "src", example / "src")
    error = compile_one("example", example / "src", example / "bot")
    if error:
        raise ValueError(error)
    for name in ("reference", "example"):
        card = league.cards[name]
        card["orders_hash"], trouble = engine.answers(card)
        if trouble:
            raise ValueError(trouble)
        if name == "example":
            card["source_hash"] = build.digest(example / "src")
        store.save(card)
    spec = league.spec("duel", ["example", "reference"], 0, "trial", minutes=2)
    game = games.Game(spec, league.cards)
    try:
        game.process.wait(timeout=300)
    except BaseException:
        game.kill()
        raise
    row = game.record()
    if not row or row["failed"] or not all(row["realms"]):
        raise ValueError("Nightly smoke game failed")
    answers = {}
    for path in sorted((live / "candidates").glob("*/candidate.json")):
        card = store.read(path)
        key = card["id"]
        if not needs_bot(key, card, path.parent):
            continue
        if key != path.parent.name:
            raise ValueError("Wrong candidate directory")
        source = path.parent / "src"
        bot = store.CANDIDATES / key / "bot"
        if store.guest() or store.free_memory() < 4500:
            raise RuntimeError("No room for candidate build")
        identity = exact(source)
        issue = compile_one(key, source, bot)
        orders, trouble = (None, issue) if issue else engine.answers(card)
        answers[key] = {"source": identity, "orders": orders, "error": trouble}
    store.write(root / "ready.json", answers)


def changes(cards, answers, digest):
    """Only paused programs lose a seat. Their score and previous status survive the next rebuild."""
    from .. import build

    result = {}
    for key, card in cards.items():
        if not needs_bot(key, card, store.CANDIDATES / key):
            continue
        if key not in answers:
            # Handed in after the staging snapshot. The normal single compiler
            # slot rebuilds it after the switch, before it takes a seat.
            result[key] = dict(card, state="new", why="waiting for the new engine",
                               before_pause=card.get("before_pause", [card["state"], card["why"]]))
            continue
        entry = answers[key]
        if entry["source"] != digest(store.CANDIDATES / key / "src"):
            raise ValueError("Changed source during staging")
        saved = card.get("before_pause", [card["state"], card["why"]])
        if entry["error"]:
            why = build.SET_ASIDE if entry["error"] == build.NO_MEMORY else "does not build or play on this engine"
            result[key] = dict(card, state="paused", why=why, before_pause=saved)
        else:
            result[key] = dict(card, state=saved[0], why=saved[1], orders_hash=entry["orders"])
            result[key].pop("before_pause", None)
    if result and not any(card["state"] in ("active", "trial", "new") for card in result.values()):
        raise ValueError("No compatible AI")
    return result


def rejoin(service, card):
    from .. import build

    def finished(orders, trouble):
        card["orders_hash"] = orders
        if trouble:
            service.league.set(card, "paused", "does not build or play on this engine")
        else:
            state, reason = card.pop("before_pause")
            service.league.set(card, state, reason)

    if service.room("build"):
        home = store.CANDIDATES / card["id"]
        service.league.set(card, "building", "being compiled for this engine")
        service.builds.append((build.Build(card["id"], home / "src", home / "bot"),
                               lambda error: finished(None, error) if error else service.look(card, finished)))


def recover(home):
    journal = home / "switch.json"
    job = store.read(journal)
    if not job:
        return
    stage, backup = home / job["stage"], home / job["backup"]
    for path in reversed(job["paths"]):
        old, new, saved = store.ROOT / path, stage / path, backup / path
        if not new.exists() and old.exists() and (saved.exists() or path in job.get("added", [])):
            old.rename(new)
        if saved.exists():
            saved.rename(old)
    journal.unlink()
    shutil.rmtree(backup)


def swap(stage, backup, paths, retire=()):
    """The service pre-start also recovers a handoff interrupted by power loss."""
    home = stage.parent
    journal = home / "switch.json"
    added = [p for p in paths if not (store.ROOT / p).exists()]
    if journal.exists() or not all((stage / p).exists() for p in paths) or any(not p.endswith("/bot") for p in added):
        raise FileNotFoundError("Incomplete installation")
    backup.mkdir()
    store.write(journal, dict(stage=stage.name, backup=backup.name, paths=[*paths, *retire], added=added))
    try:
        for path in paths:
            old, new, saved = store.ROOT / path, stage / path, backup / path
            saved.parent.mkdir(parents=True, exist_ok=True)
            if path not in added:
                old.rename(saved)
            new.rename(old)
        for path in retire:
            saved = backup / path
            saved.parent.mkdir(parents=True, exist_ok=True)
            (store.ROOT / path).rename(saved)
        journal.unlink()
    except BaseException:
        recover(home)
        raise


def prune(home, keep, stages_only=False):
    if not home.exists():
        return
    for folder in home.iterdir():
        if stages_only and folder.name.startswith("before-"):
            continue
        if (folder != keep and re.fullmatch("(before-)?[0-9a-f]{40}", folder.name)
                and folder.is_dir() and not folder.is_symlink() and not (home / "switch.json").exists()):
            shutil.rmtree(folder)


def activate(sha):
    import secrets
    import subprocess
    from .. import finals

    home = store.ROOT / "daily"
    stage = home / sha
    answers = store.read(stage / "ready.json")
    meta = store.read(stage / "engine/engine.json")
    matched = store.read(stage / "kit/matched.json")
    if (answers is None or meta["commit"] != sha or meta["changed"]
            or matched != [(stage / "kit/engine.txt").read_text().split()[0], sha] or latest() != sha or finals.running()):
        raise ValueError("No current matched handoff outside a final")
    ticket = secrets.token_hex(16)
    request, idle = home / "request.json", home / "idle.json"
    unit = "aoe-league.service"
    system = ["systemctl", "--user"]
    pid = int(subprocess.check_output([*system, "show", unit, "-p", "MainPID", "--value"]))
    idle.unlink(missing_ok=True)
    try:
        until = time.monotonic() + 86400
        while store.read(idle) != {"ticket": ticket, "pid": pid}:
            if not pid or time.monotonic() > until:
                raise TimeoutError("League did not drain")
            os.kill(pid, 0)
            store.write(request, {"expires": time.time() + 180, "ticket": ticket})
            time.sleep(10)
        if latest() != sha or finals.running() or store.control()["state"] != "run":
            raise ValueError("Nightly or league changed during the drain")
        if store.read(request)["expires"] <= time.time() + 30:
            raise TimeoutError("Drain lease expired")
        if (int(subprocess.check_output([*system, "show", unit, "-p", "MainPID", "--value"])) != pid
                or store.read(idle) != {"ticket": ticket, "pid": pid}):
            raise RuntimeError("The service restarted")
        subprocess.run([*system, "stop", unit], check=True)
        try:
            paths = ["engine", "kit", "code", "candidates/example", "candidates/reference"]
            cards = changes(store.candidates(), answers, exact)
            for key, card in cards.items():
                base = f"candidates/{key}"
                store.write(stage / base / "candidate.json", card)
                paths.append(base + "/candidate.json")
                if card["state"] != "paused" and not (card["state"] == "new" and "before_pause" in card):
                    paths.append(base + "/bot")
            current = store.read(store.ENGINE / "engine.json")
            since = current.get("round_started", current["installed_at"])
            installed = store.now()
            notes = stage / "engine/PATCHNOTES.md"
            if notes.is_file():
                notes.write_text(notes.read_text().replace(meta["installed_at"], installed, 1))
            store.write(stage / "engine/engine.json", dict(meta, installed_at=installed, round_started=since))
            retire = [f"candidates/{key}/bot" for key, card in cards.items()
                      if card["state"] in ("new", "paused") and (store.CANDIDATES / key / "bot").exists()]
            swap(stage, home / ("before-" + sha), paths, retire)
        finally:
            request.unlink(missing_ok=True)
            subprocess.run([*system, "start", unit], check=True)
        prune(home, home / ("before-" + sha))
    finally:
        request.unlink(missing_ok=True)
        idle.unlink(missing_ok=True)


if __name__ == "__main__":
    import fcntl
    import sys
    from pathlib import Path

    if sys.argv[1:] == ["recover"]:
        recover(store.ROOT / "daily")
    elif sys.argv[1:] == ["latest"]:
        print(latest() or "")
    elif len(sys.argv) == 4 and sys.argv[1] == "prepare":
        prepare(Path(sys.argv[2]).resolve(), sys.argv[3])
    elif len(sys.argv) == 3 and sys.argv[1] == "activate" and re.fullmatch("[0-9a-f]{40}", sys.argv[2]):
        with (store.ROOT / "daily/lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            activate(sys.argv[2])
    else:
        sys.exit("daily latest | prepare LIVE SHA | activate SHA")

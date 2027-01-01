"""The engine a round plays on: one build of the harness, the source it was built from, and a copy
of the league itself, so work in the repository never changes a round that is running."""

import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path

from . import games, store

REPLAY_SECONDS = 600  # for a recorded hour: 7,200 decisions of the 25 ms an AI may compute take three minutes
REPOSITORY = Path(__file__).resolve().parents[2]
READ_BY_BUILDS = [
    "web/interface/menu/units.js",
    "web/interface/menu/roster/animals.js",
    "web/interface/menu/buildings.js",
    "web/interface/menu/classes.js",
    "web/interface/hierarchy/titles.js",
]


def git(*words):
    return subprocess.run(["git", "-C", str(REPOSITORY), *words], capture_output=True, text=True, check=True).stdout


def install(binary, live=None):
    """Copies the harness at `binary`, its source, the crates it needs and the league."""
    from .history import patches

    revision = git("rev-parse", "HEAD").strip()
    # A direct install leaves compiled candidates in place. Daily staging
    # builds them again in a separate directory before switching engines.
    replaced = ("example", "reference")
    if any(bot.is_file() and bot.parent.name not in replaced for bot in store.CANDIDATES.glob("*/bot")):
        installed = store.read(store.ENGINE / "engine.json", {})
        digest = hashlib.sha256(Path(binary).read_bytes()).hexdigest()
        if installed.get("commit") != revision or installed.get("harness_sha256") != digest:
            raise SystemExit("Compiled AIs belong to another engine. For the next green scheduled nightly, "
                             "follow ai/league/worlds/daily.md to run league.worlds.daily prepare LIVE SHA "
                             "and league.worlds.daily activate SHA.")
    history = patches.reviewed(live or store.ROOT, revision)
    engine = store.ENGINE
    engine.mkdir(parents=True, exist_ok=True)
    # The installed league runs outside the checkout, including after a reboot.
    # Fetch once, before the offline games. A failed download leaves playable games.
    cache = (store.ROOT / "geodata").resolve()
    cache.mkdir(exist_ok=True)
    source = Path(os.environ.get("AOE_GEODATA_CACHE") or REPOSITORY / ".cache/geodata")
    extracts = ("cities15000.txt", "admin1CodesASCII.txt", "admin2Codes.txt")
    for name in extracts:
        if (source / name).is_file() and not (cache / name).exists():
            try:
                (cache / name).hardlink_to(source / name)
            except OSError:
                break  # a different filesystem: let the worker fetch what is missing
    if not all((cache / name).is_file() for name in extracts):
        if not shutil.which("make") or subprocess.run(["make", "geodata-cities", f"AOE_GEODATA_CACHE={cache}"], cwd=REPOSITORY).returncode:
            print("GeoNames download failed. Missing names will be invented.")
    fresh = engine / "src.new"
    shutil.rmtree(fresh, ignore_errors=True)
    files = git("ls-files", "--cached", "--others", "--exclude-standard", "crates", "docs", "Cargo.toml", "Cargo.lock", "LICENSE",
                "gates/benchmark/civilisations.blake3", *READ_BY_BUILDS)
    for name in files.splitlines():
        if (REPOSITORY / name).is_file():
            (fresh / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(REPOSITORY / name, fresh / name)
    shutil.rmtree(engine / "src", ignore_errors=True)
    fresh.rename(engine / "src")
    shutil.copy(engine / "src" / "Cargo.lock", engine / "bot.lock")
    shutil.copy(binary, engine / "aoe-harness.new")
    (engine / "aoe-harness.new").rename(engine / "aoe-harness")
    # Explicit study rosters can be deployed independently of a ranked round.
    study = engine / "study-harness"
    study.unlink(missing_ok=True)
    study.hardlink_to(engine / "aoe-harness")
    if games.CIVILISATIONS.is_file():
        fresh_trees = engine / "src" / "study-trees.new"
        with fresh_trees.open("w") as out:
            subprocess.run([study, "ai-games", "--study-trees", games.CIVILISATIONS], stdout=out, check=True)
        fresh_trees.replace(engine / "src" / "study-trees.json")
    registry = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir").strip()) / "aoe-cargo" / "registry"
    shutil.copytree(registry, engine / "cargo" / "registry", dirs_exist_ok=True, symlinks=True)
    # Made with the engine before.
    shutil.rmtree(engine / "probes", ignore_errors=True)
    for name in replaced:
        shutil.rmtree(store.CANDIDATES / name, ignore_errors=True)
    shutil.copytree(REPOSITORY / "ai" / "league", store.ROOT / "code" / "league", dirs_exist_ok=True)
    digest = hashlib.sha256((engine / "aoe-harness").read_bytes()).hexdigest()
    about = {"commit": git("rev-parse", "HEAD").strip(), "changed": bool(git("status", "--porcelain").strip()),
             "harness_sha256": digest, "installed_at": store.now()}
    (engine / "PATCHNOTES.md").write_text(patches.installed(history, about))
    store.write(engine / "engine.json", about)
    print(json.dumps(about, indent=1))


def probes():
    """The fixed recorded games, recorded now when there are none."""
    found = sorted((store.ENGINE / "probes").glob("*.bin"))
    if not found:
        for arena in store.read(store.ROOT / "arenas.json")["duel"][:2]:
            record(arena)
        found = sorted((store.ENGINE / "probes").glob("*.bin"))
    return found


def record(arena, minutes=60):
    """Records what a seat of the old AI receives in one duel, as a fixed test of orders. An hour of it:
    in ten minutes an AI with a better second half gave the same orders as its parent and was thrown out."""
    probes = store.ENGINE / "probes"
    probes.mkdir(parents=True, exist_ok=True)
    target = probes / f"{arena['name'].replace(' ', '-')}.bin"
    home = store.RUN / "probe"
    home.mkdir(parents=True, exist_ok=True)
    harness = str(store.ENGINE / "aoe-harness")
    fresh = target.with_suffix(".new")
    taped = ["sh", "-c", f"tee '{fresh}' | '{harness}' ai-seat"]
    store.write(home / "seats.json", [{"command": taped}, {"command": [harness, "ai-seat"]}])
    subprocess.run(
        [harness, "ai-games", "--games", "1", "--seats", "2", "--seed", "7", "--workers", "1",
         "--source-package", str(store.MAPS / f"{arena['package']}.json"),
         "--cut", ",".join(map(str, arena["cut"])), "--ticks", str(minutes * 60 * games.TICK_HZ),
         "--programs", str(home / "seats.json"), "--out", str(home / "game.json")], check=True,
        env={**os.environ, "AOE_CIVILISATIONS": "0"})  # fixed orders for the program check, not a game that counts
    fresh.rename(target)
    print(f"{target}: {target.stat().st_size >> 10} KB")


def answers(card):
    """(one hash of the orders the program gives on the fixed recorded games, `None`), or (`None`, what went wrong). The
    same orders on all of them and the same program make it a duplicate (build.same). The recordings answer nothing back, so they fit any AI."""
    total = hashlib.sha256()
    command = games.seat(card)["command"]
    command = [w for i, w in enumerate(command) if not (w == "--proc" or command[i - 1] == "--proc")]
    for file in probes():
        with open(file, "rb") as stream:
            try:
                done = subprocess.run(command, stdin=stream, capture_output=True, timeout=REPLAY_SECONDS)
            except subprocess.TimeoutExpired:
                return None, "too slow: ten minutes for one recorded game"
        if done.returncode != 0:
            return None, done.stderr[-500:].decode(errors="replace")
        total.update(done.stdout)
    return total.hexdigest(), None

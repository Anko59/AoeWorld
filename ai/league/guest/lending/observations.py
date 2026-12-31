"""Only the issued main-branch workflow supplies observations. No guest returns."""
import base64
import gzip
import io
import json
import math
import re
import zipfile

from ... import games, store
from . import worker

MOMENTS = (6000, 18000, 30000)


def samples(data, names):
    if data is None:
        return {}
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        by_game = {}
        for item in archive.infolist():
            name = item.filename.removesuffix(".json")
            if (item.filename != name + ".json" or name not in names or name in by_game
                    or not 0 < item.file_size <= 1024 * 1024):
                raise ValueError("Unexpected observation in artifact")
            by_game[name] = json.loads(archive.read(item))
        return by_game


def attach(row, sample, spec, revision, result, digest):
    worker.check_draw(spec, revision)
    tick = result["ended_at_tick"]
    if (sample["id"] != spec["id"] or sample["engine"] != revision or sample["map"] != spec["arena"]["name"]
            or sample["size"] != len(spec["seats"]) or sample["ais"] != spec["seats"]
            or sample["ticks"] != tick or sample["game_minutes"] != tick / games.TICK_HZ / 60 or sample["result"] != digest):
        raise ValueError("Observation does not match the ranked game")
    numbers = {key: sample[key] for key in ("rows", "reference", "phase_us")}
    for values in numbers.values():
        if not values or len(values) > 1024 or any(
                not re.fullmatch(r"[a-z0-9_.]{1,120}", key) or type(n) not in (int, float)
                or not math.isfinite(n) or not 0 <= n < 2**64 for key, n in values.items()):
            raise ValueError("Invalid counters")
    row["stages"] = {t: sample["scenes"][str(t)] for t in MOMENTS if t <= tick and str(t) in sample["scenes"]}
    row["observation"] = dict(numbers, ticks=tick, engine=revision, id=spec["id"], map=spec["arena"]["name"],
                              ais=spec["seats"], size=len(spec["seats"]), game_minutes=sample["game_minutes"])


def keep(row, spec):
    """Only after the group's replay has matched. Store bounded lists away from scores."""
    stages = row.pop("stages", {})
    if counters := row.pop("observation", None):
        store.append("observations.jsonl", counters)
    if not stages:
        return
    folder = store.ROOT / "ranked-scenes"
    folder.mkdir(exist_ok=True)
    name = spec["id"]
    if not re.fullmatch(r"lend-[a-f0-9]{16}-[0-9]+-[0-9]+", name):
        raise ValueError("Invalid scene id")
    saved = []
    for tick, encoded in stages.items():
        with gzip.GzipFile(fileobj=io.BytesIO(base64.b64decode(encoded, validate=True))) as compressed:
            data = compressed.read((8 << 20) + 1)
        if len(data) > 8 << 20:
            raise ValueError("Oversized scene")
        stage = json.loads(data)
        if stage["tick"] != tick or set(stage) != {"version", "tick", "resources", "players", "buildings", "units", "civilisations"}:
            raise ValueError("Invalid stage list")
        saved.append(stage)
    arena = spec["arena"]
    document = dict(id=name, package=arena["package"], cut=arena["cut"], engine=row["engine"], stages=saved)
    temp = folder / (name + ".new")
    data = json.dumps(document, allow_nan=False, separators=(",", ":")).encode()
    temp.write_bytes(gzip.compress(data, compresslevel=1, mtime=0))
    temp.replace(folder / (name + ".json.gz"))
    for old in recent()[50:]:
        old.unlink(missing_ok=True)


def recent():
    return sorted((store.ROOT / "ranked-scenes").glob("lend-*.json.gz"), key=lambda p: p.stat().st_mtime_ns, reverse=True)


def publish(folder, arenas):
    """One recent game per public cut. Never look in the host's saves or recordings."""
    public = {(a["package"], tuple(a["cut"])) for rows in arenas.values() for a in rows if not a.get("save")}
    sent = set()
    for path in recent():
        data = path.read_bytes()
        game = json.loads(gzip.decompress(data))
        key = (game["package"], tuple(game["cut"]))
        if key not in public or key in sent:
            continue
        dest = folder / "scenes"
        dest.mkdir(exist_ok=True)
        (dest / path.name).write_bytes(data)
        sent.add(key)
        if len(sent) >= 6:
            break

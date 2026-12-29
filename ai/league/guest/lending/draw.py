"""Draw from the published AI kit only. Run after checkout, without any league credentials."""
import gzip
import hashlib
import json
import random
import re
import sys
import tarfile
from pathlib import Path


def draw(kit, out, seed):
    pool = sorted((kit / "scenes").glob("lend-*.json.gz"))
    if not pool:
        return
    rng = random.Random(seed)
    source = rng.choice(pool)
    with gzip.open(source, "rb") as stream:
        game = json.loads(stream.read((24 << 20) + 1))
    package, cut = game["package"], game["cut"]
    arenas = json.loads((kit / "arenas.json").read_text())
    if (not re.fullmatch(r"lend-[a-f0-9]{16}-[0-9]+-[0-9]+", game["id"])
            or source.name != game["id"] + ".json.gz" or not re.fullmatch("[a-f0-9]{64}", package)
            or not re.fullmatch("[a-f0-9]{40}", game["engine"])
            or not any(a["package"] == package and a["cut"] == cut and not a.get("save")
                       for rows in arenas.values() for a in rows)):
        raise ValueError("Not a public ranked arena")
    x, y, w, h = cut
    area = dict(min=dict(x=x, y=y), max=dict(x=x + w, y=y + h))
    stage = rng.choice(game["stages"])
    name = {6000: "early", 18000: "middle", 30000: "late"}[stage["tick"]]
    stored = dict(ai_game=True, place=game["id"], package_hash=package, commit=game["engine"],
                  cut=area, stage=name, tick=stage["tick"], list=stage)
    maps = out / "map"
    maps.mkdir(parents=True, exist_ok=True)
    # Do not let an archive change the nightly map or write outside this package.
    if not (maps / (package + ".json")).exists():
        with tarfile.open(kit / f"maps/{package[:12]}.tar.xz") as archive:
            for entry in archive:
                if entry.isdir():
                    continue
                path = Path(entry.name)
                if (not entry.isfile() or ".." in path.parts or path.is_absolute()
                        or not (entry.name == package + ".json" or entry.name.startswith(
                            ("pages/" + package + "/", "navigation/" + package + "-")))):
                    raise ValueError("Unexpected kit map entry")
                target = maps / path
                target.parent.mkdir(parents=True, exist_ok=True)
                with target.open("xb") as dest:
                    dest.write(archive.extractfile(entry).read())
    folder = out / "ranked"
    folder.mkdir(exist_ok=True)
    data = json.dumps(stored, separators=(",", ":"), allow_nan=False).encode()
    (folder / (name + ".json")).write_bytes(data)
    print("Ranked scene", game["id"], game["engine"], stage["tick"], hashlib.sha256(data).hexdigest(),
          file=sys.stderr)
    return dict(stage=name, package=package, seats=len(stage["players"]))


if __name__ == "__main__":
    result = draw(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]))
    for key, value in (result or {}).items():
        print(f"{key}={value}")

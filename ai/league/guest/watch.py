"""What runs in the container of `./tool watch`: the game's own server, playing one recorded game again for a browser on this
computer. It is a container of its own, because a page needs a port and the programs of other people must have none: no AI
runs here, their orders are in the recording. The game's pictures come from a folder of the guest, which is only read."""

import gzip
import json
import os
import shutil
import subprocess
import sys
import tarfile
import time
import urllib.request
from pathlib import Path

PORT = 8377  # as in `tool`
KIT, GAME, HERE = Path("/kit"), Path("/game"), Path("/league/watch")  # HERE has the server, its page, and the guest's art as `local-assets`
CATALOGUE = Path("/civilisations.json")  # the guest's private file, mounted by `tool` when there is one


def unpacked(source, target):
    """A copy of the recording that the server can read and write beside."""
    shutil.copytree(source, target)
    if (packed := target / "orders.jsonl.gz").exists():
        with gzip.open(packed) as orders, open(target / "orders.jsonl", "wb") as out:
            shutil.copyfileobj(orders, out)
        packed.unlink()
    return target


def maps(source, target):
    target.mkdir()
    for pack in source.glob("*.tar.xz"):
        with tarfile.open(pack) as packed:
            packed.extractall(target, [m for m in packed if m.isfile() and not m.name.startswith("/") and ".." not in m.name])
    return target


def pack(packs):
    """The art to start from: the pack that brings the other ones along; `None` without any."""
    whole = [p for p in sorted(packs.glob("*")) if (p / "manifest.json").exists() and (p / "buildings" / "manifest.json").exists()]
    return next((p for p in whole if (p / "civilisations" / "manifest.json").exists()), whole[0] if whole else None)


def beside(here, catalogue, tmp):
    """The folder the server runs in. A recording names its civilisations without their rules, which the server reads from
    `local-assets`, beside the art; neither mount can be written, so both are linked into a folder of the container's own."""
    if not catalogue.exists():
        return here
    home = tmp / "run"
    (home / "local-assets").mkdir(parents=True)
    (home / "web").symlink_to(here / "web")
    for one in (here / "local-assets").glob("*"):
        if one.name != "civilisations.json":
            (home / "local-assets" / one.name).symlink_to(one)
    (home / "local-assets" / "civilisations.json").symlink_to(catalogue)
    return home


def page(game):
    """The address that shows the whole of the played part of the map."""
    with open(game / "orders.jsonl") as orders:
        cut = json.loads(orders.readline())["header"].get("cut")
    if not cut:
        return "/?play=1&spectate=1&renderer=webgl2"
    wide, high = (cut["max"][side] - cut["min"][side] for side in "xy")
    return f"/?play=1&spectate=1&renderer=webgl2#x={wide // 2}&y={high // 2}&zoom={min(1280 / 64, 660 / 32) / (wide + high):.4f}"


def main(tmp=Path("/tmp")):
    game = unpacked(GAME, tmp / "game")
    settings = {"AOE_BIND": f"0.0.0.0:{PORT}", "AOE_SCENARIO": "smoke", "AOE_WATCH_GAME": str(game), "AOE_MAP_PACKAGE_DIRECTORY": str(maps(KIT / "maps", tmp / "maps"))}
    if art := pack(HERE / "local-assets" / "packs"):
        settings["AOE_ASSET_PACK"] = f"local-assets/packs/{art.name}"
    server = subprocess.Popen([str(HERE / "aoe-server")], cwd=beside(HERE, CATALOGUE, tmp), env={**os.environ, **settings})
    while server.poll() is None:
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{PORT}/spectate", timeout=5):
                break
        except OSError:
            time.sleep(0.5)
    if server.poll() is None:
        print("ART", "yes" if art else "no", flush=True)
        print("PAGE", page(game), flush=True)
    sys.exit(server.wait())


if __name__ == "__main__":
    main()

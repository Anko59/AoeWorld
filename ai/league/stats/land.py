"""The land of a tournament map drawn small, from the water pages of its package: a row of text a
line, `1` for water. Heights and everything else of the package stay where they are."""

import json
import os

from .. import store

SIZE = 60  # cells a side


def name(arena):
    return "-".join([str(arena.get("package"))[:8], *(str(n) for n in arena.get("cut", []))])


def draw(package, cut, maps=None):
    """`None` when the map carries no water field."""
    maps = maps or store.MAPS
    meta = store.read(maps / f"{package}.json", {})
    levels = (meta.get("environment", {}).get("water") or {}).get("levels")
    if not levels:
        return None
    axis, tiles = levels[0]["samples_per_axis"], meta["estimate"]["tiles_per_side"]
    pages = {}

    def wet(x, y):
        key = (x // 64, y // 64)
        if key not in pages:
            page = json.loads((maps / "pages" / package / "water" / f"0-{key[0]}-{key[1]}.json").read_text())
            pages[key] = page
        page = pages[key]
        at = (y % 64) * page["width"] + x % 64
        return page["ocean_coverage_percent"][at] + page["inland_coverage_percent"][at] >= 50

    left, top, width, height = cut
    return ["".join("1" if wet(min(axis - 1, int((left + (i + 0.5) * width / SIZE) * axis / tiles)),
                                min(axis - 1, int((top + (j + 0.5) * height / SIZE) * axis / tiles))) else "0"
                    for i in range(SIZE)) for j in range(SIZE)]


def keep(folder, arena):
    """Draws a map once. A map that cannot be drawn is left out."""
    path = folder / f"{name(arena)}.json"
    if path.exists() or not arena.get("cut") or not arena.get("package"):
        return
    try:
        rows = draw(arena["package"], arena["cut"])
    except (OSError, KeyError, ValueError, IndexError):
        return
    if rows:
        folder.mkdir(parents=True, exist_ok=True)
        fresh = path.with_name(path.name + ".new")
        fresh.write_text(json.dumps({"name": arena["name"], "cut": arena["cut"], "water": rows}))
        os.replace(fresh, path)

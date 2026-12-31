"""The real names of the units only a civilisation brings. A game recorded before the engine named
them says `NativeUnit199` or `ImportedLand124`: the same slots as `civilisations/imported/slots.rs`
gives them, in the private catalogue on this machine. Only names leave it, and only of units seen."""

import json
import re
from functools import cache
from pathlib import Path

from .. import store

LAND, NAVAL = 320, 24  # imported slots, after the roster's own kinds
NOT_OFFERED = {2148, 2149}  # ships with no service here
DOCKS = {45, 1189, 2119, 2172}
OLD = re.compile(r"(NativeUnit|ImportedLand|ImportedNaval)(\d+)")
# Officers renamed on 29 December: a game from before shows it by its `General`.
OFFICERS = {"Captain": "Admiral", "Admiral": "HighAdmiral"}


def key(name):
    """`Man-at-Arms` as `ManAtArms`, as the engine names a kind."""
    return "".join(word[:1].upper() + word[1:] for word in re.split(r"(?:(?!')[\W_])+", name.replace("’", "'"))).replace("'", "")


def roster():
    """The public unit table: the engine's copy, or the repository's."""
    for root in (store.ENGINE / "src", Path(__file__).parents[3]):
        if (path := root / "web/interface/menu/units.js").exists():
            return json.loads(path.read_text().split("export default ")[1].rstrip().rstrip(";"))
    return []


def units():
    """The keys of the roster's own units."""
    return frozenset(row[1] for row in roster())


@cache
def catalogue(path):
    """({civilisation: era}, {era: {slot kind: name}}, kinds of the roster) or nothing without the file."""
    data, rows = store.read(path), roster()
    if not data or not rows:
        return {}, {}, 0
    own = {row[4] for row in rows if row[4] is not None}
    eras, found = {}, {}
    for civ in data["civilisations"]:
        eras[civ["name"]] = civ["era"]
        units = found.setdefault(civ["era"], {})
        for node in civ["tree"]:
            if node["available"] and node["kind"] == "unit" and node["id"] not in own | NOT_OFFERED:
                row = civ["objects"][str(node["id"])]
                naval = row["unit_class"] in (2, 20, 21, 22) or node.get("building") in DOCKS or any(
                    place["building"] in DOCKS for place in row["locations"])
                unit = units.setdefault(node["id"], [node["name"], False])
                unit[1] |= naval
    slots = {}
    for era, units in found.items():
        named = slots[era] = {}
        counts = [0, 0]
        for ident in sorted(units):
            name, naval = units[ident]
            named[(naval, counts[naval])] = key(name)
            counts[naval] += 1
    return eras, slots, len(rows)


def namer(civilisations, seen, path=None):
    """A function from an old kind to its name, for one game whose censuses hold the kinds `seen`;
    any other word stays as it is. A game without a King is from the engine that had one kind of
    the roster less, so its `NativeUnit` numbers begin one lower."""
    eras, slots, built_in = catalogue(path or store.ROOT / "civilisations.json")
    named = slots.get(next((eras[c] for c in civilisations if c in eras), None), {})
    built_in -= "King" not in seen
    officers = OFFICERS if "General" in seen else {}

    def name(kind):
        if kind == "General":
            return "Captain"
        found = OLD.fullmatch(kind)
        if not found:
            return officers.get(kind, kind)
        sort, number = found[1], int(found[2])
        if sort == "NativeUnit":
            number -= built_in
            sort, number = ("ImportedNaval", number - LAND) if number >= LAND else ("ImportedLand", number)
        return named.get((sort == "ImportedNaval", number), kind)

    return name


def old(kind):
    return OLD.fullmatch(kind) is not None


def navy(path=None):
    """The names of the civilisations' own ships."""
    return frozenset(name for named in catalogue(path or store.ROOT / "civilisations.json")[1].values()
                     for (naval, _), name in named.items() if naval)

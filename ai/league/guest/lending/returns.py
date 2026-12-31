"""Reconstruct scores from finished main runs, accepting only locally published inputs."""
import re
import sys
import zipfile
from . import archive, automatic, plan, ranked
from ... import store


def directory():
    return store.ROOT / "lending" / "actions"


def rejected():
    names = []
    for path in directory().glob("*.lane[0-5]"):
        receipt = store.read(path, {})
        issued = store.read(path.with_suffix(".issued")) if receipt.get("bug") else None
        if issued:
            names.extend(ranked.assigned(issued, issued["engine"], issued["batch"], issued["pilot"], int(path.suffix[-1])))
    return sorted(names)


def remember(folder, commit):
    data = store.read(folder / "automatic.json")
    if data:
        store.write(directory() / (commit + ".public"), dict(data=data, arenas=store.read(folder / "arenas.json")))


def checked(run, decision, published):
    if not archive.trusted(run) or not published:
        raise ValueError("Unrecognised run or kit")
    data = published["data"]
    if not data.get("catalogue") or data["catalogue"] != plan.catalogue():
        raise ValueError("Other civilisations than here")
    identity = [data["engine"], data["revision"], data["round"]]
    if identity != plan.identity() or decision["data"] != data or decision["arenas"] != published["arenas"]:
        raise ValueError("Different kit or round")
    batch = f"{int(run['id']):016x}"
    if decision["batch"] != batch or decision["engine"] != identity[0] or decision["revision"] != identity[1]:
        raise ValueError("Different batch or engine")
    # Do not let an artifact supply a private map, a path, extra arguments, or
    # a different program. Rebuild every spec with our copy of the kit.
    rows = automatic.combine(data["scores"], decision["history"])
    expected = automatic.decide(data, rows, published["arenas"], batch)
    if list(decision["games"]) != list(expected["games"]) or decision["games"] != expected["games"]:
        raise ValueError("Not the public draw")
    lanes = decision["lanes"]
    if type(lanes) is not int or not 0 <= lanes <= min(len(expected["games"]), automatic.LANES):
        raise ValueError("Invalid lane count")
    return dict(expected, identity=identity, lanes=lanes, pilot=False, run=run["id"], commit=run["head_sha"])


def collect():
    folder = directory()
    if not any(folder.glob("*.public")):
        return
    cursor = folder / "collected.json"
    visited = set(store.read(cursor, []))
    for run in archive.recent():
        number = int(run["id"])
        if number in visited:
            break
        try:
            receive(run, number, folder)
        except (ValueError, KeyError, TypeError, IndexError, ArithmeticError, zipfile.BadZipFile) as error:
            print(f"Skipping stale or invalid ranked run {number}: {error}", file=sys.stderr)
        visited.add(number)
    store.write(cursor, sorted(visited)[-100:])


def receive(run, number, folder):
    files = archive.artifacts(run)
    if "decision" not in files:
        return
    decision = archive.read(files["decision"], "decision.json")
    if "lanes" not in decision:
        return  # a run that played nothing
    sha = decision["kit"]
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise ValueError("Bad revision")
    issued = store.read(folder / (sha + ".public"))
    if issued:
        checked_draw = checked(run, decision, issued)
        if checked_draw["lanes"]:
            path = folder / (checked_draw["batch"] + ".issued")
            if not path.exists():
                store.write(path, checked_draw)
        # Update the page with the evidence at the end of this run.
        latest = store.read(folder / "progress.json", {})
        if number > latest.get("run", 0):
            rows = automatic.combine(issued["data"]["scores"], decision["history"], archive.score_rows(decision, files))
            after = automatic.decide(issued["data"], rows, issued["arenas"], checked_draw["batch"])
            store.write(folder / "progress.json", dict(run=number, identity=plan.identity(), text=archive.status(after)))


if __name__ == "__main__":
    collect()

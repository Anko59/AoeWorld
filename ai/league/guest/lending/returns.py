"""Reconstruct scores from finished main runs, accepting only locally published inputs."""
import base64
import functools
import json
import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path
from . import archive, plan, ranked, worker
from ... import store

DRAWS = ("ai/league/pick.py", "ai/league/guest/lending/automatic.py")
DRAW = """import json, sys
sys.path.insert(0, sys.argv[1])
import automatic
data, groups, arenas, batch = json.load(sys.stdin)
json.dump([automatic.decide(data, automatic.combine(*groups), arenas, batch), automatic.LANES], sys.stdout)
"""


@functools.cache
def sources(commit):
    """The files that draw the games as they were at `commit`. Only a commit that `dev` holds is run here."""
    if not re.fullmatch("[0-9a-f]{40}", commit):
        raise ValueError("Bad commit of the run")
    compared = worker.api(f"repos/{archive.HOME}/compare/{commit}...{archive.BRANCH}?per_page=1")
    if not compared or compared["status"] not in ("ahead", "identical"):
        raise ValueError("The run's commit is not on dev")
    texts = []
    for path in DRAWS:
        found = worker.api(f"repos/{archive.HOME}/contents/{path}?ref={commit}")
        if not found:
            raise ValueError(f"The run's commit has no {path}")
        texts.append(base64.b64decode(found["content"]))
    return tuple(texts)


def draw(commit, data, groups, arenas, batch):
    """The draw of the code at `commit`, and its most lanes: in a process of its own, beside the installed code."""
    with tempfile.TemporaryDirectory() as folder:
        for path, text in zip(DRAWS, sources(commit)):
            (Path(folder) / Path(path).name).write_bytes(text)
        try:
            done = subprocess.run([sys.executable, "-I", "-B", "-c", DRAW, folder], input=json.dumps([data, groups, arenas, batch]),
                                  capture_output=True, text=True, check=True, timeout=600, env={})
        except subprocess.CalledProcessError as error:
            if error.returncode < 0 or "MemoryError" in error.stderr:  # this machine's trouble: tried again
                raise RuntimeError(f"The draw was stopped ({error.returncode}): {error.stderr[-300:]}") from error
            raise ValueError(f"The run's code draws nothing: {error.stderr[-300:]}") from error
    return json.loads(done.stdout)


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
    expected, most = draw(run["head_sha"], data, [data["scores"], decision["history"]], published["arenas"], batch)
    if list(decision["games"]) != list(expected["games"]) or decision["games"] != expected["games"]:
        raise ValueError("Not the public draw")
    lanes = decision["lanes"]
    if type(lanes) is not int or not 0 <= lanes <= min(len(expected["games"]), most):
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
            groups = [issued["data"]["scores"], decision["history"], list(archive.score_rows(decision, files))]
            after, _ = draw(run["head_sha"], issued["data"], groups, issued["arenas"], checked_draw["batch"])
            store.write(folder / "progress.json", dict(run=number, identity=plan.identity(), text=archive.status(after)))


if __name__ == "__main__":
    collect()

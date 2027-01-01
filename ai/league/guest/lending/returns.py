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
CONFINE = Path(__file__).parents[1]  # the installed `confine.py`, never the run's commit's
LIMIT = 600  # seconds for one draw
TIMES = 3  # failed attempts before setting the run aside
UNCONFINED = "unconfined: "
# The child shuts itself in before it loads a line of the run's commit: the system's libraries and its own two files
# to read, nothing to write, no socket. Its input and its answer are pipes.
DRAW = """import collections, json, math, operator, random, sys
sys.path.insert(0, sys.argv[2])
try:
    import confine
    confine.confine(sys.argv[1], confine.READ | confine.READ_DIRECTORY)
    confine.restrict_draw()
except (ImportError, OSError, SystemExit) as error:
    sys.exit("unconfined: " + str(error))
sys.path[0] = sys.argv[1]
import automatic
data, groups, arenas, batch = json.load(sys.stdin)
json.dump([automatic.decide(data, automatic.combine(*groups), arenas, batch), automatic.LANES], sys.stdout)
"""


class Failed(Exception):
    """The run's draw did not come to an answer; the message is how."""


class Unconfined(Exception):
    """This computer cannot shut the draw in, so it does not run."""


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
            done = subprocess.run([sys.executable, "-I", "-B", "-c", DRAW, folder, str(CONFINE)], env={},
                                  input=json.dumps([data, groups, arenas, batch]), capture_output=True, text=True, timeout=LIMIT)
        except subprocess.TimeoutExpired as error:
            raise Failed(f"took over {LIMIT} s") from error
    if done.returncode:
        said = done.stderr.strip().splitlines()[-1:]
        if said and said[0].startswith(UNCONFINED):
            raise Unconfined(said[0])
        how = f"was killed by signal {-done.returncode}" if done.returncode < 0 else f"ended with {done.returncode}"
        raise Failed(f"{how}: {said[0][-300:]}" if said else how)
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


def checked(run, decision, published, wave=1):
    if not archive.collecting(run) or not published:
        raise ValueError("Unrecognised run or kit")
    data = published["data"]
    if not data.get("catalogue") or data["catalogue"] != plan.catalogue():
        raise ValueError("Other civilisations than here")
    identity = [data["engine"], data["revision"], data["round"]]
    if identity != plan.identity() or decision["data"] != data or decision["arenas"] != published["arenas"]:
        raise ValueError("Different kit or round")
    batch = archive.batch_id(int(run["id"]), wave)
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
    return dict(expected, identity=identity, lanes=lanes, pilot=False, wave=wave, run=run["id"], commit=run["head_sha"])


def collect():
    folder = directory()
    if not any(folder.glob("*.public")):
        return
    cursor, waiting = folder / "collected.json", folder / "failed.json"
    visited, failed = set(store.read(cursor, [])), store.read(waiting, {})
    pending = {key: entry["run"] for key, entry in failed.items()}
    active = None
    for run in archive.recent():
        number = int(run["id"])
        if number in visited:
            break
        files = archive.artifacts(run)
        waves = archive.waves(files)
        if run.get("status") == "in_progress" and waves:
            active = archive.batch_id(number, waves[-1])
        for wave in waves:
            key = archive.batch_id(number, wave)
            if not (folder / (key + ".received")).exists():
                pending[key] = dict(run, wave=wave, latest=wave == waves[-1], files=archive.wave_files(files, wave))
        if run.get("status") != "in_progress":
            visited.add(number)
    # The publisher can group hand-ins without a second GitHub request.
    store.write(folder / "active-wave.json", active)
    for key, run in pending.items():
        number = int(run["id"])
        before = failed.pop(key, {})
        try:
            if receive(run, number, folder) is False:
                continue  # the games of this wave are still running
        except Unconfined as error:
            print(f"No ranked run is drawn again here, {error}", file=sys.stderr)
            return
        except Failed as error:
            count = before.get("count", 0) + 1
            if count < TIMES:
                failed[key] = dict(run=run, count=count)
                continue
            print(f"Setting ranked batch {key} aside after {TIMES} failures, last draw {error}", file=sys.stderr)
        except (ValueError, KeyError, TypeError, IndexError, ArithmeticError, zipfile.BadZipFile) as error:
            print(f"Skipping stale or invalid ranked batch {key}: {error}", file=sys.stderr)
        (folder / (key + ".received")).touch()
    store.write(waiting, failed)
    store.write(cursor, sorted(visited)[-100:])


def receive(run, number, folder):
    wave, files = run["wave"], run["files"]
    decision = archive.read(files["decision"], "decision.json")
    if "lanes" not in decision:
        return
    # A later draw proves even a partially failed wave is finished.
    if run["status"] == "in_progress" and run["latest"]:
        if any(f"scores-{lane}" not in files or f"ranked-{lane}" not in files for lane in range(decision["lanes"])):
            return False
    sha = decision["kit"]
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise ValueError("Bad revision")
    issued = store.read(folder / (sha + ".public"))
    if issued:
        checked_draw = checked(run, decision, issued, wave)
        if checked_draw["lanes"]:
            path = folder / (checked_draw["batch"] + ".issued")
            if not path.exists():
                store.write(path, checked_draw)
        # Update the page with the evidence at the end of this wave.
        latest = store.read(folder / "progress.json", {})
        if (number, wave) > (latest.get("run", 0), latest.get("wave", 0)):
            groups = [issued["data"]["scores"], decision["history"], list(archive.score_rows(decision, files))]
            after, _ = draw(run["head_sha"], issued["data"], groups, issued["arenas"], checked_draw["batch"])
            store.write(folder / "progress.json", dict(run=number, wave=wave, identity=plan.identity(), text=archive.status(after)))


if __name__ == "__main__":
    collect()

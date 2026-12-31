"""Morning import. Read only the completed score artifact of the dev workflow, never a branch trial."""

import gzip
import io
import json
import re
import subprocess
import sys
import zipfile

from .. import games, store
from .field import compare, standings

REPO = "Anko59/AoeWorld"
SEATS = 99
TICKS = 216_000


def gh(*args):
    return subprocess.run(["gh", *args], stdout=subprocess.PIPE, check=True, timeout=180).stdout


def sheet(run):
    path = f"repos/{REPO}/actions/runs/{run}/artifacts"
    found = [a for a in json.loads(gh("api", path))["artifacts"] if a["name"] == "nightly-league" and not a["expired"]]
    if not found:
        return None
    artifact, = found
    data = gh("api", f"repos/{REPO}/actions/artifacts/{int(artifact['id'])}/zip")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        file, = archive.infolist()
        if file.filename != "result.json" or file.file_size > 128 << 20:
            raise ValueError("unexpected night artifact")
        return json.loads(archive.read(file))


def validate(run, line, cards):
    field, result, programs = line["field"], line["result"], line["programs"]
    if (line["run"] != run["databaseId"] or line["engine"] != run["headSha"]
            or not all(re.fullmatch("[0-9a-f]{40}", line[key]) for key in ("engine", "kit"))):
        raise ValueError("night engine or source differs from its run")
    if len(field) != SEATS or len(programs["civilisations"]) != SEATS or len(programs["waste"]) != SEATS:
        raise ValueError("wrong night field")
    if not all(programs["civilisations"]):
        raise ValueError("a night played without civilisations does not count")
    for entry in field:
        maintained = entry["source"] == "maintained"
        if (entry["id"] not in cards or entry["id"] == "example" or entry["source"] not in ("maintained", "leader", "few games")
                or entry["version"] != line["engine" if maintained else "kit"]):
            raise ValueError("unknown night program or version")
    players = list(range(1, SEATS + 1))
    if [seat["player"] for seat in programs["seats"]] != players or any(
            [seat["player"] for seat in sample["seats"]] != players for sample in result["series"]):
        raise ValueError("the scripted person must stay out and every AI must count")
    ticks = [s["tick"] for s in result["series"]]
    if (result["ended_at_tick"] != TICKS or result["tick_hz"] != games.TICK_HZ or ticks != sorted(set(ticks))
            or not set(range(0, TICKS + 1, 600)) <= set(ticks) or ticks[-1] != TICKS):
        raise ValueError("incomplete night")


def receive(run, line, engine):
    """Freeze the predictions at workflow creation, even when the import comes days later."""
    validate(run, line, store.candidates())
    names = {e["id"]: e["name"] for e in line["field"]}
    start, number = run["createdAt"], store.control()["round"]
    past = [g for g in store.lines(store.ROOT / "games.jsonl") if g["round"] == number and g["finished_at"] < start]
    spec = dict(id=f"world-{line['run']}", round=number, seed=line["run"], stage="ffa100", purpose="league",
                arena=dict(name=line["place"], package=line["map_hash"]), minutes=360,
                seats=[entry["id"] for entry in line["field"]], forecasts=standings(past, sorted(names)))
    line.update(spec=spec, seats=SEATS)
    row = games.summary(spec, line, line["wall_seconds"], start)
    row.update(compare(row, spec["forecasts"], names), engine=line["engine"], kit=line["kit"], remote=True,
               memory_mb=line["peak_bytes"] >> 20, legs=line["legs"], finished_at=run["updatedAt"])
    version = "same engine as this round" if engine == line["engine"] else f"round engine {engine[:12]} differs"
    row["notable"] = (f"Nightly game on {line['engine'][:12]} ({version}). All 99 AI starts count. "
                      f"{row['notable']} {row['memory_mb']} MiB peak, {row['wall_seconds']/360:.1f} wall minutes per game hour.")
    json.dumps(row, allow_nan=False)
    home = store.ROOT / "worlds" / spec["id"]
    home.mkdir(parents=True, exist_ok=True)
    store.GAMES.mkdir(exist_ok=True)
    with gzip.open(home / "game.gz", "wt", compresslevel=1) as out:
        json.dump(line, out, allow_nan=False)
    (home / "game.gz").replace(store.GAMES / (spec["id"] + ".json.gz"))
    store.write(home / "ready.json", row)
    print(row["notable"], flush=True)


def morning():
    engine = store.read(store.ENGINE / "engine.json")
    runs = json.loads(gh("run", "list", "--repo", REPO, "--workflow", "benchmark-nightly.yml", "--branch", "dev",
                         "--limit", "14", "--json", "databaseId,headSha,createdAt,updatedAt,event,status"))
    for run in reversed(runs):
        if run["event"] not in ("schedule", "workflow_dispatch") or run["createdAt"] < engine.get("round_started", engine["installed_at"]):
            continue
        ident = run["databaseId"]
        home = store.ROOT / "worlds" / f"world-{ident}"
        if (home / "ready.json").exists() or (home / "counted.json").exists():
            continue
        try:
            if data := sheet(ident):
                receive(run, data, engine["commit"])
        except (KeyError, TypeError, ValueError, IndexError, OSError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
            print(f"Skipped night {ident} ({error}). Will retry next morning.", file=sys.stderr)

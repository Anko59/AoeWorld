"""One manual, unranked rehearsal on two maps from the published draw."""
import concurrent.futures
import hashlib
import json
import os
import secrets
import tempfile
import threading
import subprocess
import time
from pathlib import Path

import worker
import ranked
from league.guest.lending import observations, draw, intake
from league import dashboard, store

plan = json.loads(Path("ranked.json").read_text())
draws = {}
for name, spec in plan["games"].items():
    if spec["minutes"] == 60:
        draws.setdefault(spec["arena"]["name"], name)
names = list(draws.values())[:2]
if len(names) != 2:
    raise ValueError("This draw needs two public maps")
revision = os.environ["GITHUB_SHA"]
engine = revision[:16]
queue = Path("upcoming.json")


def play(name):
    with tempfile.TemporaryDirectory() as folder:
        slot = (Path(folder), "aoe-trial-" + secrets.token_hex(8))
        data = worker.play(slot, name, engine, threading.Event(), time.monotonic() + 3600)
        ranked.collect(slot[0],name,revision)
        report, row, _, _ = intake.unpack(data, plan["games"][name])
        if Path(slot[0], ".work/observation.json").exists():
            store.append("games.jsonl", dashboard.game_row(dict(row,engine=revision)))
        result = hashlib.sha256(json.dumps(report["result"], sort_keys=True).encode()).hexdigest()
        print(name, result, flush=True)
        return result


queue.write_text(json.dumps(dict(plan, engine=engine, revision=revision)))
with concurrent.futures.ThreadPoolExecutor(3) as pool:
    results = list(pool.map(play, names))
for name in names:
    sample = json.loads(Path("observations", name + ".json").read_text())
    if not sample["reference"] or not sample["rows"] or sample["engine"] != revision:
        raise ValueError("Missing game counters")
    if set(sample["scenes"]) != {"6000","18000","30000"}:
        raise ValueError("Missing scenes")
    spec = plan["games"][name]
    row = dict(engine=revision)
    observations.attach(row, sample, spec, revision, {"ended_at_tick":sample["ticks"]}, results[names.index(name)])
    observations.keep(row, spec)
    print("OBSERVATION_BYTES", Path("observations", name + ".json").stat().st_size, flush=True)
    sample.pop("scenes")
    print("OBSERVATION", json.dumps(sample, separators=(",", ":"), allow_nan=False), flush=True)
kit = Path.cwd()
observations.publish(kit, json.loads(Path("arenas.json").read_text()))
out = kit / "bench"
scene = draw.draw(kit, out, 44)
stage = scene["stage"]
store.RESULTS.rename(out / "results")
print("SCENE", scene, flush=True)
command = ["docker", "run", "--rm", "--network", "none", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
           "--user", f"{os.getuid()}:{os.getgid()}", "-v", f"{out}:/kit", "aoeworld-scene:"+engine,"/league/engine/aoe-harness"]
subprocess.run([*command, "site", "tournament", "--from","results","--out","results.json"],check=True)
versions = json.loads((out / "results.json").read_text())["trends"]["versions"]
if len(versions)!=1 or versions[0]["games"]!=2 or versions[0]["maps"]!=2 or not versions[0]["reference"]:
    raise ValueError("Missing version group")
print("TREND",versions[0]["engine"],versions[0]["rows"]["size.units_produced"],flush=True)
subprocess.run(command + ["game-score", "--scenario", "stage-"+stage, "--package-directory", "map",
                          "--stage-directory","ranked", "--workers","1", "--count-slice", "20", "--seats",str(scene["seats"])], check=True)
subprocess.run(command + ["fidelity", "--stage", "ranked/"+stage+".json", "--package-directory", "map",
                          "--list", "--minutes", "1"], check=True)
score = json.loads((out / ".cache/game-score/game-score.json").read_text())
cost, = [w["cost"]["counted"] for w in score["scenarios"][0]["windows"] if w["id"]=="measure"]
print("COUNTED",cost["slice_ticks"],cost["per_tick"],cost["per_tick_per_unit"],flush=True)
queue.write_text(json.dumps(dict(plan, engine=engine)))
if play(names[0]) != results[0]:
    raise ValueError("Observation changed the result")

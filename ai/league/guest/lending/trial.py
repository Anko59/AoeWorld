"""One manual, unranked rehearsal on six maps from the published draw."""
import concurrent.futures
import gzip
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
from league.guest.lending import observations, draw

plan = json.loads(Path("ranked.json").read_text())
draws = {}
for name, spec in plan["games"].items():
    if spec["minutes"] == 60:
        draws.setdefault(spec["arena"]["name"], name)
names = list(draws.values())[:2]
if len(names) != 2:
    raise ValueError("This draw needs six public maps")
revision = os.environ["GITHUB_SHA"]
engine = revision[:16]
queue = Path("upcoming.json")


def play(name):
    with tempfile.TemporaryDirectory() as folder:
        slot = (Path(folder), "aoe-trial-" + secrets.token_hex(8))
        data = worker.play(slot, name, engine, threading.Event(), time.monotonic() + 3600)
        ranked.collect(slot[0],name,revision)
        report, _ = json.loads(gzip.decompress(data))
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
    sample.pop("scenes")
    print("OBSERVATION", json.dumps(sample, separators=(",", ":"), allow_nan=False), flush=True)
kit = Path.cwd()
observations.publish(kit, json.loads(Path("arenas.json").read_text()))
out = kit / "bench"
scene = draw.draw(kit, out, 44)
stage = scene["stage"]
print("SCENE", scene, flush=True)
command = ["docker", "run", "--rm", "--network", "none", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
           "--user", f"{os.getuid()}:{os.getgid()}", "-v", f"{out}:/kit", "aoeworld-ai-kit:"+engine,"/league/engine/aoe-harness"]
subprocess.run(command + ["game-score", "--scenario", "stage-"+stage, "--package-directory", "map",
                          "--stage-directory","ranked", "--workers","1", "--seats",str(scene["seats"])], check=True)
subprocess.run(command + ["fidelity", "--stage", "ranked/"+stage+".json", "--package-directory", "map",
                          "--list", "--minutes", "1"], check=True)
queue.write_text(json.dumps(dict(plan, engine=engine)))
if play(names[0]) != results[0]:
    raise ValueError("Observation changed the result")

"""One manual, unranked rehearsal on six maps from the published draw."""
import concurrent.futures
import gzip
import hashlib
import json
import os
import secrets
import tempfile
import threading
import time
from pathlib import Path

import worker

plan = json.loads(Path("ranked.json").read_text())
draws = {}
for name, spec in plan["games"].items():
    if spec["minutes"] == 60:
        draws.setdefault(spec["arena"]["name"], name)
names = list(draws.values())[:6]
if len(names) != 6:
    raise ValueError("This draw needs six public maps")
revision = os.environ["GITHUB_SHA"]
engine = revision[:16]
queue = Path("upcoming.json")


def play(name):
    with tempfile.TemporaryDirectory() as folder:
        slot = (Path(folder), "aoe-trial-" + secrets.token_hex(8))
        data = worker.play(slot, name, engine, threading.Event(), time.monotonic() + 3600)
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
    print("OBSERVATION", json.dumps(sample, separators=(",", ":"), allow_nan=False), flush=True)
queue.write_text(json.dumps(dict(plan, engine=engine)))
if play(names[0]) != results[0]:
    raise ValueError("Observation changed the result")

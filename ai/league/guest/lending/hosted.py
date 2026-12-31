"""Only the main workflow plays ranked games. The host collects and verifies them."""
import hashlib
import io
import json
import re
import subprocess
import sys
import time
import zipfile
import zlib

from ... import finals, store
from . import archive, observations, plan, ranked, returns, worker

API, WORKFLOW = archive.API, archive.WORKFLOW
DAY = 86400
ORIGIN = "GitHub Actions"


def root():
    return store.ROOT / "lending" / "actions"


def proven():
    return store.read(root() / "verified.json") == plan.identity()


def digest(result):
    return hashlib.sha256(json.dumps(result, sort_keys=True, allow_nan=False).encode()).hexdigest()


def read_group(data, issued, lane, played, unpack, observed=None):
    names = ranked.assigned(issued, issued["engine"], issued["batch"], issued["pilot"], lane)
    try:
        measured = observations.samples(observed, names)
    except (ValueError, KeyError, TypeError, EOFError, OSError, RuntimeError, RecursionError, zlib.error, zipfile.BadZipFile):
        print(f"Invalid observation archive for lane {lane}", file=sys.stderr)
        measured = {}
    returned = {}
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        if len(archive.infolist()) > len(names):
            raise ValueError("Too many reports")
        for item in archive.infolist():
            name = item.filename
            if name not in names or name in returned or not 0 < item.file_size <= worker.LIMIT:
                raise ValueError("Unexpected game in artifact")
            if name in played:
                continue
            spec = issued["games"][name]
            report = archive.read(item)
            line, row, _, _ = unpack(report, spec)
            row = dict(row, engine=issued["revision"])
            if name in measured:
                try:
                    observations.attach(row, measured[name], spec, issued["revision"], line["result"], digest(line["result"]))
                except (ValueError, KeyError, TypeError, AttributeError, ArithmeticError):
                    print(f"Invalid observation for {name}", file=sys.stderr)
            returned[name] = (spec, report, row)
    if issued["pilot"] and len(returned) + len(set(names) & played) != 2:
        raise ValueError("Pilot needs two complete games")
    return returned


def download(artifact):
    if not 0 < artifact["size_in_bytes"] <= 10 * worker.LIMIT:
        raise ValueError("Oversized ranked artifact")
    result = subprocess.run(["gh", "api", f"{API}/artifacts/{int(artifact['id'])}/zip"],
                            capture_output=True, timeout=180, check=True)
    return result.stdout


def playing():
    """Only give up local seats after a match, and only for this exact public kit."""
    if not proven() or not any(root().glob("*.public")):
        return False
    found = worker.api(f"{WORKFLOW}/runs?branch={archive.BRANCH}&status=in_progress")
    for run in found["workflow_runs"] if found else []:
        if not archive.source(run) or run["status"] != "in_progress":
            continue
        files = archive.artifacts(run)
        waves = archive.waves(files)
        if not waves:
            continue
        wave = waves[-1]
        draw = archive.read(files[archive.prefix(wave) + "decision"], "decision.json")
        if not re.fullmatch("[0-9a-f]{40}", str(draw.get("kit"))):
            continue
        published = store.read(root() / (draw["kit"] + ".public"))
        if not published:
            continue
        data = published["data"]
        if [data["engine"], data["revision"], data["round"]] != plan.identity():
            continue
        if draw.get("data") == data and draw.get("lanes") and draw.get("batch") == archive.batch_id(int(run["id"]), wave):
            return True
    return False


def fetch(played, unpack):
    """One random comparison per runner's group. Ignore forks, other workflows and unissued commits."""
    returns.collect()
    recent = sorted(root().glob("*.issued"), key=lambda p: p.stat().st_mtime)
    busy = playing()
    for path in recent:
        if time.time() - path.stat().st_mtime > 90 * DAY:
            continue
        issued = store.read(path)
        if issued["identity"] != plan.identity() or path.with_suffix(".done").exists():
            continue
        if "wave" in issued and all(path.with_suffix(f".lane{i}").exists() for i in range(issued["lanes"])):
            path.with_suffix(".done").touch()
            continue
        sha = issued["commit"]
        if "run" in issued:
            record = worker.api(f"{API}/runs/{int(issued['run'])}")
            runs = {"workflow_runs": [record] if archive.collecting(record) and record["id"] == issued["run"] else []}
        else:
            runs = worker.api(f"{WORKFLOW}/runs?branch={archive.BRANCH}&event=workflow_dispatch&head_sha={sha}")
        for run in runs["workflow_runs"]:
            if (run["head_sha"] != sha or run["head_branch"] != archive.BRANCH or run["event"] not in (archive.EVENTS if "run" in issued else ("workflow_dispatch",))
                    or run["head_repository"]["full_name"] != archive.HOME or run["path"] != archive.PATH):
                continue
            running = run["status"] == "in_progress"
            busy |= running and not issued["pilot"] and proven()
            if run["status"] not in ("completed", "in_progress"):
                continue
            files = archive.wave_files({a["name"]: a for a in archive.listing(run)}, issued.get("wave", 1))
            for filename, artifact in files.items():
                match = re.fullmatch("ranked-([0-5])", filename)
                if not match or (issued["pilot"] and match[1] != "0"):
                    continue
                lane = int(match[1])
                if lane >= issued["lanes"]:
                    continue
                names = ranked.assigned(issued, issued["engine"], issued["batch"], issued["pilot"], lane)
                if not set(names) - played or path.with_suffix(f".lane{lane}").exists():
                    continue
                extra = files.get(f"observations-{lane}")
                if running and not extra and "wave" not in issued:
                    continue  # the workflow uploads the recordings first
                data = download(artifact)
                try:
                    observed = download(extra) if extra else None
                except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
                    print(f"Observation unavailable for lane {lane}", file=sys.stderr)
                    observed = None
                try:
                    group = read_group(data, issued, lane, played, unpack, observed)
                except (ValueError, KeyError, TypeError, IndexError, EOFError, zipfile.BadZipFile) as error:
                    path.with_suffix(f".lane{lane}").write_text(str(error))
                    raise
                if group:
                    return busy, (issued, lane, group)
            if not running:
                path.with_suffix(".done").touch()
            break
    return busy, None


def local(service, running):
    """GitHub plays ordinary ranked games. Only a due final runs here."""
    final = finals.running()
    return bool(final and finals.due(service.league, final, running))

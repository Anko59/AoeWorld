"""Only the league dispatches ranked games. A runner has no credential for returning them."""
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
from . import capacity, observations, plan, ranked, worker

API = f"repos/{worker.REPO}/actions"
WORKFLOW = API + "/workflows/ranked.yml"
DAY = 86400
ORIGIN = "GitHub Actions"


def root():
    return store.ROOT / "lending" / "actions"


def proven():
    return store.read(root() / "verified.json") == plan.identity()


def dispatch(folder, commit):
    return start(store.read(folder / "ranked.json", {}), commit)


def start(public, commit):
    if not public.get("games"):
        return "No public ranked games available."
    identity = plan.identity()
    if store.read(store.ROOT / "kit/matched.json") != identity[:2]:
        raise ValueError("unmatched engine")
    if public["engine"] != identity[0] or public["revision"] != identity[1] or not re.fullmatch("[0-9a-f]{40}", commit):
        raise ValueError("unmatched publication")
    if any(game["round"] != identity[2] for game in public["games"].values()):
        raise ValueError("The round changed during publication")
    pilot = not proven()
    batch = public["batch"]
    names = ranked.assigned(dict(public, lanes=1), identity[0], batch, pilot, 0)
    if pilot and len(names) != 2:
        return "Need two games to verify the runner."
    lanes = min(1 if pilot else len(public["games"]), capacity.allowance())
    if lanes == 5:
        lanes = 4
    pending = root() / (batch + ".pending")
    if not lanes:
        if not pending.exists():
            store.write(pending, dict(public=public, commit=commit, identity=identity))
        return "Ranked games stay local while Actions is busy."
    issued = dict(public, identity=identity, commit=commit, pilot=pilot, lanes=lanes)
    # Bind every artifact to the commit we just published, even across a service restart.
    store.write(root() / (batch + ".issued"), issued)
    body = {"ref": "main", "inputs": {"batch": batch, "pilot": pilot, "lanes": str(lanes)}}
    result = subprocess.run(["gh", "api", WORKFLOW + "/dispatches", "--input", "-"], input=json.dumps(body),
                            capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise RuntimeError(f"Ranked dispatch failed: {result.stderr[-240:]}")
    pending.unlink(missing_ok=True)
    return f"Dispatched {batch} on {lanes} runners."


def retry():
    for path in root().glob("*.pending"):
        waiting = store.read(path)
        if waiting["identity"] != plan.identity():
            path.unlink(missing_ok=True)
            continue
        head = worker.api(f"repos/{worker.REPO}/git/ref/heads/main")
        if head["object"]["sha"] != waiting["commit"]:
            path.unlink(missing_ok=True)
            continue
        # A timed-out POST may have reached GitHub. Never dispatch that commit twice.
        if path.with_suffix(".issued").exists():
            runs = worker.api(f"{WORKFLOW}/runs?branch=main&event=workflow_dispatch&head_sha={waiting['commit']}")
            if runs["workflow_runs"]:
                path.unlink(missing_ok=True)
                continue
        start(waiting["public"], waiting["commit"])
        break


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


def fetch(played, unpack):
    """One random comparison per runner's group. Ignore forks, other workflows and unissued commits."""
    recent = sorted(root().glob("*.issued"), key=lambda p: p.stat().st_mtime)
    busy = False
    for path in recent:
        if time.time() - path.stat().st_mtime > 2 * DAY:
            continue
        issued = store.read(path)
        if issued["identity"] != plan.identity() or path.with_suffix(".done").exists():
            continue
        sha = issued["commit"]
        runs = worker.api(f"{WORKFLOW}/runs?branch=main&event=workflow_dispatch&head_sha={sha}")
        for run in runs["workflow_runs"]:
            if (run["head_sha"] != sha or run["head_branch"] != "main" or run["event"] != "workflow_dispatch"
                    or run["head_repository"]["full_name"] != worker.REPO or run["path"] != ".github/workflows/ranked.yml"):
                continue
            running = run["status"] == "in_progress"
            busy |= running and not issued["pilot"] and proven()
            if run["status"] not in ("completed", "in_progress"):
                continue
            artifacts = worker.api(f"{API}/runs/{int(run['id'])}/artifacts")["artifacts"]
            for artifact in artifacts:
                match = re.fullmatch("ranked-([0-5])", artifact["name"])
                if not match or artifact["expired"] or (issued["pilot"] and match[1] != "0"):
                    continue
                lane = int(match[1])
                if lane >= issued["lanes"]:
                    continue
                names = ranked.assigned(issued, issued["engine"], issued["batch"], issued["pilot"], lane)
                if not set(names) - played or path.with_suffix(f".lane{lane}").exists():
                    continue
                extra = next((a for a in artifacts if a["name"] == f"observations-{lane}" and not a["expired"]), None)
                if running and not extra:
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
    if not busy:
        retry()
    return busy, None


def active(service):
    return time.monotonic() < getattr(service, "ranked_until", 0)


def local(service, running):
    """Only a due final needs a local ranked seat while the runners are playing."""
    if not active(service):
        return True
    final = finals.running()
    return bool(final and finals.due(service.league, final, running))

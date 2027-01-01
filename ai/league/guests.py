"""AIs of other people, each a pull request in the public repository of the kit (ai/league/guest). Anybody can open one there,
so only accounts named in `guests.json` on this machine are looked at; all others are neither fetched nor answered. Only
`ai.rs`, files under `ai/`, the card and optional reports are taken, as text; nothing of a branch is ever run or checked out. From then on such an AI goes the way of all others: source check, sandboxed build, copy check, trial."""

import base64
import json
import re
import shutil
import subprocess
import sys
import time

from . import build, store
from .authors import lineage
from .guest import REPOSITORY
from .history import reports
from .guest.lending import intake, returns

LOOK_SECONDS = 300
SHARE_SECONDS = 6 * 3600
A_DAY = 6
FILES = 200
FOLDER = "submission/"
SOURCE = re.compile(r"ai(\.rs|(/[A-Za-z0-9_]+)+\.rs)")
MOST = 1900  # letters of an answer


def get(path, body=None, method="POST"):
    command = ["gh", "api", f"repos/{REPOSITORY}/{path}", *(["--method", method, "--input", "-"] if body else [])]
    done = subprocess.run(command, input=json.dumps(body) if body else None, capture_output=True, text=True, timeout=60)
    if done.returncode:
        raise RuntimeError(done.stderr.strip()[-300:])
    return json.loads(done.stdout)


def text(sha):
    return base64.b64decode(get(f"git/blobs/{sha}")["content"]).decode()


def fetch(known, left):
    """The new AIs in the pull requests of the guests in `left`, no more than it says of each: login, number, commit, files as text or what is wrong."""
    found = []
    for pull in get("pulls?state=open&per_page=100"):
        login, commit = pull["user"]["login"], pull["head"]["sha"]
        if left.get(login, 0) < 1 or commit in known:
            continue
        left = {**left, login: left[login] - 1}
        try:
            found.append((login, pull["number"], commit, files(get(f"git/trees/{commit}?recursive=1")), None))
        except (ValueError, KeyError, UnicodeDecodeError) as error:
            found.append((login, pull["number"], commit, {}, f"the branch cannot be read: {error}"))
    return found


def files(tree):
    named = [(e["path"].removeprefix(FOLDER), e) for e in tree["tree"] if e["type"] == "blob" and e["mode"] == "100644" and e["path"].startswith(FOLDER)]
    blobs = {path: e for path, e in named if path == "card.json" or SOURCE.fullmatch(path)}
    if len(blobs) > FILES or sum(e["size"] for e in blobs.values()) > 2 * build.MAX_SOURCE:
        raise ValueError("too many files, or too large")
    result = {path: text(e["sha"]) for path, e in blobs.items()}
    for path, e in named:
        if path == "reports.jsonl" and e["size"] <= reports.TRANSFER:
            try:
                result[path] = text(e["sha"])
            except UnicodeDecodeError:
                pass  # a malformed report must not disqualify an AI
    return result


def look(service):
    """Every few minutes, beside the loop: GitHub can be slow or away."""
    allowed = store.read(store.ROOT / "guests.json", [])
    if time.time() - getattr(service, "asked", 0) < LOOK_SECONDS:
        return
    service.asked = time.time()
    intake.look(service)
    if any((store.ROOT / "kit" / name).exists() for name in ("publishing", "deferred")):
        share(service)  # retry even if no more results have arrived
    if not allowed:
        return
    cards = service.league.cards.values()
    today = [c["author"]["by"] for c in cards if c["author"].get("by") and c["created"][:10] == store.now()[:10]]
    left = {login: A_DAY - today.count(login) for login in allowed}
    known = {c.get("commit") for c in cards}
    news = [(c, answer(c)) for c in cards if c.get("pull") and c["state"] not in ("new", "building", "trial") and c.get("answered") != c["state"]]
    # A paused AI is tried again, so its pull request stays open. All others are finished with the answer.
    finished = [c for c in cards if c.get("pull") and c["state"] in ("active", "failed", "duplicate", "dropped") and not c.get("closed")]

    def close(card):
        """A newer commit in the same request is another AI, whose own answer closes it."""
        path = f"pulls/{card['pull']}"
        pull = get(path)
        if pull["head"]["sha"] == card["commit"]:
            pull = get(path, {"state": "closed"}, "PATCH")
        if pull["head"]["sha"] != card["commit"] and pull["state"] == "closed":
            get(path, {"state": "open"}, "PATCH")  # it came during the closing, now or at an attempt before
        card["closed"] = True
        store.save(card)

    def work():
        for card in finished:
            try:
                if card.get("answered") == card["state"]:
                    close(card)
            except (RuntimeError, OSError, ValueError, KeyError, subprocess.TimeoutExpired) as error:
                print(f"Pull request {card['pull']} stays open for now: {error}", file=sys.stderr)
        try:
            for card, words in news:
                get(f"issues/{card['pull']}/comments", {"body": words})
                card["answered"] = card["state"]
                store.save(card)
            return fetch(known, left), None
        except (RuntimeError, OSError, ValueError, subprocess.TimeoutExpired) as error:
            return [], str(error)

    def then(found):
        rows, trouble = found
        if trouble:
            service.note(f"the guests' pull requests cannot be read or answered: {trouble}")
        for row in rows:
            card = enter(service.league, *row)
            service.note(f"{card['id']}: {card['name']} came from {row[0]}")

    service.beside((work,), then)


def share(service):
    """Publish once per observed ranked wave. Scores alone can wait for the usual interval."""
    last = store.ROOT / "kit" / "shared"
    if not (last.parent / "engine.txt").exists() or getattr(service, "sharing", False):
        return
    attempt = last.with_name("publishing")
    if attempt.exists() and time.time() - attempt.stat().st_mtime < 1800:
        return
    deferred = last.with_name("deferred")
    roster = sorted(service.league.living())
    if last.exists() and time.time() - last.stat().st_mtime < SHARE_SECONDS and set(roster) <= set(store.read(last, [])):
        deferred.unlink(missing_ok=True)
        return
    wave = store.read(returns.directory() / "active-wave.json")
    published_wave = last.with_name("shared-wave.json")
    if wave and store.read(published_wave) == wave:
        deferred.touch()
        return
    from .guest import kit  # it needs the league, which needs the service that needs this

    attempt.touch()
    shown = kit.shown(service.league)  # here, where nothing changes meanwhile
    service.sharing = True

    def work():
        try:
            return kit.refresh(shown), True
        except (RuntimeError, OSError, ValueError, subprocess.SubprocessError) as error:
            return f"the guests' repository was not brought up to date: {error}", False

    def done(result):
        service.sharing = False
        message, published = result
        service.note(message)
        if published:
            store.write(published_wave, wave)
            store.write(last, roster)
            deferred.unlink(missing_ok=True)
            attempt.unlink(missing_ok=True)
            if set(service.league.living()) - set(roster):
                share(service)  # another hand-in completed while this kit was being published

    service.beside((work,), done)


def said(card, key, most):
    """One line of plain letters: a guest can write anything, and it goes into files, pages and other authors' notes."""
    text = str(card.get(key) or "")[: 4 * most]
    return " ".join("".join(c if c.isprintable() else " " for c in text).split())[:most]


def answer(card):
    """What the guest is told in his pull request."""
    words = {"active": "It works, passed its trial and plays in the ranking now", "failed": "It does not take part", "duplicate": "It does not take part",
             "paused": "It will be tried again on the next engine", "dropped": "It plays no more"}[card["state"]]
    return f"{card['name']}: {words}: {card['why']}. Its results: `./tool status`, or https://anko59.github.io/AoeWorld/ai.html"[:MOST]


def enter(league, login, pull, commit, sources, wrong):
    """A guest's AI as a candidate."""
    try:
        told = json.loads(sources.pop("card.json", "{}"))
        told = told if isinstance(told, dict) else {}
        hz = min(4.0, max(0.2, float(told.get("decision_hz", 2.0))))
    except (TypeError, ValueError, OverflowError, RecursionError):
        told, hz = {}, 2.0
    ident = f"g_{re.sub('[^a-z0-9]', '', login.lower())}_{commit[:8]}"
    home = store.CANDIDATES / ident
    shutil.rmtree(home, ignore_errors=True)
    claims = sources.pop("reports.jsonl", "")
    for path, code in sources.items():
        (home / "src" / path).parent.mkdir(parents=True, exist_ok=True)
        (home / "src" / path).write_text(code)
    named = told.get("parents") if isinstance(told.get("parents"), list) else []
    parents = [p for p in named if isinstance(p, str) and p in league.cards][:2]
    model = said(told, "assistant", 40) or "unknown"
    card = {
        "id": ident, "name": said(told, "name", 60) or f"An AI by {login}", "idea": said(told, "idea", 600),
        "family": league.cards[parents[0]]["family"] if parents and parents[0] != "reference" else f"by {login}",
        "kind": "improve" if parents else "scratch", "brief": "", "parents": parents,
        "author": {"name": model, "family": "guest", "cli": "guest", "model": model, "effort": "", "by": login},
        "written_on": revision(told),
        "commit": commit, "pull": pull, "round": store.control()["round"], "created": store.now(), "decision_hz": hz,
        "state": "failed" if wrong else "new", "why": wrong or "waiting for its first test",
    }
    lineage.found(card, lineage.fingerprint(home / "src"), league.cards)
    reports.receive(claims, card)
    store.save(card)
    league.cards[ident] = card
    return card


def revision(card):
    value = card.get("written_on")
    return value if isinstance(value, str) and re.fullmatch(r"[a-f0-9]{40}", value) else "unknown"

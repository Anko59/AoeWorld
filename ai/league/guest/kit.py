"""python3 -m league.guest.kit game <commit or tree> <words> | make <folder> | publish <folder> [branch]

Makes the kit out of this machine's league: a folder with the tool, the rules, the maps and all AIs so far. `publish` makes it
the next commit of the public repository, after a look for what must never be in it; on another branch than main it is a trial
(kit.yml, run by hand there) that no guest gets.
`game` packs the source the guests' image is built from, once for each version; `words` say where it came from."""

import base64
import gzip
import hashlib
import io
import json
import lzma
import re
import shutil
import subprocess
import sys
import tarfile
from pathlib import Path

from .. import engine, games, pick, rating, store
from ..history import orders, patches
from ..authors.briefs import KINGDOMS
from ..league import BUILT_IN, League
from . import REPOSITORY
from .lending import hosted, observations, plan, returns

HERE = Path(__file__).parent
LOST = 3  # lost games of each AI that go along, for `losses`
TREE_PART = 100  # files in one request for a tree
GAME = store.ROOT / "kit"  # the packed source and what it is
BUILT_FROM = ["crates", "ai/league", "gates", "web", "fuzz/corpus", "Cargo.toml", "Cargo.lock", "LICENSE"]
SHOWN = ("id", "name", "idea", "family", "kind", "parents", "state", "decision_hz")
OWN = {"tool": "tool", "try.sh": "try.sh", "parity.py": "parity.py", "AGENTS.md": "AGENTS.md", "CLAUDE.md": "CLAUDE.md", "README.md": "README.md", "kit.yml": ".github/workflows/kit.yml"}
OWN["lending/worker.py"] = "worker.py"
OWN["../pick.py"] = "pick.py"
for module in ("ranked", "automatic", "archive", "capacity"):
    OWN[f"lending/{module}.py"] = f"{module}.py"
# The public repository's workflow goes once the games of the game's own workflow have been verified. With these
# files it only says that it has nothing to play: it has no file of civilisations, so it is no fallback.
OLD_WORKFLOW = ("lending/ranked.yml", ".github/workflows/ranked.yml")
NEVER = {
    "a key": r"\b(sk-[\w-]{16,}|gh[pousr]_\w{20,}|github_pat_\w+|AKIA[0-9A-Z]{16})|-----BEGIN [A-Z ]*PRIVATE KEY",
    "a path of this machine": r"/(home|Users)/(?!someone\b)\w|/tmp/[c]laude",
    "a mail address": r"\w@[\w-]+\.(com|org|net|fr|io|de)\b",
    "the name of an account here": rf"(?i)\b{re.escape(Path.home().name or 'nobody')}\b",
    "the private civilisations": r"dat_[b]lake3|\"[e]mblem\"",
}


def game(tree, words):
    """Packs the source. What the scan finds in it may go only when the very same line is public already."""
    raw = subprocess.run(["git", "-C", str(engine.REPOSITORY), "archive", "--format=tar", tree, *BUILT_FROM], capture_output=True, check=True).stdout
    GAME.mkdir(exist_ok=True)
    wrong, out = [], io.BytesIO()
    with tarfile.open(fileobj=io.BytesIO(raw)) as there, tarfile.open(fileobj=out, mode="w:xz") as packed:
        for entry in there:
            data = there.extractfile(entry).read() if entry.isfile() else b""
            if hits := never(data):
                public = subprocess.run(["git", "-C", str(engine.REPOSITORY), "show", f"origin/dev:{entry.name}"], capture_output=True).stdout
                new = b"\n".join(set(data.splitlines()) - set(public.splitlines()))
                wrong += [f"{entry.name}: {what}" for what in hits if what in never(new)]
            packed.addfile(nobody(entry), io.BytesIO(data) if entry.isfile() else None)
    if wrong:
        raise ValueError("not packed, " + "; ".join(wrong[:20]))
    (GAME / "game.tar.xz").write_bytes(out.getvalue())
    (GAME / "engine.txt").write_text(f"{hashlib.sha256(out.getvalue()).hexdigest()[:16]}\n{words}\n")
    # A kit can also be packed for practice on a different revision. Never offer its games for ranking.
    revision = store.read(store.ENGINE / "engine.json", {}).get("commit")
    if revision and all(engine.git("rev-parse", f"{tree}:{path}") == engine.git("rev-parse", f"{revision}:{path}")
                        for path in ("crates", "Cargo.toml", "Cargo.lock", "ai/league/games.py")):
        store.write(GAME / "matched.json", [(GAME / "engine.txt").read_text().split()[0], revision])
    return f"{len(out.getvalue()) >> 10} KB, {words}"


def frame(folder):
    """What every kit has."""
    folder = Path(folder)
    folder.mkdir(parents=True)
    old = () if (hosted.root() / "handed-over").exists() else (OLD_WORKFLOW,)
    for name, place in (*OWN.items(), *old):
        (folder / place).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(HERE / name, folder / place)
    (folder / "KINGDOMS.md").write_text(KINGDOMS)
    source = store.ENGINE / "src"
    licence = source / "LICENSE"
    shutil.copy(licence if licence.exists() else engine.REPOSITORY / "LICENSE", folder / "LICENSE")
    for name in ("game.tar.xz", "engine.txt"):
        shutil.copy(GAME / name, folder / name)
    (folder / ".gitignore").write_text("/.work/\n/mine/\n/games/mine-*\n")
    shutil.copytree(source / "crates" / "sdk" / "src", folder / "docs" / "sdk")
    for name in ("ai-completeness.md", "economy.md", "military.md"):
        shutil.copy(source / "docs" / name, folder / "docs" / name)
    return folder


def make(folder, there=None):
    folder = frame(folder)
    there = there or shown(League())
    (folder / "NOTEBOOK.md").write_text(League.notebook())
    (folder / "PATCHNOTES.md").write_text(patches.notes())
    (folder / "ORDERS.md").write_text(orders.table(there["games"]))
    store.write(folder / "revision.json", store.read(GAME / "matched.json", []))
    arenas = {size: rows for size, rows in games.maps().items() if size != "final"}
    store.write(folder / "arenas.json", arenas)  # the final's maps stay unknown to all authors
    for package in sorted({arena["package"] for rows in arenas.values() for arena in rows}):
        pack(package, folder / "maps")
    observations.publish(folder, arenas)
    return ais(there, folder)


def pack(package, target):
    target.mkdir(exist_ok=True)
    with tarfile.open(target / f"{package[:12]}.tar.xz", "w:xz") as out:
        for path in (f"{package}.json", f"pages/{package}", *(f"navigation/{f.name}" for f in (store.MAPS / "navigation").glob(f"{package}-*.bin"))):
            out.add(store.MAPS / path, path, filter=nobody)


def nobody(entry):
    entry.uid = entry.gid = entry.mtime = 0
    entry.uname = entry.gname = ""
    return entry


def shown(league):
    """What the kit tells of the league, as it is now: the league goes on while the files are written."""
    living = {*league.living(), "reference"}
    return {
        "cards": [{**c, "large_games": league.counts.get(c["id"], {}).get("games", 0)} for c in league.cards.values() if c["id"] not in BUILT_IN and c["state"] not in ("new", "building", "failed")],
        "living": living,
        "upcoming": plan.upcoming(league),
        "settings": league.settings,
        "busy": sorted({pick.region(s["arena"]) for s in league.open_series() if s["order"]}),
        "families": {n: games.ancestors(league.cards, n) for n in living},
        "pools": league.pools,
        "rated": [{"id": n, "name": league.cards[n]["name"], "written_on": patches.written(league.cards[n]), "rating": round(league.rated(n)[0])} for n in living if league.counts.get(n)],
        "games": [*league.games],
    }


def ais(there, folder):
    """Writes them; those that are left out, because their author wrote what must not be published."""
    out = {}
    for card in there["cards"]:
        home = folder / "ais" / card["id"]
        shutil.copytree(store.CANDIDATES / card["id"] / "src", home / "src")
        author = {key: card["author"].get(key, "") for key in ("model", "effort", "by")}
        store.write(home / "candidate.json", {**{key: card.get(key) for key in SHOWN}, "author": author, "large_games": card.get("large_games", 0)})
        if wrong := found(home):
            out[card["id"]] = wrong
            shutil.rmtree(home)
    plan.publish(folder, there.get("upcoming", {}), set(out))

    living = there["living"] - set(out)
    store.write(folder / "ranking.json", sorted((row for row in there["rated"] if row["id"] in living), key=lambda row: -row["rating"]))
    if "settings" in there:
        automatic(folder, there, living, set(out))
    lost = {}
    for row in reversed(there["games"]):
        for name in {n for n, place in zip(row["seats"], row["places"]) if place > 1} & living:
            if len(lost.setdefault(name, [])) < LOST:
                lost[name].append(row["id"])
    chosen = {game for games in lost.values() for game in games}
    (folder / "games").mkdir()
    rows = [row for row in there["games"] if row["id"] in chosen and (store.GAMES / f"{row['id']}.json.gz").exists()]
    (folder / "games.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows))
    for row in rows:
        shutil.copy(store.GAMES / f"{row['id']}.json.gz", folder / "games")
    return "; ".join(f"{name} is left out: {', '.join(wrong)}" for name, wrong in out.items())


def automatic(folder, there, living, excluded):
    """Only public ranked evidence. No save names, programs, local paths or private AIs."""
    identity = plan.identity()
    if store.read(folder / "revision.json") != identity[:2]:
        return  # practice kits can still publish AIs but cannot supply ranked games
    fields = ("id", "series", "seats", "fitness", "stage", "from_minute", "planned", "wide", "ended",
              "game_minutes", "arena", "finished_at", "engine", "civilisations")
    scores = []
    meta = store.read(store.ENGINE / "engine.json", {})
    for row in rating.counted(there["games"]):
        if (row["stage"] not in pick.RANKED or row.get("failed") or row.get("purpose") != "league"
                or excluded.intersection(row["seats"]) or "example" in row["seats"]):
            continue
        if meta.get("changed") and row.get("engine") == patches.label(meta):
            row = dict(row, engine=identity[1])
        scores.append({key: row[key] for key in fields if key in row})
    data = dict(engine=identity[0], revision=identity[1], round=identity[2], pacts=bool(store.control()["pacts"]),
                catalogue=plan.catalogue(),
                families={n: there["families"][n] for n in sorted(living)}, busy=there["busy"],
                settings=there["settings"],
                pools=[own for pool in there["pools"] if (own := [n for n in pool if n in living])], scores=scores, rejected=returns.rejected())
    store.write(folder / "automatic.json", data)


def never(data):
    text = data.decode("latin-1")
    return [what for what, pattern in NEVER.items() if re.search(pattern, text)]


def found(folder):
    """What must not be published, by file; the packed games and maps are opened too. The source was looked at when it was packed."""
    wrong = []
    for file in sorted(f for f in folder.rglob("*") if f.is_file()):
        data = file.read_bytes()
        if file.name == "game.tar.xz" and hashlib.sha256(data).hexdigest()[:16] == (folder / "engine.txt").read_text().split()[0]:
            continue
        if file.suffix == ".gz":
            data = gzip.decompress(data)
        elif file.suffix == ".xz":
            data = lzma.decompress(data)
        wrong += [f"{file.relative_to(folder)}: {what}" for what in never(data)]
    return wrong


def api(method, path, body=None):
    command = ["gh", "api", "--method", method, f"repos/{REPOSITORY}/{path}", *(["--input", "-"] if body else [])]
    done = subprocess.run(command, input=json.dumps(body) if body else None, capture_output=True, text=True)
    if done.returncode:
        raise RuntimeError(f"{method} {path}: {done.stderr.strip()}")
    return json.loads(done.stdout)


def publish(folder, branch="main"):
    folder = Path(folder)
    if wrong := found(folder):
        raise ValueError("not published, " + "; ".join(wrong[:20]))
    person = json.loads(subprocess.run(["gh", "api", "user"], capture_output=True, text=True, check=True).stdout)
    who = {"name": person["login"], "email": f"{person['id']}+{person['login']}@users.noreply.github.com", "date": store.now()}
    try:
        parent = api("GET", "git/ref/heads/main")["object"]["sha"]
    except RuntimeError:  # an empty repository takes a first file only this way
        first = {"message": "The licence", "content": base64.b64encode((folder / "LICENSE").read_bytes()).decode(), "branch": "main"}
        parent = api("PUT", "contents/LICENSE", {**first, "author": who, "committer": who})["commit"]["sha"]
    there = {e["path"]: e["sha"] for e in api("GET", f"git/trees/{parent}?recursive=1")["tree"]}
    tree, new = [], 0
    for file in sorted(f for f in folder.rglob("*") if f.is_file()):
        data, path = file.read_bytes(), str(file.relative_to(folder))
        sha = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
        if there.get(path) != sha:
            new += 1
            api("POST", "git/blobs", {"content": base64.b64encode(data).decode(), "encoding": "base64"})
        tree.append({"path": path, "mode": "100755" if path == "tool" else "100644", "type": "blob", "sha": sha})
    made = {}  # starts from nothing, so what is not in the folder goes; in parts, because GitHub gives up on a long list
    for at in range(0, len(tree), TREE_PART):
        made = {"base_tree": api("POST", "git/trees", {"tree": tree[at : at + TREE_PART], **made})["sha"]}
    commit = api("POST", "git/commits", {"message": f"The tournament's AIs and results of {store.now()}", "tree": made["base_tree"], "parents": [parent], "author": who, "committer": who})["sha"]
    if branch == "main":
        returns.remember(folder, commit)
        api("PATCH", "git/refs/heads/main", {"sha": commit, "force": False})
    else:
        api("POST", "git/refs", {"ref": f"refs/heads/{branch}", "sha": commit})
    said = f"{REPOSITORY} is at {commit}: {len(tree)} files, {new} of them new"
    return said


def refresh(there):
    """What the league does every few hours."""
    folder = store.RUN / "kit"
    shutil.rmtree(folder, ignore_errors=True)
    left_out = make(folder, there)
    plan.remember(folder)
    said = publish(folder)
    shutil.rmtree(folder)
    return f"{said}. {left_out}" if left_out else said


if __name__ == "__main__":
    store.save = lambda card: None  # by hand beside the running league: it only reads
    print({"game": game, "make": make, "publish": publish}[sys.argv[1]](*sys.argv[2:]) or "made")

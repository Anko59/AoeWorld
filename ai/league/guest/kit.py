"""python3 -m league.guest.kit game <commit or tree> <words> | make <folder> | publish <folder>

Makes the kit out of this machine's league: a folder with the tool, the rules, the maps and all AIs so far. `publish` makes it
the next commit of the public repository, after a look for what must never be in it.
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

from .. import engine, store
from ..league import BUILT_IN, League
from . import REPOSITORY

HERE = Path(__file__).parent
LOST = 3  # lost games of each AI that go along, for `losses`
GAME = store.ROOT / "kit"  # the packed source and what it is
BUILT_FROM = ["crates", "ai/league", "gates", "web/interface", "fuzz/corpus", "Cargo.toml", "Cargo.lock", "LICENSE"]
SHOWN = ("id", "name", "idea", "family", "kind", "parents", "state", "decision_hz")
OWN = {"tool": "tool", "try.sh": "try.sh", "AGENTS.md": "AGENTS.md", "CLAUDE.md": "CLAUDE.md", "README.md": "README.md", "kit.yml": ".github/workflows/kit.yml"}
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
    return f"{len(out.getvalue()) >> 10} KB, {words}"


def frame(folder):
    """What every kit has."""
    folder = Path(folder)
    folder.mkdir(parents=True)
    for name, place in OWN.items():
        (folder / place).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(HERE / name, folder / place)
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


def make(folder):
    folder = frame(folder)
    shutil.copy(store.ROOT / "notebook.md", folder / "NOTEBOOK.md")
    arenas = {size: rows for size, rows in store.read(store.ROOT / "arenas.json").items() if size != "final"}
    store.write(folder / "arenas.json", arenas)  # the final's maps stay unknown to all authors
    for package in sorted({arena["package"] for rows in arenas.values() for arena in rows}):
        pack(package, folder / "maps")
    ais(League(), folder)


def pack(package, target):
    target.mkdir(exist_ok=True)
    with tarfile.open(target / f"{package[:12]}.tar.xz", "w:xz") as out:
        for path in (f"{package}.json", f"pages/{package}", *(f"navigation/{f.name}" for f in (store.MAPS / "navigation").glob(f"{package}-*.bin"))):
            out.add(store.MAPS / path, path, filter=nobody)


def nobody(entry):
    entry.uid = entry.gid = entry.mtime = 0
    entry.uname = entry.gname = ""
    return entry


def ais(league, folder):
    cards = [c for c in league.cards.values() if c["id"] not in BUILT_IN and c["state"] not in ("new", "building", "failed")]
    for card in cards:
        home = folder / "ais" / card["id"]
        shutil.copytree(store.CANDIDATES / card["id"] / "src", home / "src")
        author = {key: card["author"].get(key, "") for key in ("model", "effort", "by")}
        store.write(home / "candidate.json", {**{key: card.get(key) for key in SHOWN}, "author": author})
    living = {*league.living(), "reference"}
    rated = [{"id": n, "name": league.cards[n]["name"], "rating": round(league.rated(n)[0])} for n in living if league.counts.get(n)]
    store.write(folder / "ranking.json", sorted(rated, key=lambda row: -row["rating"]))
    lost = {}
    for row in reversed(league.games):
        for name in {n for n, place in zip(row["seats"], row["places"]) if place > 1} & living:
            if len(lost.setdefault(name, [])) < LOST:
                lost[name].append(row["id"])
    chosen = {game for games in lost.values() for game in games}
    (folder / "games").mkdir()
    rows = [row for row in league.games if row["id"] in chosen and (store.GAMES / f"{row['id']}.json.gz").exists()]
    (folder / "games.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows))
    for row in rows:
        shutil.copy(store.GAMES / f"{row['id']}.json.gz", folder / "games")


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


def publish(folder):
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
    made = api("POST", "git/trees", {"tree": tree})["sha"]  # the whole tree: what is not in the folder goes
    commit = api("POST", "git/commits", {"message": f"The tournament's AIs and results of {store.now()}", "tree": made, "parents": [parent], "author": who, "committer": who})["sha"]
    api("PATCH", "git/refs/heads/main", {"sha": commit, "force": False})
    return f"{REPOSITORY} is at {commit}: {len(tree)} files, {new} of them new"


def refresh():
    """What the league does after a round."""
    folder = store.RUN / "kit"
    shutil.rmtree(folder, ignore_errors=True)
    make(folder)
    said = publish(folder)
    shutil.rmtree(folder)
    return said


if __name__ == "__main__":
    print({"game": game, "make": make, "publish": publish}[sys.argv[1]](*sys.argv[2:]) or "made")

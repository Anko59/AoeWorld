"""Generate review material in the checkout. Only reviewed prose travels with an engine."""

import json
import re
import subprocess
from pathlib import Path

from .. import store

FIRST = "2026-12-22"
SEED = Path(__file__).with_name("december.md")
DAWN = "a30cca4cb3675f1fb586d8b65afd9e84242c025d"
SOURCE = re.compile(r"crates/(?:(?:simulation|sdk|protocol|core)/src/|server/src/gameplay/|[^/]+/src/.*civili[sz]ation)")
EXCLUDE = re.compile(r"(?:^|/)(?:tests?|benches|fixtures|snapshots)(?:/|[._])|_tests?\.rs$")


def what(body):
    section = re.split(r"(?im)^#+\s+[^\w\n]*what\s*$", body, maxsplit=1)
    if len(section) == 1:
        return ""
    prose = re.split(r"(?m)^#|^<!--|^!\[|^https://", section[1])[0]
    return " ".join(prose.split())


def changes(before, after):
    from ..engine import git

    span = [f"{before}..{after}"] if before else [f"--since={FIRST}T00:00:00Z", after]
    log = git("log", "--first-parent", "--format=%x1e%H %s", "--name-only", *span)
    for entry in log.split("\x1e")[1:]:
        subject, *files = entry.splitlines()
        pull = re.search(r"\(#(\d+)\)$", subject)
        paths = [p for p in files if SOURCE.match(p) and not EXCLUDE.search(p)]
        if paths and pull:
            yield int(pull[1]), subject.split()[0], paths


def draft(root, revision):
    from ..engine import REPOSITORY

    base = previous(root)
    rows = []
    for number, sha, paths in changes(base, revision):
        body = subprocess.check_output(["gh", "pr", "view", str(number), "--json", "body", "-q", ".body"],
                                       cwd=REPOSITORY, text=True)
        rows.append(dict(pr=number, commit=sha, source=paths[0], text=what(body), paths=paths))
    path = root / "patches" / f"{revision}.draft.json"
    store.write(path, dict(base=base, revision=revision, short="", changes=rows))
    print(path)


def previous(root):
    if (root / "engine/PATCHNOTES.md").exists():
        return store.read(root / "engine/engine.json")["commit"]
    return DAWN


def reviewed(root, revision):
    base = previous(root)
    old = root / "engine/PATCHNOTES.md"
    history = (old if old.exists() else SEED).read_text()
    if revision == base:
        return history
    path = root / "patches" / f"{revision}.reviewed.json"
    if not path.exists() and not path.with_name(f"{revision}.draft.json").exists():
        draft(root, revision)
    review = store.read(path, {})
    if review.get("base") != base or review.get("revision") != revision or not review.get("short", "").strip():
        raise ValueError(f"Run python3 -m league.history.patches and review changes in {path}")
    choices = {pr: (sha, paths) for pr, sha, paths in changes(base, revision)}
    lines = [f"## @installed@ · {revision[:12]} · {review['short'].strip()}"]
    for row in review["changes"]:
        sha, paths = choices[row["pr"]]
        text = row["text"].strip()
        if not text or row["source"] not in paths or "\n" in text:
            raise ValueError(f"Check PR #{row['pr']} in {path}")
        lines.append(note(row["pr"], sha, row["source"], text))
    return "\n".join(lines) + "\n\n" + history


def note(pr, sha, source, text):
    return f"- {text} (#{pr}, `{source}` at {sha[:12]})"


def notes():
    path = store.ENGINE / "PATCHNOTES.md"
    return (path if path.exists() else SEED).read_text()


def summaries():
    return [line[3:] for line in notes().splitlines() if line.startswith("## ")]


def label(meta):
    revision = meta.get("commit") or "unknown"
    if meta.get("changed"):
        return revision[:12] + "+" + meta["harness_sha256"][:8]
    return revision[:12]


def installed(history, meta):
    revision = label(meta)
    stamp = meta["installed_at"]
    if history.startswith("## @installed@"):
        return history.replace("@installed@", stamp, 1).replace(meta["commit"][:12], revision, 1)
    if revision != history.split(" · ", 2)[1]:
        return f"## {stamp} · {revision} · Same revision. Local changes are outside the merged history.\n\n" + history
    return history


def current():
    return label(store.read(store.ENGINE / "engine.json", {}))


def written(card):
    if card.get("written_on"):
        revision = card["written_on"]
        return revision if "+" in revision else revision[:12]
    if card.get("kind") == "reference":
        return current()
    return at(card.get("created") or "")


def annotated(line, history):
    match = re.match(r"^- (\S+) `[^`]+`: ", line)
    if not match or line.startswith("[engine ", match.end()):
        return line
    return line[:match.end()] + f"[engine {at(match[1], history)}] " + line[match.end():]


def at(timestamp, history=None):
    for line in summaries() if history is None else history:
        start, revision, _ = line.split(" · ", 2)
        if start <= timestamp:
            return revision
    return "unknown"


if __name__ == "__main__":
    from ..engine import git

    draft(store.ROOT, git("rev-parse", "HEAD").strip())

"""One author job, with a new working copy after each round of results."""

import shutil

from .. import build, store

LIMIT = 4
RANKED = 8


def same(author, models):
    model = models.get(author.get("name"))
    return model and all(model.get(k) == author.get(k) for k in ("cli", "model", "effort", "provider"))


def take(league, models, number, limit):
    for card in sorted(league.cards.values(), key=lambda c: c.get("created", "")):
        if card.get("kind") != "open" or card.get("round") != number or card.get("returned") or not card.get("job_id"):
            continue
        name, author = card["id"], card["author"]
        model = models.get(author.get("name"))
        if not same(author, models):
            continue
        if card["state"] not in ("failed", "duplicate", "dropped") and (
                card["state"] != "active" or league.counts.get(name, {}).get("games", 0) < RANKED):
            continue
        prior = store.read(store.checkpoint(card["job_id"]))
        if not prior or prior.get("trial") or prior.get("sitting", 1) >= LIMIT:
            continue
        seconds = round(prior["minutes"] * 60) - author["seconds"]
        if seconds <= 0 or prior.get("spent", 0) + author.get("usd", 0) >= limit:
            continue
        sitting = prior.get("sitting", 1) + 1
        root = prior.get("first", prior["id"])
        job = {key: prior[key] for key in ("kind", "family", "parents", "round", "trial", "brief")}
        job.update(id=f"{root}_s{sitting}", previous=name, first=root, sitting=sitting,
                   title=card["name"], model=model, minutes=seconds / 60,
                   plays=max(0, prior["plays"] - author["plays"]), large=author.get("large", 0),
                   spent=prior.get("spent", 0) + author.get("usd", 0))
        card["returned"] = job["id"]
        store.save(card)
        return job


def restore(worker, previous):
    home = store.CANDIDATES / previous
    worker.copy(home / "src", worker.dir / "src")
    card = store.read(home / "candidate.json")
    store.write(worker.dir / "card.json", {k: card[k] for k in ("name", "idea", "decision_hz", "from")})
    if (home / "NOTES.md").is_file():
        shutil.copy(home / "NOTES.md", worker.dir / "NOTES.md")


def results(league, job):
    name = job.get("previous")
    if not name:
        return ""
    rows = ["", "Entry | game | stage | seat | place | fitness | CPU µs/decision"]
    while name:
        for game in league.games:
            for i, seat in enumerate(game["seats"]):
                if seat == name:
                    rows.append(f"{name} | {game['id']} | {game['stage']} | {i+1} | {game['places'][i]} | "
                                f"{game['fitness'][i]} | {game['cpu_us'][i]}")
        name = league.cards[name].get("previous")
    return "\n".join(rows)


def submit(league, worker):
    previous = worker.job.get("previous")
    if previous:
        prior = league.cards[previous]
        source = worker.good() if worker.early and worker.good().exists() else worker.dir / "src"
        if (worker.dir / "FINISHED").exists() or build.digest(source) == build.digest(store.CANDIDATES / previous / "src"):
            shutil.rmtree(worker.dir / "tmp", ignore_errors=True)
            shutil.rmtree(store.checkpoint(worker.job["id"]).with_suffix(".files"), ignore_errors=True)
            return prior
    card = worker.deliver()
    shutil.rmtree(store.checkpoint(worker.job["id"]).with_suffix(".files"), ignore_errors=True)
    # A later version is a claim, not a result: the earlier one plays on until the games end either.
    league.dirty = True
    league.cards[card["id"]] = card
    return card


def facts(league, worker):
    """One factual continuation, with the original clock and counters still running."""
    job = worker.job
    elapsed = worker.elapsed()
    left = job["minutes"] * 60 - elapsed
    games = job["plays"] - worker.plays
    pending = getattr(worker, "pending_return", False)
    if left <= 0 or not (pending or (elapsed < left and games > 0) or (job.get("previous") and elapsed < 120)):
        return None
    lines = [f"{left / 60:.2f} minutes and {games} games left in this sitting."]
    name = job.get("previous")
    last = next(((g, job["id"]) for g in reversed(worker.practice) if job["id"] in g["seats"]), None)
    if not last and name:
        last = next(((g, name) for g in reversed(league.games) if name in g["seats"]), None)
    if last:
        row, seat = last
        i = row["seats"].index(seat)
        score = row["fitness"][i]
        place = row["places"][i]
        lines.append(f"Last game {row['id']}, {row['ended']}, fitness {score:.3f}, place {place} of {len(row['seats'])}.")
    else:
        lines.append("No game result yet.")
    field = [n for n in league.living() if n in league.ratings]
    if name in field:
        rank = 1 + sum(league.ratings[n][0] > league.ratings[name][0] for n in field)
        lines.append(f"Previous entry ranked {rank} of {len(field)} by rating.")
    if pending:
        lines.append("Your pending request completed. Read answer.txt for the full result. " + worker.last_answer[:1000])
    lines.append("You may continue in this sitting or reply FINISHED to end it now.")
    return " ".join(lines)


def offer(league, worker, note):
    if (worker.job.get("kind") != "open" or worker.early or (worker.process.returncode != 0 and not getattr(worker, "pending_return", False))
            or getattr(worker, "continued", False) or (worker.dir / "FINISHED").exists()
            or worker.waiting_since is not None or worker.refused() or (worker.budget is not None and (worker.near_cap() or worker.switched_off()))):
        return False
    if not (line := facts(league, worker)):
        return False
    try:
        worker.continue_once(line)
    except (OSError, ValueError, KeyError) as error:
        note(f"{worker.job['id']}: continuation unavailable ({type(error).__name__}), keeping the submission")
        return False
    note(f"{worker.job['id']}: same sitting resumed. {line.partition('Your pending request')[0]}")
    return True


def report(cards, card, note):
    """Private, one sample per submission. Replaced entries still used their time."""
    from statistics import median

    groups, recent = {}, []
    for row in sorted(cards.values(), key=lambda c: (c.get("created", ""), c["id"])):
        author = row.get("author", {})
        if row.get("kind") != "open" or "seconds" not in author:
            continue
        key = (row["created"][:10], author["model"], author["effort"])
        groups.setdefault(key, []).append((author["seconds"], author["plays"]))
        recent.append(author["seconds"])
    store.write(store.ROOT / "author-time.json", [
        {"day_utc": day, "model": model, "effort": effort, "entries": len(samples),
         "median_minutes": round(median(s for s, _ in samples) / 60, 2), "median_games": median(p for _, p in samples)}
        for (day, model, effort), samples in sorted(groups.items())
    ])
    author = card["author"]
    note(f"{card['id']}: handed in after {author['seconds'] / 60:.2f} minutes, {author['plays']} games")
    if len(recent) >= 10 and (seconds := median(recent[-10:])) < 600:
        note(f"Last ten hand-ins below 10 minutes median ({seconds / 60:.2f} minutes).")


def take_source(worker, words):
    """Only candidate Rust sources. Never follow a link at the destination."""
    from pathlib import Path
    from tempfile import TemporaryDirectory

    if len(words) not in (1, 2) or words[1:] not in ([], ["--force"]) or not isinstance(words[0], str):
        return "Usage: take <id> [--force]"
    if not words[0] or Path(words[0]).name != words[0] or words[0] not in store.candidates():
        return "Unknown candidate."
    source, target = store.CANDIDATES / words[0] / "src", worker.dir / "src"
    if not (source / "ai.rs").is_file() or source.is_symlink() or any(p.is_symlink() for p in source.rglob("*")):
        return "Source unavailable."
    if target.is_symlink() or not target.is_dir():
        return "Invalid src directory."
    with TemporaryDirectory(dir=store.checkpoint(worker.job["id"]).parent) as staging:
        fresh, old = Path(staging) / "new", Path(staging) / "old"
        worker.copy(source, fresh)
        target.rename(old)
        try:
            if len(words) == 1 and (list(old.iterdir()) != [old / "ai.rs"] or not (old / "ai.rs").is_file() or (old / "ai.rs").is_symlink()
                                    or (old / "ai.rs").read_bytes() != Path(__file__).with_name("minimal.rs").read_bytes()):
                return "Your source has changed. Use take <id> --force to overwrite it."
            fresh.rename(target)
        finally:
            if not target.exists():
                old.rename(target)
    return f"Copied {words[0]} into src."


def priority(card, models):
    author = card.get("author", {})
    return int(bool(author.get("plays"))) + int(bool(same(author, models)))


def grading(cards, counts, models):
    # First get the evidence for a return. Once graded, the ordinary draw applies.
    return [c["id"] for c in sorted(cards.values(), key=lambda c: (-priority(c, models), c["created"], c["id"]))
            if c["state"] == "active" and c.get("kind") == "open" and priority(c, models)
            and counts.get(c["id"], {}).get("games", 0) < RANKED]

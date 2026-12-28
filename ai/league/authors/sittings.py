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
            return prior
    card = worker.deliver()
    if previous:
        league.set(prior, "replaced", f"replaced by {card['id']}")
        league.dirty = True
    league.cards[card["id"]] = card
    return card

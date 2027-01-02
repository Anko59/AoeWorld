"""The public results: the files the web page's publisher reads."""

import calendar
import time

from . import finals, games, pick, rating, store
from .history import patches
from .authors import cost, mutators


def shown(card, champion):
    """A candidate as the page shows it: no paths, no source."""
    state = {"trial": "active", "new": "building"}.get(card["state"], card["state"])
    row = {key: card[key] for key in ("id", "name", "family", "idea", "kind", "parents", "created", "why")}
    row["written_on"] = patches.written(card)
    row["state"] = "champion" if card["id"] == champion else state
    author = card["author"]
    if card["kind"] != "reference":
        spent = author.get("tokens", {})
        row["author"] = {"cli": author["cli"], "model": author["model"], "effort": author["effort"]}
        if author.get("by"):  # what a guest's assistant used is his own affair
            row["author"]["by"] = author["by"]
        else:
            row["author"] |= {
                "input_tokens": spent.get("input", 0) + spent.get("cached", 0),
                "wall_seconds": author.get("wall_seconds"),
                "cached_tokens": spent.get("cached", 0), "minutes": author.get("minutes"), "plays": author.get("plays"),
                "output_tokens": spent.get("output", 0), "seconds": author.get("seconds"), "usd": author.get("usd", 0),
            }
    for key in ("cost", "weight", "load", "originality", "commit"):
        if card.get(key) is not None:
            row[key] = card[key]
    return row


def game_row(game):
    row = {
        "id": game["id"], "round": game["round"], "finished": game["finished_at"], "stage": game["stage"],
        "purpose": game["purpose"],
        "engine": game.get("engine"),
        "realms": game.get("realms", []),
        "map": {"name": game["arena"], "water": bool(game.get("water"))}, "from_minute": game.get("from_minute", 0), "seats": game["seats"], "places": game["places"],
        "end": "last_standing" if game["ended"] == "won" else "cap",
        "game_minutes": game["game_minutes"], "failed": game["failed"],
        **({"pacts": game["pacts"]} if game.get("pacts") else {}),  # relatives that were allied in it: they do not count there
    }
    if game.get("notable"):
        row["notable"] = game["notable"]
    return row


def at_work(mutator):
    """One running mutator, for whoever wants to see what it does at this moment."""
    doing = {"playing": "playing", "building": "compiling", "waiting": "waiting for the machine"}
    job = mutator.job
    return {
        "id": job["id"], "name": job["model"]["name"], "model": job["model"]["model"], "effort": job["model"]["effort"],
        "job": job["kind"], "brief": job["title"], "from": job["parents"],
        "doing": doing.get(getattr(mutator, "serving", None), "thinking"),
        "minutes": round(mutator.elapsed() / 60), "of_minutes": job["minutes"],
        "practice_games": mutator.plays, "answers": mutator.checks, "usd": round(mutator.usd(), 4),
    }


def limits(league):
    """What the ranking does not cover, in plain sentences."""
    sizes = [f"{games.STAGES[stage]['seats']} realms on {league.arenas[stage][0]['cut'][2]} x {league.arenas[stage][0]['cut'][3]} tiles"
             for stage in pick.GAMES_PER_MAP if league.arenas.get(stage)]
    said = [f"Regular ranked games have {' or '.join(sizes)}."] if sizes else []
    if any(g["stage"] in pick.WORLDS for g in league.games):
        said.append("Each night 99 AI seats count in a separate six-hour setting on the benchmark engine, even when it differs from this round. The scripted player sits out the ranking. See Games for the engine and predictions from smaller fields.")
    if not league.arenas.get("ffa50"):
        said.append("Games of 50 realms are off: there is no map for them.")
    known = [kind for kind, row in league.basis.items() if row.get("learned")]
    said.append("Which size and length the next games have is decided by what they tell about the biggest games for their time. " + (
        f"Learned from games so far: {', '.join(known)}." if known else "How well small games predict the biggest is still a guess: too few of the biggest were played."))
    said.insert(0, "The first eight ranked games give priority to entries from the current roster and those tested in games. "
                "Other seats go to AIs for which it is still open whether they are among the best five, or the best "
                f"of all. An AI whose chance for that falls under {pick.UNLIKELY:.0%} gets no more games. It is judged against those that think no longer than it does, and against those whose play takes no more of the game server; the better chance counts. So the league keeps the strongest AI, the strongest that thinks little and the strongest that is light to play against. Who is really stronger than the old AI is proven in a final.")
    said.insert(1, "A new AI plays one duel as a check that its program works, unless a practice game that counts has shown it. Duels count only a little "
                f"for the ranking: in the same computing time one tells about {pick.worth('duel') / pick.worth('ffa20-90'):.0%} of what a game of 20 realms does, and that number is itself uncertain.")
    said.append("Practice games of an author count too, for all who play in them, when the league chose the map and the opponents: for the author's own AI "
                "only if the very program that played is the one handed in. A game against a rival the author named counts for nobody.")
    said.append("From round 2 on, finals are played on maps that no ranked game uses." if league.arenas.get("final") else
                "Finals are played on the same maps as the ranked games, so they do not show how an AI does on a map it was not bred on.")
    said.append("AIs may make alliances, but not with one of their own family, that is one built mostly on the same founder. Until 26 December copies of one AI could "
                "ally with each other; in those games they do not count, all others do." if store.control()["pacts"] else "Alliances rest: the game refuses every pact between AIs.")
    if not games.CIVILISATIONS.exists():
        said.append("Every realm plays the same civilization.")
    said.append(f"Most ranked games stop after 60 minutes of game time, some after 150 or on wide maps 90, those of a final after {games.FINAL_MINUTES}. Realms still standing then are told apart by their strength.")
    from .guest.lending import plan
    progress = store.read(store.ROOT / "lending/actions/progress.json", {})
    if progress and progress["identity"] == plan.identity():
        said.insert(0, progress["text"])
    return said + store.read(store.ROOT / "limits.json", [])  # what is known to be wrong in this round


def settings_told(league):
    """Every kind of ranked game, what it tells, and whether that was learned from games or is still a guess."""
    found = getattr(league, "gains", {})
    nightly = [{"setting": kind, "realms": int(kind.split("-")[0][3:]) - 1, "minutes": pick.length(kind), "nightly": True, **league.basis.get(kind, {})}  # one seat is the scripted player's
               for kind in league.settings if kind.split("-")[0] in pick.WORLDS]
    return nightly + [{"setting": kind, "realms": games.STAGES[kind.split("-")[0]]["seats"], "minutes": pick.length(kind) if "-" in kind else None, "from_save": pick.saved(kind), "wide": pick.form(kind) == "wide",
             "core_seconds": round(seconds), "shows": round(shown, 2), "lasting_error": round(error, 3), "gain": round(found[kind] * 1e6, 2) if kind in found else None,
             **league.basis.get(kind, {})} for kind, (shown, _, seconds, error) in league.settings.items()
            if kind.split("-")[0] not in pick.WORLDS and (pick.form(kind) != "wide" or league.arenas.get("ffa20-wide"))]


def by_kind(league):
    """{AI: {kind of map: [starts, mean fitness, as many times an even share]}} of the ranked games."""
    out = {}
    for game in rating.counted(league.games):
        if game["stage"] not in pick.RANKED or game["purpose"] != "league":
            continue
        kind = f"{'water' if game.get('water') else 'land'}-{'save' if game.get('from_minute') else 'wide' if game.get('wide') else len(game['seats'])}"
        if game["stage"] in pick.WORLDS:
            kind = "night-100"
        even = sum(game["fitness"]) / len(game["fitness"]) or 1
        for name, own in zip(game["seats"], game["fitness"]):
            row = out.setdefault(name, {}).setdefault(kind, [0, 0.0, 0.0])
            row[0], row[1], row[2] = row[0] + 1, row[1] + own, row[2] + own / even
    return {name: {kind: [n, round(own / n, 3), round(times / n, 2)] for kind, (n, own, times) in kinds.items()} for name, kinds in out.items() if name != pick.STRANGER}


def postponed(league):
    """Jobs that wait for their turn, were put off, or ended without an AI."""
    rows = [(job, "waits for its turn" if job.get("queued") else "put off: its subscription is used up for now, or its model does not answer")
            for job in store.read(store.ROOT / "jobs.json", {}).get("again", [])]
    later = {job["id"] for job, _ in rows} | {c.get("job_id") for c in league.cards.values()}
    for path in sorted((store.ROOT / "assignments").glob("*.json")):
        job = store.read(path)
        if job and job.get("ended") and job["id"] not in later and job["id"] not in league.cards:
            rows.append((job, job["ended"]))
    return [{"name": job["model"]["name"], "brief": job["title"], "why": why} for job, why in rows]


KNOWN = 40  # points of error; one of whom nothing is known has about 70


def champion(league):
    """The best AI that is not the old one, once its rating is known well enough to say so."""
    sure = [
        c for c in league.cards.values()
        if c["state"] == "active" and c["kind"] != "reference" and league.rated(c["id"])[1] < KNOWN
    ]
    best = max(sure, key=lambda c: league.rated(c["id"])[0], default=None)
    return best["id"] if best and league.rated(best["id"])[0] > 1500 else None


def chapters(cards):
    """Past standings, once at startup. Keep only the public contestants and the five rating fields."""
    previous = store.ROOT / "kings" / "previous"
    change = store.read(previous / "regraded.json", {}).get("regraded")
    out = {"opening": [], "fitness": [], "regraded": []}
    for path in (store.ROOT / "results-history-before-fitness.jsonl", previous / "results" / "history.jsonl"):
        for row in store.lines(path):
            if not isinstance(row, dict) or row.get("id") not in cards or not isinstance(row.get("time"), str):
                continue
            if not all(isinstance(row.get(key), (int, float)) for key in ("rating", "error", "games")) or row["games"] <= 0:
                continue
            key = "opening" if path.parent == store.ROOT else "regraded" if change and row["time"] >= change else "fitness"
            out[key].append({field: row[field] for field in ("time", "id", "rating", "error", "games")})
    return out


class Report:
    """What was already told, so each line is written once."""

    def __init__(self):
        self.ais = {}
        self.games = {row["id"] for row in store.lines(store.RESULTS / "games.jsonl")}
        self.rated_games = len(self.games)
        self.rated = False  # the ratings are told once at every start: all games may have been graded again
        self.written = {}  # id -> ranked games in its last row of the history
        self.places = None

    def update(self, league):
        places = {a["name"]: a["at"] for rows in league.arenas.values() for a in rows if "at" in a}
        if places != self.places:
            store.write(store.RESULTS / "places.json", places)
            self.places = places
        best = champion(league)
        for card in league.cards.values():
            row = shown(card, best)
            if self.ais.get(card["id"]) != row:
                store.write(store.RESULTS / "candidates" / card["id"] / "candidate.json", row)
                self.ais[card["id"]] = row
        fresh = [game for game in league.games if game["id"] not in self.games]
        for game in fresh:
            store.append("games.jsonl", game_row(game))
            self.games.add(game["id"])
        if not fresh and self.rated:
            return
        if not self.rated:
            store.write(store.RESULTS / "chapters.json", chapters(league.cards))
        self.rated = True
        at, none, kinds = store.now(), {"games": 0, "wins": 0}, by_kind(league)
        costs = cost.report(league)
        rows = [
            {"id": name, "rating": round(points), "play_cost": costs.get(name),
             "thinking_us_per_decision": costs.get(name, {}).get("thinking_us_per_decision"),
             "selection_us_per_decision": league.cards.get(name, {}).get("cost", {}).get("cpu_us_per_decision"),
             "error": round(error), **league.counts.get(name, none),
             "starts": league.starts.get(name), "by_kind": kinds.get(name, {})}
            for name, (points, error) in league.ratings.items()
        ]
        store.write(store.RESULTS / "ratings.json", {"updated": at, "round": store.control()["round"], "best_of_level": rating.best(league), "best_of_load": rating.best(league, "load"), "rows": rows})
        if len(self.games) >= self.rated_games + 10 or not self.rated_games:
            self.rated_games = len(self.games)
            for row in rows:
                # Also one that is out of the league but plays in a final.
                if row["games"] != self.written.get(row["id"]):
                    self.written[row["id"]] = row["games"]
                    store.append("history.jsonl", {"time": at, **row})


def report(service, settings):
    told = getattr(service, "report", None)
    if told is None:
        told = service.report = Report()
    told.update(service.league)
    state = {"run": "running", "pause": "paused", "stop": "stopped"}[settings["state"]]
    if getattr(service, "said", None) != state:
        service.said, service.since = state, store.now()
    recent = [g for g in service.league.games if stamp(g["finished_at"]) > time.time() - 3600]
    spent = service.league.spent()
    playing = [g.spec for g, _ in service.games if g.spec["purpose"] != "practice" and not g.frozen]
    store.write(store.RESULTS / "status.json", {
        **store.read(store.ROOT / "regraded.json", {}),  # {"regraded": when all games got the fitness of today}
        "state": state, "since": service.since, "round": settings["round"], "now": sentence(service, playing),
        "games_per_hour": len(recent), "authors_running": len(service.mutators),
        "running": [
            {"id": g.spec["id"], "stage": g.spec["stage"], "purpose": g.spec["purpose"], "map": g.spec["arena"]["name"],
             "minutes": round(((g.frozen or time.time()) - g.started) / 60, 1), "memory_mb": g.memory, "frozen": bool(g.frozen),
             "ais": sorted(set(g.spec["seats"]))} for g, _ in service.games
        ],
        "mutators": [at_work(m) for m in service.mutators],
        "waiting": [{"id": c["id"], "state": c["state"], "why": c["why"]} for c in service.league.cards.values()
                    if c["state"] in ("new", "building", "trial")],
        "limits": limits(service.league) + ([] if getattr(service, "big", True) else ["Games of 50 realms are off at the moment: too little memory is free, or the machine has other work soon."]),
        "patches": patches.summaries(),
        "settings": settings_told(service.league),
        "postponed": postponed(service.league),
        "costs": [{"name": m["name"], "on": m["on"], "jobs": m["jobs"], "usd": round(spent.get(m["name"], 0), 2), "cap_usd": m.get("cap_usd")}
                  for m in mutators.roster()],
        **final_at_work(service.league),
    })


def final_at_work(league):
    """The final being played, for the page: nothing without one."""
    row = finals.running()
    if not row:
        return {}
    return {"final": {"round": row["round"], "ais": row["ais"], "games": len(finals.played(league, row)), "of_games": row["of_games"]}}


def sentence(service, playing):
    cards = service.league.cards.values()
    trials = sum(c["state"] in ("new", "building", "trial") for c in cards)
    alive = sum(c["state"] == "active" for c in cards)
    waiting = sum(bool(g.frozen) for g, _ in service.games)
    room = "" if service.workers else f"; {waiting} games frozen to make room, a game server may have run in the last five minutes"
    return f"{len(playing)} games running, {alive} AIs in the league, {trials} new ones being tested{room}"


def stamp(text):
    return calendar.timegm(time.strptime(text, "%Y-%m-%dT%H:%M:%SZ"))

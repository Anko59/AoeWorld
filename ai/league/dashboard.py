"""The public results: the files the web page's publisher reads (docs/site.md, "The AI tournament")."""

import calendar
import time

from . import store


def shown(card, champion):
    """A candidate as the page shows it: no paths, no source."""
    state = {"trial": "active", "new": "building"}.get(card["state"], card["state"])
    row = {key: card[key] for key in ("id", "name", "family", "idea", "kind", "parents", "created", "why")}
    row["state"] = "champion" if card["id"] == champion else state
    author = card["author"]
    if card["kind"] != "reference":
        spent = author.get("tokens", {})
        row["author"] = {
            "cli": author["cli"], "model": author["model"], "effort": author["effort"],
            "input_tokens": spent.get("input", 0) + spent.get("cached", 0),
            "cached_tokens": spent.get("cached", 0),
            "output_tokens": spent.get("output", 0), "seconds": author.get("seconds"),
        }
    for key in ("cost", "originality"):
        if card.get(key) is not None:
            row[key] = card[key]
    return row


def game_row(game):
    row = {
        "id": game["id"], "round": game["round"], "finished": game["finished_at"], "stage": game["stage"],
        "map": {"name": game["arena"]}, "seats": game["seats"], "places": game["places"],
        "end": "last_standing" if game["ended"] == "won" else "cap",
        "game_minutes": game["game_minutes"], "failed": game["failed"],
    }
    if game.get("notable"):
        row["notable"] = game["notable"]
    return row


def champion(league):
    """The best AI that is not today's, once its rating is known well enough to say so."""
    sure = [
        c for c in league.cards.values()
        if c["state"] == "active" and c["kind"] != "reference" and league.rated(c["id"])[1] < 90
    ]
    best = max(sure, key=lambda c: league.rated(c["id"])[0], default=None)
    return best["id"] if best and league.rated(best["id"])[0] > 1500 else None


class Report:
    """What was already told, so each line is written once."""

    def __init__(self):
        self.ais = {}
        self.games = {row["id"] for row in store.lines(store.RESULTS / "games.jsonl")}
        self.rated_games = len(self.games)

    def update(self, league):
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
        if not fresh:
            return
        at, none = store.now(), {"games": 0, "wins": 0}
        rows = [
            {"id": name, "rating": round(points), "error": round(error), **league.counts.get(name, none)}
            for name, (points, error) in league.ratings.items()
        ]
        store.write(store.RESULTS / "ratings.json", {"updated": at, "round": store.control()["round"], "rows": rows})
        if len(self.games) >= self.rated_games + 10 or not self.rated_games:
            self.rated_games = len(self.games)
            for row in rows:
                if league.cards[row["id"]]["state"] in ("active", "trial"):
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
    playing = [g.spec for g, _ in service.games if g.spec["purpose"] != "author"]
    store.write(store.RESULTS / "status.json", {
        "state": state, "since": service.since, "round": settings["round"], "now": sentence(service, playing),
        "games_per_hour": len(recent), "authors_running": len(service.authors),
        "running": [
            {"stage": s["stage"], "map": s["arena"]["name"], "ais": sorted(set(s["seats"]))} for s in playing
        ],
        "authors": [{"model": a.job["model"]["model"], "brief": a.job["title"]} for a in service.authors],
    })


def sentence(service, playing):
    cards = service.league.cards.values()
    trials = sum(c["state"] in ("new", "building", "trial") for c in cards)
    alive = sum(c["state"] == "active" for c in cards)
    return f"{len(playing)} games running, {alive} AIs in the league, {trials} new ones being tested"


def stamp(text):
    return calendar.timegm(time.strptime(text, "%Y-%m-%dT%H:%M:%SZ"))

"""What the league knows and decides: which candidates live, who plays whom, what mutators are asked and told."""

import json
import math
import random
import re

from . import briefs, games, mutators, rating, store, style

ACTIVE = 14  # most AIs that keep playing: the best of each style
TRIAL = ("example", "reference", "peer")  # duels that only sort out what does not work
RANKED = "ffa20"  # the games that make the ranking: all against all on large maps
FIELD = (4, 6)  # fewest and most AIs in one series: a small one gives a new AI its first 20 starts soon
KNOWN = 200  # starts after which an AI rests until a final: more games would tell little
WORTH, NOISE = 0.05, 0.4  # a lead over today's AI worth looking for; how much one start scatters
TRIAL_USD, JOB_USD = 0.50, 0.85  # what one job of a model that costs money may cost at most
# The jobs of a round of 24: 14 improve an AI, five join two, five start from scratch; new ideas early.
JOBS = [{"i": "improve", "c": "combine", "s": "scratch"}[letter] for letter in "sisiiciisiiciisciicisici"]
TRIAL_MINUTES, TRIAL_PLAYS = 20, 2  # the small first job of a model that never wrote an AI
LIGHT, MIDDLE, HEAVY = 3_000, 10_000, 25_000  # microseconds of processor time per decision; over HEAVY is out
BUILT_IN = {
    "reference": ("Today's AI", "today's AI", "The AI that plays in the game today, unchanged. The yardstick: its rating stays at 1500."),
    "example": ("The example", "example", "The small example every AI from scratch starts from. An AI that cannot beat it is dropped."),
}


class League:
    def __init__(self, clock=store.now):
        self.clock = clock
        self.cards = store.candidates()
        for card in self.cards.values():
            if card["state"] == "building":  # cut off by a restart
                card["state"] = "new"
        for name, (title, family, idea) in BUILT_IN.items():
            if name not in self.cards:
                self.cards[name] = {
                    "id": name, "name": title, "idea": idea, "family": family, "kind": "reference",
                    "brief": "", "parents": [], "author": {"cli": "hand", "model": "hand", "effort": ""},
                    "round": 0, "created": "2026-12-22T00:00:00Z", "decision_hz": 2.0,
                    "state": "active", "why": "always plays",
                }
                store.save(self.cards[name])
        self.games = [games.measured(g) for g in store.lines(store.ROOT / "games.jsonl") if g["purpose"] != "practice"]
        self.arenas = store.read(store.ROOT / "arenas.json", {})
        self.ratings, self.counts, self.seen, self.starts, self.ahead, self.spread = {}, {}, {}, {}, {}, None
        self.dirty = True
        self.refresh()

    # ----- results -------------------------------------------------------------------------

    def notable(self, game):
        """Why a game is worth watching, or `None`: a first win over today's AI, or a big upset."""
        if game["ended"] != "won":
            return None
        winner = game["seats"][game["places"].index(1)]
        losers = [n for n, place in zip(game["seats"], game["places"]) if place > 1 and n != winner]
        if winner in BUILT_IN or not losers:
            return None
        name = self.cards[winner]["name"]
        if "reference" in losers and not any(
            winner in g["seats"] and "reference" in g["seats"] and g["ended"] == "won"
            and g["places"][g["seats"].index(winner)] == 1 for g in self.games
        ):
            return f"{name} beats today's AI for the first time"
        best = max(losers, key=lambda n: self.rated(n)[0])
        if self.played(winner) >= 5 and self.rated(best)[0] - self.rated(winner)[0] > 200:
            return f"{name} beats the much stronger {self.cards[best]['name']}"
        return None

    def add(self, row):
        if row["purpose"] != "practice" and (why := self.notable(row)):
            row["notable"] = why
        with open(store.ROOT / "games.jsonl", "a") as out:
            out.write(json.dumps(row) + "\n")
        if row["purpose"] != "practice":
            self.games.append(row)
            self.dirty = True

    def broke(self, spec, why):
        """A game that ended without a result, over its time or memory limit. A trial charges the
        candidate on trial. In a league game nobody knows whose fault it was: whoever is in such
        games most often goes."""
        for series in (rows := self.open_series()):
            if series["id"] == spec.get("series"):
                series["broken"].append(spec["turn"])
                store.write(store.ROOT / "series.json", rows)
        trial = [self.cards[n] for n in spec["seats"] if self.cards[n]["state"] == "trial"]
        others = [self.cards[n] for n in set(spec["seats"]) if n not in BUILT_IN and self.cards[n]["state"] == "active"]
        for card in trial or others:
            card["broken"] = card.get("broken", 0) + 1
            store.save(card)
        if trial:
            if trial[0]["broken"] >= 2:
                self.set(trial[0], "failed", f"two of its trial games ended without a result ({why})")
            return
        worst = max(others, key=self.breaks, default=None)
        if worst and worst["broken"] >= 3 and self.breaks(worst) > 0.2:
            self.set(worst, "dropped", f"{worst['broken']} of its games ended without a result ({why})")

    def breaks(self, card):
        broken = card.get("broken", 0)
        return broken / max(1, broken + self.played(card["id"]))

    def refresh(self):
        """New ratings, styles and costs; then who stays."""
        if not self.dirty:
            return False
        self.dirty = False
        ranked = [g for g in self.games if g["stage"] == RANKED]
        self.ratings, self.starts = rating.rate(ranked), rating.starts(ranked)
        self.ahead = rating.versus(ranked)
        seen, counts, styles = {}, {}, {}
        for game in self.games:
            for index, name in enumerate(game["seats"]):
                seen.setdefault(name, []).append((game, index))
        for name, rows in seen.items():
            card = self.cards.get(name)
            if not card:
                continue
            ranked = [(g, i) for g, i in rows if g["stage"] == RANKED]
            wins = sum(g["places"][i] == 1 and g["ended"] == "won" for g, i in ranked)
            counts[name] = {"games": len({g["id"] for g, _ in ranked}), "wins": wins}
            self.seen[name] = len({g["id"] for g, _ in rows})
            styles[name] = [g["styles"][i] for g, i in rows]
            card["style"], card["style_games"] = style.mean(styles[name]), self.seen[name]
            costs = sorted(g["cpu_us"][i] for g, i in rows)
            cost = costs[len(costs) // 2]
            card["cost"] = {"cpu_us_per_decision": cost}
            card["weight"] = "light" if cost <= LIGHT else "middle" if cost <= MIDDLE else "heavy"
        self.counts, self.spread = counts, style.spread(styles)
        self.select()
        return True

    def rated(self, name):
        return self.ratings.get(name, (rating.CENTRE - 100, 350.0))

    def played(self, name):
        return self.seen.get(name, 0)

    def set(self, card, state, why):
        if (card["state"], card["why"]) != (state, why):
            card["state"], card["why"] = state, why
            card["changed"] = self.clock()
        store.save(card)

    def select(self):
        """Ends trials, then keeps the best AI of each style and drops the rest."""
        for card in [c for c in self.cards.values() if c["state"] == "trial"]:
            self.judge_trial(card)
        pool = [c for c in self.cards.values() if c["state"] == "active" and c["kind"] != "reference" and c.get("style")]
        for card in pool[:]:
            row = self.ahead.get(card["id"])
            # The rule is fixed for every AI alike, and only ever ends one: luck cannot make a winner here.
            if row and row["starts"] >= 20 and row["lead"] + 1.64 * NOISE / math.sqrt(row["starts"]) < WORTH:
                self.set(card, "dropped", f"not better than today's AI: a lead of {row['lead']:+.2f} from {row['starts']} equal starts")
                pool.remove(card)
        for card in pool:
            others = [style.between(card, c, self.spread) for c in self.cards.values() if c.get("style") and c["id"] != card["id"]]
            card["originality"] = round(min(others), 3) if others else None
        # Today's AI holds its own style: what plays like it must clearly beat it.
        field = pool + [c for c in self.cards.values() if c["id"] == "reference" and c.get("style")]
        kept, copies = style.keep(field, {c["id"]: self.rated(c["id"]) for c in field}, ACTIVE + 1, self.spread)
        for card in pool:
            # A copy that does better so far gets the games that can show it.
            twin = copies.get(card["id"])
            if card["id"] in kept or (twin and self.had(card["id"]) < KNOWN / 2 and self.rated(card["id"])[0] > self.rated(twin)[0]):
                store.save(card)
            elif card["id"] in copies:
                self.set(card, "duplicate", f"plays like {self.cards[copies[card['id']]]['name']} and is not clearly better")
            else:
                self.set(card, "dropped", f"weaker than {ACTIVE} AIs of other styles")

    def judge_trial(self, card):
        mine = [g for g in self.games if card["id"] in g["seats"]]
        broken = [g for g in mine for f in g["failed"] if g["seats"][f["seat"]] == card["id"]]
        lost = [g for g in mine if g["places"][g["seats"].index(card["id"])] > 1]
        example = [g for g in lost if "example" in g["seats"]]
        cost = card.get("cost", {}).get("cpu_us_per_decision", 0)
        if len(broken) >= 2:
            self.set(card, "failed", f"its program failed in {len(broken)} games")
        elif len(example) >= 2:
            self.set(card, "dropped", "lost twice to the example")
        elif cost > HEAVY:
            self.set(card, "dropped", f"too heavy: {cost / 1000:.0f} ms of computing per decision")
        elif len(mine) >= len(TRIAL):
            # Weak is not enough to go while the style is new: `select` decides that by style.
            self.set(card, "active", "passed its trial duels")

    # ----- pairing -------------------------------------------------------------------------

    def next_trial(self, running):
        """The next trial duel of a new candidate, or `None`. `running`: specs of running games."""
        for card in sorted(self.cards.values(), key=lambda c: c["created"]):
            if card["state"] != "trial":
                continue
            name = card["id"]
            mine = [g for g in self.games if name in g["seats"]]
            waiting = sum(name in spec["seats"] for spec in running)
            step = len(mine) + waiting
            # The first game alone: a hopeless candidate costs one short duel, not three.
            if waiting >= (1 if not mine else 2) or step >= len(TRIAL):
                continue
            rival = TRIAL[step]
            if mine and rival == "reference" and any("example" in g["seats"] and g["places"][g["seats"].index(name)] > 1 for g in mine):
                if sum("example" in g["seats"] for g in mine) < 2:
                    rival = "example"
            if rival == "peer":
                rival = self.peer(name)
            return self.spec("duel", [name, rival], step, "trial")
        return None

    def peer(self, name):
        others = [c["id"] for c in self.cards.values() if c["state"] == "active" and c["id"] not in (name, "example")]
        faced = [n for g in self.games if name in g["seats"] for n in g["seats"]]
        mine = self.rated(name)[0]
        return min(others, key=lambda o: (faced.count(o), abs(self.rated(o)[0] - mine)))

    def had(self, name):
        """How many starts it had that today's AI played too."""
        return self.ahead.get(name, {"starts": 0})["starts"]

    def open_series(self):
        return store.read(store.ROOT / "series.json", [])

    def next_game(self, running):
        """The next ranked game. A series is one map with one seed, played as often as it has AIs: each
        time all move one seat on, so every AI plays every start and is compared with the others there."""
        rows, chosen = [], None
        final = store.read(store.ROOT / "final.json")
        if final:
            final = [n for n in final["ais"] if self.cards[n]["state"] != "failed"]
        for series in self.open_series():
            if final and series["order"] != final:
                rows.append(series)  # goes on after the final
                continue
            if not final and all(n == "reference" or self.had(n) >= KNOWN for n in series["order"]):
                continue  # what a final left over: all of them rest now
            played = [g["turn"] for g in self.games if g.get("series") == series["id"]] + series["broken"]
            under_way = [s["turn"] for s in running if s.get("series") == series["id"]]
            turns = [t for t in range(len(series["order"])) if t not in played]
            if not turns or any(self.cards[n]["state"] == "failed" for n in series["order"]):
                continue
            rows.append(series)
            turns = [t for t in turns if t not in under_way]
            if turns and not chosen:
                chosen = (series, turns[0])
        living = [c["id"] for c in self.cards.values() if c["state"] == "active" and c["id"] != "example"]
        waiting = [n for n in living if n not in BUILT_IN and not self.had(n) and not any(n in s["order"] for s in rows)]
        if not chosen or (waiting and not final):
            if len(living) < 2 or not self.arenas.get(RANKED):
                return None
            made = store.read(store.ROOT / "jobs.json", {})
            number = made.get("series", 0)
            store.write(store.ROOT / "jobs.json", {**made, "series": number + 1})
            chance = random.Random(f"series-{number}")
            # Today's AI is always in, as the yardstick; then those with the fewest starts, then the strong ones.
            order = sorted(living, key=lambda n: (n != "reference", n not in waiting, min(self.had(n), KNOWN), -self.rated(n)[0]))
            order = order[:max(FIELD[0], min(FIELD[1], sum(n == "reference" or self.had(n) < KNOWN for n in order)))]
            chance.shuffle(order)
            order = final or order
            arenas = self.arenas[RANKED]
            series = {"id": f"s{number:04}", "arena": arenas[number % len(arenas)], "seed": chance.randrange(1, 10**6),
                      "order": order, "broken": [], "minutes": games.FINAL_MINUTES if final else games.STAGES[RANKED]["minutes"]}
            rows.append(series)
            chosen = (series, 0)
        store.write(store.ROOT / "series.json", rows)
        series, turn = chosen
        order = series["order"]
        return {
            "id": f"{series['id']}-{turn:02}", "round": store.control()["round"], "stage": RANKED, "purpose": "league",
            "arena": series["arena"], "seed": series["seed"], "series": series["id"], "turn": turn,
            "seats": [order[(seat + turn) % len(order)] for seat in range(games.STAGES[RANKED]["seats"])],
            "minutes": series.get("minutes", 150),
        }

    def final(self, count):
        """From now on only the best `count` AIs and today's play ranked games, and only those games prove
        who is stronger: being the best of many in earlier games is partly luck."""
        # One proven better than today's AI over many starts comes back, also when it plays like another.
        proven = {n for n, row in self.ahead.items() if row["starts"] >= KNOWN and (row["range"][0] or 0) > 0}
        able = [n for n, card in self.cards.items() if n not in BUILT_IN and self.counts.get(n, {"games": 0})["games"] > 2
                and (card["state"] == "active" or (card["state"] == "duplicate" and n in proven))]
        best = sorted(able, key=lambda n: -self.rated(n)[0])[:count]
        # Ranked games stop early. An AI made for the late game gets its place too: one that still clearly gains
        # at the end of them, when its rating with its uncertainty reaches the last of the best.
        late = [n for n, card in self.cards.items() if n not in best and n not in BUILT_IN and best and self.counts.get(n, {"games": 0})["games"] > 2
                and (n in able or card["why"].startswith("not better")) and sum(self.rated(n)) >= self.rated(best[-1])[0]]
        records = {n: [] for n in late}
        for game in self.games:
            wanted = [n for n in late if game["stage"] == RANKED and n in game["seats"]]
            series = games.stored(game["id"])["result"]["series"] if wanted else None
            for name in wanted:
                records[name].append((game["seats"], series))
        gains = {n: rating.growth(records[n], n) for n in late}
        late = [n for n in late if gains[n][0] > 2 * gains[n][1]]
        row = {"ais": [*best, *late, "reference"], "since": store.now(), "chosen_from": len(able), "late": late,
               "ratings_then": {n: [round(x) for x in self.rated(n)] for n in [*best, *late]}}
        store.write(store.ROOT / "final.json", row)
        return row

    def spec(self, stage, seats, number, purpose, minutes=None):
        """One game: the arena, the seed and the seat order all follow from its number."""
        key = f"{purpose}-{stage}-{number}-{'-'.join(seats)}-{len(self.games)}"
        chance = random.Random(key)
        seats = list(seats)
        chance.shuffle(seats)
        out = {
            "id": f"{stage}-{len(self.games):05}-{chance.randrange(16**5):05x}",
            "round": store.control()["round"], "stage": stage, "purpose": purpose,
            "arena": chance.choice(self.arenas[stage]), "seats": seats, "seed": chance.randrange(1, 10**6),
        }
        if minutes:
            out["minutes"] = minutes
        return out

    # ----- mutators ------------------------------------------------------------------------

    def trial(self, entry, made):
        """`None` when the model needs no trial, else "due", "running", "passed" or "failed"."""
        if not entry.get("trial"):
            return None
        job = made.get("trials", {}).get(entry["name"])
        if job in (None, "failed"):
            return "failed" if job else "due"
        card = self.cards.get(job)
        if not card or card["state"] in ("new", "building"):
            return "running"
        return "failed" if card["state"] == "failed" else "passed"

    def open_jobs(self, entry, roster, made):
        """How many jobs a model still has. Those of a model that failed its trial go to its family."""
        done = made.get("by", {})
        family = [m for m in roster if m["family"] == entry["family"]]
        fit = [m for m in family if m["on"] and self.trial(m, made) != "failed"]
        if entry not in fit:
            return 0
        failed = [m for m in family if m["on"] and m not in fit]
        extra = sum(m["jobs"] - done.get(m["name"], 0) for m in failed) if entry is fit[0] else 0
        return entry["jobs"] + extra - done.get(entry["name"], 0)

    def next_mutator(self, roster, free, made):
        """Whose turn it is: a trial that is due first, else the model with the most jobs open."""
        ready = [m for m in free if self.trial(m, made) in (None, "passed", "due") and self.open_jobs(m, roster, made) > 0]
        due = [m for m in ready if self.trial(m, made) == "due"]
        return (due or sorted(ready, key=lambda m: made.get("by", {}).get(m["name"], 0) / m["jobs"]) or [None])[0]

    def choose(self, kind, model, made):
        """What to start from: strong, not already the parent of many, and new to this model."""
        kids = [p for c in self.cards.values() for p in c["parents"]]
        used = made.get("parents", {}).get(model["name"], [])
        living = [c for c in self.cards.values() if c["state"] == "active" and c["id"] != "example"]
        fresh = [c for c in living if c["id"] not in used] or living
        worth = {c["id"]: self.rated(c["id"])[0] - 120 * kids.count(c["id"]) for c in living}
        own = [c for c in living if c["id"] not in BUILT_IN]
        if kind == "combine" and len(own) >= 2:
            first = max([c for c in own if c in fresh] or own, key=lambda c: worth[c["id"]])
            far = lambda c: style.between(first, c, self.spread) if c.get("style") and first.get("style") else 0
            return kind, [first, max((c for c in own if c is not first), key=lambda c: worth[c["id"]] + 400 * (far(c) or 0))]
        return "improve", [max(fresh, key=lambda c: worth[c["id"]])]

    def next_job(self, roster, free):
        """The next brief, its mutator out of `free` (those of the roster that may start now) and the
        AIs it starts from; nothing once all jobs of the roster are given out."""
        made = {"count": 0, "scratch": 0, "reference": 0, **store.read(store.ROOT / "jobs.json", {})}
        settings = store.control()
        for job in made.get("again", []):
            if any(m["name"] == job["model"]["name"] for m in free):
                made["again"].remove(job)
                job.pop("queued", None)  # handed out by hand, not put off
                store.write(store.ROOT / "jobs.json", made)
                return job, [self.cards[p] for p in job["parents"] if p not in BUILT_IN]
        model = self.next_mutator(roster, free, made)
        if not model:
            return None, []
        trial = self.trial(model, made) == "due"
        kind, parents = "improve" if trial else JOBS[made["count"] % len(JOBS)], []
        if kind != "scratch":
            kind, parents = self.choose(kind, model, made)
        if trial:
            title, text = f"trial of {model['name']}", briefs.TRIAL
        elif kind == "scratch":
            title, text = briefs.SCRATCH[made["scratch"] % len(briefs.SCRATCH)]
            made["scratch"] += 1
        elif kind == "combine":
            title, text = f"{parents[0]['name']} and {parents[1]['name']}", briefs.COMBINE
        elif parents[0]["id"] == "reference":
            title, text = briefs.REFERENCE[made["reference"] % len(briefs.REFERENCE)]
            made["reference"] += 1
        else:
            title, text = f"a better {parents[0]['name']}", briefs.IMPROVE
        round_, name = settings["round"], model["name"]
        slug = re.sub(r"[^a-z0-9]+", "_", title.lower()).strip("_")[:28].strip("_")
        ident = f"r{round_}_{slug}" + "_again" * (name in made.get("second", [])) if trial else f"r{round_}_{made['count']:03}_{slug}"
        if trial:
            made.setdefault("trials", {})[name] = ident
        else:
            made["count"] += 1
            made.setdefault("by", {})[name] = made.get("by", {}).get(name, 0) + 1
            made.setdefault("parents", {}).setdefault(name, []).extend(p["id"] for p in parents)
        store.write(store.ROOT / "jobs.json", made)
        job = {
            "id": ident, "kind": kind, "title": title, "brief": text,
            "family": parents[0]["family"] if parents and parents[0]["id"] != "reference" else title, "model": model,
            "parents": [p["id"] for p in parents], "round": round_, "trial": trial,
            "plays": TRIAL_PLAYS if trial else settings["plays"],
            "minutes": min(TRIAL_MINUTES, settings["minutes"]) if trial else settings["minutes"],
        }
        return job, [p for p in parents if p["id"] not in BUILT_IN]

    def share(self, model, roster, spent, trial=False):
        """What the job just given out may cost: an equal part of the model's money for each job it still has, and never more than one job is worth."""
        left = mutators.left(model, spent)
        if left is None:
            return None
        return min(TRIAL_USD if trial else JOB_USD, left / (1 + self.open_jobs(model, roster, store.read(store.ROOT / "jobs.json"))))

    def give_back(self, job):
        """A job that ended with nothing through no fault of its mutator: the same brief comes again."""
        if not job.get("trial"):
            self.postpone({k: v for k, v in job.items() if k not in ("ended", "played", "checked", "seconds", "usd", "started_at")})
            return
        made = store.read(store.ROOT / "jobs.json")
        made["trials"].pop(job["model"]["name"], None)
        store.write(store.ROOT / "jobs.json", made)

    def trial_failed(self, name):
        """The trial gave nothing. Every model gets a second one; returns whether this was the first."""
        made = store.read(store.ROOT / "jobs.json")
        again = name not in made.setdefault("second", [])
        made["second"].append(name)
        made["trials"][name] = None if again else "failed"
        store.write(store.ROOT / "jobs.json", made)
        return again

    def spent(self):
        """US dollars by roster name, over all rounds."""
        return store.read(store.ROOT / "spent.json", {})

    def charge(self, name, usd):
        if usd:
            spent = self.spent()
            store.write(store.ROOT / "spent.json", {**spent, name: spent.get(name, 0.0) + usd})

    def notebook(self):
        try:
            return (store.ROOT / "notebook.md").read_text()[-40_000:]
        except FileNotFoundError:
            return "Nothing yet. You are the first: say what you find out.\n"

    def write_down(self, who, text):
        """One fact in the notebook all mutators share."""
        with open(store.ROOT / "notebook.md", "a") as out:
            out.write(f"- {store.now()} `{who}`: {' '.join(text.split())[:1000]}\n")

    def postpone(self, job):
        """The mutator's subscription was out before it had anything: the same brief comes again."""
        made = store.read(store.ROOT / "jobs.json", {})
        made.setdefault("again", []).append(job)
        store.write(store.ROOT / "jobs.json", made)

    def lessons(self, limit=30):
        """What a mutator is told about the others: results first, then the notes their mutators left."""
        rows = sorted((c for c in self.cards.values() if self.played(c["id"])), key=lambda c: -self.rated(c["id"])[0])
        out = ["# The AIs so far, best first", "", "`id` | rating (today's AI is 1500) | games, wins | what it is | what happened", ""]
        for card in rows[:limit]:
            points, error = self.rated(card["id"])
            count = self.counts.get(card["id"], {"games": 0, "wins": 0})
            out.append(
                f"- `{card['id']}` | {points:.0f} +- {error:.0f} | {count['games']}, {count['wins']} | "
                f"{card['name']}: {card['idea']} | {card['state']}, {card['why']}"
            )
        out += ["", "# Notes of earlier mutators", ""]
        for card in rows[:12]:
            notes = store.CANDIDATES / card["id"] / "NOTES.md"
            if notes.exists():
                out += [f"## {card['name']} ({points_of(self, card)})", notes.read_text()[:1800], ""]
        return "\n".join(out)


def points_of(league, card):
    return f"rating {league.rated(card['id'])[0]:.0f}"

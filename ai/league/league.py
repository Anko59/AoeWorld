"""What the league knows and decides: which candidates live, who plays whom, what mutators are asked and told."""

import json
import math
import random

from . import finals, games, pick, rating, store, style
from .authors import briefs, failure, mutators, practice

RANKED = "ffa20"  # the games that make the ranking: all against all on large maps
KNOWN = 200  # starts after which an AI is well known
WEAK = "not strong enough"  # why the formula ends an AI
IDEAS = 5  # so many weak AIs with a style of their own stay as parents, without games
TRIAL_USD, JOB_USD = 0.50, 0.85  # what one job of a model that costs money may cost at most
# Of 24 jobs half start from scratch, eight improve an AI and four join two: many families, not one tree.
JOBS = [{"i": "improve", "c": "combine", "s": "scratch"}[letter] for letter in "siscsi" * 4]
TRIAL_MINUTES, TRIAL_PLAYS = 20, 2  # the small first job of a model that never wrote an AI
TODAY, POINTS = 1500, 1000  # the rating of the old AI, and how many points one whole of fitness is
BUILT_IN = {
    "reference": ("The old AI", "old AI", "What the game played until 26 December 2026, unchanged. The yardstick: its rating stays at 1500."),
    "example": ("The example", "example", "The small example every AI from scratch starts from."),
}


class League:
    KNOWN = KNOWN

    def __init__(self, clock=store.now):
        self.clock = clock
        self.cards = store.candidates()
        for card in self.cards.values():
            if card["state"] == "building":  # cut off by a restart
                card["state"] = "new"
        for name, (title, family, idea) in BUILT_IN.items():
            card = self.cards.get(name) or {
                "id": name, "kind": "reference", "brief": "", "parents": [], "round": 0, "created": "2026-12-22T00:00:00Z",
                "author": {"cli": "hand", "model": "hand", "effort": ""}, "decision_hz": 2.0, "state": "active", "why": "always plays",
            }
            self.cards[name] = {**card, "name": title, "family": family, "idea": idea}  # as it is called now
            if self.cards[name] != card:
                store.save(self.cards[name])
        rows = store.lines(store.ROOT / "games.jsonl")
        self.games = [games.measured(g) for g in rows if g["purpose"] != "practice"]
        self.practice = [games.measured(g) for g in rows if practice.fair(g)]  # of programs nobody handed in (yet)
        self.arenas = games.maps()
        self.ratings, self.counts, self.seen, self.starts, self.ahead, self.spread = {}, {}, {}, {}, {}, None
        self.styles, self.differ, self.dirty = {}, {}, True  # of every large game's starts, by AI; and whose play can be told apart
        self.family = lambda name: games.ancestors(self.cards, name)[0]
        self.refresh()

    # ----- results -------------------------------------------------------------------------

    def notable(self, game):
        """Why a game is worth watching, or `None`: a first win over the old AI, or a big upset."""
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
            return f"{name} beats the old AI for the first time"
        best = max(losers, key=lambda n: self.rated(n)[0])
        if self.played(winner) >= 5 and self.rated(best)[0] - self.rated(winner)[0] > 100:
            return f"{name} beats the much stronger {self.cards[best]['name']}"
        return None

    def add(self, row):
        if row["purpose"] != "practice" and (why := self.notable(row)):
            row["notable"] = why
        with open(store.ROOT / "games.jsonl", "a") as out:
            out.write(json.dumps(row) + "\n")
        if row["purpose"] != "practice" or practice.fair(row):
            (self.practice if row["purpose"] == "practice" else self.games).append(row)
            self.dirty = True

    def broke(self, spec, why):
        """A game that ended without a result, over its time or memory limit. A trial charges the
        candidate on trial. In a league game nobody knows whose fault it was: whoever is in such
        games most often goes."""
        for series in (rows := self.open_series()):
            if series["id"] == spec.get("series"):
                series["broken"].append(spec["turn"])
                store.write(store.ROOT / "series.json", rows)
        self.dirty = True  # it may have been the last game of a series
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
        practice.sift(self)
        ranked = [g for g in rating.counted(self.games) if g["stage"] == RANKED]
        self.starts = rating.starts(ranked)
        self.ahead = rating.versus(ranked)
        seen, counts, styles = {}, {}, {}
        for game in self.games:
            for index, name in enumerate(game["seats"]):
                seen.setdefault(name, []).append((game, index))
        for name, rows in seen.items():
            card = self.cards.get(name)
            if not card:
                continue
            ranked = [(g, i) for g, i in rows if g["stage"] in pick.GAMES_PER_MAP]
            alone = [(g, i) for g, i in ranked if name not in g.get("pacts", []) and not g.get("no_pacts")]
            wins = sum(g["places"][i] == 1 and g["ended"] == "won" for g, i in alone)
            counts[name] = {"games": len({g["id"] for g, _ in alone}), "wins": wins}
            self.seen[name] = len({g["id"] for g, _ in rows})
            styles[name] = [g["styles"][i] for g, i in rows if not g.get("from_minute")] or [rows[0][0]["styles"][rows[0][1]]]
            card["style"], card["style_games"] = {k: v for k, v in style.mean(styles[name]).items() if not k.startswith("fine_")}, self.seen[name]
            rating.thinking(card, ranked, rows)
        self.counts, self.spread = counts, style.spread(styles)
        self.styles = {name: [g["styles"][i] for g, i in rows if style.whole(g)] for name, rows in seen.items()}
        self.select()
        self.ratings = {name: self.rated(name) for name in self.estimate.names if self.played(name)}
        return True

    def rated(self, name):
        """(points, one standard deviation): how much more fitness than the old AI, which stays at 1500, all games of
        every size say it has. The same numbers that choose the next game and end the weak."""
        at = self.estimate.at
        if name not in at or "reference" not in at:
            return TODAY, POINTS * pick.SPREAD * math.sqrt(2)  # its own strength and that of the old AI are open
        i, today = at[name], at["reference"]
        lead = self.estimate.mean[i] - self.estimate.mean[today]
        doubt = sum((d[i] - d[today] - lead) ** 2 for d in self.draws) / len(self.draws)
        return TODAY + POINTS * lead, POINTS * math.sqrt(doubt)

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
        self.weigh()
        pool = [c for c in self.cards.values() if c["state"] == "active" and c["kind"] != "reference" and c.get("style")]
        for card in pool:
            others = [style.between(card, c, self.spread) for c in self.cards.values() if c.get("style") and c["id"] != card["id"]]
            card["originality"] = round(min(others), 3) if others else None
        # The old AI holds its own style: what plays like it must clearly beat it.
        # How it plays shows in large games only: before its first one it is nobody's copy.
        tried = [c for c in pool if self.counts.get(c["id"], {"games": 0})["games"]]
        field = tried + [c for c in self.cards.values() if c["id"] == "reference" and c.get("style")]
        copies = style.keep(field, {c["id"]: self.strength(c["id"]) for c in field}, len(field), self.spread, self.told)[1]
        for card in pool:
            twin = copies.get(card["id"])
            # A copy that does better so far gets the games that can show it.
            if twin and not (self.had(card["id"]) < KNOWN / 2 and self.strength(card["id"])[0] > self.strength(twin)[0]):
                self.set(card, "duplicate", rating.copied(self.cards[twin], card))
        self.weigh()  # a copy takes nobody's place among the best
        for card in pool:
            # The rule is fixed, the same for all, and only ever ends one: luck cannot make a winner here.
            large = self.counts.get(card["id"], {"games": 0})["games"]
            if card["state"] == "active" and large and self.odds[card["id"]][0] < pick.UNLIKELY:
                self.set(card, "dropped", f"{WEAK}: its chance to be among the best {pick.BEST} of those that think no more is under {pick.UNLIKELY:.0%}")
            store.save(card)

    def told(self, one, other):
        """Whether two AIs play differently, looked at again after every tenth start of either."""
        starts = [self.styles.get(name, []) for name in (one, other)]
        key = (one, other, *(len(rows) // 10 for rows in starts), min(map(len, starts)) >= style.STARTS)
        if key not in self.differ:
            self.differ[key] = style.apart(*starts)
        return self.differ[key]

    def living(self):
        return [c["id"] for c in self.cards.values() if c["state"] == "active" and c["id"] != "example"]

    def weigh(self):
        """What the games say about the strength of every AI, all sizes together, and who may still be the best."""
        ranked = [g for g in rating.counted([*self.games, *practice.others(self)]) if g["stage"] in pick.STAGES and "example" not in g["seats"]]
        self.basis = pick.counted(getattr(self, "basis", dict.fromkeys(pick.SETTINGS, {})), ranked)
        had = {kind: row["with_the_biggest"] // (1 if kind == pick.BIGGEST else pick.KNOWN) for kind, row in self.basis.items()}
        if getattr(self, "learned_at", None) != had:  # after every biggest game, and every fourth that can be compared with them
            self.learned_at = had
            self.settings, self.basis = pick.learned(ranked)
        names = sorted({n for g in ranked for n in g["seats"]} | set(self.living()))
        if getattr(self, "weighed", None) != (len(ranked), names):
            self.weighed = (len(ranked), names)
            self.estimate = pick.Estimate(ranked, names, settings=self.settings)
            self.draws = self.estimate.draws()
        self.odds, self.pools = rating.judged([self.cards[name] for name in self.living()], self.estimate, self.draws)

    def strength(self, name):
        """(strength, one standard deviation), as `pick.py` has them."""
        if name not in self.estimate.at:
            return 0.0, pick.SPREAD
        i = self.estimate.at[name]
        return self.estimate.mean[i], math.sqrt(sum((d[i] - self.estimate.mean[i]) ** 2 for d in self.draws) / len(self.draws))

    def judge_trial(self, card):
        """A duel only shows whether a program works. Who wins it says next to nothing about the large games."""
        mine = [g for g in self.games if card["id"] in g["seats"]]
        broken = [g for g in mine for f in g["failed"] if g["seats"][f["seat"]] == card["id"]]
        if len(broken) >= 2:
            self.set(card, "failed", f"its program failed in {len(broken)} games")
        elif (cost := card.get("cost", {}).get("cpu_us_per_decision", 0)) > rating.HEAVY:
            self.set(card, "dropped", f"too heavy: {cost / 1000:.0f} ms of computing per decision")
        elif len(mine) > len(broken):
            self.set(card, "active", "its program works")

    # ----- pairing -------------------------------------------------------------------------

    def next_trial(self, running):
        """The duel that shows whether a new candidate's program works, or `None`: against the AI of which the least is
        known (today's when a first duel broke: it may have been the other's fault), and only when no practice game that
        counts has shown it. `running`: specs of running games."""
        if self.dirty and any(card["state"] == "trial" for card in self.cards.values()):
            self.refresh()  # its practice games may show it already
        for card in sorted(self.cards.values(), key=lambda c: c["created"]):
            if card["state"] == "trial" and not any(card["id"] in spec["seats"] for spec in running):
                played = sum(card["id"] in g["seats"] for g in self.games)
                return self.spec("duel", [card["id"], "reference" if card.get("broken") else practice.opponent(self)], played, "trial")
        return None

    def had(self, name):
        """How many starts it had that the old AI played too."""
        return self.ahead.get(name, {"starts": 0})["starts"]

    def open_series(self):
        return [s for s in store.read(store.ROOT / "series.json", []) if games.playable(s["arena"])]

    def next_game(self, running, big=True):
        """The next ranked game; `big`: there is room for one of fifty. A final, while there is one, has up to half of them."""
        if len(self.living()) < 2 or not self.arenas.get(RANKED):
            return None
        final = finals.running()
        due = final if final and finals.due(self, final, running) else None
        return self.in_series(running, due, big and all(spec.get("stage") != "ffa50" for spec in running))

    def in_series(self, running, final, big=True):
        """A game on the map in use, or on a new one: with those in its seats of whom the league most needs to know
        more (`pick.py`), or in a final with all of its AIs, each on every start in turn."""
        order = final["ais"] if final else None
        rows, chosen = [], None
        for series in self.open_series():
            turns = range(finals.turns(series) if series["order"] else pick.GAMES_PER_MAP[series["stage"]])
            over = {g["turn"] for g in self.games if g.get("series") == series["id"]} | set(series["broken"])
            taken = over | {spec["turn"] for spec in running if spec.get("series") == series["id"]}
            if len(over) < len(turns):
                rows.append(series)  # a game that a pause ended is played again
                free = [t for t in turns if t not in taken]
                small = series["stage"] == RANKED
                if series["order"] == order and free and (big or small) and (not chosen or not small):
                    chosen = series, free[0]
        self.weigh()
        few = big and not final and self.arenas.get("ffa50") and self.basis[pick.BIGGEST]["games"] < pick.KNOWN
        if not chosen or (few and chosen[0]["stage"] == RANKED):  # the biggest wait for no smaller ones until they can be learned from
            made = store.read(store.ROOT / "jobs.json", {})
            number, maps = made.get("series", 0), made.get("maps", {})
            kind, among = (RANKED, self.arenas[RANKED]) if final else self.setting(number, big)
            stage, pool, minutes = kind.split("-")[0], pick.pool(kind), games.FINAL_MINUTES if final else pick.length(kind)
            own = final and self.arenas.get("final")  # it goes through them in turn, however many other series lie between
            arena = own[len(final["series"]) % len(own)] if own else pick.in_turn(among, maps.get(pool, 0))
            store.write(store.ROOT / "jobs.json", {**made, "series": number + 1, "maps": {**maps, pool: maps.get(pool, 0) + (not own)}})
            rows.append({"id": f"s{number:04}", "stage": stage, "arena": arena, "order": order, "seats": {}, "broken": [],
                         "seed": random.Random(f"series-{number}").randrange(1, 10**6), "minutes": minutes, **({"turns": final["turns"]} if final and "turns" in final else {})})
            chosen = (rows[-1], 0)
            if final:
                store.write(store.ROOT / "final.json", {**final, "series": [*final["series"], rows[-1]["id"]]})
        series, turn = chosen
        count = games.realms(series)
        if final:
            seats = finals.seats(series, turn, count)
        else:
            chance = random.Random(f"{series['id']}-{turn}-{len(self.games)}")
            names = pick.seats(self.estimate, self.living(), self.draws, chance, count, ["reference"], self.pools, self.family)
            seats = pick.seated(names, [row for t, row in series["seats"].items() if t != str(turn)], chance)
        series["seats"][str(turn)] = seats
        store.write(store.ROOT / "series.json", rows)
        return {
            "id": f"{series['id']}-{turn:02}", "round": store.control()["round"], "stage": series["stage"], "purpose": "league",
            "arena": series["arena"], "seed": series["seed"], "series": series["id"], "turn": turn, "seats": seats, "minutes": series["minutes"],
            "record": not series["arena"].get("save"), "final": bool(final), **({"pacts": final["pacts"]} if final and "pacts" in final else {}),  # the story decides which one is filmed
        }

    def setting(self, number, big):
        """(kind, its maps) of the next series: the kind of game that tells most about who is the best for its time."""
        chance = random.Random(f"setting-{number}")
        self.gains = pick.gains(self.estimate, self.living(), self.draws, chance, self.family)
        maps = {**self.arenas, **{f"{stage}-save": games.ends(stage) for stage in pick.GAMES_PER_MAP}}
        able = {kind for kind in self.gains if maps.get(pick.pool(kind)) and (big or kind.startswith(RANKED))}
        kind = pick.next_setting(self.gains, self.basis, able, chance, number)
        return kind, maps[pick.pool(kind)]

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
        return {**out, "minutes": minutes} if minutes else out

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
        if card["state"] == "failed":
            return "failed" if entry["name"] in made.get("second", []) else "due"
        return "passed"

    def share_of(self, entry, roster, made):
        """The share of all jobs a model has. That of a model that failed its trial goes to its family."""
        family = [m for m in roster if m["family"] == entry["family"]]
        fit = [m for m in family if m["on"] and self.trial(m, made) != "failed"]
        if entry not in fit:
            return 0
        return entry["jobs"] + (sum(m["jobs"] for m in family if m["on"] and m not in fit) if entry is fit[0] else 0)

    def next_mutator(self, roster, free, made):
        """Whose turn it is: a trial that is due first, else the model furthest behind its share. There is always a next job."""
        ready = [m for m in free if self.trial(m, made) in (None, "passed", "due") and self.share_of(m, roster, made)]
        due = [m for m in ready if self.trial(m, made) == "due"]
        behind = lambda m: made.get("by", {}).get(m["name"], 0) / self.share_of(m, roster, made)
        return (due or sorted(ready, key=behind) or [None])[0]

    def choose(self, kind, model, made):
        """What to start from: strong, not already the parent of many, and new to this model."""
        kids = [p for c in self.cards.values() for p in c["parents"]]
        used = made.get("parents", {}).get(model["name"], [])
        living = [self.cards[n] for n in self.living()]
        weak = [c for c in self.cards.values() if c["state"] == "dropped" and c["why"].startswith(WEAK) and (c.get("originality") or 0) > style.NEAR]
        living += sorted(weak, key=lambda c: -c["originality"])[:IDEAS]
        fresh = [c for c in living if c["id"] not in used] or living
        worth = {c["id"]: self.rated(c["id"])[0] - 30 * kids.count(c["id"]) for c in living}
        own = [c for c in living if c["id"] not in BUILT_IN]
        if kind == "combine" and len(own) >= 2:
            first = max([c for c in own if c in fresh] or own, key=lambda c: worth[c["id"]])
            far = lambda c: style.between(first, c, self.spread) if c.get("style") and first.get("style") else 0
            return kind, [first, max((c for c in own if c is not first), key=lambda c: worth[c["id"]] + 100 * (far(c) or 0))]
        return "improve", [max(fresh, key=lambda c: worth[c["id"]])]

    def next_job(self, roster, free):
        """The next brief, its mutator out of `free` (those of the roster that may start now) and the
        AIs it starts from."""
        made = {"count": 0, "scratch": 0, "reference": 0, **store.read(store.ROOT / "jobs.json", {})}
        settings = store.control()
        for job in made.get("again", []):
            if model := next((m for m in free if m["name"] == job["model"]["name"]), None):
                made["again"].remove(job)
                job["model"] = model  # as the roster has it now: the owner may have lowered its limit
                job["plays"] = min(job["plays"], settings["plays"])
                job.pop("queued", None)  # handed out by hand, not put off
                store.write(store.ROOT / "jobs.json", made)
                return job, [self.cards[p] for p in job["parents"] if p not in BUILT_IN]
        model = self.next_mutator(roster, free, made)
        if not model:
            return None, []
        trial = self.trial(model, made) == "due"
        kind, parents = "improve" if trial else JOBS[made["count"] % len(JOBS)], []
        if trial:
            parents = [self.cards["reference"]]  # the same start for every new model
        elif kind != "scratch":
            kind, parents = self.choose(kind, model, made)
        if trial:
            if made.get("trials", {}).get(name := model["name"]):  # the first gave an AI that does not work
                made.setdefault("second", []).append(name)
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
            title, text = f"a better {parents[0]['name']}", briefs.IMPROVE + briefs.lighter(parents[0])
        if not trial and made["count"] % 4 == 3:
            title, text = title + ", more thought", text.removesuffix(briefs.lighter(parents[0]) if parents else "") + briefs.HEAVY
        round_, name = settings["round"], model["name"]
        slug = store.slug(title)
        ident = f"r{round_}_{slug}" + "_again" * (name in made.get("second", [])) if trial else f"r{round_}_{made['count']:03}_{slug}"
        if trial:
            made.setdefault("trials", {})[name] = ident
        else:
            made["count"] += 1
            made.setdefault("by", {})[name] = made.get("by", {}).get(name, 0) + 1
            made.setdefault("parents", {}).setdefault(name, []).extend(p["id"] for p in parents)
        job = {
            "id": ident, "kind": kind, "title": title, "brief": text,
            "family": parents[0]["family"] if parents and parents[0]["id"] != "reference" else title, "model": model,
            "parents": [p["id"] for p in parents], "round": round_, "trial": trial,
            "plays": min(TRIAL_PLAYS, settings["plays"]) if trial else settings["plays"],
            "minutes": min(TRIAL_MINUTES, settings["minutes"]) if trial else settings["minutes"],
        }
        failure.note(self, job, made, parents)
        store.write(store.ROOT / "jobs.json", made)
        return job, [p for p in parents if p["id"] not in BUILT_IN]

    def allowance(self, model, spent, trial=False):
        """What the job just given out may cost, in US dollars; `None` on a subscription."""
        left = mutators.left(model, spent)
        return None if left is None else min(TRIAL_USD if trial else JOB_USD, left)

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
        out = ["# The AIs so far, best first", "", "`id` | rating (the old AI is 1500) | games, wins | thinking of 199 | what it is | what happened", ""]
        for card in rows[:limit]:
            points, error = self.rated(card["id"])
            count = self.counts.get(card["id"], {"games": 0, "wins": 0})
            out.append(
                f"- `{card['id']}` | {points:.0f} +- {error:.0f} | {count['games']}, {count['wins']} | {rating.share(card):.0%} | "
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

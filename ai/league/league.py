"""What the league knows and decides: which candidates live, who plays whom, what authors are told."""

import json
import random
import re

from . import briefs, games, rating, store, style

ACTIVE = 14  # most AIs that keep playing: the best of each style
TRIAL = ("example", "reference", "reference", "peer", "peer", "peer")
# Share of the playing time of each kind of league game.
SHARES = {"duel": 0.30, "ffa4": 0.20, "ffa8": 0.20, "ffa20": 0.30}
LIGHT, MIDDLE, HEAVY = 3_000, 10_000, 25_000  # microseconds of processor time per decision; over HEAVY is out
BUILT_IN = {
    "reference": ("Today's AI", "today's AI", "The AI that plays in the game today, unchanged. The yardstick: its rating stays at 1500."),
    "example": ("The example", "example", "The small example every author starts from. An AI that cannot beat it is dropped."),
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
        self.games = [games.measured(g) for g in store.lines(store.ROOT / "games.jsonl") if g["purpose"] != "author"]
        self.arenas = store.read(store.ROOT / "arenas.json", {})
        self.ratings, self.counts, self.spread = {}, {}, None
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
        if row["purpose"] != "author" and (why := self.notable(row)):
            row["notable"] = why
        with open(store.ROOT / "games.jsonl", "a") as out:
            out.write(json.dumps(row) + "\n")
        if row["purpose"] != "author":
            self.games.append(row)
            self.dirty = True

    def broke(self, spec, why):
        """A game that ended without a result, over its time or memory limit. A trial charges the
        candidate on trial. In a league game nobody knows whose fault it was: whoever is in such
        games most often goes."""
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
        self.ratings = rating.rate(self.games)
        seen, counts, styles = {}, {}, {}
        for game in self.games:
            for index, name in enumerate(game["seats"]):
                seen.setdefault(name, []).append((game, index))
        for name, rows in seen.items():
            card = self.cards.get(name)
            if not card:
                continue
            wins = sum(g["places"][i] == 1 and g["ended"] == "won" for g, i in rows)
            counts[name] = {"games": len({g["id"] for g, _ in rows}), "wins": wins}
            styles[name] = [g["styles"][i] for g, i in rows]
            card["style"], card["style_games"] = style.mean(styles[name]), counts[name]["games"]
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
        return self.counts.get(name, {"games": 0})["games"]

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
        for card in pool:
            others = [style.between(card, c, self.spread) for c in self.cards.values() if c.get("style") and c["id"] != card["id"]]
            card["originality"] = round(min(others), 3) if others else None
        # Today's AI holds its own style: what plays like it must clearly beat it.
        field = pool + [c for c in self.cards.values() if c["id"] == "reference" and c.get("style")]
        kept, copies = style.keep(field, {c["id"]: self.rated(c["id"]) for c in field}, ACTIVE + 1, self.spread)
        for card in pool:
            if card["id"] in kept:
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
            reason = next(f["reason"] for f in broken[-1]["failed"])
            self.set(card, "failed", f"its program failed in {len(broken)} games ({reason})")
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
            # The first game alone: a hopeless candidate costs one short duel, not six.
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

    def next_game(self, running, spent):
        """A league game between living AIs, of the kind that has had the least of its share."""
        active = [c["id"] for c in self.cards.values() if c["state"] == "active" and c["id"] != "example"]
        if len(active) < 2:
            return None
        kinds = [k for k in SHARES if self.arenas.get(k) and len(active) >= {"duel": 2, "ffa4": 3, "ffa8": 4, "ffa20": 5}[k]]
        busy = {k: sum(s["stage"] == k for s in running) for k in kinds}
        if busy.get("ffa20", 0) >= 3:
            kinds.remove("ffa20")
        if not kinds:
            return None
        stage = min(kinds, key=lambda k: (spent.get(k, 0) + 300 * busy[k]) / SHARES[k])
        size = {"duel": 2, "ffa4": 4, "ffa8": 8, "ffa20": 20}[stage]
        number = sum(g["stage"] == stage for g in self.games) + busy[stage]
        chance = random.Random(f"{stage}-{number}-{len(self.games)}")
        # Uncertain and strong AIs first; today's AI is in half of the games as the yardstick.
        order = sorted(
            (n for n in active if n != "reference"),
            key=lambda n: -(self.rated(n)[1] * 2 + (self.rated(n)[0] - 1500) / 4 + chance.random() * 120),
        )
        if chance.random() < 0.5 or len(order) < size:
            order.insert(min(1, len(order)), "reference")
        if stage == "duel":
            first = order[0]
            near = sorted(order[1:], key=lambda n: abs(self.rated(n)[0] - self.rated(first)[0]) + chance.random() * 150)
            seats = [first, near[0]]
        else:
            seats = [order[i % len(order)] for i in range(size)]
        return self.spec(stage, seats, number, "league")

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

    # ----- authors -------------------------------------------------------------------------

    def next_job(self, models, numbers_model, open_models):
        """The next brief and its author. Of ten: seven from scratch, two rewrites, one of numbers."""
        made = store.read(store.ROOT / "jobs.json", {"count": 0, "scratch": 0, "rewrite": 0})
        settings = store.control()
        for job in made.get("again", []):
            parent = self.cards.get(job["parents"][0]) if job["kind"] == "rewrite" else None
            if job["model"]["cli"] in open_models and (job["kind"] != "rewrite" or parent):
                made["again"].remove(job)
                store.write(store.ROOT / "jobs.json", made)
                return job, parent
        number, round_ = made["count"], settings["round"]
        slot = number % 10
        living = [c for c in self.cards.values() if c["state"] == "active" and c["kind"] in ("scratch", "rewrite")]
        kind, parent = "scratch", None
        if slot in (5, 8) and living:
            # The parent: strong or still young, never the same one twice in a row.
            kids = [p for c in self.cards.values() for p in c["parents"]]
            parent = max(living, key=lambda c: self.rated(c["id"])[0] - 120 * kids.count(c["id"]))
            kind = "rewrite"
        elif slot == 9:
            kind = "numbers"
        model = numbers_model if kind == "numbers" else models[made["scratch" if kind == "scratch" else "rewrite"] % len(models)]
        if model["cli"] not in open_models:
            others = [m for m in models if m["cli"] in open_models]
            if not others:
                return None, None
            model = others[number % len(others)]
        if kind == "scratch":
            # Each brief goes to every model once before it comes back: 24 briefs, 3 models.
            texts = briefs.SCRATCH + briefs.REFERENCE
            turn = made["scratch"]
            title, text = texts[(turn + turn // len(texts)) % len(texts)]
        elif kind == "rewrite":
            title, text = f"rewrite of {parent['name']}", briefs.REWRITE
        else:
            title, text = "numbers of today's AI", briefs.NUMBERS.format(engine=store.ENGINE / "src")
        made["count"] += 1
        if kind in made:
            made[kind] += 1
        store.write(store.ROOT / "jobs.json", made)
        slug = re.sub(r"[^a-z0-9]+", "_", title.lower()).strip("_")[:28].strip("_")
        job = {
            "id": f"r{round_}_{number:03}_{slug}", "kind": kind, "title": title, "brief": text,
            "family": parent["family"] if parent else title, "model": model,
            "parents": [parent["id"]] if parent else (["reference"] if kind == "numbers" else []),
            "round": round_, "plays": settings["plays"], "minutes": settings["minutes"],
        }
        return job, parent

    def postpone(self, job):
        """The author's subscription was out before it had anything: the same brief comes again."""
        made = store.read(store.ROOT / "jobs.json")
        made.setdefault("again", []).append(job)
        store.write(store.ROOT / "jobs.json", made)

    def lessons(self, limit=30):
        """What an author is told about the others: results first, then what their authors learnt."""
        rows = sorted((c for c in self.cards.values() if c["id"] in self.ratings), key=lambda c: -self.rated(c["id"])[0])
        out = ["# The AIs so far, best first", "", "`id` | rating (today's AI is 1500) | games, wins | what it is | what happened", ""]
        for card in rows[:limit]:
            points, error = self.rated(card["id"])
            count = self.counts.get(card["id"], {"games": 0, "wins": 0})
            out.append(
                f"- `{card['id']}` | {points:.0f} +- {error:.0f} | {count['games']}, {count['wins']} | "
                f"{card['name']}: {card['idea']} | {card['state']}, {card['why']}"
            )
        out += ["", "# Notes of earlier authors", ""]
        for card in rows[:12]:
            notes = store.CANDIDATES / card["id"] / "NOTES.md"
            if notes.exists():
                out += [f"## {card['name']} ({points_of(self, card)})", notes.read_text()[:1800], ""]
        return "\n".join(out)


def points_of(league, card):
    return f"rating {league.rated(card['id'])[0]:.0f}"

"""The league at work: one loop that starts, watches and ends games, builds and mutators. All of
its state is on disk, so it can be killed at any moment and started again."""

import json
import shutil
import signal
import sys
import time
import traceback
from concurrent import futures

from . import build, dashboard, engine, finals, games, guests, rating, stats, store, worlds
from .authors import desk, events, lineage, mutators, practice, sittings, study
from .guest.lending import hosted, intake
from .league import BUILT_IN, League
from .store import free_memory, guest
from .worlds import daily

MIN_FREE_MB = {"frozen": 3000, "game": 3300, "big": games.GOES_ON_MB, "build": 4500, "mutator": 3400, "extra": 5000}
SURE_PLACES = 5  # more games than this only while memory is plenty; the youngest end when it gets short
MIN_DISK_MB = 12000
LEAST_USD = 0.25  # with less left, one dear answer could go over the limit
CHECK_MINUTES = 10  # of game time, the real game in a mutator's own check
SETTLE_SECONDS = 10  # until the memory of a game that was given up shows as free
QUIET_SECONDS = 300  # without a game server before the league takes the whole machine


def login(entry):
    """What runs out together: one subscription, or one provider of pi."""
    return entry.get("provider") or entry["cli"]


class Service:
    short, gave_up = False, 0.0
    looks = ()  # programs that answer the recorded games now, each with what comes after

    def __init__(self):
        for directory in (store.CANDIDATES, store.WORK, store.GAMES, store.RESULTS):
            directory.mkdir(parents=True, exist_ok=True)
        games.end_all()  # left over from a league that was killed
        build.end_all()
        shutil.rmtree(store.RUN, ignore_errors=True)
        store.RUN.mkdir()
        self.league, self.games, self.builds, self.mutators = League(), [], [], []
        self.closed = {}  # command line tool -> time until which its subscription is out
        self.refreshed = self.reported = self.looked = 0.0
        self.guest, self.workers, self.seen = True, 0, time.time() - QUIET_SECONDS + 30
        self.adopt()

    def adopt(self):
        """After a crash or a shutdown: an AI that already played a game is handed in as it is."""
        for path in sorted((store.ROOT / "assignments").glob("*.json")):
            info = store.read(path)
            if not info or info.get("ended") or info["id"] in self.league.cards:
                continue
            self.cut_off(info, "cut off by a restart")

    def cut_off(self, info, why):
        left = mutators.Mutator.cut_off(info)
        self.league.charge(info["model"]["name"], left.usd())
        store.write(store.checkpoint(left.job["id"]), {**info, "ended": why})
        some = info.get("played") or left.good().exists()
        self.enter(left) if some else self.league.give_back(info)
        self.note(f"{info['id']}: {why}, {'handed in as it was' if some else 'its brief comes again'}")

    def go(self):
        """One step. An error in it must not end the games and the mutators that are at work."""
        try:
            return self.step()
        except Exception:
            self.note(f"ERROR in the league itself, next try in 30 seconds:\n{traceback.format_exc()}")
            time.sleep(30)
            return True

    def step(self):
        settings = store.control()
        # Room for somebody else: all is given up when less than `leave` MB is free, and nothing starts until that is taken back.
        self.short = settings["leave"] > 0 and (self.short or free_memory() < settings["leave"])
        for worker in getattr(self, "mutators", ()):
            worker.pause(settings["state"] != "run" or self.short)
        if settings["state"] != "run" or self.short:
            self.halt(settings["state"] == "pause" and not self.short)
            self.collect()  # a spending limit and the owner's switch hold in a pause too
        elif not daily.draining(self, settings):
            self.width(settings)
            self.collect()
            guests.look(self)
            self.admit_new()
            self.serve()
            self.launch(settings)
        else:
            if time.time() - self.reported > 10:
                dashboard.report(self, settings)
            return True
        if time.time() - self.refreshed > 20 and worlds.refresh(self.league):
            self.refreshed = time.time()
            events.keep()
            stats.beside_the_league(list(self.league.games), self.note)
            if said := finals.settle(self.league):
                self.note(said)
            guests.share(self)
        if time.time() - self.reported > 10:
            self.reported = time.time()
            dashboard.report(self, settings)
        return settings["state"] != "stop"

    def width(self, settings):
        """How much runs at once. Beside a game server only `beside` games. League games freeze where
        they are and go on later, unless memory gets short; the others start again later."""
        if time.time() - self.looked > 5:
            self.looked, before = time.time(), self.guest
            self.seen = time.time() if guest() else self.seen
            # A server that restarts or loads a save is gone for a moment only.
            self.guest = time.time() - self.seen < QUIET_SECONDS
            if self.guest != before:
                self.note("a game server runs: making room" if self.guest else "no game server: full width")
        self.workers = min(settings["beside"], settings["workers"]) if self.guest else settings["workers"]
        for game in [game for game, _ in self.games if not game.frozen and games.waits(game, free_memory())]:
            game.freeze()
        awake, frozen = ([entry for entry in self.games if bool(entry[0].frozen) == still] for still in (False, True))
        if len(awake) > SURE_PLACES and free_memory() < MIN_FREE_MB["frozen"]:  # one a step, then look again
            self.give_up(awake, "memory is short")
        while len(awake) > self.workers + any(entry[0].spec["id"].endswith("-check") for entry in awake):  # see `room`
            entry = awake.pop()
            if entry[0].spec["purpose"] == "league":
                entry[0].freeze()
            else:
                self.games.remove(entry)
                self.drop(entry[0])
        for game in [game for game, _ in frozen if not games.waits(game, free_memory())][: max(0, self.workers - len(awake))]:
            game.thaw()
        if any(game.frozen for game, _ in frozen) and free_memory() < MIN_FREE_MB["frozen"]:
            self.give_up(list(self.games), "memory is short")  # a small one that plays goes before one of 50 that waits

    def give_up(self, entries, why):
        """Ends one of these games for its memory. What it frees shows a little later, so the next has to wait for that."""
        if time.time() - self.gave_up > SETTLE_SECONDS:
            entries.remove(entry := games.cheapest(entries))
            self.games.remove(entry)
            self.note(f"{why}: {entry[0].spec['id']} is given up after {entry[0].played() / 60:.0f} minutes, it is played again later")
            self.drop(entry[0])
            self.gave_up = time.time()

    def drop(self, work):
        """Ends a game or a build now. What asked for it asks again: a league game is picked anew,
        a candidate waits for its build, and a mutator's request is still in its directory."""
        work.kill()
        name = work.spec["id"] if isinstance(work, games.Game) else work.name.removeprefix("aoe-league-")
        shutil.rmtree(store.RUN / name, ignore_errors=True)
        for mutator in self.mutators:
            if name == mutator.job["id"] or name.startswith(mutator.job["id"] + "-"):
                mutator.serving = None
                practice.give_back(mutator, getattr(work, "spec", None))
        card = self.league.cards.get(name)
        if card and card["state"] == "building":
            self.league.set(card, "new", "waiting for its first test")

    def halt(self, keep=False):
        """Give the processors back at once. In a pause, `keep`, league games freeze and go on after it. While others have
        less than 5 GB of memory they are given up, the cheapest to play again first, but the last only under 3 GB: it holds
        half a GB at most. All else is played again later; mutators keep thinking but get no games, and their clock stops."""
        kept, free = [entry for entry in self.games if keep and entry[0].spec["purpose"] == "league"], free_memory()
        if kept and free < MIN_FREE_MB["extra" if len(kept) > 1 else "frozen"]:
            self.give_up(list(kept), "memory is short in the pause")
        kept = [entry for entry in kept if entry in self.games]
        for entry in [entry for entry in self.games + self.builds if entry not in kept]:
            self.drop(entry[0])
        self.games, self.builds = kept, []
        for game in [game for game, _ in kept if not game.frozen]:
            game.freeze()

    def close(self):
        self.halt()
        for mutator in self.mutators:
            mutator.kill()

    def collect(self):
        for entry in [e for e in self.games if e[0].done()]:
            self.games.remove(entry)
            game, after = entry
            row = game.record()
            if row and not game.spec.get("public"):
                self.league.add(row)
            elif not row and game.interrupted():
                self.note(f"game {game.spec['id']} was stopped from outside, it is played again")
                self.drop(game)
                continue
            elif not row:
                late = time.time() - game.started > game.limit
                self.note(f"game {game.spec['id']} broke, {'too slow' if late else 'ended early'}: {game.errors(600)}")
                if game.spec["purpose"] != "practice" and not game.spec.get("public"):
                    self.league.broke(game.spec, "it took too long" if late else "it stopped, perhaps out of memory")
            if after:
                after(game, row)
            shutil.rmtree(game.dir, ignore_errors=True)
        for entry in [e for e in self.builds if e[0].done()]:
            self.builds.remove(entry)
            error = entry[0].finish()
            if error in (build.STOPPED, build.NO_MEMORY):
                self.note(f"{entry[0].name}: {error}, it runs again")
                self.drop(entry[0])
                daily.set_aside(self.league, entry[0].name)
            else:
                entry[1](error)
        for entry in [e for e in self.looks if e[0].done()]:
            self.looks = tuple(e for e in self.looks if e is not entry)
            entry[1](entry[0].result())
        for mutator in [a for a in self.mutators if a.done()]:
            if not sittings.offer(self.league, mutator, self.note):
                self.mutators.remove(mutator)
                self.hand_in(mutator)

    def look(self, card, then):
        """Has the program answer the recorded games."""
        self.beside((engine.answers, card), lambda found: then(*found))

    def beside(self, work, then):
        """Runs a function beside the loop, which must go on watching games and money."""
        if not hasattr(self, "pool"):
            self.pool = futures.ThreadPoolExecutor(2)
        self.looks = (*self.looks, (self.pool.submit(*work), then))

    def note(self, text):
        with open(store.ROOT / "log.txt", "a") as out:
            out.write(f"{store.now()} {text}\n")

    def enter(self, mutator):
        card = sittings.submit(self.league, mutator)
        if card.get("kind") == "open" and card["id"] != mutator.job.get("previous"):
            sittings.report(self.league.cards, card, self.note)
        lineage.resolve(self.league.practice, {card["id"]: card})
        return card

    def hand_in(self, mutator):
        info = store.read(store.checkpoint(mutator.job["id"]))
        if mutator.process.returncode in (-9, 137) and not mutator.early:  # the machine ran out of memory
            return self.cut_off(info, "killed from outside")
        self.league.charge(mutator.job["model"]["name"], mutator.usd())
        if mutator.job.get("trial") and not info.get("played") and not mutator.good().exists() and (mutator.process.returncode != 0 or not mutator.checks) and not mutator.used_up() and not mutator.unanswered():
            # Not the subscription: this model cannot do it, or is not there at all.
            again = self.league.trial_failed(mutator.job["model"]["name"])
            info["ended"] = "gave nothing in its trial, " + ("one more try" if again else "its jobs go to its family")
            store.write(store.checkpoint(mutator.job["id"]), info)
            self.note(f"{mutator.job['id']}: {info['ended']}. Its last words: {mutator.last_words()}")
            return
        if mutator.refused():
            self.closed[login(mutator.job["model"])] = time.time() + 1200
            if info.get("played") or getattr(mutator, "continued", False):
                info["ended"] = "the subscription ran out, handed in as it was"
                self.enter(mutator)
            else:
                info["ended"] = "the subscription was out, the brief comes again"
                self.league.postpone(mutator.job)
            self.note(f"{mutator.job['id']}: {mutator.job['model']['cli']} refused, next try in 20 minutes")
            store.write(store.checkpoint(mutator.job["id"]), info)
            return
        info["ended"] = "handed in"
        store.write(store.checkpoint(mutator.job["id"]), info)
        self.enter(mutator)

    def serve(self):
        """The requests of the mutators' `tool`."""
        for mutator in sorted(self.mutators, key=lambda m: -m.waited):  # who waited longest comes first
            words = mutator.request()
            if not words or getattr(mutator, "serving", None) in ("building", "playing", "asking"):
                continue
            self.answer(mutator, words)

    def answer(self, mutator, words):
        source, me = mutator.dir / "src", mutator.job["id"]
        if words[0] == "take":
            return mutator.answer(sittings.take_source(mutator, words[1:]))
        if desk.read(self.league, mutator, words[0], words[1:], me):
            return
        if words[0] in ("query", "state", "orders"):
            mutator.serving = "asking"
            desk.query(self, mutator, words)
            return
        if words[0] not in ("check", "play", "study") or (words[0] == "check" and len(words) != 1):
            return mutator.answer("Invalid request.")
        if words[0] in ("play", "study") and mutator.plays >= mutator.job["plays"]:
            mutator.answer(practice.USED if mutator.plays else practice.NONE)
            return
        if wrong := build.problems(source):
            mutator.answer(wrong)
            return
        digest = build.digest(source)
        if getattr(mutator, "built", None) == digest:
            self.ready(mutator, words, None)
            return
        mutator.serving = "waiting"
        if build.put_off(mutator.job["id"]):
            return mutator.answer(f"Not compiled: {build.NO_MEMORY}. Your program is not at fault, ask again later.")
        if not self.room("build"):
            return
        mutator.serving = "building"

        def after(error):
            mutator.serving = None
            mutator.built = None if error else digest
            self.ready(mutator, words, error)

        mutator.copy(source, mutator.cache / "built")  # it may write on while this is tried
        self.builds.append((build.Build(mutator.job["id"], mutator.cache / "built", mutator.cache / "bot"), after))

    def ready(self, mutator, words, error):
        if error:
            mutator.answer(error)
            return
        checking = words[0] == "check"
        asked = [str(word) for word in words[1:]]
        stage = next((word for word in asked if word in games.PRACTICE), "duel" if checking else "ffa8")
        rivals = [word for word in asked if word not in games.PRACTICE]
        custom = None
        if words[0] == "study":
            try:
                stage, size, chosen = study.prepare(self.league, mutator, asked[0])
            except (ValueError, IndexError, RecursionError) as problem:
                return mutator.answer(str(problem))
            rivals, custom = [], (size, chosen)
        if wrong := practice.refused(self.league, mutator, stage, rivals):
            mutator.answer(wrong)
            return
        if not self.room("game", check=checking, practice=not checking):
            mutator.serving = "waiting"
            return
        me, mutator.serving = mutator.job["id"], None
        if not (mutator.cache / "bot").exists():
            mutator.answer("There is no compiled AI yet.")
            return
        details = mutator.card()
        card = {"id": me, "home": str(mutator.cache), "parents": details.get("parents", []), "decision_hz": details["decision_hz"]}
        if mutator.job.get("kind") == "open":
            card["previous"] = mutator.job.get("previous")
            lineage.relate(card, mutator.cache / "built", self.league.cards)
            lineage.found(card, lineage.fingerprint(mutator.cache / "built"), self.league.cards)
        began, program = time.time(), practice.version(mutator.built, card["decision_hz"])
        if checking and getattr(mutator, "looked", None) != mutator.built:
            def then(_, trouble):
                mutator.serving = None
                if trouble:
                    mutator.answer(f"It compiles, but fails on the recorded games: {trouble}")
                    return
                mutator.looked = mutator.built
                self.ready(mutator, words, None)

            mutator.serving = "playing"
            self.look(card, then)
            return
        if checking and (row := mutator.ran.get(program)):
            mutator.keep()
            mutator.answer(desk.verdict(row, me, 0, rating.HEAVY) + "This program went through a real game already: no other is needed.")
            return
        spec = practice.spec(self.league, mutator, stage, rivals, CHECK_MINUTES if checking else None, custom)
        mutator.serving = "playing"
        mutator.plays, mutator.named = mutator.plays + (not checking), mutator.named + bool((rivals or custom) and not checking)
        mutator.large += stage == "ffa20"

        def after(game, row):
            mutator.serving = None
            mutator.practice += [row] if row else []
            story = desk.tell(game, row, me, mutator)
            said = desk.verdict(row, me, time.time() - began, rating.HEAVY)
            if said.startswith("READY"):
                mutator.ran[program] = row
                if getattr(mutator, "looked", None) == mutator.built:  # it does well on the recorded games too
                    mutator.keep()
            mutator.answer(said * checking + story)

        self.start(spec, after, {me: card})

    def room(self, kind, practice=False, check=False):
        """Whether one more may start. A build or a check may take one place more; practice leaves the last one."""
        if kind == "build" and self.builds:  # one compile at a time: each takes up to 3 GB
            return False
        used = len(self.games) + 2 * len(self.builds)
        if practice and self.workers > 1 and not any(g.spec["purpose"] == "league" for g, _ in self.games):
            used += bool(getattr(self, "checking", None) or hosted.local(self, []))
        need = max(MIN_FREE_MB[kind], MIN_FREE_MB["extra"] if used >= SURE_PLACES else 0)
        return used < (self.workers and self.workers + (check or kind == "build")) and free_memory() > need

    def start(self, spec, after=None, extra=None):
        self.games.append((games.Game({"pacts": bool(store.control()["pacts"]), **spec}, {**self.league.cards, **(extra or {})}), after))

    def launch(self, settings):
        if shutil.disk_usage(store.ROOT).free < MIN_DISK_MB << 20 or not self.basics():
            return
        if not games.reload(self):
            return
        self.big = settings["large"] and free_memory() > MIN_FREE_MB["big"] or any(game.spec["stage"] == "ffa50" for game, _ in self.games)  # for the page
        while self.room("game"):
            running = [g.spec for g, _ in self.games if g.spec["purpose"] != "practice"]
            ranked = sum(spec["purpose"] == "league" for spec in running)
            full = ranked >= max(1, self.workers - (settings["kept"] if self.mutators and settings["plays"] else 0)) or any(g.spec.get("stage") == "ffa50" and g.frozen for g, _ in self.games)
            if not full and intake.start(self, running, settings["large"] and free_memory() > MIN_FREE_MB["big"]):
                continue
            if not (spec := self.league.next_trial(running) or (None if full or not hosted.local(self, running) else self.league.next_game(running, settings["large"] and free_memory() > MIN_FREE_MB["big"]))):
                break
            self.start(spec)
        if len(self.mutators) < settings["mutators"] and free_memory() > MIN_FREE_MB["mutator"]:
            spent = self.league.spent()
            roster = mutators.roster()
            job, parents = self.league.next_job(roster, [m for m in roster if self.may_start(m, spent)])
            if job:
                model = job["model"]
                try:
                    budget = self.league.allowance(model, spent, job["trial"], job.get("spent", 0))
                    lessons = self.league.lessons() + sittings.results(self.league, job)
                    self.mutators.append(mutators.Mutator(job, lessons, self.league.notebook(), parents, budget))
                except RuntimeError as error:  # no key: the others go on
                    self.closed[login(model)] = time.time() + 1200
                    self.league.postpone(job)
                    self.note(f"{model['name']} cannot start: {error}")
                    return
                self.note(f"{job['id']}: {model['name']} ({model['model']}, {model['effort']}) starts on '{job['title']}'")

    def may_start(self, entry, spent):
        """As many of a family at once as the roster says (`at_once`), else one. A mutator that costs money needs a cap
        with something left, and is always alone: no two count on the same money."""
        if sum(m.job["model"]["family"] == entry["family"] for m in self.mutators) >= (1 if entry["cli"] == "pi" else entry.get("at_once", 1)):
            return False
        if not entry["on"] or not entry["model"] or time.time() < self.closed.get(login(entry), 0):
            return False
        money = mutators.left(entry, spent)
        return money is None or money >= LEAST_USD

    def basics(self):
        """The example is built like any AI, and both built-in AIs have their orders on record, so a
        copy of them is known as one. Nothing else starts before."""
        example = store.CANDIDATES / "example"
        if self.builds and not (example / "bot").exists():
            return False
        if not (example / "bot").exists():
            if not self.room("build"):
                return False
            shutil.copytree(build.TEMPLATE / "src", example / "src", dirs_exist_ok=True)
            self.league.cards["example"].pop("orders_hash", None)
            self.builds.append((build.Build("example", example / "src", example / "bot"),
                                lambda error: error and self.note(f"the example does not compile: {error}")))
            return False
        for name in BUILT_IN:
            card = self.league.cards[name]
            if not card.get("orders_hash"):
                card["orders_hash"], trouble = engine.answers(card)
                if trouble:
                    raise RuntimeError(f"{name} fails on the recorded games: {trouble}")
                if name == "example":
                    card["source_hash"] = build.digest(example / "src")
                store.save(card)
        return True

    def admit_new(self):
        for card in [c for c in self.league.cards.values() if c["state"] == "new" and not build.put_off(c["id"])] if self.basics() else ():
            daily.rejoin(self, card) if "before_pause" in card else self.admit(card)

    def admit(self, card):
        """A new candidate: refused source, copies and broken builds never reach a game."""
        home = store.CANDIDATES / card["id"]
        if wrong := build.problems(home / "src"):
            self.league.set(card, "failed", wrong)
            return
        card["source_hash"] = build.digest(home / "src")
        if same := [c for c in self.league.cards.values() if c["id"] != card["id"] and c.get("source_hash") == card["source_hash"]]:
            self.league.set(card, "duplicate", f"the same source as {same[0]['name']}")
            return
        if not self.room("build"):
            return
        self.league.set(card, "building", "being compiled")
        self.builds.append((build.Build(card["id"], home / "src", home / "bot"), lambda error: self.check_orders(card, error)))

    def check_orders(self, card, error):
        if error:
            self.league.set(card, "failed", "does not compile")
            return
        self.look(card, lambda orders, trouble: self.compare_orders(card, orders, trouble))

    def compare_orders(self, card, orders, trouble):
        card["orders_hash"] = orders
        if trouble:
            # The words can name files of this machine, and `why` is public.
            self.note(f"{card['id']} fails on the recorded games: {trouble}")
            self.league.set(card, "failed", "its program fails on the recorded games")
            return
        # The recordings hold two realms without civilisations. An AI that differs in diplomacy or in how it plays its
        # people gives the same orders on them, so only the same program is a duplicate.
        code = build.digest(store.CANDIDATES / card["id"] / "src")
        same = [c for c in self.league.cards.values() if c["id"] != card["id"] and c.get("orders_hash") == orders
                and build.digest(store.CANDIDATES / c["id"] / "src") == code]
        if same:
            self.league.set(card, "duplicate", f"gives the same orders as {same[0]['name']}")
        else:
            self.league.set(card, "trial", "in its trial duel")
            self.league.dirty = True  # its practice games may have shown already that it works


def main():
    # `systemctl stop` and a shutdown end the games and the mutators too.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    service = Service()
    try:
        while service.go():
            time.sleep(1)
    finally:
        service.close()

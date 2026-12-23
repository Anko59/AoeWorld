"""The league at work: one loop that starts, watches and ends games, builds and authors. All of
its state is on disk, so it can be killed at any moment and started again."""

import hashlib
import json
import shutil
import signal
import subprocess
import sys
import time
import traceback
from pathlib import Path

from . import authors, build, dashboard, engine, games, store
from .league import BUILT_IN, League

MIN_FREE_MB = {"game": 3000, "build": 4500, "author": 2500}
MIN_DISK_MB = 12000
QUIET_SECONDS = 300  # without a game server before the league takes the whole machine


def free_memory():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable"):
            return int(line.split()[1]) // 1024
    return 0


def guest():
    """Whether somebody runs a game server on this machine, the owner above all: any process of
    that name counts, so nobody has to tell the league that he plays."""
    for name in Path("/proc").glob("[0-9]*/comm"):
        try:
            if name.read_text().strip() == "aoe-server":
                return True
        except OSError:
            continue
    return False


def probe(card):
    """One hash of the orders the program gives on the fixed recorded games: the same orders on
    all of them make it the same AI. The recordings answer nothing back, so they fit any AI."""
    total = hashlib.sha256()
    command = games.seat(card)["command"]
    command = [w for i, w in enumerate(command) if not (w == "--proc" or command[i - 1] == "--proc")]
    for file in engine.probes():
        with open(file, "rb") as stream:
            done = subprocess.run(command, stdin=stream, capture_output=True, timeout=120)
        if done.returncode != 0:
            return None, done.stderr[-500:].decode(errors="replace")
        total.update(done.stdout)
    return total.hexdigest(), None


class Service:
    def __init__(self):
        for directory in (store.CANDIDATES, store.WORK, store.GAMES, store.RESULTS):
            directory.mkdir(parents=True, exist_ok=True)
        games.end_all()  # left over from a league that was killed
        build.end_all()
        shutil.rmtree(store.RUN, ignore_errors=True)
        store.RUN.mkdir()
        self.league = League()
        self.games, self.builds, self.authors = [], [], []
        self.closed = {}  # command line tool -> time until which its subscription is out
        self.spent = {}
        for game in self.league.games:
            if game["purpose"] == "league":
                self.spent[game["stage"]] = self.spent.get(game["stage"], 0) + game["wall_seconds"]
        self.refreshed = self.reported = self.looked = 0.0
        self.guest, self.workers, self.seen = True, 0, time.time()
        self.adopt()

    def adopt(self):
        """After a crash or a shutdown: an AI that already played a game is handed in as it is."""
        for path in sorted(store.WORK.glob("*/job.json")):
            info = store.read(path)
            if not info or info.get("ended") or info["id"] in self.league.cards:
                continue
            info["ended"] = "cut off by a restart"
            store.write(path, info)
            if info.get("played"):
                card = authors.Author.cut_off(info).deliver()
                self.league.cards[card["id"]] = card
            self.note(f"{info['id']}: {info['ended']}, {'handed in as it was' if info.get('played') else 'nothing to keep'}")

    # ----- the loop ------------------------------------------------------------------------

    def go(self):
        """One step. An error in it must not end the games and the authors that are at work."""
        try:
            return self.step()
        except Exception:
            self.note(f"ERROR in the league itself, next try in 30 seconds:\n{traceback.format_exc()}")
            time.sleep(30)
            return True

    def step(self):
        settings = store.control()
        if settings["state"] != "run":
            self.halt()
        else:
            self.width(settings)
            self.collect()
            self.serve()
            self.launch(settings)
        if time.time() - self.refreshed > 20 and self.league.refresh():
            self.refreshed = time.time()
        if time.time() - self.reported > 10:
            self.reported = time.time()
            dashboard.report(self, settings)
        return settings["state"] != "stop"

    def width(self, settings):
        """How much runs at once. Beside a game server only `beside` games; the rest stop now."""
        if time.time() - self.looked > 5:
            self.looked, before = time.time(), self.guest
            if guest():
                self.seen = time.time()
            # A server that restarts or loads a save is gone for a moment only.
            self.guest = time.time() - self.seen < QUIET_SECONDS
            if self.guest != before:
                self.note("a game server runs: making room" if self.guest else "no game server: full width")
        self.workers = min(settings["beside"], settings["workers"]) if self.guest else settings["workers"]
        while len(self.games) > self.workers:
            self.drop(self.games.pop()[0])

    def drop(self, work):
        """Ends a game or a build now. What asked for it asks again: a league game is picked anew,
        a candidate waits for its build, and an author's request is still in its directory."""
        work.kill()
        name = work.spec["id"] if isinstance(work, games.Game) else work.name.removeprefix("aoe-league-")
        shutil.rmtree(store.RUN / name, ignore_errors=True)
        for author in self.authors:
            if name == author.job["id"] or name.startswith(author.job["id"] + "-"):
                author.serving = None
                author.plays -= name != author.job["id"]
        card = self.league.cards.get(name)
        if card and card["state"] == "building":
            self.league.set(card, "new", "waiting for its first test")

    def halt(self):
        """Give the machine back at once. Games are played again later; authors keep thinking but
        get no games, and their clock stops."""
        for work, _ in self.games + self.builds:
            self.drop(work)
        self.games, self.builds = [], []
        for author in self.authors:
            author.waited += 1

    def close(self):
        self.halt()
        for author in self.authors:
            author.kill()

    def collect(self):
        for entry in [e for e in self.games if e[0].done()]:
            self.games.remove(entry)
            game, after = entry
            row = game.record()
            if row and game.spec["purpose"] == "league":
                stage = game.spec["stage"]
                self.spent[stage] = self.spent.get(stage, 0) + row["wall_seconds"]
            if row:
                self.league.add(row)
            else:
                late = time.time() - game.started > game.limit
                self.note(f"game {game.spec['id']} broke, {'too slow' if late else 'ended early'}: {game.errors(600)}")
                if game.spec["purpose"] != "author":
                    stage = game.spec["stage"]
                    self.spent[stage] = self.spent.get(stage, 0) + time.time() - game.started
                    self.league.broke(game.spec, "it took too long" if late else "it stopped, perhaps out of memory")
            if after:
                after(game, row)
            shutil.rmtree(game.dir, ignore_errors=True)
        for entry in [e for e in self.builds if e[0].done()]:
            self.builds.remove(entry)
            entry[1](entry[0].finish())
        for author in [a for a in self.authors if a.done()]:
            self.authors.remove(author)
            self.hand_in(author)

    def note(self, text):
        with open(store.ROOT / "log.txt", "a") as out:
            out.write(f"{store.now()} {text}\n")

    # ----- authors -------------------------------------------------------------------------

    def hand_in(self, author):
        info = store.read(author.dir / "job.json")
        if author.refused():
            self.closed[author.job["model"]["cli"]] = time.time() + 1200
            if info.get("played"):  # it ran out on the way: what it has is an AI already
                info["ended"] = "the subscription ran out, handed in as it was"
                card = author.deliver()
                self.league.cards[card["id"]] = card
            else:
                info["ended"] = "the subscription was out, the brief comes again"
                self.league.postpone(author.job)
            self.note(f"{author.job['id']}: {author.job['model']['cli']} refused, next try in 20 minutes")
            store.write(author.dir / "job.json", info)
            return
        info["ended"] = "handed in"
        store.write(author.dir / "job.json", info)
        card = author.deliver()
        self.league.cards[card["id"]] = card
        self.note(f"{card['id']}: handed in after {card['author']['seconds'] // 60} minutes, {card['author']['plays']} games")

    def serve(self):
        """The requests of the authors' `tool`."""
        for author in self.authors:
            author.waited += 1 if getattr(author, "serving", None) == "waiting" else 0
            words = author.request()
            if not words or getattr(author, "serving", None) in ("building", "playing"):
                continue
            self.answer(author, words)

    def answer(self, author, words):
        source, numbers = author.dir / "src", author.job["kind"] == "numbers"
        if words[0] == "play" and author.plays >= author.job["plays"]:
            author.answer("You have used all your games. Finish card.json and NOTES.md.")
            return
        if numbers:
            settings = store.read(author.dir / "config.json")
            self.ready(author, words, None if isinstance(settings, dict) else "config.json is not a JSON object")
            return
        wrong = build.problems(source)
        if wrong:
            author.answer(wrong)
            return
        digest = build.digest(source)
        if getattr(author, "built", None) == digest:
            self.ready(author, words, None)
            return
        author.serving = "waiting"
        if not self.room("build"):
            return
        author.serving = "building"

        def after(error):
            author.serving = None
            author.built = None if error else digest
            self.ready(author, words, error)

        self.builds.append((build.Build(author.job["id"], source, author.dir / "bot"), after))

    def ready(self, author, words, error):
        if error or words[0] == "check":
            author.answer(error or "It compiles.")
            return
        rival = words[1] if len(words) > 1 else "reference"
        stage = words[2] if len(words) > 2 else "duel"
        if rival in games.STAGES:
            rival, stage = "reference", rival
        if rival not in self.league.cards or stage not in ("duel", "ffa4"):
            author.answer("No such opponent or game. Opponents are the ids in LESSONS.md, games are duel and ffa4.")
            return
        if not self.room("game"):
            author.serving = "waiting"
            return
        me = author.job["id"]
        card = {"id": me, "home": str(author.dir), "decision_hz": author.card()["decision_hz"]}
        others = [rival, "reference", "example"][: games.STAGES[stage]["seats"] - 1]
        spec = self.league.spec(stage, [me, *others], author.plays, "author")
        spec["id"] = f"{me}-{author.plays}"
        author.serving = "playing"
        author.plays += 1

        def after(game, row):
            author.serving = None
            author.answer(self.tell(game, row, me, author))

        self.start(spec, after, {me: card})

    def tell(self, game, row, me, author):
        said = "\n".join(game.errors(20000).splitlines()[-60:])
        if not row:
            return f"The game broke:\n{said}"
        seat = row["seats"].index(me)
        failed = [f"minute {f['minute']}: {f['reason']}" for f in row["failed"] if f["seat"] == seat]
        lines = [
            f"Place {row['places'][seat]} of {len(row['seats'])} after {row['game_minutes']} minutes "
            f"({'somebody won' if row['ended'] == 'won' else 'time limit'}) on {row['arena']} "
            f"against {', '.join(n for n in row['seats'] if n != me)}.",
            f"Computing: {row['cpu_us'][seat]} microseconds per decision.",
            f"Games left: {author.job['plays'] - author.plays}.",
        ]
        if failed:
            lines.append(f"YOUR PROGRAM FAILED and lost at once: {failed[0]}")
        lines += ["", games.story(row["id"], seat), "", "What your program wrote with eprintln!:", said]
        return "\n".join(lines)

    # ----- starting work --------------------------------------------------------------------

    def room(self, kind):
        if kind == "build" and len(self.builds) >= (1 if self.guest else 2):
            return False
        used = len(self.games) + 2 * len(self.builds)
        return used < self.workers and free_memory() > MIN_FREE_MB[kind]

    def start(self, spec, after=None, extra=None):
        self.games.append((games.Game(spec, {**self.league.cards, **(extra or {})}), after))

    def launch(self, settings):
        if shutil.disk_usage(store.ROOT).free < MIN_DISK_MB << 20:
            return
        if not self.basics():
            return
        for card in [c for c in self.league.cards.values() if c["state"] == "new"]:
            self.admit(card)
        while self.room("game"):
            running = [g.spec for g, _ in self.games if g.spec["purpose"] != "author"]
            spec = self.league.next_trial(running) or self.league.next_game(running, self.spent)
            if not spec:
                break
            self.start(spec)
        open_models = [m for m in ("claude", "codex") if settings[m] and time.time() > self.closed.get(m, 0)]
        if len(self.authors) < settings["authors"] and free_memory() > MIN_FREE_MB["author"] and open_models:
            job, parent = self.league.next_job(authors.MODELS, authors.NUMBERS_MODEL, open_models)
            if job:
                if parent:
                    mine = [g for g in self.league.games if parent["id"] in g["seats"]]
                    lost = [g for g in mine if g["places"][g["seats"].index(parent["id"])] > 1][-4:]
                    parent = {**parent, "games": "\n\n".join(
                        f"{g['stage']} on {g['arena']}, place {g['places'][g['seats'].index(parent['id'])]} of {len(g['seats'])}, "
                        f"against {', '.join(n for n in g['seats'] if n != parent['id'])}\n"
                        + games.story(g["id"], g["seats"].index(parent["id"])) for g in lost)}
                self.authors.append(authors.Author(job, self.league.lessons(), parent))
                self.note(f"{job['id']}: {job['model']['model']} {job['model']['effort']} starts on '{job['title']}'")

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
                card["orders_hash"], trouble = probe(card)
                if trouble:
                    raise RuntimeError(f"{name} fails on the recorded games: {trouble}")
                if name == "example":
                    card["source_hash"] = build.digest(example / "src")
                store.save(card)
        return True

    def admit(self, card):
        """A new candidate: refused source, copies and broken builds never reach a game."""
        home = store.CANDIDATES / card["id"]
        if card["kind"] == "numbers":
            settings = store.read(home / "config.json")
            if not isinstance(settings, dict) or not settings:
                self.league.set(card, "failed", "its author left no settings")
                return
            card["source_hash"] = hashlib.sha256(json.dumps(settings, sort_keys=True).encode()).hexdigest()
            self.check_orders(card, None)
            return
        wrong = build.problems(home / "src")
        if wrong:
            self.league.set(card, "failed", wrong)
            return
        card["source_hash"] = build.digest(home / "src")
        same = [c for c in self.league.cards.values() if c["id"] != card["id"] and c.get("source_hash") == card["source_hash"]]
        if same:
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
        try:
            card["orders_hash"], trouble = probe(card)
        except subprocess.TimeoutExpired:
            card["orders_hash"], trouble = None, "too slow on the recorded games"
        if trouble:
            # The words can name files of this machine, and `why` is public.
            self.note(f"{card['id']} fails on the recorded games: {trouble}")
            self.league.set(card, "failed", "its program fails on the recorded games")
            return
        same = [c for c in self.league.cards.values() if c["id"] != card["id"] and c.get("orders_hash") == card["orders_hash"]]
        if same:
            self.league.set(card, "duplicate", f"gives the same orders as {same[0]['name']}")
        else:
            self.league.set(card, "trial", "in its trial duels")


def main():
    # `systemctl stop` and a shutdown end the games and the authors too.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    service = Service()
    try:
        while service.go():
            time.sleep(1)
    finally:
        service.close()

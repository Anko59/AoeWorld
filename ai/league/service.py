"""The league at work: one loop that starts, watches and ends games, builds and authors. All of
its state is on disk, so it can be killed at any moment and started again."""

import hashlib
import json
import shutil
import subprocess
import time

from . import authors, build, dashboard, games, store
from .league import League

MIN_FREE_MB = {"game": 3000, "build": 4500, "author": 2500}
MIN_DISK_MB = 12000


def free_memory():
    for line in open("/proc/meminfo"):
        if line.startswith("MemAvailable"):
            return int(line.split()[1]) // 1024
    return 0


def probe(card):
    """One hash of the orders the program gives on the fixed recorded games: the same orders on
    all of them make it the same AI. The recordings answer nothing back, so they fit any AI."""
    total = hashlib.sha256()
    command = games.seat(card)["command"]
    command = [w for i, w in enumerate(command) if not (w == "--proc" or command[i - 1] == "--proc")]
    for file in sorted((store.ENGINE / "probes").glob("*.bin")):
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
        shutil.rmtree(store.RUN, ignore_errors=True)
        store.RUN.mkdir()
        self.league = League()
        self.games, self.builds, self.authors = [], [], []
        self.closed = {}  # command line tool -> time until which its subscription is out
        self.spent = {}
        for game in self.league.games:
            if game["purpose"] == "league":
                self.spent[game["stage"]] = self.spent.get(game["stage"], 0) + game["wall_seconds"]
        self.refreshed = self.reported = 0.0
        self.adopt()

    def adopt(self):
        """After a restart: authors that were cut off hand in what they have, if it is theirs."""
        for job in store.WORK.glob("*/job.json"):
            info = store.read(job)
            if info.get("ended") or info["id"] in self.league.cards:
                continue
            info["ended"] = "cut off by a restart"
            store.write(job, info)

    # ----- the loop ------------------------------------------------------------------------

    def step(self):
        settings = store.control()
        if settings["state"] != "run":
            self.halt()
        else:
            self.collect()
            self.serve()
            self.launch(settings)
        if time.time() - self.refreshed > 20 and self.league.refresh():
            self.refreshed = time.time()
        if time.time() - self.reported > 10:
            self.reported = time.time()
            dashboard.report(self, settings)
        return settings["state"] != "stop"

    def halt(self):
        """Give the machine back at once. Games are played again later; authors keep thinking but
        get no games, and their clock stops."""
        for game, _ in self.games:
            game.kill()
        for work, _ in self.builds:
            work.kill()
        self.games, self.builds = [], []
        for author in self.authors:
            author.serving = None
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
                self.note(f"game {game.spec['id']} broke: {game.errors(600)}")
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
            info["ended"] = "the subscription was out"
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
        author.checks += 1
        if words[0] == "play" and author.plays >= authors.PLAYS:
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
            author.checks -= 1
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
            f"Games left: {authors.PLAYS - author.plays}.",
        ]
        if failed:
            lines.append(f"YOUR PROGRAM FAILED and lost at once: {failed[0]}")
        lines += ["", games.story(row["id"], seat), "", "What your program wrote with eprintln!:", said]
        return "\n".join(lines)

    # ----- starting work --------------------------------------------------------------------

    def room(self, kind):
        settings = store.control()
        used = len(self.games) + 2 * len(self.builds)
        if kind == "build" and len(self.builds) >= 2:
            return False
        return used < settings["workers"] and free_memory() > MIN_FREE_MB[kind]

    def start(self, spec, after=None, extra=None):
        self.games.append((games.Game(spec, {**self.league.cards, **(extra or {})}), after))

    def launch(self, settings):
        if shutil.disk_usage(store.ROOT).free < MIN_DISK_MB << 20:
            return
        for card in [c for c in self.league.cards.values() if c["state"] == "new"]:
            self.admit(card)
        while self.room("game"):
            running = [g.spec for g, _ in self.games if g.spec["purpose"] != "author"]
            spec = self.league.next_trial(running) or self.league.next_game(running, self.spent)
            if not spec:
                break
            self.start(spec)
        open_models = [m for m in ("claude", "codex") if time.time() > self.closed.get(m, 0)]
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
            self.league.set(card, "failed", f"its program fails on the recorded games: {trouble[:200]}")
            return
        same = [c for c in self.league.cards.values() if c["id"] != card["id"] and c.get("orders_hash") == card["orders_hash"]]
        if same:
            self.league.set(card, "duplicate", f"gives the same orders as {same[0]['name']}")
        else:
            self.league.set(card, "trial", "in its trial duels")


def main():
    service = Service()
    try:
        while service.step():
            time.sleep(1)
    finally:
        service.close()

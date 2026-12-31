"""The mutators: coding agents that turn the league's AIs into better ones, each in a directory of its own.

Claude and Codex run on the owner's subscriptions. pi runs any other model, and that costs money: such a
mutator needs a spending cap in the roster, which ends it before it is passed."""

import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import time
import urllib.request
import uuid
from pathlib import Path

from .. import build, store
from ..history import patches
from . import box, briefs, lineage, sittings

SILENT_SECONDS = 170  # without a first answer
LIMIT_WORDS = re.compile(r"usage limit|rate.?limit|quota|limit reached|out of (extra )?usage|overloaded|log ?in", re.I)
TOOL = build.TEMPLATE / "tool"
MOST_USD = 4  # what the owner allows one model at most


def roster():
    """Who may write: the league's own `roster.json`, else the one that comes with this code; with
    the money the owner allowed (`allow`)."""
    rows = store.read(store.ROOT / "roster.json") or store.read(build.TEMPLATE / "roster.json")
    allowed = store.read(store.ROOT / "allowed.json", {})
    return [{**m, "on": allowed[m["name"]] > 0, "cap_usd": allowed[m["name"]]} if m["name"] in allowed else m for m in rows]


def allow(name, usd):
    """Switches a model that costs money on with this cap over all rounds, or off with 0."""
    entry = next((m for m in roster() if m["name"] == name and m["cli"] == "pi"), None)
    if not entry:
        raise SystemExit(f"{name} is no model that costs money: {', '.join(m['name'] for m in roster() if m['cli'] == 'pi')}")
    if not 0 <= usd <= MOST_USD:
        raise SystemExit(f"between 0 and {MOST_USD} US dollars")
    store.write(store.ROOT / "allowed.json", {**store.read(store.ROOT / "allowed.json", {}), name: usd})


def left(entry, spent):
    """What a mutator may still cost in US dollars; `None` for a subscription, which costs nothing more."""
    if entry["cli"] != "pi":
        return None
    return float(entry.get("cap_usd") or 0) - spent.get(entry["name"], 0.0)


def price(model):
    """US dollars per token: (new input, output, input read again), each at the dearest provider and hour of the
    model, for nobody knows before which one answers. pi guesses the price of a model it does not know."""
    if model["provider"] != "openrouter":
        raise RuntimeError(f"nobody says what {model['model']} costs at {model['provider']}")
    try:
        with urllib.request.urlopen(f"https://openrouter.ai/api/v1/models/{model['model']}/endpoints", timeout=30) as page:
            offers = json.load(page)["data"]["endpoints"]
        rows = [row for offer in offers for row in (offer["pricing"], *offer["pricing"].get("overrides", ()))]
        dearest = lambda key: max(float(row[key]) for row in rows)
        found = [dearest("prompt"), dearest("completion"), max(float(row.get("input_cache_read", row["prompt"])) for row in rows)]
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise RuntimeError(f"the price of {model['model']} is not to be had: {error}") from error
    if not all(value >= 0 for value in found) or not found[1]:
        raise RuntimeError(f"the price of {model['model']} makes no sense: {found}")
    return found


def command(model, directory, session=None, resume=False):
    if model["cli"] == "claude":
        # The whole path: "./" would mean another place once it has changed directory.
        roots = (directory, store.ENGINE / "src", store.CANDIDATES, Path(__file__).parents[1])
        reads = ",".join(f"{tool}(/{root}/**)" for root in roots for tool in ("Read", "Glob", "Grep"))
        allowed = f"{reads},Edit(/{directory}/**),Write(/{directory}/**),Bash"
        return [
            "claude", "-p", "--model", model["model"], "--effort", model["effort"],
            "--setting-sources", "", "--strict-mcp-config",
            "--resume" if resume else "--session-id", str(session or uuid.uuid4()),
            "--tools", "Read,Glob,Grep,Edit,Write,Bash", "--allowedTools", allowed,
            "--permission-mode", "dontAsk", "--add-dir", str(store.ENGINE / "src"), str(store.CANDIDATES),
            "--output-format", "json",
        ]
    if model["cli"] == "codex":
        return [
            "codex", "exec", "--ignore-user-config", "--skip-git-repo-check", "--json",
            "-m", model["model"], "-c", f"model_reasoning_effort={model['effort']}",
            "-c", "sandbox_workspace_write.exclude_slash_tmp=true",
            "-s", "workspace-write", "-C", str(directory), *(["resume", session] if resume else []), "-",
        ]
    # pi asks nobody before it writes or runs something: no shell, and a sandbox where only its own directory
    # is writable and of the home directory nothing but pi itself is there. No /proc: it would show pi its key.
    node, pi = (Path(shutil.which(name) or name).resolve() for name in ("node", "pi"))
    package = next((p for p in pi.parents if p.name == "node_modules"), pi.parent)
    seen = [store.ENGINE / "src", store.CANDIDATES, store.ROOT / "games.jsonl", store.GAMES, Path(__file__).parents[1], package, node]
    seen += [Path("/etc/ssl"), Path("/etc/resolv.conf").resolve(), Path("/etc/hosts")]
    box = ["bwrap", "--unshare-pid", "--unshare-ipc", "--unshare-uts", "--die-with-parent", "--cap-drop", "ALL"]
    box += ["--ro-bind", "/usr", "/usr", "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib"]
    box += ["--symlink", "usr/lib64", "/lib64", "--dev", "/dev", "--tmpfs", "/tmp"]
    for path in seen:
        box += ["--ro-bind-try", str(path), str(path)]
    if Path("/etc/resolv.conf").is_symlink():
        box += ["--symlink", str(Path("/etc/resolv.conf").resolve()), "/etc/resolv.conf"]
    box += ["--bind", str(directory), str(directory), "--chdir", str(directory)]
    box += ["--setenv", "HOME", "/tmp", "--setenv", "LEAGUE_TOOL", str(TOOL)]
    return box + [
        str(node), str(pi), "--mode", "json", "--print", "--session", str(Path(directory) / "tmp/session.jsonl"), "--no-extensions", "--no-skills",
        "--no-context-files", "--provider", model["provider"], "--model", model["model"], "--thinking", model["effort"],
        "--extension", str(build.TEMPLATE / "league.ts"), "--tools", "read,grep,find,ls,edit,write,league",
    ]


def clean_environment(model):
    """No paid key reaches a mutator, except the one of its own provider when its roster entry has a cap."""
    hidden = re.compile(r"API_KEY|AUTH_TOKEN|^CLAUDE|^ANTHROPIC|^OPENAI|^AOE_|SECRET|TOKEN")
    clean = {k: v for k, v in os.environ.items() if not hidden.search(k)}
    if model["cli"] == "pi":
        name = f"{model['provider'].upper()}_API_KEY"
        asked = subprocess.run(["secret-tool", "lookup", "service", "codex-api", "name", name], capture_output=True, text=True)
        if asked.returncode != 0 or not asked.stdout.strip():
            raise RuntimeError(f"no key named {name} in the keyring")
        clean[name] = asked.stdout.strip()
    return clean


class Mutator:
    """A running mutator. `job`: id, kind, title, brief, model (its roster entry), parents, round.
    `budget`: what it may still cost, `None` on a subscription."""

    paused = expired = False
    waiting_since = None
    capped = early = False  # ended by its spending limit; ended by the league at all

    def __init__(self, job, lessons, notebook, parents=(), budget=None):
        job = {**job, "written_on": patches.current()}
        if job["model"]["cli"] == "pi":
            job = {**job, "price": price(job["model"])}
        self.job, self.dir, self.budget = job, store.workspace(job["id"]), budget
        environment = {**clean_environment(job["model"]), "LEAGUE_JOB": str(self.dir)}
        # What it builds or lays aside goes to the disk: /tmp may be memory.
        environment["TMPPREFIX"] = str(self.dir / "tmp" / "zsh")
        environment |= {"TMPDIR": str(self.dir / "tmp"), "CARGO_TARGET_DIR": str(self.dir / "tmp" / "target")}
        shutil.rmtree(self.cache, ignore_errors=True)
        shutil.rmtree(self.dir, ignore_errors=True)
        (self.dir / "src").mkdir(parents=True)
        (self.dir / "tmp").mkdir()
        if job["model"]["cli"] == "claude":
            if not box.available():
                raise RuntimeError("Claude command isolation failed, no Claude authors this run")
            environment.update(CLAUDE_CODE_SHELL_PREFIX=str(box.PREFIX), CLAUDE_CODE_TMPDIR=str(self.dir / "tmp"))
        shutil.copy(Path(__file__).with_name("minimal.rs"), self.dir / "src" / "ai.rs")
        if job.get("previous"):
            sittings.restore(self, job["previous"])
        (self.dir / "LESSONS.md").write_text(lessons)
        (self.dir / "PATCHNOTES.md").write_text(patches.notes())
        (self.dir / "NOTEBOOK.md").write_text(notebook)
        extra = "" if budget is None else f"Budget USD {budget:.2f}."
        if job["model"]["cli"] == "pi":
            extra += " The league tool takes the arguments shown after the executable."
        self.prompt = briefs.GUIDE.format(
            minutes=job["minutes"], plays=job["plays"], extra=extra,
            engine=store.ENGINE / "src", tool=TOOL, candidates=store.CANDIDATES,
            code=Path(__file__).parents[1], root=store.ROOT,
        )
        if job.get("previous"):
            self.prompt += f"\nSitting {job['sitting']} of four for {job['previous']}. Source, card and notes restored. Results in LESSONS.md.\n"
        (self.dir / "BRIEF.md").write_text(self.prompt)
        self.started, self.waited, self.plays, self.checks = time.time(), 0.0, 0, 0
        self.large, self.named, self.practice = job.get("large", 0), 0, []  # games of 20 realms, against rivals it named; what its games gave
        self.ran = {}  # the programs that went through a whole game, with that game
        store.write(store.checkpoint(self.job["id"]), {**job, "started_at": store.now()})
        self.session = str(uuid.uuid4())
        # A thread ID is authority to resume a conversation. Only the scheduler
        # and CLI may write this log, even if an author replaces its workspace.
        self.output = store.checkpoint(job["id"]).with_suffix(".out")
        self.out = open(self.output, "wb")
        self.err = open(self.dir / "agent.err", "wb")
        self.environment = environment
        self.launch(self.prompt, False)

    def launch(self, prompt, resume):
        self.process = subprocess.Popen(
            command(self.job["model"], self.dir, self.session, resume), cwd=self.dir, env=self.environment,
            stdin=subprocess.PIPE, stdout=self.out, stderr=self.err, start_new_session=True,
        )
        self.process.stdin.write(prompt.encode())
        self.process.stdin.close()

    def log(self):
        return getattr(self, "output", self.dir / "agent.out")

    def continue_once(self, facts):
        if self.job["model"]["cli"] == "codex":
            with self.output.open() as stream:
                start = json.loads(stream.readline())
            if start.get("type") != "thread.started":
                raise ValueError("no author thread")
            self.session = str(uuid.UUID(start["thread_id"]))
        self.continued = True
        self.out.write(b"\n")
        self.out.flush()
        self.remember()
        self.launch(facts, True)

    @classmethod
    def cut_off(cls, info):
        """A mutator that a crash or a shutdown ended: what it wrote is still in its directory."""
        self = cls.__new__(cls)
        self.job, self.dir, self.budget = info, store.workspace(info["id"]), None
        if (output := store.checkpoint(info["id"]).with_suffix(".out")).exists():
            self.output = output
        self.large, self.named, self.practice, self.ran = info.get("large", 0), 0, [], {}
        self.waited, self.plays, self.checks, self.early = info.get("waited", 0), info.get("played", 0), info.get("checked", 0), True
        self.started = time.time() - info.get("seconds", 0) - self.waited
        return self

    def remember(self):
        """What `cut_off` needs, written after every answer."""
        info = store.read(store.checkpoint(self.job["id"]))
        seconds = round(self.elapsed())
        store.write(store.checkpoint(self.job["id"]), {**info, "waited": self.waited, "played": self.plays, "checked": self.checks, "seconds": seconds,
                                               "usd": self.usd(), "large": getattr(self, "large", 0)})

    @property
    def cache(self):
        """Keep all scheduler-written build products outside the author's writable tree."""
        return store.checkpoint(self.job["id"]).with_suffix(".files")

    def pause(self, paused):
        if paused:
            self.waiting()
        elif self.paused:
            self.unblock()
        self.paused = paused

    def watching(self):
        """Pause only during a live blocking tool call. Edits during it count as work."""
        try:
            with (self.dir / "request.json").open() as request:
                fcntl.flock(request, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            files = [self.dir / "src", *build.sources(self.dir / "src"), self.dir / "card.json", self.dir / "NOTES.md"]
            try:
                stamp = tuple((p, p.stat().st_mtime_ns) for p in files if p.exists())
            except FileNotFoundError:  # an editor just replaced it
                stamp = time.time_ns()
            if self.waiting_since is not None and stamp != getattr(self, "stamp", stamp):
                # Work in the latest sample cannot consume earlier idle time.
                self.waited += max(0, self.observed - self.waiting_since)
                self.waiting_since = None
            self.stamp, self.observed = stamp, time.time()
            self.waiting()
            return
        except FileNotFoundError:
            pass
        self.unblock()

    def unblock(self):
        if self.waiting_since is not None:
            self.waited += time.time() - self.waiting_since
            self.waiting_since = None

    def waiting(self):
        if self.waiting_since is None:
            self.waiting_since = time.time()

    def elapsed(self):
        now = self.waiting_since if self.waiting_since is not None else time.time()
        return max(0, now - self.started - self.waited)

    def request(self):
        """What the mutator asked its `tool` for, once."""
        words = store.read(self.dir / "request.json")
        return words if isinstance(words, list) and words else None

    def answer(self, text):
        if self.budget is not None:
            used = self.usd()
            text += f"\n\nMoney: ${used:.2f} of ${self.budget:.2f} used."
        if not self.paused:
            self.unblock()
        if isinstance(before := store.read(self.dir / "requested.json"), dict):
            files = [self.dir / "card.json", self.dir / "NOTES.md", *build.sources(self.dir / "src")]
            now = {}
            for file in files:
                try:
                    if file.is_file() and not file.is_symlink():
                        with file.open("rb") as stream:
                            now[str(file.relative_to(self.dir))] = hashlib.file_digest(stream, "sha256").hexdigest()
                except FileNotFoundError:
                    pass
            changed = sorted(k for k in before.keys() | now.keys() if before.get(k) != now.get(k))
            text += "\nChanged since request: " + (", ".join(changed) or "none")
            (self.dir / "requested.json").unlink(missing_ok=True)
        if hasattr(self, "process") and self.process.poll() is not None:
            self.pending_return = True
        self.last_answer = text
        fresh = store.checkpoint(self.job["id"]).with_suffix(".answer")
        fresh.write_text(text)
        fresh.replace(self.dir / "answer.txt")
        self.checks += 1
        self.remember()
        (self.dir / "request.json").unlink(missing_ok=True)

    def done(self):
        if self.process.poll() is not None:
            if self.request() or getattr(self, "serving", None) in ("building", "playing", "asking"):
                self.pending_return = True
                self.waiting()
                return False
            # Collection either hands in or launches the one return. Defer
            # both until resume clears the pause from the author's clock.
            return not self.paused
        if not self.paused and ((self.dir / "request.json").exists() or hasattr(self, "stamp")):
            self.watching()
        if self.budget is not None and (self.near_cap() or self.switched_off()):
            self.capped = self.early = True
            self.kill()
            return True
        # A model that says nothing at all counts as refused: its brief comes again later.
        if self.job["model"]["cli"] == "pi" and time.time() - self.started > SILENT_SECONDS and not any(self.messages()):
            self.early = True
            self.kill()
            return True
        # Time spent waiting for the machine is not the mutator's.
        if self.elapsed() >= self.job["minutes"] * 60:
            self.expired = self.early = True
            self.kill()
            return True
        return False

    def kill(self):
        try:
            os.killpg(self.process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        self.process.wait()

    def last_words(self):
        """What a model that failed said last, its own error first: for the log only."""
        read = lambda name: name.read_text(errors="replace") if name.exists() else ""
        errors = re.findall(r'"(?:errorMessage|error)":\s*("(?:[^"\\]|\\.)*")', read(self.log()))
        said = (errors[-1] if errors else read(self.dir / "agent.err")[-600:] or read(self.log())[-600:] or "nothing")
        return " ".join(re.sub(r"\bsk-\S+", "(a key)", said).split())[:600]

    def used_up(self):
        """Whether its last words speak of a used-up subscription."""
        said = [self.dir / "agent.err", self.log()]
        return bool(LIMIT_WORDS.search("".join(p.read_text(errors="replace")[-4000:] for p in said if p.exists())))

    def refused(self):
        """Whether the subscription is out for now, rather than the mutator having failed."""
        if self.expired or self.capped:  # our own spending limit ended it: what it has is handed in
            return False
        failed, limit = self.process.returncode != 0 or self.unanswered(), self.used_up()
        if self.unanswered() and not self.plays and not self.good().exists():
            return True
        short = time.time() - self.started < SILENT_SECONDS + 10 and self.checks == 0
        return (short and (failed or limit)) or (failed and limit)

    def unanswered(self):
        """Whether the provider failed the last call of pi, which ends without an error of its own then."""
        said = self.log()
        ends = [line for line in said.read_text(errors="replace").splitlines() if '"message_end"' in line] if said.exists() else []
        return self.job["model"]["cli"] == "pi" and bool(ends) and bool(re.search(r'"stopReason":\s*"error"', ends[-1]))

    def messages(self):
        """The finished answers of a pi mutator, with what each used and cost."""
        said = self.log()
        for line in said.read_text(errors="replace").splitlines() if said.exists() else ():
            if '"message_end"' in line:
                try:
                    usage = json.loads(line).get("message", {}).get("usage")
                except json.JSONDecodeError:
                    continue  # still being written
                if usage:
                    yield usage

    def usd(self):
        """What it has cost so far; a subscription costs nothing more."""
        if self.job["model"]["cli"] != "pi":
            return 0.0
        return sum(self.costs())

    def costs(self):
        """What each answer cost at the prices known when the job began. Written input counts a quarter more."""
        new, out, again = self.job["price"]
        return [new * (u.get("input", 0) + 1.25 * u.get("cacheWrite", 0)) + out * u.get("output", 0) + again * u.get("cacheRead", 0)
                for u in self.messages()]

    def switched_off(self):
        return any(not m["on"] for m in roster() if m["name"] == self.job["model"]["name"])

    def near_cap(self):
        """What an answer costs is known only after it: it ends while two more of its dearest would still fit."""
        costs = self.costs()
        return sum(costs) + 2 * max(costs, default=0) >= self.budget

    def tokens(self):
        """Input (cached included) and output tokens, as the command line tool reports them."""
        text = self.log().read_text(errors="replace") if self.log().exists() else ""
        spent = {"input": 0, "cached": 0, "output": 0}
        if self.job["model"]["cli"] == "claude":
            for line in text.splitlines():
                try:
                    usage = json.loads(line).get("usage", {})
                except json.JSONDecodeError:
                    continue
                spent["cached"] += usage.get("cache_read_input_tokens", 0)
                spent["input"] += usage.get("input_tokens", 0) + usage.get("cache_creation_input_tokens", 0)
                spent["output"] += usage.get("output_tokens", 0)
            return spent
        if self.job["model"]["cli"] == "pi":
            for usage in self.messages():
                spent["cached"] += usage.get("cacheRead", 0)
                spent["input"] += usage.get("input", 0) + usage.get("cacheWrite", 0)
                spent["output"] += usage.get("output", 0)
            return spent
        for line in text.splitlines():
            if '"turn.completed"' in line:
                usage = json.loads(line).get("usage", {})
                cached = usage.get("cached_input_tokens", 0)
                spent["cached"] += cached
                spent["input"] += usage.get("input_tokens", 0) - cached
                spent["output"] += usage.get("output_tokens", 0)
        return spent

    def card(self):
        """The candidate the mutator leaves behind."""
        said = store.read(self.dir / "card.json", {}) or {}
        job = self.job
        said = said if isinstance(said, dict) else {}
        try:
            hz = min(4.0, max(0.2, float(said.get("decision_hz", 2.0))))
        except (TypeError, ValueError):
            hz = 2.0
        return {
            "id": job["id"],
            "name": str(said.get("name") or job["title"])[:60],
            "idea": str(said.get("idea") or job["brief"])[:600],
            "family": job["family"],
            "kind": job["kind"],
            "brief": job["title"],
            "parents": lineage.declared(said.get("from", [])),
            "author": {
                **job["model"], "tokens": self.tokens(), "usd": round(self.usd(), 4),
                "wall_seconds": round(time.time() - self.started),
                "seconds": round(self.elapsed()), "minutes": round(self.elapsed() / 60, 2),
                "waited": round(self.waited), "plays": self.plays, "checks": self.checks, "large": getattr(self, "large", 0),
            },
            "round": job["round"],
            "written_on": job.get("written_on") or patches.at(job.get("started_at", "")),
            "created": store.now(),
            "decision_hz": hz,
            "state": "new",
            "why": "waiting for its first test",
        }

    def good(self):
        """Its last version that a check found READY."""
        return self.cache / "good"

    def keep(self):
        """The source that was built and tried is the good one, not what was written since."""
        self.copy(self.cache / "built", self.good())

    def copy(self, source, target):
        shutil.rmtree(target, ignore_errors=True)
        for file in build.sources(source):
            copy = target / file.relative_to(source)
            copy.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(file, copy)

    def deliver(self):
        """Copies the source to the candidates; returns the card."""
        card = self.card()
        source = self.dir / "src"
        shutil.rmtree(self.dir / "tmp", ignore_errors=True)
        if self.early and self.good().exists():
            source = self.good()  # it was cut off, maybe in the middle of a change
        if self.job.get("previous"):
            card["previous"] = self.job["previous"]
        if self.job.get("kind") == "open":
            lineage.identify(card, source)
        home = store.CANDIDATES / card["id"]
        home.mkdir(parents=True)
        self.copy(source, home / "src")
        for name in ("NOTES.md", "BRIEF.md"):
            if (self.dir / name).is_file() and not (self.dir / name).is_symlink():
                shutil.copy(self.dir / name, home / name)
        store.save(card)
        return card

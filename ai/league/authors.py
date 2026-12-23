"""The author agents: a coding agent in a directory of its own, on the owner's subscriptions."""

import json
import os
import re
import shutil
import signal
import subprocess
import time

from . import briefs, build, store

# Who writes: the same briefs go round all of them, so their results can be compared.
MODELS = [
    {"cli": "claude", "model": "claude-opus-5-6", "effort": "high"},
    {"cli": "codex", "model": "gpt-6.3-astra", "effort": "medium"},
    {"cli": "claude", "model": "claude-sonnet-5-6", "effort": "high"},
]
NUMBERS_MODEL = {"cli": "claude", "model": "claude-sonnet-5-6", "effort": "low"}
LIMIT_WORDS = re.compile(r"usage limit|rate.?limit|quota|limit reached|out of (extra )?usage|overloaded|log ?in", re.I)


TOOL = build.TEMPLATE / "tool"


def command(model, directory):
    if model["cli"] == "claude":
        allowed = f"Read,Glob,Grep,Edit(./**),Write(./**),Bash({TOOL}:*)"
        return [
            "claude", "-p", "--model", model["model"], "--effort", model["effort"],
            "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence",
            "--tools", "Read,Glob,Grep,Edit,Write,Bash", "--allowedTools", allowed,
            "--permission-mode", "dontAsk", "--add-dir", str(store.ENGINE / "src"),
            "--output-format", "json",
        ]
    return [
        "codex", "exec", "--ignore-user-config", "--ephemeral", "--skip-git-repo-check", "--json",
        "-m", model["model"], "-c", f"model_reasoning_effort={model['effort']}",
        "-s", "workspace-write", "-C", str(directory), "-",
    ]


def clean_environment():
    """The owner's subscriptions only: no paid key can reach an author."""
    hidden = re.compile(r"API_KEY|AUTH_TOKEN|^CLAUDE|^ANTHROPIC|^OPENAI|^AOE_|SECRET|TOKEN")
    return {k: v for k, v in os.environ.items() if not hidden.search(k)}


class Author:
    """A running author. `job`: id, kind, title, brief, model, parents, round."""

    def __init__(self, job, lessons, parent=None):
        self.job, self.dir = job, store.WORK / job["id"]
        shutil.rmtree(self.dir, ignore_errors=True)
        (self.dir / "src").mkdir(parents=True)
        template = build.TEMPLATE
        shutil.copy(template / "src" / "ai.rs", self.dir / "src" / "ai.rs")
        (self.dir / "LESSONS.md").write_text(lessons)
        if parent:
            shutil.copytree(store.CANDIDATES / parent["id"] / "src", self.dir / "parent" / "src")
            shutil.copytree(self.dir / "parent" / "src", self.dir / "src", dirs_exist_ok=True)
            (self.dir / "parent" / "games.txt").write_text(parent["games"])
        extra = "\nThe other AIs, their results and what their authors learnt: `LESSONS.md`.\n"
        if job["kind"] == "numbers":
            extra += "\nFor this brief `config.json` replaces `src/ai.rs`; the tools work the same.\n"
        self.prompt = briefs.GUIDE.format(
            title=job["title"], brief=job["brief"], plays=job["plays"], minutes=job["minutes"], extra=extra,
            engine=store.ENGINE / "src", tool=TOOL,
        )
        (self.dir / "BRIEF.md").write_text(self.prompt)
        self.started, self.waited, self.plays, self.checks = time.time(), 0.0, 0, 0
        store.write(self.dir / "job.json", {**job, "started_at": store.now()})
        self.out = open(self.dir / "agent.out", "wb")
        self.err = open(self.dir / "agent.err", "wb")
        self.process = subprocess.Popen(
            command(job["model"], self.dir), cwd=self.dir, env=clean_environment(),
            stdin=subprocess.PIPE, stdout=self.out, stderr=self.err, start_new_session=True,
        )
        self.process.stdin.write(self.prompt.encode())
        self.process.stdin.close()

    @classmethod
    def cut_off(cls, info):
        """An author that a crash or a shutdown ended: what it wrote is still in its directory."""
        self = cls.__new__(cls)
        self.job, self.dir = info, store.WORK / info["id"]
        self.waited, self.plays, self.checks = 0.0, info.get("played", 0), info.get("checked", 0)
        self.started = time.time() - info.get("seconds", 0)
        return self

    def remember(self):
        """What `cut_off` needs, written after every answer."""
        info = store.read(self.dir / "job.json")
        seconds = round(time.time() - self.started - self.waited)
        store.write(self.dir / "job.json", {**info, "played": self.plays, "checked": self.checks, "seconds": seconds})

    def request(self):
        """What the author asked its `tool` for, once."""
        words = store.read(self.dir / "request.json")
        return words if isinstance(words, list) and words else None

    def answer(self, text):
        fresh = self.dir / "answer.new"
        fresh.write_text(text)
        fresh.replace(self.dir / "answer.txt")
        self.checks += 1
        self.remember()
        (self.dir / "request.json").unlink(missing_ok=True)

    def done(self):
        if self.process.poll() is not None:
            return True
        # Time spent waiting for the machine is not the author's.
        if time.time() - self.started - self.waited > self.job["minutes"] * 100:
            self.kill()
            return True
        return False

    def kill(self):
        try:
            os.killpg(self.process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        self.process.wait()

    def refused(self):
        """Whether the subscription is out for now, rather than the author having failed."""
        text = (self.dir / "agent.err").read_text(errors="replace")[-4000:]
        text += (self.dir / "agent.out").read_text(errors="replace")[-4000:]
        failed, limit = self.process.returncode != 0, bool(LIMIT_WORDS.search(text))
        short = time.time() - self.started < 180 and self.checks == 0
        return (short and (failed or limit)) or (failed and limit)

    def tokens(self):
        """Input (cached included) and output tokens, as the command line tool reports them."""
        text = (self.dir / "agent.out").read_text(errors="replace")
        spent = {"input": 0, "cached": 0, "output": 0}
        if self.job["model"]["cli"] == "claude":
            usage = (json.loads(text) if text.startswith("{") else {}).get("usage", {})
            spent["cached"] = usage.get("cache_read_input_tokens", 0)
            spent["input"] = usage.get("input_tokens", 0) + usage.get("cache_creation_input_tokens", 0)
            spent["output"] = usage.get("output_tokens", 0)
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
        """The candidate the author leaves behind."""
        said = store.read(self.dir / "card.json", {}) or {}
        job = self.job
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
            "parents": job["parents"],
            "author": {
                **job["model"], "tokens": self.tokens(),
                "seconds": round(time.time() - self.started - self.waited),
                "waited": round(self.waited), "plays": self.plays, "checks": self.checks,
            },
            "round": job["round"],
            "created": store.now(),
            "decision_hz": hz,
            "state": "new",
            "why": "waiting for its first test",
        }

    def deliver(self):
        """Copies the source to the candidates; returns the card."""
        card = self.card()
        home = store.CANDIDATES / card["id"]
        shutil.rmtree(home, ignore_errors=True)
        home.mkdir(parents=True)
        for file in build.sources(self.dir / "src"):
            copy = home / "src" / file.relative_to(self.dir / "src")
            copy.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(file, copy)
        for name in ("config.json", "NOTES.md", "BRIEF.md"):
            if (self.dir / name).is_file() and not (self.dir / name).is_symlink():
                shutil.copy(self.dir / name, home / name)
        if card["kind"] != "numbers":
            (home / "config.json").unlink(missing_ok=True)
        store.save(card)
        return card

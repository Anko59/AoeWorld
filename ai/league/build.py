"""Turning a mutator's source into a seat program: a check of the source, then a build in a
container without network. Only `ai.rs` and files under `ai/` come from the mutator."""

import hashlib
import os
import re
import shutil
import subprocess
import time
from pathlib import Path

from . import store

TEMPLATE = Path(__file__).parent / "template"
LIMIT = 2400 if store.ALONE else 600  # seconds for a build; a guest's computer may be slow
IMAGE = "aoeworld/rust-tools:1.99.1-sccache0.19.0-wasm0.2.128-p1"
MAX_SOURCE = 400_000
STOPPED = "stopped from outside"  # not the source's fault: the build runs again
NO_MEMORY = "the machine ran out of memory"  # killed twice over: no fault of the source either
KILLED = re.compile(r"^  process didn't exit successfully: .*\(signal: 9, SIGKILL", re.M)  # cargo, of its compiler
# An AI is a function of what its seat sees. The sandbox enforces it; this says so before a game.
BANNED = {
    r"\bunsafe\b": "unsafe code",
    r"\bstd\s*::\s*(fs|net|process|thread|os|env|time)\b": "files, network, processes, threads and clocks",
    r"\bstd\s*::\s*\{[^;]*\b(fs|net|process|thread|os|env|time)\b": "files, network, processes, threads and clocks",
    r"\bstd\s+as\b": "another name for std",
    r"\b(print|println)!": "print! and println! (standard output carries the orders; use eprintln!)",
    r"\binclude(_str|_bytes)?!": "include macros",
    r"#\s*!?\[\s*path\b": "path attributes",
    r"\bextern\s+crate\b": "extern crate",
    r"\b(stdin|stdout)\s*\(": "standard input and output",
    r"\basm!": "assembly",
}

WAIT = 15 * 60  # seconds before a build that found no memory is tried again: others go first
PUT_OFF = {}  # by name, until when
TIMES = 3  # builds in a row without memory, then the AI is set aside until the next engine
SHORT = {}  # by name, how many
SET_ASIDE = f"{NO_MEMORY} compiling it {TIMES} times; it is tried again on the next engine"


def put_off(name):
    return PUT_OFF.get(name, 0) > time.time()


def sources(directory):
    directory = Path(directory)
    files = [directory / "ai.rs", *sorted((directory / "ai").rglob("*.rs"))]
    return [f for f in files if f.is_file() and not f.is_symlink()]


def digest(directory):
    """One hash of the code without comments and spacing, so a copy with new comments is a copy."""
    total = hashlib.sha256()
    for file in sources(directory):
        text = re.sub(r"//[^\n]*|/\*.*?\*/", "", file.read_text(), flags=re.S)
        total.update(str(file.relative_to(directory)).encode() + b"\0")
        total.update("".join(text.split()).encode() + b"\0")
    return total.hexdigest()


def same(one, other):
    """The recorded games hold two realms without civilisations: AIs that differ in diplomacy or in how they play their
    people give the same orders on them. So equal orders alone make no duplicate, the program has to be the same too."""
    return digest(store.CANDIDATES / one["id"] / "src") == digest(store.CANDIDATES / other["id"] / "src")


def problems(directory):
    files = sources(directory)
    if not files or files[0].name != "ai.rs":
        return "src/ai.rs is missing"
    if sum(f.stat().st_size for f in files) > MAX_SOURCE:
        return f"the source is over {MAX_SOURCE} bytes"
    for file in files:
        code = re.sub(r"//[^\n]*", "", file.read_text())
        for pattern, name in BANNED.items():
            if re.search(pattern, code):
                return f"{file.name} uses {name}, which an AI may not"
    return None


def failure(name, error):
    """What stops a game whose AI has no program, `error` being what `Build.finish` said."""
    if error == NO_MEMORY:
        return MemoryError(f"{NO_MEMORY} while compiling {name}")
    return RuntimeError(f"{name} does not compile here: {error[:500]}")


def end_all():
    """Ends builds that a killed league left behind; they would hold their names."""
    left = subprocess.run(["docker", "ps", "-aq", "--filter", "name=^aoe-league-"], capture_output=True, text=True).stdout.split()
    if left:
        subprocess.run(["docker", "rm", "-f", *left], capture_output=True)


class Build:
    """A running build of `source` (a directory with ai.rs) into `target` (the program file). One killed
    for memory starts once more by itself, with one compiler at a time."""

    retried = False

    def __init__(self, name, source, target):
        self.target, self.late = Path(target), False
        self.home = store.RUN / f"build-{name}"
        shutil.rmtree(self.home, ignore_errors=True)
        (self.home / "src").mkdir(parents=True)
        for file in sources(source):
            copy = self.home / "src" / file.relative_to(source)
            copy.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(file, copy)
        shutil.copy(TEMPLATE / "src" / "main.rs", self.home / "src" / "main.rs")
        manifest = (TEMPLATE / "Cargo.toml.in").read_text()
        engine = store.ENGINE / "src"
        (self.home / "Cargo.toml").write_text(manifest.replace("@ENGINE@", str(engine)))
        if (store.ENGINE / "bot.lock").exists():
            shutil.copy(store.ENGINE / "bot.lock", self.home / "Cargo.lock")
        cache = store.ENGINE / "target-0"
        cache.mkdir(parents=True, exist_ok=True)
        self.name = f"aoe-league-{name}"
        environment = {"CARGO_HOME": "/tmp/cargo", "CARGO_TARGET_DIR": str(cache), "CARGO_TERM_COLOR": "never"}
        command = ["docker", "run", "--rm", "--init", "--name", self.name, "--network", "none"]
        command += ["--memory=3g", "--memory-swap=3g", "--cpus=3", "--cpu-shares=256"]
        command += ["--user", f"{os.getuid()}:{os.getgid()}", "--cap-drop", "ALL"]
        command += ["-v", f"{engine}:{engine}:ro", "-v", f"{self.home}:{self.home}"]
        command += ["-v", f"{cache}:{cache}", "-v", f"{store.ENGINE}/cargo:/cargo:ro"]
        command += [word for item in environment.items() for word in ("-e", "=".join(item))]
        command += ["-w", str(self.home), IMAGE]
        crates = "mkdir -p /tmp/cargo && ln -sfn /cargo/registry /tmp/cargo/registry"
        self.cache = cache
        if store.ALONE:  # this is a container without network already
            # Cargo builds everything again when its home is not the one the image was built with.
            command, crates, environment["CARGO_HOME"] = [], "true", f"{store.ENGINE}/cargo"
        self.command, self.crates, self.environment = command, crates, environment
        self.start(3)

    def start(self, jobs):
        cache, self.started = self.cache, time.time()
        command = self.command + [
            "sh", "-c",
            # All AIs are the package `bot` in one cache: one at a time, and nothing of the last one stays.
            f"{self.crates} && exec 9>{cache}/lock && flock 9 && "
            f"rm -rf {cache}/release/bot {cache}/release/deps/bot-* {cache}/release/.fingerprint/bot-* && "
            f"cargo build --release --offline -j {jobs} 2>&1 && cp {cache}/release/bot {self.home}/bot"
        ]
        self.log = open(self.home / "log", "wb")
        self.process = subprocess.Popen(command, stdout=self.log, stderr=self.log, cwd=self.home, env={**os.environ, **self.environment})

    def killed(self):
        """Whether the build or its compiler was killed, as a machine short of memory does."""
        code = self.process.returncode
        return not self.late and code != 0 and (code in (137, -9) or bool(KILLED.search((self.home / "log").read_text(errors="replace"))))

    def done(self):
        if self.process.poll() is not None:
            if self.retried or not self.killed():
                return True
            self.retried = True
            self.log.close()
            self.start(1)
            return False
        if time.time() - self.started > LIMIT:
            self.late = True
            self.kill()
            return True
        return False

    def kill(self):
        if store.ALONE:
            self.process.kill()
        else:
            subprocess.run(["docker", "rm", "-f", self.name], capture_output=True)
        self.process.wait()

    def finish(self):
        """`None` when the program is in place, `NO_MEMORY` when it was killed a second time, `STOPPED`
        when somebody ended the container, else the compiler's words."""
        built = self.home / "bot"
        if self.process.returncode == 0 and built.exists():
            self.target.parent.mkdir(parents=True, exist_ok=True)
            shutil.move(built, self.target)
            shutil.rmtree(self.home, ignore_errors=True)
            SHORT.pop(self.name.removeprefix("aoe-league-"), None)
            return None
        if self.retried and self.killed():
            name = self.name.removeprefix("aoe-league-")
            PUT_OFF[name], SHORT[name] = time.time() + WAIT, SHORT.get(name, 0) + 1
            return NO_MEMORY
        text = (self.home / "log").read_text(errors="replace")
        first = re.search(r"^error(\[|:)", text, re.M)
        if first:
            return text[first.start() :][:6000]
        return f"the build took over {LIMIT // 60} minutes" if self.late else STOPPED

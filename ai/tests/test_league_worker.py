"""Recovery of a guest worker when games or uploads fail."""
from types import SimpleNamespace

import pytest
from league.guest.lending import worker
from league import build, league, service
from test_league import card, root  # noqa: F401  the league of a temporary folder


def session(tmp_path, monkeypatch, count, cores=1):
    batch = "0123456789abcdef"
    names = [f"lend-{batch}-0-0{i}" for i in range(count)]
    monkeypatch.chdir(tmp_path)
    (tmp_path / "civilisations.json").write_text("made up")
    monkeypatch.setenv("AOE_CATALOGUE", str(tmp_path / "civilisations.json"))
    (tmp_path / "engine.txt").write_text(batch)
    monkeypatch.setattr(worker, "queue", lambda: dict(engine=batch, batch=batch, games={n: dict(id=n) for n in names}))
    monkeypatch.setattr(worker.sys, "argv", ["worker", "--cores", str(cores), "--hours", "1"])
    monkeypatch.setattr(worker.signal, "signal", lambda *_: None)
    monkeypatch.setattr(worker.random, "shuffle", lambda todo: todo.sort(reverse=True))
    return names


@pytest.mark.parametrize("failure", ["game", "upload"])
def test_one_failed_game_does_not_cancel_other_slots_or_the_queue(tmp_path, monkeypatch, failure):
    import threading

    names = session(tmp_path, monkeypatch, 3, cores=2)
    sent, last = [], threading.Event()

    def send(name, data):
        if name == names[0]:
            raise ValueError("Recording too large")
        sent.append(name)

    monkeypatch.setattr(worker, "Branch", lambda _: SimpleNamespace(done=set(), send=send))

    def play(slot, name, engine, stop, deadline, catalogue):
        if name == names[0]:
            if failure == "game":
                raise RuntimeError("AI forfeited")
            return b"oversized"
        if name == names[2]:
            last.set()
        assert last.wait(5) and not stop.is_set()
        return b"game"

    monkeypatch.setattr(worker, "play", play)
    worker.main()
    assert sorted(sent) == names[1:]


def test_upload_failures_skip_only_that_game_and_success_resets_the_streak(tmp_path, monkeypatch, capsys):
    names = session(tmp_path, monkeypatch, 6)
    attempts, sent, delays = [], [], []
    stop = SimpleNamespace(is_set=lambda: False, wait=delays.append, set=lambda: None)
    monkeypatch.setattr(worker, "threading", SimpleNamespace(Event=lambda: stop))

    def send(name, data):
        attempts.append(name)
        if name in (names[0], names[3]):
            raise ValueError("Recording too large")
        if name in (names[1], names[4]) or (name == names[2] and attempts.count(name) == 1):
            raise RuntimeError("network\noffline")
        sent.append(name)

    monkeypatch.setattr(worker, "Branch", lambda _: SimpleNamespace(done=set(), send=send))
    monkeypatch.setattr(worker, "play", lambda *_: b"game")
    worker.main()
    assert sent == [names[2], names[5]]
    assert delays == [1, 2, 1, 1, 2]
    assert [attempts.count(name) for name in names] == [1, 3, 2, 1, 3, 1]
    assert [line.split()[1] for line in capsys.readouterr().err.splitlines()] == [
        names[i] + ":" for i in (0, 1, 3, 4)
    ]


def test_unavailable_docker_stops_after_consecutive_failures(tmp_path, monkeypatch):
    names = session(tmp_path, monkeypatch, 10)
    played = []

    def fail(slot, name, *args):
        played.append(name)
        raise FileNotFoundError("docker")

    monkeypatch.setattr(worker, "Branch", lambda _: SimpleNamespace(done=set()))
    monkeypatch.setattr(worker, "play", fail)
    with pytest.raises(SystemExit, match="3 consecutive failures.*Docker"):
        worker.main()
    assert played == names[:3]


def test_retry_reconciles_an_upload_whose_reply_was_lost(monkeypatch):
    writes = []

    def api(path, body=None, method="POST"):
        if path == "user":
            return dict(login="Guest", id=42)
        if path.endswith("ref/heads/lend-a"):
            return dict(object=dict(sha="commit")) if writes else None
        if path.endswith("trees/commit"):
            return dict(sha="tree", tree=[dict(path="first")])
        if path.endswith("refs"):
            writes.append(body)
            raise worker.subprocess.TimeoutExpired("gh", 60)
        return dict(sha="commit")

    monkeypatch.setattr(worker, "api", api)
    branch = worker.Branch("a")
    stop = SimpleNamespace(is_set=lambda: False, wait=lambda _: False)
    assert worker.upload(branch, "first", b"report", stop, float("inf"))
    assert branch.done == {"first"} and len(writes) == 1


def test_retry_respects_stop_and_deadline():
    import threading

    calls = []
    stop = threading.Event()

    def send(name, data):
        calls.append(name)
        stop.set()
        raise RuntimeError("offline")

    branch = SimpleNamespace(send=send)
    assert not worker.upload(branch, "expired", b"data", stop, 0)
    assert not worker.upload(branch, "stopped", b"data", stop, float("inf"))
    assert calls == ["stopped"]


@pytest.mark.parametrize("code, said", [
    (137, ""), (101, "  process didn't exit successfully: `rustc --crate-name aoe_ai` (signal: 9, SIGKILL: kill)\n")])
def test_a_build_killed_for_memory_is_tried_once_more_alone_and_is_no_fault_of_the_ai(root, monkeypatch, code, said):
    started = []

    def killed(command, stdout, **_):
        started.append(command[-1])
        stdout.write(f"error: could not compile `aoe-ai` (lib)\n{said}".encode())
        stdout.flush()
        return type("Process", (), {"returncode": code, "poll": lambda self: code})()

    monkeypatch.setattr(build.subprocess, "Popen", killed)
    monkeypatch.setattr(build, "SHORT", {})
    monkeypatch.setattr(build, "PUT_OFF", {})
    (root / "a").mkdir()
    (root / "a/ai.rs").write_text("")
    one = build.Build("a", root / "a", root / "bot")
    assert not one.done() and one.done()
    assert ["-j 3" in started[0], "-j 1" in started[1], len(started)] == [True, True, 2]
    assert one.finish() == build.NO_MEMORY
    assert isinstance(build.failure("a", build.NO_MEMORY), MemoryError)
    work = service.Service.__new__(service.Service)
    work.league, work.games, work.mutators, one.kill = league.League(), [], [], lambda: None
    work.league.cards["a"] = {**card("a"), "state": "building"}
    work.builds = [(one, lambda error: pytest.fail("told the AI"))]
    work.collect()
    assert work.league.cards["a"]["state"] == "new" and not work.builds

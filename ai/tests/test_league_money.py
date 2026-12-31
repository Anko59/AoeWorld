"""What a model that costs money may cost, and what becomes of its job when its provider fails."""

import io
import json
import time
from types import SimpleNamespace

import pytest
from test_league import card, entry, root  # noqa: F401 (a fixture)
from test_league_mutators import at_work, job, said

from league import league, service, store
from league.authors import mutators


def test_an_answer_costs_what_the_dearest_provider_takes(monkeypatch):
    model = {"provider": "openrouter", "model": "m/x"}
    offers = [{"pricing": {"prompt": "0.1", "completion": "0.5", "input_cache_read": "0.03"}},
              {"pricing": {"prompt": "0.2", "completion": "0.4", "overrides": [{"prompt": "0.1", "completion": "0.9", "input_cache_read": "0.01"}]}}]
    page = {"data": {"endpoints": offers}}
    monkeypatch.setattr(mutators.urllib.request, "urlopen", lambda url, timeout: io.StringIO(json.dumps(page)))
    assert mutators.price(model) == [0.2, 0.9, 0.2], "without a price for input read again it costs like new"
    page["data"]["endpoints"] = []
    for unknown in (model, {**model, "provider": "other"}):
        with pytest.raises(RuntimeError):
            mutators.price(unknown)


def test_all_an_answer_used_is_counted(root):  # noqa: F811
    one = at_work(job("m1", entry("Paid", "pi"), price=[2, 10, 1]))
    usage = {"input": 3, "cacheWrite": 4, "output": 5, "cacheRead": 7, "cost": {"total": 999}}
    (one.dir / "agent.out").write_text(json.dumps({"type": "message_end", "message": {"usage": usage}}))
    assert one.usd() == 2 * (3 + 5) + 50 + 7


def test_a_job_put_off_obeys_the_limit_of_today(root):  # noqa: F811
    judge, before = league.League(), entry("Paid", "pi", cap_usd=4)
    judge.postpone(job("m1", before))
    now = {**before, "cap_usd": 1}
    again = judge.next_job([now], [now])[0]
    assert again["kind"] == "open" and not again["parents"] and again["brief"] != "m1" and judge.allowance(again["model"], {"Paid": 0.5}) <= 0.5


def failed(root_, **more):
    one = at_work(job("m1", entry("Paid", "pi", provider="openrouter"), **more))
    said(one, 0.01)
    with open(one.dir / "agent.out", "a") as out:
        out.write('\n{"type":"message_end","message":{"stopReason":"error","errorMessage":"Connection error."}}\n')
    one.process = SimpleNamespace(returncode=0, poll=lambda: 0)
    one.started -= 1000
    return one


@pytest.mark.parametrize("trial", [True, False])
def test_a_provider_that_fails_costs_no_job(root, trial):  # noqa: F811
    one = failed(root, trial=trial)
    work = service.Service.__new__(service.Service)
    work.league, work.closed = league.League(), {}
    work.hand_in(one)
    assert "m1" not in work.league.cards and work.closed["openrouter"] > time.time()
    assert [row["id"] for row in store.read(root / "jobs.json")["again"]] == ["m1"]
    assert work.league.spent() == {"Paid": pytest.approx(0.01)}


def test_the_limit_holds_while_the_league_is_paused(root, monkeypatch):  # noqa: F811
    one = at_work(job("m1", entry("Paid", "pi", provider="openrouter")), 1.0)
    said(one, 0.4, 0.4)
    one.process, one.kill = SimpleNamespace(returncode=-9, poll=lambda: None), lambda: None
    work = service.Service.__new__(service.Service)
    work.league, work.closed, work.games, work.builds, work.mutators = league.League(), {}, [], [], [one]
    work.refreshed = work.reported = time.time()
    store.write(root / "control.json", {**store.control(), "state": "pause"})
    handed = []
    monkeypatch.setattr(work, "hand_in", handed.append)
    work.step()
    assert handed == [one] and one.capped and not work.mutators


def test_the_league_gives_all_up_when_somebody_needs_the_memory(root, monkeypatch):  # noqa: F811
    work, free, halted = service.Service.__new__(service.Service), [9000], []
    work.refreshed = work.reported = time.time()
    monkeypatch.setattr(service, "free_memory", lambda: free[0])
    for name in ("width", "collect", "admit_new", "serve", "launch"):
        monkeypatch.setattr(work, name, lambda *_: None)
    monkeypatch.setattr(work, "halt", lambda keep: halted.append(1))
    for leave, megabytes, count in ((0, 100, 0), (7500, 9000, 0), (7500, 7000, 1), (7500, 9000, 2), (0, 9000, 2)):
        store.set_control(leave=leave)
        free[0] = megabytes
        work.step()
        assert len(halted) == count, "given up once, it stays so until the memory is not needed any more"


def test_a_trial_gets_no_parent_and_one_that_does_not_compile_gets_a_second(root):  # noqa: F811
    judge, new = league.League(), entry("New", trial=True)
    judge.cards["strong"] = card("strong")
    first = judge.next_job([new], [new])[0]
    assert first["parents"] == []
    for state, told in (("failed", "due"), ("failed", "failed")):
        judge.cards[first["id"]] = card(first["id"], state=state)
        assert judge.trial(new, store.read(root / "jobs.json")) == told
        if told == "due":
            first = judge.next_job([new], [new])[0]
            assert first["trial"] and first["id"].endswith("_again")


def test_beside_a_game_server_league_games_freeze_and_go_on_later(monkeypatch):
    class Game:
        def __init__(self, purpose, played=0):
            self.spec, self.frozen, self.played = {"id": purpose, "purpose": purpose, "stage": "ffa20"}, None, lambda: played
            self.freeze, self.thaw = lambda: setattr(self, "frozen", 1.0), lambda: setattr(self, "frozen", None)

    room, dropped = service.Service.__new__(service.Service), []
    one, two, check = Game("league", 900), Game("league", 60), Game("practice")
    room.games, room.drop = [(one, None), (check, None), (two, None)], dropped.append
    room.guest, room.seen, room.looked, room.note = False, 0.0, 0.0, lambda text: None
    server, free = [True], [9000]
    monkeypatch.setattr(service, "guest", lambda: server[0])
    monkeypatch.setattr(service, "free_memory", lambda: free[0])

    def later(seconds=0):
        room.looked, room.seen = 0.0, room.seen - seconds
        room.width({"workers": 3, "beside": 0})

    later()
    assert one.frozen and two.frozen and dropped == [check] and len(room.games) == 2
    free[0] = 2000  # the owner's game needs the memory
    later()
    assert dropped == [check, two] and [g for g, _ in room.games] == [one]
    free[0], server[0] = 9000, False
    later()
    assert one.frozen, "it may only restart"
    later(400)
    assert not one.frozen and dropped == [check, two]


def test_a_game_of_fifty_stands_still_before_memory_gets_short(monkeypatch):
    class Game:
        def __init__(self, stage):
            self.spec, self.frozen, self.played = {"id": stage, "purpose": "league", "stage": stage}, None, lambda: 60
            self.freeze, self.thaw = lambda: setattr(self, "frozen", 1.0), lambda: setattr(self, "frozen", None)

    room, dropped, free = service.Service.__new__(service.Service), [], [0]
    big, small = Game("ffa50"), Game("ffa20")
    room.games, room.drop, room.note = [(big, None), (small, None)], dropped.append, lambda text: None
    room.guest, room.seen, room.looked = False, 0.0, 0.0
    monkeypatch.setattr(service, "guest", lambda: False)
    monkeypatch.setattr(service, "free_memory", lambda: free[0])
    told = []
    for free[0] in (4100, 3900, 4900, 5100):
        room.width({"workers": 3, "beside": 2})
        told.append(bool(big.frozen))
    assert told == [False, True, True, False] and not small.frozen and not dropped
    for free[0] in (3900, 2900):
        room.width({"workers": 3, "beside": 2})
    assert dropped == [small] and big.frozen, "hours of play go last"
    room.gave_up = 0.0
    room.width({"workers": 3, "beside": 2})
    assert dropped == [small, big]


def test_while_a_game_of_fifty_waits_for_memory_no_other_ranked_one_starts(monkeypatch):
    # Exercise slot and memory limits when a final is due.
    monkeypatch.setattr(service.finals, "running", lambda: {"series": ["f"]})
    monkeypatch.setattr(service.finals, "due", lambda *_: True)
    room, asked = service.Service.__new__(service.Service), []
    big = SimpleNamespace(spec={"id": "big", "purpose": "league", "stage": "ffa50"}, frozen=1.0)
    room.games, room.builds, room.mutators, room.workers = [(big, None)], [], [], 3
    room.league = SimpleNamespace(next_trial=lambda running: None, next_game=lambda running, big: asked.append(big))
    monkeypatch.setattr(room, "basics", lambda: True)
    monkeypatch.setattr(service.shutil, "disk_usage", lambda path: SimpleNamespace(free=1 << 50))
    monkeypatch.setattr(service, "free_memory", lambda: 4900)
    room.launch({"mutators": 0, "plays": 0, "kept": 2, "large": 1})
    assert not asked and room.big, "and the page does not call such games off while there is one"
    big.frozen = None
    room.launch({"mutators": 0, "plays": 0, "kept": 2, "large": 1})
    assert len(asked) == 1


def test_a_pause_freezes_league_games_and_gives_them_up_only_for_memory(monkeypatch):
    class Work:
        def __init__(self, purpose, stage="ffa20", played=0):
            self.spec, self.frozen, self.played = {"id": purpose, "purpose": purpose, "stage": stage}, None, lambda: played
            self.freeze = lambda: setattr(self, "frozen", 1.0)

    room, dropped, free, clock = service.Service.__new__(service.Service), [], [9000], [1000.0]
    big, one, two, check, made = Work("league", "ffa50"), Work("league", played=900), Work("league", played=60), Work("practice"), Work("build")
    room.games, room.builds, room.mutators = [(two, None), (check, None), (one, None), (big, None)], [(made, None)], []
    monkeypatch.setattr(service.time, "time", lambda: clock[0])
    room.drop, room.note = dropped.append, lambda text: None
    monkeypatch.setattr(service, "free_memory", lambda: free[0])
    room.halt(keep=True)
    assert big.frozen and one.frozen and two.frozen and dropped == [check, made] and not room.builds
    free[0] = 4000
    room.halt(keep=True)
    room.halt(keep=True)
    assert dropped[2:] == [two], "the one that ran shortest first, and what it frees has to show before another"
    clock[0] += 60
    room.halt(keep=True)
    assert dropped[3:] == [one] and [game for game, _ in room.games] == [big], "one of fifty realms last, however young"
    clock[0] += 60
    room.halt(keep=True)
    assert [game for game, _ in room.games] == [big], "it waits: thrown away in every pause, it would never end"
    free[0] = 2900
    room.halt(keep=True)
    assert dropped[4:] == [big] and not room.games
    clock[0], free[0], room.games = clock[0] + 60, 4000, [(one, None)]
    room.halt(keep=True)
    assert room.games, "the last one waits whatever its size: pauses in a row would leave no game finished"
    room.games = [(big, None)]
    room.halt()
    assert not room.games and dropped[5:] == [big], "a stop ends all"


def test_no_game_of_fifty_starts_while_it_would_not_reach_its_end(monkeypatch):
    # Exercise slot and memory limits when a final is due.
    monkeypatch.setattr(service.finals, "running", lambda: {"series": ["f"]})
    monkeypatch.setattr(service.finals, "due", lambda *_: True)
    room, asked = service.Service.__new__(service.Service), []
    room.games, room.builds, room.mutators, room.workers = [], [], [], 1
    room.league = SimpleNamespace(next_trial=lambda running: None, next_game=lambda running, big: asked.append(big))
    monkeypatch.setattr(room, "basics", lambda: True)
    monkeypatch.setattr(service.shutil, "disk_usage", lambda path: SimpleNamespace(free=1 << 50))
    for free, large in ((9000, 1), (4000, 1), (9000, 0)):
        monkeypatch.setattr(service, "free_memory", lambda: free)
        room.launch({"mutators": 0, "plays": 0, "kept": 2, "large": large})
        assert bool(room.big) == bool(asked[-1]), "the page says when they are off, or nobody would see it"
    assert [bool(big) for big in asked] == [True, False, False]


@pytest.mark.parametrize("cli", ["claude", "codex", "pi"])
def test_one_turn_back_preserves_the_session_and_allowances(root, monkeypatch, cli):  # noqa: F811
    from league.authors import sittings

    judge = league.League()
    model = entry("Writer", cli, provider="openrouter")
    calls = []
    thread = "4014d14e-1447-4675-81e9-e26004a50f29"

    def start(args, **kw):
        calls.append(args)
        assert kw["env"]["TMPPREFIX"] == str(kw["cwd"] / "tmp/zsh")
        if cli == "claude":
            assert kw["env"]["CLAUDE_CODE_SHELL_PREFIX"] == str(mutators.box.PREFIX)
            assert kw["env"]["CLAUDE_CODE_TMPDIR"] == str(kw["cwd"] / "tmp")
        row = {"type": "thread.started", "thread_id": thread} if cli == "codex" else {"usage": {"output_tokens": 2}}
        kw["stdout"].write(json.dumps(row).encode())
        kw["stdout"].flush()
        return SimpleNamespace(returncode=0, stdin=io.BytesIO(), poll=lambda: 0)

    monkeypatch.setattr(mutators.box, "available", lambda: True)
    monkeypatch.setattr(mutators, "clean_environment", lambda model: {})
    monkeypatch.setattr(mutators, "price", lambda model: [0, 0, 0])
    monkeypatch.setattr(mutators.subprocess, "Popen", start)
    worker = mutators.Mutator(job("r3_123_open", model, kind="open", minutes=60, plays=12), "", "")
    worker.plays, worker.large = 3, 1
    worker.practice = [{"id": "test", "seats": ["reference", worker.job["id"]], "fitness": [0.4, 0.8], "places": [1, 2], "ended": "time_limit"}]
    (worker.dir / "agent.out").write_text('{"type":"thread.started","thread_id":"untrusted"}')
    notes = []
    room = service.Service.__new__(service.Service)
    room.league, room.games, room.builds, room.mutators = judge, [], [], [worker]
    room.note, room.hand_in = notes.append, lambda _: pytest.fail("lost the return")
    worker.pause(True)
    room.collect()
    assert room.mutators == [worker] and len(calls) == 1
    worker.pause(False)
    room.collect()
    assert room.mutators == [worker]
    assert len(calls) == 2 and "9 games left" in notes[0] and "place 2 of 2" in notes[0]
    assert not sittings.offer(judge, worker, notes.append)
    assert worker.plays == 3 and worker.large == 1 and worker.job["id"] == "r3_123_open"
    assert store.read(store.checkpoint(worker.job["id"]))["played"] == 3
    if cli == "claude":
        assert calls[0][calls[0].index("--session-id") + 1] == calls[1][calls[1].index("--resume") + 1]
        assert worker.tokens()["output"] == 4
    elif cli == "codex":
        assert calls[1][-3:] == ["resume", thread, "-"] and "--ephemeral" not in calls[0]
    else:
        assert calls[0] == calls[1] and "--session" in calls[0]


def test_half_time_and_the_short_return(root):  # noqa: F811
    from league.authors import sittings

    judge = league.League()
    worker = at_work(job("m", entry("Writer"), minutes=3, plays=1))
    worker.practice = []
    worker.elapsed = lambda: 90
    assert sittings.facts(judge, worker) is None
    worker.elapsed = lambda: 89
    assert "FINISHED" in sittings.facts(judge, worker)
    worker.plays = 1
    assert sittings.facts(judge, worker) is None
    worker.job.update(previous="reference", sitting=4)
    worker.elapsed = lambda: 119
    judge.cards["reference"] = dict(id="reference", state="active")
    judge.ratings["reference"] = (1500, 50)
    assert "ranked 1 of 1" in sittings.facts(judge, worker)
    worker.elapsed = lambda: 120
    assert sittings.facts(judge, worker) is None


def test_private_medians_keep_efforts_separate_and_warn_on_ten(root):  # noqa: F811
    from league.authors import sittings

    rows, notes = {}, []
    for i in range(10):
        author = dict(model="m", effort="high" if i % 2 else "medium", seconds=60 * i, plays=i)
        row = dict(id=str(i), created=f"2026-12-28T00:00:0{i}Z", kind="open", author=author)
        rows[str(i)] = row
        sittings.report(rows, row, notes.append)
    assert sum("Last ten" in line for line in notes) == 1 and "4.50 minutes" in notes[-1]
    stats = store.read(root / "author-time.json")
    assert [(r["effort"], r["median_minutes"], r["median_games"]) for r in stats] == [("high", 5, 5), ("medium", 4, 4)]


def test_take_copies_modules_and_requires_consent_to_replace_edits(root):  # noqa: F811
    from pathlib import Path
    from league.authors import sittings

    worker = at_work(job("new", entry("Writer")))
    source = store.CANDIDATES / "other" / "src"
    (source / "ai").mkdir(parents=True)
    (source / "ai" / "extra.rs").write_text("extra")
    (source / "ai.rs").write_text("other")
    store.save(card("other"))
    main = worker.dir / "src/ai.rs"
    main.write_bytes(Path(mutators.__file__).with_name("minimal.rs").read_bytes())
    assert "Unknown" in sittings.take_source(worker, ["../other"])
    assert "Copied" in sittings.take_source(worker, ["other"])
    assert (main.parent / "ai/extra.rs").read_text() == "extra"
    main.write_text("changed")
    assert "--force" in sittings.take_source(worker, ["other"])
    assert main.read_text() == "changed"
    assert "Copied" in sittings.take_source(worker, ["other", "--force"])
    assert main.read_text() == "other"


def test_pending_work_and_blocked_wait_have_different_clocks(root, monkeypatch):  # noqa: F811
    import fcntl
    from league.authors import sittings

    worker = at_work(job("new", entry("Writer"), kind="open", minutes=10, plays=1))
    worker.process = SimpleNamespace(poll=lambda: None, returncode=None)
    worker.practice, worker.plays = [], 1
    clock = [worker.started + 330]
    monkeypatch.setattr(time, "time", lambda: clock[0])
    request = worker.dir / "request.json"
    store.write(request, ["play"])
    store.write(worker.dir / "requested.json", {"src/ai.rs": "original"})
    assert not worker.done()
    clock[0] += 10
    assert worker.elapsed() == 340
    with request.open() as waiting:
        fcntl.flock(waiting, fcntl.LOCK_SH)
        assert not worker.done()
        clock[0] += 300
        assert not worker.done() and worker.elapsed() == 340
    assert not worker.done()
    clock[0] += 20
    (worker.dir / "src/ai.rs").write_text("edited")
    worker.process = SimpleNamespace(poll=lambda: 0, returncode=0)
    assert not worker.done()
    clock[0] += 40
    worker.answer("duel won")
    assert worker.done() and worker.elapsed() == 360
    assert "Changed since request: src/ai.rs" in worker.last_answer
    assert "duel won" in sittings.facts(league.League(), worker)
    assert worker.card()["author"]["wall_seconds"] == 700


def test_grading_gives_the_first_games_to_the_roster_and_tested_entries():
    from league.authors import sittings

    model = entry("Writer")
    cards = {k: card(k, kind="open", state="active", author=a) for k, a in (
        ("a", {}), ("b", {"plays": 1}), ("c", model), ("d", dict(model, plays=1)), ("e", model))}
    assert sittings.grading(cards, {"e": {"games": 8}}, {"Writer": model}) == ["d", "b", "c"]


def test_claude_is_never_launched_without_a_working_box(root, monkeypatch):  # noqa: F811
    monkeypatch.setattr(mutators.box, "available", lambda: False)
    monkeypatch.setattr(mutators.subprocess, "Popen", lambda *a, **k: pytest.fail("unboxed author"))
    with pytest.raises(RuntimeError, match="isolation failed"):
        mutators.Mutator(job("blocked", entry("Writer")), "", "")


def test_an_edit_during_a_blocking_call_charges_only_the_work_interval(root, monkeypatch):  # noqa: F811
    import fcntl

    worker = at_work(job("edit", entry("Writer"), minutes=5))
    worker.process = SimpleNamespace(poll=lambda: None)
    clock = [worker.started + 5]
    monkeypatch.setattr(time, "time", lambda: clock[0])
    request = worker.dir / "request.json"
    store.write(request, ["check"])
    with request.open() as waiting:
        fcntl.flock(waiting, fcntl.LOCK_SH)
        assert not worker.done()
        clock[0] += 360
        assert not worker.done()
        clock[0] += 1
        (worker.dir / "NOTES.md").write_text("edited")
        assert not worker.done() and worker.elapsed() == 6
        clock[0] += 120
        worker.answer("result")
        assert worker.elapsed() == 6


def test_owner_pause_freezes_a_thinking_author_until_resume(root, monkeypatch):  # noqa: F811
    worker = at_work(job("pause", entry("Writer"), minutes=1))
    worker.process = SimpleNamespace(poll=lambda: None)
    clock = [worker.started + 5]
    monkeypatch.setattr(time, "time", lambda: clock[0])
    room = service.Service.__new__(service.Service)
    room.games, room.builds, room.mutators = [], [], [worker]
    room.refreshed = room.reported = clock[0] + 600
    for name in ("width", "admit_new", "serve", "launch"):
        monkeypatch.setattr(room, name, lambda *_: None)
    monkeypatch.setattr(service.guests, "look", lambda *_: None)
    store.set_control(state="pause")
    room.step()
    clock[0] += 180
    room.step()
    assert worker.elapsed() == 5
    store.set_control(state="run")
    room.step()
    clock[0] += 3
    assert worker.elapsed() == 8


def test_answers_and_checked_sources_ignore_workspace_links(root):  # noqa: F811
    worker = at_work(job("links", entry("Writer")))
    outside = root / "outside"
    outside.write_text("untouched")
    for name in ("answer.new", "answer.txt"):
        (worker.dir / name).symlink_to(outside)
    for name in ("built", "good"):
        (worker.dir / name).symlink_to(root, target_is_directory=True)
    (worker.dir / "src/ai.rs").write_text("ready")
    worker.copy(worker.dir / "src", worker.cache / "built")
    worker.keep()
    store.write(worker.dir / "requested.json", {"NOTES.md": "before"})
    worker.answer("ok")
    assert (worker.dir / "answer.txt").read_text() == "ok\nChanged since request: NOTES.md, src/ai.rs"
    assert outside.read_text() == "untouched" and not (root / "ai.rs").exists()
    assert (worker.good() / "ai.rs").read_text() == "ready"

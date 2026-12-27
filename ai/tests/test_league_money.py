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

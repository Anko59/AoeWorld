"""What becomes of a mutator that is cut off, and how its model's money is shared out."""

import json
import time
from types import SimpleNamespace

import pytest
from test_league import card, entry, root  # noqa: F401 (a fixture)

from league import league, mutators, rating, service, store


def at_work(job, budget=None):
    one = mutators.Mutator.__new__(mutators.Mutator)
    one.job, one.dir, one.budget = job, store.WORK / job["id"], budget
    one.started, one.waited, one.plays, one.checks = time.time(), 0.0, 0, 0
    (one.dir / "src").mkdir(parents=True)
    store.write(one.dir / "job.json", job)
    return one


def job(name, model, **more):
    return {"id": name, "title": name, "brief": name, "family": name, "kind": "improve", "parents": [], "round": 1, "model": model,
            "minutes": 45, "plays": 10, **more}


def said(one, *costs):
    lines = [{"type": "message_end", "message": {"usage": {"cost": {"total": cost}}}} for cost in costs]
    (one.dir / "agent.out").write_text("\n".join(map(json.dumps, lines)))


def test_the_money_of_a_model_is_shared_by_the_jobs_it_still_has(root):  # noqa: F811
    judge, paid = league.League(), entry("Paid", "pi", jobs=4, trial=True, cap_usd=4)
    trial = judge.next_job([paid], [paid])[0]
    assert trial["trial"] and judge.share(paid, [paid], {}, trial=True) == 0.5
    judge.cards[trial["id"]] = {**card(trial["id"]), "state": "trial"}
    for spent, part in ((0.4, 0.85), (1.6, 0.8), (3.0, 0.5), (3.6, 0.4)):
        assert judge.next_job([paid], [paid])[0]
        assert judge.share(paid, [paid], {"Paid": spent}) == pytest.approx(part)
    assert judge.share(entry("Opus"), [entry("Opus")], {}) is None


def test_one_cut_off_hands_in_its_last_ready_version(root):  # noqa: F811
    one = at_work(job("m1", entry("Paid", "pi")), 1.0)
    (one.dir / "src" / "ai.rs").write_text("ready")
    one.keep()
    (one.dir / "src" / "ai.rs").write_text("half a change")
    said(one, 0.3, 0.3)
    one.answer("READY")
    assert (one.dir / "answer.txt").read_text() == "READY\n\nMoney: $0.60 of $1.00 used."
    said(one, 0.3, 0.35)
    one.answer("READY")
    assert "Finish now" in (one.dir / "answer.txt").read_text()
    home = store.CANDIDATES / one.deliver()["id"]
    assert (home / "src" / "ai.rs").read_text() == "half a change", "it ended by itself: its own word counts"
    one.early = True
    one.deliver()
    assert (home / "src" / "ai.rs").read_text() == "ready"


def test_claude_may_write_in_its_own_directory_wherever_it_stands():
    allowed = mutators.command(entry("Claude"), "/jobs/m1")
    allowed = allowed[allowed.index("--allowedTools") + 1]
    assert "Edit(//jobs/m1/**),Write(//jobs/m1/**)" in allowed and "./" not in allowed


def test_a_restart_gives_unfinished_jobs_back_and_keeps_what_was_ready(root):  # noqa: F811
    haiku, opus = entry("Haiku", jobs=1, trial=True), entry("Opus", jobs=1)
    again = service.Service.__new__(service.Service)
    again.league = league.League()
    trial, work = (again.league.next_job([haiku, opus], [haiku, opus])[0] for _ in range(2))
    at_work(trial), at_work(work)
    done = at_work(job("m3", opus))
    (done.dir / "src" / "ai.rs").write_text("ready")
    done.keep()
    for one in (trial, work, done.job):
        (store.WORK / one["id"] / "agent.out").write_text("")
    again.adopt()
    assert "m3" in again.league.cards and len(again.league.cards) == 3
    back = [again.league.next_job([haiku, opus], [haiku, opus])[0] for _ in range(3)]
    assert sorted(b["id"] for b in back if b) == sorted([trial["id"], work["id"]])
    assert all("ended" not in b for b in back if b)


def test_ranked_games_leave_places_for_the_mutators_at_work(monkeypatch):
    monkeypatch.setattr(service, "free_memory", lambda: 9000)
    monkeypatch.setattr(service.shutil, "disk_usage", lambda path: SimpleNamespace(free=1 << 40))
    for at_work, ranked in (([object()] * 4, 7 - service.KEPT_FREE), ([], 7)):
        busy = service.Service.__new__(service.Service)
        busy.games, busy.builds, busy.mutators, busy.workers, busy.guest = [], [], at_work, 7, False
        busy.basics = lambda: True
        busy.league = SimpleNamespace(next_trial=lambda running: None, next_game=lambda running: {"purpose": "league"})
        busy.start = lambda spec, busy=busy: busy.games.append((SimpleNamespace(spec=spec), None))
        busy.launch({"mutators": 0})
        assert len(busy.games) == ranked


def test_a_mutator_the_machine_killed_is_cut_off_not_blamed(root):
    job = {"id": "r1_trial", "trial": True, "model": {"name": "Haiku", "model": "h", "effort": "low", "cli": "claude"}}
    one = at_work(job)
    store.write(one.dir / "job.json", job)
    one.process = SimpleNamespace(returncode=-9)
    busy = service.Service.__new__(service.Service)
    busy.league = league.League()
    store.write(store.ROOT / "jobs.json", {"trials": {"Haiku": "r1_trial"}})
    busy.hand_in(one)
    assert store.read(store.ROOT / "jobs.json") == {"trials": {}}
    assert store.read(one.dir / "job.json")["ended"] == "killed from outside"


def test_an_ai_is_compared_with_todays_from_the_same_starts():
    # On every map start 0 is good and start 1 bad; the new AI outlasts today's from both.
    rows = []
    for number in range(4):
        for turn in range(3):
            order = ["new", "reference", "third", "third"]
            seats = [order[(seat + turn) % 4] for seat in range(4)]
            rank = {"new": 1, "reference": 2, "third": 3}
            rows.append({"series": f"s{number}", "seats": seats, "places": [rank[n] for n in seats]})
    found = rating.versus(rows)["new"]
    assert found["maps"] == 4 and found["lead"] == pytest.approx(1 / 3) and found["range"] == pytest.approx((1 / 3, 1 / 3))
    assert rating.versus(rows, bad=True)["new"]["starts"] < found["starts"]
    assert rating.versus(rows[:3])["new"]["range"] == (None, None)


def test_the_final_plays_only_the_chosen_and_todays_ai(root):
    store.write(store.ROOT / "arenas.json", {"ffa20": [{"name": "Here", "package": "p", "cut": [0, 0, 480, 480]}]})
    judge = league.League()
    for name, points in (("one", 1600.0), ("two", 1550.0), ("three", 1400.0)):
        judge.cards[name] = {**card(name), "state": "active"}
        judge.ratings[name], judge.counts[name] = (points, 50.0), {"games": 3, "wins": 0}
    before = judge.next_game([])
    assert judge.final(2)["ais"] == ["one", "two", "reference"]
    spec = judge.next_game([])
    assert set(spec["seats"]) == {"one", "two", "reference"} and spec["series"] != before["series"]
    assert judge.next_game([spec])["series"] == spec["series"]


def test_a_shared_place_is_split_by_twice_the_soldiers_and_villagers():
    seat = lambda soldiers, villagers: {"features": {"military": soldiers}, "census": {"Villager": villagers}}
    last = [seat(1000, 100), seat(500, 50), seat(400, 90), seat(0, 0)]
    shares = [rating.clearly_ahead({"places": [1, 1, 1, 4]}, i, last) for i in range(4)]
    assert shares == pytest.approx([(1 + 0.5 + 1) / 3, (0 + 0.5 + 1) / 3, (0.5 + 0.5 + 1) / 3, 0])

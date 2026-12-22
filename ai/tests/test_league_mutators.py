"""What becomes of a mutator that is cut off, and how its model's money is shared out."""

import json
import time

import pytest
from test_league import card, entry, root  # noqa: F401 (a fixture)

from league import league, mutators, service, store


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

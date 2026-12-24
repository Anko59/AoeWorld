"""What becomes of a mutator that is cut off, and how its model's money is shared out."""

import json
import random
import time
from types import SimpleNamespace

import pytest
from test_league import card, entry, minute, root  # noqa: F401 (a fixture)

from league import dashboard, games, league, mutators, pick, rating, service, store, style


def at_work(job, budget=None):
    one = mutators.Mutator.__new__(mutators.Mutator)
    one.job, one.dir, one.budget = job, store.WORK / job["id"], budget
    one.started, one.waited, one.plays, one.checks = time.time(), 0.0, 0, 0
    (one.dir / "src").mkdir(parents=True)
    store.write(one.dir / "job.json", job)
    return one


def job(name, model, **more):
    return {"id": name, "title": name, "brief": name, "family": name, "kind": "improve", "parents": [], "round": 1, "model": model,
            "minutes": 45, "plays": 10, "price": [0, 1, 0], **more}


def said(one, *costs):
    lines = [{"type": "message_end", "message": {"usage": {"output": cost}}} for cost in costs]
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
    one.copy(one.dir / "src", one.dir / "built")
    (one.dir / "src" / "ai.rs").write_text("half a change")
    one.keep()  # it wrote on while its check ran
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
    done.copy(done.dir / "src", done.good())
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


def test_the_page_hears_of_a_final_while_it_is_played(root):
    judge = league.League()
    assert dashboard.final_at_work(judge, 2) == {}
    judge.final(4, 75, "2026-12-25T05:00:00Z")
    row = {**store.read(root / "final.json"), "since": "2026-12-24T11:03:49Z"}
    store.write(root / "final.json", row)
    judge.games = [{"purpose": "league", "began_at": at} for at in ("2026-12-24T11:00:00Z", "2026-12-24T11:09:00Z")]
    said = dashboard.final_at_work(judge, 2)["final"]
    assert said == {"round": 2, "ais": row["ais"], "games": 1, "of_games": 75, "result_by": "2026-12-25T05:00:00Z"}
    store.write(store.RESULTS / "final-round-2.json", {})
    assert dashboard.final_at_work(judge, 2) == {}


def test_a_shared_place_is_split_by_twice_the_soldiers_and_villagers():
    seat = lambda soldiers, villagers: {"features": {"military": soldiers}, "census": {"Villager": villagers}}
    last = [seat(1000, 100), seat(500, 50), seat(400, 90), seat(0, 0)]
    shares = [rating.clearly_ahead({"places": [1, 1, 1, 4]}, i, last) for i in range(4)]
    assert shares == pytest.approx([(1 + 0.5 + 1) / 3, (0 + 0.5 + 1) / 3, (0.5 + 0.5 + 1) / 3, 0])


def big(judge, strengths, count, seed=1):
    """`count` large games as the league itself would pick them, among AIs of known strength."""
    chance = random.Random(seed)
    for _ in range(count):
        judge.weigh()
        spec = judge.next_game([])
        marks = [strengths.get(n, 0) + chance.gauss(0, 0.2) for n in spec["seats"]]
        places = [1 + sum(other > mark for other in marks) for mark in marks]
        judge.games.append({"id": spec["id"], "stage": "ffa20", "seats": spec["seats"], "series": spec["series"], "turn": spec["turn"],
                            "arena": spec["arena"]["name"], "places": places, "ended": "time_limit"})


def test_the_formula_finds_the_strong_and_stops_playing_the_weak(root):
    judge = league.League()
    strengths = {**{f"weak{n}": -0.2 for n in range(6)}, **{f"good{n}": 0.1 for n in range(4)}, "best": 0.3}
    for name in strengths:
        judge.cards[name] = card(name)
    big(judge, strengths, 24)
    judge.weigh()
    assert max(strengths, key=lambda n: judge.strength(n)[0]) == "best" and judge.odds["best"][1] > 0.9
    assert all(judge.odds[f"weak{n}"][0] < 0.05 for n in range(6))
    seats = [n for g in judge.games[-8:] for n in g["seats"]]
    assert sum(n.startswith("weak") for n in seats) < sum(n.startswith("good") for n in seats)
    assert all(g["seats"].count(n) <= pick.MOST_SEATS for g in judge.games for n in strengths)
    assert len({(g["series"], g["turn"]) for g in judge.games}) == 24, "eight games on one map, then the next"
    assert len({g["series"] for g in judge.games}) == 3


def test_what_a_start_gives_is_not_put_down_to_the_ai():
    # "a" always has the good seats. "c" shows on the same starts that they are good.
    rows = [["a"] * 5 + ["b"] * 5 + ["c"] * 10, ["c"] * 10 + ["a"] * 5 + ["b"] * 5, ["c"] * 5 + ["b"] * 5 + ["c"] * 10]
    games_ = [{"stage": "ffa20", "series": "s", "seats": seats, "places": [1] * 5 + [6] * 15} for seats in rows]
    alone = [{**g, "series": None} for g in games_]
    told, apart = pick.Estimate(games_, "abc"), pick.Estimate(alone, "abc")
    assert 0 < told.mean[0] < apart.mean[0]


def test_large_games_tell_more_for_their_time_than_small_ones():
    assert pick.worth("ffa20") > 2 * pick.worth("ffa8") > pick.worth("ffa4") > pick.worth("duel")


def test_an_ai_plays_other_starts_before_the_same_again():
    names, before = ["a"] * 5 + ["b"] * 5 + ["c"] * 10, []
    for _ in range(4):
        before.append(pick.seated(names, before, random.Random(len(before))))
        assert sorted(before[-1]) == names
    assert max(sum(row[seat] == "a" for row in before) for seat in range(20)) <= 2


def test_a_weak_ai_goes_and_its_new_style_stays_as_a_parent(root):
    judge = league.League()
    plan = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)
    other = style.measure([minute(m, Villager=90, TownCenter=3, Steward=2) for m in range(3, 30)], 0, 10)
    for name in ("weak", "even", "good", *"defg"):
        judge.cards[name] = card(name, style=plan if name in ("even", "good") else None, style_games=style.SURE)
    judge.cards["weak"]["style"] = other
    judge.counts = {n: {"games": 9, "wins": 0} for n in judge.cards}
    told = {"weak": -0.3, "even": 0.1, "good": 0.12, "reference": 0.0, **dict.fromkeys("defg", 0.0)}

    def weigh():
        names = list(judge.living())
        judge.estimate = pick.Estimate([], names)
        judge.estimate.mean = [told[n] for n in names]
        judge.draws = [[told[n] + d for n in names] for d in (-0.02, 0.02)]
        judge.odds = pick.chances(judge.estimate, names, judge.draws)

    judge.weigh, judge.ahead = weigh, {"good": {"starts": league.KNOWN}}
    judge.select()
    assert judge.cards["weak"]["state"] == "dropped" and judge.cards["weak"]["why"].startswith(league.WEAK)
    assert judge.cards["good"]["state"] == "duplicate" and "not clearly better" in judge.cards["good"]["why"]
    judge.cards["good"]["state"], judge.ahead = "active", {"good": {"starts": 20}}
    judge.select()
    assert judge.cards["good"]["state"] == "active", "ahead so far, it gets the games that can show it"
    models = {"name": "m"}
    kids = {"parents": {"m": [n for n in judge.cards if n != "weak"]}}
    assert judge.choose("improve", models, kids)[1][0]["id"] == "weak", "an author may still start from it"


def test_the_games_of_a_final_are_recorded_and_a_game_played_again_starts_a_new_recording(root, monkeypatch):
    judge, started = league.League(), []
    judge.cards.update({name: card(name) for name in "ab"})
    assert not judge.next_game([])["record"], "a ranked game is not"
    store.write(root / "final.json", {"ais": ["a", "b", "reference"], "since": ""})
    spec = judge.next_game([])
    store.write(store.ENGINE / "engine.json", {"commit": "0123456789abcdef"})
    monkeypatch.setattr(games, "seat", lambda one: {})
    monkeypatch.setattr(games.subprocess, "Popen", lambda command, **_: started.append(command))
    place = root / "recordings" / "0123456789ab" / spec["id"]
    place.mkdir(parents=True)
    (place / "orders.jsonl").write_text("the half of a game that a pause ended")
    games.Game(spec, judge.cards)
    assert started[0][started[0].index("--record") + 1] == str(place) and not place.exists()
    games.Game({**spec, "record": False}, judge.cards)
    assert "--record" not in started[1]


def test_a_final_also_takes_an_ai_that_still_gains_when_ranked_games_stop(root, monkeypatch):
    judge = league.League()
    for name in ("best", "late", "flat", "far"):
        judge.cards[name] = card(name)
    judge.cards["late"].update(state="dropped", why=league.WEAK)
    seats = ["best", "late", "flat", "far"]
    judge.games = [{"id": str(n), "stage": "ffa20", "seats": seats} for n in range(20)]
    judge.counts = {n: {"games": 20, "wins": 0} for n in seats}
    judge.ratings = {"best": (1600, 30), "late": (1575, 30), "flat": (1580, 30), "far": (1400, 30)}
    held = {60: (400, 100, 200, 100), 90: (300, 200, 200, 200)}

    def stored(name):
        noise = int(name) % 3
        rows = [{"tick": m * 600, "seats": [{"census": {}, "features": {"military": w + noise}} for w in row]} for m, row in held.items()]
        return {"result": {"series": rows}}

    monkeypatch.setattr(league.games, "stored", stored)
    row = judge.final(1)
    assert row["ais"] == ["best", "late", "reference"], "far gains as well but is too weak, flat gains nothing"
    assert row["late"] == ["late"]
    judge.cards["flat"]["state"] = "duplicate"
    judge.ahead = {"flat": {"starts": 300, "lead": 0.1, "range": (0.05, 0.15)}}
    assert judge.final(2)["ais"][:2] == ["best", "flat"], "a proven one comes back though it plays like another"


def test_more_than_five_games_only_while_memory_is_plenty(root, monkeypatch):
    room, free, ended = service.Service.__new__(service.Service), [9000], []
    room.games = [(SimpleNamespace(spec={"id": str(n), "purpose": "league"}, frozen=None), None) for n in range(7)]
    room.builds, room.guest, room.seen, room.looked, room.note = [], False, 0.0, 0.0, lambda text: None
    room.drop = lambda work: ended.append(work.spec["id"])
    monkeypatch.setattr(service, "guest", lambda: False)
    monkeypatch.setattr(service, "free_memory", lambda: free[0])
    settings = {"workers": 8, "beside": 0}
    room.width(settings)
    assert not ended and room.room("game")
    free[0] = 4000
    room.width(settings)
    assert not ended and not room.room("game"), "nothing ends, nothing more starts"
    free[0] = 2500
    for _ in range(4):
        room.width(settings)
    assert ended == ["6", "5"] and len(room.games) == service.SURE_PLACES
    free[0] = 4000
    room.games.pop()
    assert room.room("game"), "five need no more than any game"

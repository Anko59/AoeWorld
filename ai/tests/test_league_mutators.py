"""What becomes of a mutator that is cut off, and how its model's money is shared out."""

import gzip
import json
import os
import random
import statistics
import time
from types import SimpleNamespace

import pytest
from test_league import card, entry, minute, root  # noqa: F401 (a fixture)

from league import dashboard, games, league, pick, rating, service, store, style
from league.authors import mutators


def at_work(job, budget=None):
    one = mutators.Mutator.__new__(mutators.Mutator)
    one.job, one.dir, one.budget = job, store.workspace(job["id"]), budget
    one.started, one.waited, one.plays, one.checks = time.time(), 0.0, 0, 0
    (one.dir / "src").mkdir(parents=True)
    store.write(store.checkpoint(one.job["id"]), job)
    return one


def job(name, model, **more):
    return {"id": name, "title": name, "brief": name, "family": name, "kind": "improve", "parents": [], "round": 1, "model": model,
            "minutes": 45, "plays": 10, "price": [0, 1, 0], **more}


def said(one, *costs):
    lines = [{"type": "message_end", "message": {"usage": {"output": cost}}} for cost in costs]
    (one.dir / "agent.out").write_text("\n".join(map(json.dumps, lines)))


def test_a_job_may_cost_so_much_and_never_more_than_is_left(root):  # noqa: F811
    judge, paid = league.League(), entry("Paid", "pi", cap_usd=4)
    assert judge.allowance(paid, {}, trial=True) == league.TRIAL_USD
    assert [judge.allowance(paid, {"Paid": spent}) for spent in (0.4, 3.6)] == pytest.approx([league.JOB_USD, 0.4])
    assert judge.allowance(entry("Opus"), {}) is None


def test_one_cut_off_hands_in_its_last_ready_version(root):  # noqa: F811
    one = at_work(job("m1", entry("Paid", "pi")), 1.0)
    (one.dir / "src" / "ai.rs").write_text("ready")
    one.copy(one.dir / "src", one.cache / "built")
    (one.dir / "src" / "ai.rs").write_text("half a change")
    one.keep()  # it wrote on while its check ran
    said(one, 0.3, 0.3)
    one.answer("READY")
    assert (one.dir / "answer.txt").read_text() == "READY\n\nMoney: $0.60 of $1.00 used."
    said(one, 0.3, 0.35)
    one.answer("READY")
    assert (one.dir / "answer.txt").read_text() == "READY\n\nMoney: $0.65 of $1.00 used."
    home = store.CANDIDATES / one.deliver()["id"]
    assert (home / "src" / "ai.rs").read_text() == "half a change", "it ended by itself: its own word counts"
    home.rename(one.dir / "voluntary")  # simulate the other outcome in an empty candidate slot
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
    back = [again.league.next_job([haiku, opus], [haiku, opus])[0] for _ in range(2)]
    assert sorted(b["id"] for b in back) == sorted([trial["id"], work["id"]])
    assert all("ended" not in b for b in back)


def test_ranked_games_leave_places_for_the_mutators_at_work(monkeypatch):
    # Exercise slot and memory limits when a final is due.
    monkeypatch.setattr(service.finals, "running", lambda: {"series": ["f"]})
    monkeypatch.setattr(service.finals, "due", lambda *_: True)
    monkeypatch.setattr(service, "free_memory", lambda: 9000)
    monkeypatch.setattr(service.shutil, "disk_usage", lambda path: SimpleNamespace(free=1 << 40))
    # With two places the authors would otherwise take both, and no ranked game ever started.
    for places, at_work, plays, kept, ranked in (
        (7, [object()] * 4, 12, 2, 5), (7, [], 12, 2, 7), (5, [object()] * 4, 12, 1, 4), (2, [object()] * 3, 12, 2, 1), (1, [object()], 12, 2, 1), (5, [object()] * 4, 0, 2, 5),
    ):
        busy = service.Service.__new__(service.Service)
        busy.games, busy.builds, busy.mutators, busy.workers, busy.guest = [], [], at_work, places, False
        busy.basics = lambda: True
        busy.league = SimpleNamespace(next_trial=lambda running: None, next_game=lambda running, big: {"purpose": "league"})
        busy.start = lambda spec, busy=busy: busy.games.append((SimpleNamespace(spec=spec), None))
        busy.launch({"mutators": 0, "large": 1, "plays": plays, "kept": kept})
        assert len(busy.games) == ranked
    assert busy.room("game", check=True) and busy.room("build") and not busy.room("game"), "an author waits for no ranked game to end"
    busy.builds.append(None)
    assert not busy.room("game", check=True), "one place more, not two"


def test_practice_leaves_the_last_place_to_a_ranked_game(root, monkeypatch):
    monkeypatch.setattr(service, "free_memory", lambda: 9000)
    busy, game = service.Service.__new__(service.Service), lambda purpose: (SimpleNamespace(spec={"purpose": purpose, "id": "m1-1"}), None)
    busy.builds, busy.workers, busy.games = [], 2, [game("practice")]
    assert busy.room("game", practice=True)
    busy.checking = object()
    for places, running, free in ((2, [], True), (2, ["practice"], False), (2, ["league"], True), (3, ["practice", "practice"], False), (1, [], True)):
        busy.workers, busy.games = places, [game(purpose) for purpose in running]
        assert busy.room("game", practice=True) == free and busy.room("game") == (len(running) < places)
    store.set_control(kept=1)
    for running, free in ((["league"], True), (["practice", "league"], True), (["practice"] * 4, False), (["league"] + ["practice"] * 4, False)):
        busy.workers, busy.games = 5, [game(purpose) for purpose in running]
        assert busy.room("game", practice=True) == free, "practice may share available capacity, leaving room for ranking"


def test_a_mutator_the_machine_killed_is_cut_off_not_blamed(root):
    job = {"id": "r1_trial", "trial": True, "model": {"name": "Haiku", "model": "h", "effort": "low", "cli": "claude"}}
    one = at_work(job)
    store.write(store.checkpoint(one.job["id"]), job)
    one.process = SimpleNamespace(returncode=-9)
    busy = service.Service.__new__(service.Service)
    busy.league = league.League()
    store.write(store.ROOT / "jobs.json", {"trials": {"Haiku": "r1_trial"}})
    busy.hand_in(one)
    assert store.read(store.ROOT / "jobs.json") == {"trials": {}}
    assert store.read(store.checkpoint(one.job["id"]))["ended"] == "killed from outside"


def test_an_ai_is_compared_with_todays_from_the_same_starts():
    # On every map start 0 is good and start 1 bad; the new AI outlasts today's from both.
    rows = []
    for number in range(4):
        for turn in range(3):
            order = ["new", "reference", "third", "third"]
            seats = [order[(seat + turn) % 4] for seat in range(4)]
            rank = {"new": 1, "reference": 2, "third": 3}
            rows.append({"series": f"s{number}", "seats": seats, "fitness": [(3 - rank[n]) / 3 for n in seats]})
    found = rating.versus(rows)["new"]
    assert found["maps"] == 4 and found["lead"] == pytest.approx(1 / 3) and found["range"] == pytest.approx((1 / 3, 1 / 3))
    assert rating.versus(rows, bad=True)["new"]["starts"] < found["starts"]
    assert rating.versus(rows[:3])["new"]["range"] == (None, None)


def big(judge, strengths, count, seed=1):
    """`count` large games as the league itself would pick them, among AIs of known strength."""
    chance = random.Random(seed)
    for _ in range(count):
        judge.weigh()
        spec = judge.next_game([], big=False)
        fitness = [max(0.0, 0.2 + strengths.get(n, 0) / 3 + chance.gauss(0, 0.13)) for n in spec["seats"]]
        judge.games.append({"id": spec["id"], "stage": "ffa20", "seats": spec["seats"], "series": spec["series"], "turn": spec["turn"],
                            "arena": spec["arena"]["name"], "fitness": fitness, "ended": "time_limit", "game_minutes": spec["minutes"],
                            "civilisations": ["North"] * len(spec["seats"])})


def test_the_formula_finds_the_strong_and_stops_playing_the_weak(root):
    judge = league.League()
    strengths = {**{f"weak{n}": -0.2 for n in range(6)}, **{f"good{n}": 0.1 for n in range(4)}, "best": 0.3}
    for name in strengths:
        judge.cards[name] = card(name)
    big(judge, strengths, 64)
    judge.weigh()
    assert max(strengths, key=lambda n: judge.strength(n)[0]) == "best" and judge.odds["best"][1] > 0.8
    assert all(judge.odds[f"weak{n}"][0] < 0.05 for n in range(6))
    seats = [n for g in judge.games[-8:] for n in g["seats"]]
    assert sum(n.startswith("weak") for n in seats) < sum(n.startswith("good") for n in seats)
    assert all(g["seats"].count(n) <= pick.MOST_SEATS for g in judge.games for n in strengths)
    assert len({(g["series"], g["turn"]) for g in judge.games}) == 64, "eight games on one map, then the next"
    assert len({g["series"] for g in judge.games}) == 8


def test_what_a_start_gives_is_not_put_down_to_the_ai():
    # "a" always has the good seats. "c" shows on the same starts that they are good.
    rows = [["a"] * 5 + ["b"] * 5 + ["c"] * 10, ["c"] * 10 + ["a"] * 5 + ["b"] * 5, ["c"] * 5 + ["b"] * 5 + ["c"] * 10]
    games_ = [{"stage": "ffa20", "series": "s", "seats": seats, "fitness": [0.4] * 5 + [0.1] * 15} for seats in rows]
    alone = [{**g, "series": None} for g in games_]
    told, apart = pick.Estimate(games_, "abc"), pick.Estimate(alone, "abc")
    assert 0 < told.mean[0] < apart.mean[0]


def test_short_games_never_tell_all_and_then_longer_ones_are_played():
    chance = random.Random(3)

    def after(count, minutes):
        """The doubt about an AI, and the length to play next, once so many games of a length were played."""
        plans = [chance.sample(["a", "b", "c", "d"] * 5, 20) for _ in range(count)]
        told = pick.Estimate([{"stage": "ffa20", "series": None, "seats": s, "fitness": [0.2 + 0.01 * (n == "a") for n in s], "game_minutes": minutes}
                              for s in plans], "abcd")
        found = {int(k[6:]): v for k, v in pick.gains(told, "abcd", told.draws(), random.Random(1)).items() if k.startswith("ffa20") and not pick.form(k)}
        apart = [d[0] - d[1] for d in told.draws(2000)]
        return statistics.pstdev(apart), max(found, key=found.get)

    assert after(0, 60)[1] == 60, "of AIs nobody knows a short game tells most for its time"
    assert after(150, 60)[0] > 1.3 * after(150, 150)[0], "what a game of twenty gets wrong for good stays in both"
    assert after(150, 60)[1] > 60 and after(150, 90)[1] != 90, "more of the same tells least"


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
        judge.cards[name] = card(name, style=plan if name in ("even", "good") else None, style_games=style.SURE, cost={"server_us_per_tick": 400})
    judge.cards["weak"]["style"] = other
    judge.counts = {n: {"games": 9, "wins": 0} for n in judge.cards}
    told = {"weak": -0.3, "even": 0.1, "good": 0.12, "reference": 0.0, **dict.fromkeys("defg", 0.0)}

    def weigh():
        names = list(judge.living())
        judge.estimate = pick.Estimate([], names)
        judge.estimate.mean = [told[n] for n in names]
        judge.draws = [[told[n] + (n == "good") * more for n in names] for more in (-0.01, 0.01, -0.05)]  # weaker in one of three truths
        judge.odds = pick.chances(judge.estimate, names, judge.draws)

    judge.told, judge.weigh, judge.ahead = lambda *_: False, weigh, dict.fromkeys(("good", "even"), {"starts": league.KNOWN})
    judge.select()
    assert judge.cards["weak"]["state"] == "dropped" and judge.cards["weak"]["why"].startswith(league.WEAK)
    assert judge.cards["good"]["state"] == "active", "the newer one stays when its games show it ahead"
    assert judge.cards["even"]["state"] == "duplicate" and judge.cards["even"]["why"] == "plays like good, which is as strong or stronger"
    judge.cards["even"]["state"], judge.ahead = "active", {"good": {"starts": 20}}
    judge.select()
    assert judge.cards["good"]["state"] == judge.cards["even"]["state"] == "active", "ahead so far, it gets the games that can show it"
    assert "weak |" in judge.lessons() and judge.cards["weak"]["why"] in judge.lessons()


def test_ranked_games_are_recorded_and_a_game_played_again_starts_a_new_recording(root, monkeypatch):
    judge, started = league.League(), []
    judge.cards.update({name: card(name) for name in "ab"})
    ranked = judge.next_game([])
    assert ranked["record"] and not ranked["final"], "any game may have the best story"
    store.write(root / "final.json", {"ais": ["a", "b", "reference"], "series": [], "of_games": 75, "since": ""})
    spec = judge.next_game([])
    store.write(store.ENGINE / "engine.json", {"commit": "0123456789abcdef"})
    monkeypatch.setattr(games, "CIVILISATIONS", root / "civilisations.json")
    store.write(games.CIVILISATIONS, {})
    monkeypatch.setattr(games, "seat", lambda one: {})
    monkeypatch.setattr(games.subprocess, "Popen", lambda command, **_: started.append(command))
    place = root / "recordings" / "0123456789ab" / spec["id"]
    place.mkdir(parents=True)
    (place / "orders.jsonl").write_text("the half of a game that a pause ended")
    games.Game(spec, judge.cards)
    assert started[0][started[0].index("--record") + 1] == str(place) and not place.exists()
    games.Game({**spec, "record": False}, judge.cards)
    assert "--record" not in started[1]
    assert "--save-end" not in started[0], "nobody starts from the maps of a final"
    games.Game({**spec, "final": False}, judge.cards)
    assert "--save-end" in started[2] and "--record" in started[2], "any other ranked game is filmed and gone on from"
    place.mkdir(parents=True)
    assert games.Game.record(SimpleNamespace(dir=root / "nothing", spec=spec)) is None
    assert not place.exists(), "the recording of a game that broke goes with it"


def test_the_oldest_recordings_go_but_never_those_of_a_final(root, monkeypatch):
    monkeypatch.setattr(games, "MOST_RECORDED", 250)
    store.GAMES.mkdir(exist_ok=True)
    for age, (name, spec) in enumerate((("final", {"final": True}), ("before", {}), ("old", {"final": False}), ("new", {"final": False}), ("runs", None))):
        folder = root / "recordings" / "0123456789ab" / name
        folder.mkdir(parents=True)
        (folder / "orders.jsonl").write_text("x" * 60)
        os.utime(folder, (1000 + age, 1000 + age))
        if spec is not None:
            with gzip.open(store.GAMES / f"{name}.json.gz", "wt") as out:
                json.dump({"spec": spec}, out)
    games.keep_recordings()
    assert sorted(p.name for p in (root / "recordings" / "0123456789ab").iterdir()) == ["before", "final", "new", "runs"]


def test_more_than_five_games_only_while_memory_is_plenty(root, monkeypatch):
    room, free, ended = service.Service.__new__(service.Service), [9000], []
    room.games = [(SimpleNamespace(spec={"id": str(n), "purpose": "league", "stage": "ffa20"}, frozen=None, played=lambda n=n: 60 * (9 - n)), None) for n in range(7)]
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
    monkeypatch.setattr(service, "SETTLE_SECONDS", 0)
    for _ in range(4):
        room.width(settings)
    assert ended == ["6", "5"] and len(room.games) == service.SURE_PLACES
    free[0] = 4000
    room.games.pop()
    assert room.room("game"), "five need no more than any game"


def test_an_authors_check_goes_on_beside_a_full_house(monkeypatch):
    room, ended = service.Service.__new__(service.Service), []
    game = lambda name, purpose: (SimpleNamespace(spec={"id": name, "purpose": purpose, "stage": "ffa20"}, frozen=None, played=lambda: 60), None)
    room.games = [game("s1", "league"), game("s2", "league"), game("m1-check", "practice")]
    room.builds, room.guest, room.seen, room.looked, room.note, room.drop = [], False, 0.0, 0.0, lambda text: None, lambda work: ended.append(work.spec["id"])
    monkeypatch.setattr(service, "guest", lambda: False)
    monkeypatch.setattr(service, "free_memory", lambda: 9000)
    room.width({"workers": 2, "beside": 0})
    assert not ended
    room.games.append(game("m2-1", "practice"))
    room.width({"workers": 2, "beside": 0})
    assert ended == ["m2-1"]


def test_only_measured_sources_contribute_to_family(root):  # noqa: F811
    from league.authors import lineage

    for name in ("declared", "silent"):
        store.save(card(name, family=name))
    source = store.CANDIDATES / "silent" / "src"
    source.mkdir()
    (source / "ai.rs").write_text("\n".join(f"fn routine{i}() {{ let n = {i}; }}" for i in range(120)))
    child = {"id": "r3_123_open", "name": "Own Name", "parents": lineage.declared(["declared", "../oops", "missing"])}
    lineage.identify(child, source)
    assert child["id"] == "entry_r3_123__own_name"
    assert child["from"] == [] and child["parents"] == ["silent"]
    assert child["similarity"] == {"silent": 1.0}
    row = {"counts": {"mine": "r3_123_open"}, "seats": ["r3_123_open", "reference"]}
    lineage.resolve([row], {"child": child})
    assert row["seats"][0] == row["counts"]["mine"] == child["id"]


def test_pi_has_read_only_game_files(root):  # noqa: F811
    command = mutators.command(entry("Pi", "pi", provider="test"), root)
    for path in (store.GAMES, store.ROOT / "games.jsonl", mutators.TOOL.parent.parent):
        assert command[command.index(str(path)) - 1] == "--ro-bind-try"


def test_trial_names_are_distinct_from_retry_jobs(root):  # noqa: F811
    from league.authors import lineage

    child = {"id": "r3_trial_m", "name": "Again", "parents": []}
    lineage.identify(child, root)
    assert child["id"] != "r3_trial_m_again"


def test_sittings_share_the_job_and_enter_only_changed_source(root):  # noqa: F811
    from test_league import game
    from league.authors import sittings

    judge, model = league.League(), entry("Writer", "codex")
    roster = [model]
    job1, _ = judge.next_job(roster, roster)
    one = at_work(job1)
    one.early, one.large, one.plays = False, 2, 4
    one.started -= 300
    (one.dir / "src/ai.rs").write_text("one")
    (one.dir / "NOTES.md").write_text("notes")
    said(one)
    first = sittings.submit(judge, one)
    judge.set(first, "active", "played")
    name = first["id"]
    judge.games = [game([name, "reference"], [1, 2], "ffa20") for _ in range(8)]
    judge.counts[name] = {"games": 7}
    assert "previous" not in judge.next_job(roster, roster)[0]
    judge.counts[name]["games"] = 8
    job2, _ = judge.next_job(roster, roster)
    assert job2["previous"] == name and job2["minutes"] == job1["minutes"] - 5
    assert job2["plays"] == job1["plays"] - 4 and job2["large"] == 2
    assert all(g["id"] in sittings.results(judge, job2) for g in judge.games)
    assert "previous" not in judge.next_job(roster, roster)[0]
    for n in (2, 3, 4):
        two = at_work(job2)
        two.early = False
        said(two)
        sittings.restore(two, name)
        assert (two.dir / "NOTES.md").read_text() == "notes"
        if n == 2:
            assert (two.dir / "src/ai.rs").read_text() == "one"
        (two.dir / "src/ai.rs").write_text(str(n))
        before = judge.cards[name]["state"]
        new = sittings.submit(judge, two)
        assert judge.cards[name]["state"] == before and new["state"] != "replaced"
        assert new["previous"] == name and new["roots"]
        assert (store.CANDIDATES / name / "src/ai.rs").exists()
        judge.set(new, "dropped", "out")
        name = new["id"]
        job2, _ = judge.next_job(roster, roster)
    assert "previous" not in job2


def test_siblings_do_not_each_get_credit_for_the_same_source(root):  # noqa: F811
    from league.authors import lineage

    for name in ("sibling", "source", "stranger"):
        store.save(card(name))
        folder = store.CANDIDATES / name / "src"
        folder.mkdir()
        prefix = "other" if name == "stranger" else "routine"
        (folder / "ai.rs").write_text("\n".join(f"fn {prefix}{i}() {{ let n = {i}; }}" for i in range(120)))
    child = {"parents": ["stranger", "source"]}
    lineage.relate(child, store.CANDIDATES / "source/src", store.candidates())
    assert child["from"] == child["parents"] == ["source"]
    assert child["similarity"] == {"source": 1.0, "sibling": 1.0}


def test_author_can_finish_without_replacing_the_ranked_ai(root):  # noqa: F811
    from league.authors import sittings

    judge = league.League()
    first = judge.cards["original"] = card("original")
    two = at_work(job("again", entry("Writer"), previous="original"))
    two.early = False
    (two.dir / "FINISHED").touch()
    assert sittings.submit(judge, two) is first
    assert "original" in judge.living() and "again" not in judge.cards


def test_a_later_version_never_ends_the_best_ai(root):  # noqa: F811
    from league.authors import sittings

    judge = league.League()
    judge.cards["original"] = card("original")
    two = at_work(job("again", entry("Writer"), previous="original"))
    two.early = False
    said(two)
    (two.dir / "src/ai.rs").write_text("a later version")
    later = sittings.submit(judge, two)
    assert later["id"] != "original" and later["id"] in judge.cards
    assert "original" in judge.living(), "only results end an AI"


def test_workspace_metadata_cannot_change_an_assignment(root):  # noqa: F811
    model = entry("Writer", "codex")
    judge = league.League()
    first, _ = judge.next_job([model], [model])
    worker = at_work(first)
    worker.early = False
    said(worker)
    (worker.dir / "src/ai.rs").write_text("one")
    store.write(worker.dir / "job.json", {**first, "first": "/elsewhere", "minutes": 999, "plays": 999})
    worker.remember()
    result = service.Service.__new__(service.Service)
    result.league = judge
    submitted = result.enter(worker)
    judge.set(submitted, "dropped", "out")
    back, _ = judge.next_job([model], [model])
    assert back["id"] == first["id"] + "_s2"
    assert back["plays"] == first["plays"] and back["minutes"] <= first["minutes"]
    with pytest.raises(ValueError):
        store.workspace("../elsewhere")
    with pytest.raises(ValueError):
        store.workspace("/elsewhere")
    judge.postpone(back)
    changed = {**model, "model": "other"}
    assert "previous" not in judge.next_job([changed], [changed])[0]
    assert judge.next_job([model], [model])[0] == back


def test_a_long_tool_wait_does_not_consume_a_short_return_or_retry_its_expiry(root, monkeypatch):  # noqa: F811
    worker = at_work(job("return", entry("Writer", "codex"), minutes=1))
    worker.process = SimpleNamespace(poll=lambda: None, returncode=-9)
    worker.kill = lambda: None
    said(worker)
    clock = [worker.started + 10]
    monkeypatch.setattr(time, "time", lambda: clock[0])
    worker.waiting()
    clock[0] += 360
    assert not worker.done()
    worker.answer("result")
    assert worker.elapsed() == 10
    worker.checks = 0
    clock[0] += 51
    assert worker.done() and not worker.refused()
    short = at_work(job("short", entry("Writer", "codex"), minutes=1))
    short.process, short.kill = worker.process, worker.kill
    clock[0] += 61
    assert short.done() and not short.refused()


def test_only_the_closest_silent_near_copy_can_join_declared_parents():
    from league.authors import lineage

    measured = {"a": 0.75, "b": 0.93, "c": 0.98, "d": 0.91}
    child = {"similarity": measured}
    lineage.parents(child, ["a", "b", "a"])
    assert child["from"] == ["a", "b"] and child["parents"] == ["a", "b", "c"]
    assert child["similarity"] == measured
    lineage.parents(child, ["c"])
    assert child["parents"] == ["c"]
    child["similarity"] = {"a": 0.89}
    lineage.parents(child, [])
    assert not child["parents"]

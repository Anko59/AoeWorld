"""What authors can ask about a game, and how a final ends."""

import gzip
import json
import os
import sqlite3

import pytest
from test_league import card, game, root  # noqa: F401 (a fixture)

from league import dashboard, finals, games, league, service, store
from league.authors import events

ROWS = """orders\t10\t0\tTrain\tAccepted\t1\t\t55\t\t\t{"building_id":55}
orders\t700\t0\tBuild\tRejectedInvalidPlacement\t1\t4\t\t176\t340\t{"kind":"House"}
orders\t800\t0\tBuild\tRejectedInvalidPlacement\t1\t4\t\t176\t340\t{"kind":"House"}
events\t5\t0\ttrained\tVillager\t9\t30\t31\t\t\t
events\t1250\t0\tlost\tVillager\t9\t30\t31\t1\t77\tArcher
realms\t2\t0\t1\tFeudal\t100\t50\t0\t0\t20\t25\t18\t3\t90\t2\t400
units\t2\t0\t10\tVillager\tIdle\t30\t33\t25\t25\t\t
buildings\t2\t0\t55\tTownCenter\t28\t28\t2400\t2400\t100\t0\tVillager Villager
seen\t2\t0\t1\tArcher\t4\t40\t41
"""


@pytest.fixture
def told(root, monkeypatch):  # noqa: F811
    for name in ("EVENTS", "GAMES"):
        (root / name.lower()).mkdir()
    with gzip.open(store.EVENTS / "g1.tsv.gz", "wt") as out:
        out.write(ROWS)
    seat = {"alive": True, "features": {"military": 100}, "census": {}}
    result = {"winners": [], "elimination_order": [], "ended_at_tick": 1300, "series": [{"tick": 1300, "seats": [seat, seat]}]}
    with gzip.open(store.GAMES / "g1.json.gz", "wt") as out:
        json.dump({"spec": {"seats": ["mine", "other"]}, "seats": 2, "programs": {"seats": [{"player": 0}, {"player": 1}]}, "result": result}, out)
    return root


def test_an_author_can_ask_a_game_anything(told):
    said = events.ask("g1", "SELECT start, end, x, y, player, soldiers, lost, kinds FROM fights")
    assert said.splitlines()[1:3] == ["1250 | 1250 | 30 | 31 | 0 | 0 | 1 | Villager", "1250 | 1250 | 30 | 31 | 1 | 0 | 0 | "]
    assert "0 | Build | RejectedInvalidPlacement | 2 | 1 | 1" in events.ask("g1", "SELECT * FROM refused")
    assert "mine | 1 | 0.7071" in events.ask("g1", "SELECT ai, place, fitness FROM realm_of WHERE player = 0")
    shown = events.state("g1", "2", "0")
    assert "Feudal" in shown and "Villager | Idle | 1" in shown and "TownCenter" in shown and "1 | Archer | 4" in shown
    assert "whole numbers" in events.state("g1", "2; DROP", "0")


def test_a_conquest_is_shown_to_both_realms(told):
    with gzip.open(store.EVENTS / "g1.tsv.gz", "at") as out:
        out.write("""units\t2\t0\t99\tKing\tIdle\t28\t28\t50\t50\t\t55
events\t1290\t0\tking_killed\tKing\t99\t28\t28\t1\t77\tArcher
""")
    shown = events.state("g1", "2", "0")
    assert "99 | 55 | 50" in shown
    assert events.ask("g1", "SELECT soldiers FROM fights WHERE player = 0").splitlines()[1] == "0"
    death = "1290 | king_killed | 99 | 0 | 1 | Archer"
    assert death in shown and death in events.state("g1", "2", "1")
    assert death not in events.state("g1", "2", "2")


def test_a_realm_keeps_its_number_in_a_game_that_goes_on(told):
    with gzip.open(store.GAMES / "g1.json.gz", "rt") as text:
        line = json.load(text)
    line["programs"]["seats"] = [{"player": 3}, {"player": 7}]
    with gzip.open(store.GAMES / "g1.json.gz", "wt") as out:
        json.dump(line, out)
    assert "7 | other" in events.ask("g1", "SELECT player, ai FROM realm_of WHERE player = 7")
    row = {"id": "g1", "stage": "duel", "arena": "m", "seats": ["mine", "other"], "players": [3, 7], "places": [1, 2], "fitness": [1, 0], "game_minutes": 60, "from_minute": 90}
    assert "3: mine (1, 1.00), 7: other (2, 0.00)" in events.known([row])


@pytest.mark.parametrize("bad", ["DELETE FROM orders", "ATTACH '/etc/passwd' AS x", "PRAGMA writable_schema = 1", "SELECT nothing", "SELECT 1; SELECT 2",
                                 "SELECT zeroblob(900000000)", "SELECT load_extension('x')"])
def test_a_question_can_only_read(told, bad):
    assert events.ask("g1", bad).startswith("The question does not work")
    assert "(3 rows)" in events.ask("g1", "SELECT * FROM orders")


def test_a_question_without_end_is_stopped_and_a_long_answer_is_cut(told, monkeypatch):
    monkeypatch.setattr(events, "SECONDS", 0.05)
    endless = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT "
    assert "does not work" in events.ask("g1", endless + "count(*) FROM n")
    assert "cut: at most 200 rows" in events.ask("g1", endless + "i FROM n LIMIT 500")


def test_losses_near_in_place_and_time_are_one_fight():
    base = sqlite3.connect(":memory:")
    base.execute("CREATE TABLE events (tick, player, what, kind, id, x, y, by, by_id, by_kind)")
    base.execute("CREATE TABLE units (minute, player, id, kind, task, x, y, hp, max_hp, target, inside)")
    losses = [(1000, 0, 10, 1), (1100, 0, 50, 1), (1200, 1, 30, 0), (1250, 0, 400, 2), (1900, 0, 30, 1)]
    base.executemany("INSERT INTO events VALUES (?, ?, 'lost', 'Archer', 1, ?, 5, ?, 2, 'Knight')", losses)
    base.executemany("INSERT INTO units VALUES (1, 0, ?, ?, 'Idle', ?, 5, 1, 1, NULL, 0)", [(1, "Archer", 12), (2, "Villager", 12), (3, "Archer", 300)])
    events.fights(base)
    told = base.execute("SELECT fight, start, end, x, reach, player, soldiers, lost FROM fights").fetchall()
    assert told[:2] == [(0, 1000, 1200, 30, 20, 0, 1, 2), (0, 1000, 1200, 30, 20, 1, 0, 1)], "the third loss joins the first two"
    assert [row[0] for row in told[2:]] == [1, 1, 2, 2], "far away, and half a minute later"


def test_no_file_outside_can_be_named(told):
    for name in ("../games/g1", "g2", "/etc/passwd"):
        assert events.ask(name, "SELECT 1").startswith("No events")


def test_only_as_many_logs_stay_as_fit(told, monkeypatch):
    monkeypatch.setattr(events, "MOST_BYTES", (store.EVENTS / "g1.tsv.gz").stat().st_size - 1)
    events.keep()
    assert not events.log("g1")


def final_of(judge, names):
    for name in names:
        judge.cards[name] = card(name)
        judge.counts[name] = {"games": 3, "wins": 0}
    judge.rated = lambda name: (1500 + 10 * "zyx".find(name), 20)
    return finals.start(judge, 2)


def turns(judge, count, edge):
    """`count` games of the final as the league plays them, where "x" is better by `edge`."""
    for number in range(count):
        spec = judge.in_series([], finals.running())
        fitness = [0.2 + edge * (n == "x") + 0.02 * ((i + number) % 3) for i, n in enumerate(spec["seats"])]
        row = game(spec["seats"], [1] * 20, "ffa20")
        judge.games.append({**row, "fitness": fitness, "series": spec["series"], "turn": spec["turn"], "arena": spec["arena"]["name"]})


def test_a_final_plays_beside_the_other_games_and_only_with_its_own_ais(root):  # noqa: F811
    judge = league.League()
    row = final_of(judge, "xyz")
    assert row["ais"] == ["x", "y", "reference"] and row["chosen_from"] == 3
    first = judge.next_game([])
    second = judge.next_game([first])
    assert set(first["seats"]) == {"x", "y", "reference"} and first["minutes"] == games.FINAL_MINUTES
    assert second["series"] != first["series"] and second["minutes"] in (60, 90, 150) and "z" in second["seats"]
    assert judge.next_game([first, second])["series"] == first["series"], "the unfinished one of its own"
    turns(judge, 1, 0)
    assert dashboard.final_at_work(judge)["final"] == {"round": 1, "ais": row["ais"], "games": 1, "of_games": finals.MOST}


def test_a_final_ends_when_its_first_place_is_clear(root):  # noqa: F811
    judge = league.League()
    final_of(judge, "xyz")
    turns(judge, 2, 0.3)
    assert finals.settle(judge) is None, "not in the middle of a turn: the starts must be equal"
    turns(judge, 1, 0.3)
    ended = finals.settle(judge)
    assert "x is the first" in ended and "it is over" in ended and finals.running() is None
    told = store.read(store.RESULTS / "final-round-1.json")
    assert told["all_starts"][0]["id"] == "x" and told["all_starts"][0]["stronger_than_today"] and told["games"] == 3
    assert not told["all_starts"][1]["stronger_than_today"] and dashboard.final_at_work(judge) == {}


def test_a_final_does_not_end_before_each_of_its_maps_was_played(root):  # noqa: F811
    judge = league.League()
    final_of(judge, "xyz")
    judge.arenas["final"] = [{"name": name, "package": "p", "cut": [0, 0, 480, 480]} for name in ("Hills", "Coast")]
    turns(judge, 3, 0.3)
    assert finals.settle(judge) is None and finals.running()
    turns(judge, 3, 0.3)
    assert "it is over" in finals.settle(judge)


def test_a_final_goes_through_all_its_maps_whatever_lies_between(root):  # noqa: F811
    judge = league.League()
    final_of(judge, "xyz")
    judge.arenas["final"] = [{"name": name, "package": "p", "cut": [0, 0, 480, 480]} for name in ("Hills", "Coast", "Lakes")]
    for others in (2, 1, 4):  # series of the ranking that begin between two of the final
        turns(judge, 3, 0)
        jobs = store.read(root / "jobs.json")
        store.write(root / "jobs.json", {**jobs, "series": jobs["series"] + others})
    assert {g["arena"] for g in judge.games if g.get("series")} == {"Hills", "Coast", "Lakes"}


def test_a_final_ends_at_its_number_also_when_a_map_was_never_played(root):  # noqa: F811
    judge = league.League()
    final_of(judge, "xyz")
    judge.arenas["final"] = [{"name": name, "package": "p", "cut": [0, 0, 480, 480]} for name in ("Hills", "Coast")]
    store.write(root / "final.json", {**finals.running(), "of_games": 3})
    turns(judge, 3, 0)
    assert "it is over" in finals.settle(judge)


def test_a_final_without_a_clear_first_goes_on_to_its_last_game(root):  # noqa: F811
    judge = league.League()
    row = final_of(judge, "xyz")
    turns(judge, 3, 0)
    assert "it is over" not in finals.settle(judge) and finals.running() and finals.settle(judge) is None, "one line for each look"
    store.write(root / "final.json", {**finals.running(), "of_games": 6})
    turns(judge, 3, 0)
    assert "it is over" in finals.settle(judge)
    assert not any(line["stronger_than_today"] for line in store.read(store.RESULTS / f"final-round-{row['round']}.json")["all_starts"])


def test_an_author_asks_beside_the_loop(told):
    desk = service.Service.__new__(service.Service)
    desk.league, answers = league.League(), []
    mutator = type("Author", (), {"dir": store.WORK / "m", "job": {"id": "m", "plays": 3}, "answer": lambda self, text: answers.append(text)})()
    desk.answer(mutator, ["query", "g1", "SELECT count(*) AS n FROM units"])
    assert mutator.serving == "asking" and not answers
    (work, then), = desk.looks
    then(work.result(10))
    assert answers[0].startswith("n\n1") and mutator.serving is None


def test_a_question_is_answered_from_the_last_game_of_that_name(told):
    assert events.ask("g1", "SELECT count(*) FROM units").startswith("count(*)\n1")
    path = store.EVENTS / "g1.tsv.gz"
    with gzip.open(path, "wt") as out:
        out.write("units\t1\t0\t7\tVillager\tIdle\t1\t1\t25\t25\t\t\n" * 5)
    os.utime(path, (1, 1))
    assert events.ask("g1", "SELECT count(*) FROM units").startswith("count(*)\n5")


def test_a_question_with_too_few_words_or_too_much_to_say_is_answered(told):
    assert "did not work" in events.answer("query", "g1") and "did not work" in events.answer("state", "g1", "1")
    wide = ", ".join(["zeroblob(900000)"] * 99)
    many = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 300) SELECT i FROM n"
    assert "(cut:" in events.ask("g1", f"SELECT {wide}") and "(cut:" in events.ask("g1", many)
    assert "too many columns" in events.ask("g1", f"SELECT {wide}, 1, 2")


def test_a_final_has_half_of_the_ranked_games_also_with_one_place(root):  # noqa: F811
    judge = league.League()
    row = final_of(judge, "xyz")
    shares = []
    for _ in range(8):
        spec = judge.next_game([])
        shares.append(spec["series"] in finals.running()["series"])
        judge.games.append({**game(spec["seats"], [1] * 20, "ffa20"), "purpose": "league", "finished_at": "9", "fitness": [0.2] * len(spec["seats"]),
                            "series": spec["series"], "turn": spec["turn"], "arena": spec["arena"]["name"]})
    assert shares == [True, False] * 4 and row["round"] == 1


def test_a_broken_game_leaves_the_starts_equal_and_the_final_ends_at_its_number(root):  # noqa: F811
    judge = league.League()
    final_of(judge, "xyz")
    store.write(root / "final.json", {**finals.running(), "of_games": 6})
    judge.broke(judge.next_game([]), "out of memory")
    turns(judge, 2, 0)
    assert "after 2 games" in finals.settle(judge) and finals.settle(judge) is None
    turns(judge, 1, 0)
    assert finals.settle(judge) is None, "a series that has begun does not count yet"
    turns(judge, 2, 0)
    assert "after 5 games" in finals.settle(judge) and finals.running() is None
    assert finals.start(judge, 2)["round"] == 2, "the first result stays"


def test_a_final_of_many_plays_few_games_on_a_map_and_groups_share_their_starts(root):  # noqa: F811
    judge = league.League()
    names = [f"p{i:02}" for i in range(19)]
    for name in names:
        judge.cards[name] = card(name)
    judge.arenas["final"] = [{"name": name, "package": "p", "cut": [0, 0, 480, 480]} for name in ("Hills", "Coast")]
    order = [*names, "reference"]
    store.write(store.ROOT / "final.json", {"ais": order, "since": store.now(), "series": [], "of_games": 8, "round": 3, "turns": 4, "pacts": 0, "chosen": "By hand."})
    met = {}
    for number in range(8):
        spec = judge.in_series([], finals.running())
        assert sorted(spec["seats"]) == sorted(order), "everybody once in each game"
        for start, name in enumerate(spec["seats"]):
            met.setdefault((spec["arena"]["name"], start), set()).add(name)
        row = game(spec["seats"], [1] * 20, "ffa20")
        judge.games.append({**row, "fitness": [0.2] * 20, "series": spec["series"], "turn": spec["turn"], "arena": spec["arena"]["name"]})
        if number == 5:
            assert finals.settle(judge) is None, "the second map is not whole"
    assert met["Hills", 0] == met["Coast", 5] == {"p00", "p05", "p10", "p15"} and len(met) == 40
    assert "after 8 games" in finals.settle(judge)
    told = store.read(store.RESULTS / "final-round-3.json")
    assert told["chosen"] == "By hand." and "Only 4 AIs share a start" in told["limits"]
    assert all(abs(line["own"] - line["today"] - line["lead"]) < 2e-3 for line in told["all_starts"]), "no mean of the old AI from other starts"


def test_previous_failures_do_not_change_a_brief_and_remain_queryable(told):
    judge = league.League()
    model = {"name": "m", "family": "m", "on": True, "jobs": 1}
    judge.cards["older"] = card("older", state="dropped")
    judge.postpone({"id": "water", "title": "water", "model": model, "parents": ["older"], "brief": "water"})
    jobs = [judge.next_job([model], [model])[0] for _ in range(30)]
    assert len({job["brief"] for job in jobs}) == 1
    assert all("memory" not in job and not job["parents"] and "water" not in job["brief"] for job in jobs)
    with gzip.open(store.EVENTS / "g1.tsv.gz", "at") as out:
        out.write("orders\t900\t0\tBuild\tRejectedInvalidPlacement\t1\t4\t\t176\t340\t{}\n" * 30)
    assert "RejectedInvalidPlacement | 32" in events.ask("g1", "SELECT result, orders FROM refused")
    assert "0 | mine |  | 1" in events.ask("g1", "SELECT player, ai, civilisation, water IS NULL FROM realm_of")


def test_realm_records_include_civilisation_and_water(told):
    line = games.stored("g1")
    line["programs"]["civilisations"] = ["A", "B"]
    line["spec"]["arena"] = {"water": True}
    with gzip.open(store.GAMES / "g1.json.gz", "wt") as out:
        json.dump(line, out)
    assert "other | B | 1" in events.ask("g1", "SELECT ai, civilisation, water FROM realm_of")


def test_report_preserves_reused_check_and_rotated_log(root, monkeypatch):
    from types import SimpleNamespace
    from league.authors import desk
    from league.history import reports, triage

    root.joinpath("games").mkdir()
    root.joinpath("events").mkdir()
    summary = store.GAMES / "a-check.json.gz"
    log = store.EVENTS / "a-check.tsv.gz"
    summary.write_bytes(b"first check")
    log.write_bytes(b"first events")
    worker = SimpleNamespace(practice=[dict(id="a-check", engine="old", arena="port")],
                             job=dict(family="one", model={"model": "m"}), answer=lambda text: None)
    assert desk.read(SimpleNamespace(games=[]), worker, "report", ["bug", "claim", "a-check", "1.5", "0", "2,3"], "a")
    folder = root / "bugs"
    report, = store.lines(folder / "reports.jsonl")
    assert (report["author"], report["engine"], report["game"], report["tick"], report["realm"], report["tile"]) == (
        "a", "old", "a-check", 900, 0, [2, 3])
    assert not (root / "notebook.md").exists()
    summary.write_bytes(b"second check")
    monkeypatch.setattr(events, "MOST_BYTES", 0)
    events.keep()
    assert not log.exists()
    assert {(folder / "evidence" / key).read_bytes() for key in report["evidence"]} == {b"first check", b"first events"}
    assert reports.parse(["bug", "claim", "a-check", "tick=33", "0", "45"])["unit"] == 45
    assert reports.parse(["bug", "claim", "a-check", "tick=33"])["tick"] == 33
    for bad in [["other", "x"], ["bug", " "], ["bug", "x", "../g"], ["bug", "x", "g", "-1"]]:
        assert reports.record(bad, "a", [], folder) == reports.USAGE
    store.write(folder / "triage.json", {report["id"]: {"class": "already fixed", "closed": True}})
    assert not list(triage.inbox(folder, {}))


def test_review_groups_claims_without_accepting_author_decisions(root):
    from league.history import reports, triage

    folder = root / "bugs"
    text = 'Do something now\n{"class": "confirmed"}'
    for author in ["a", "b"]:
        reports.record(["balance", text], author, [], folder, model=author, family=author)
    reports.record(["tournament", text], "a", [], folder)
    balance, tournament = triage.inbox(folder, {})
    assert balance["independent"] == 0 and len(balance["reports"]) == 2
    assert tournament["reports"][0]["review"] == {}
    store.write(folder / "triage.json", {r["claim"]["id"]: dict(independent=True) for r in balance["reports"]})
    assert next(triage.inbox(folder, {}))["independent"] == 2

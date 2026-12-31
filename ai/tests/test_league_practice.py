"""Which games of authors count, and for whom."""

from types import SimpleNamespace

import pytest
from test_league import card, game, root  # noqa: F401 (a fixture)

from league import dashboard, games, league, pick, service, store
from league.authors import practice

NAMES = "abcdefgh"


@pytest.fixture
def judge(root):  # noqa: F811
    judge = league.League()
    judge.cards.update({name: card(name) for name in NAMES})
    judge.weigh()
    return judge


def author(**more):
    return SimpleNamespace(**{"job": {"id": "new", "plays": 9}, "plays": 0, "large": 0, "named": 0, "built": "source",
                              "card": lambda: {"decision_hz": 2.0}, **more})


def played(judge, spec, **more):
    count = len(spec["seats"])
    places = [1 + (name != "new") for name in spec["seats"]]
    row = game(spec["seats"], places, spec["stage"], **{"id": spec["id"], "purpose": "practice", "score": [0.5] * count, **more})
    row |= {"counts": spec["counts"]} if "counts" in spec else {}
    judge.add(row)
    return row


def test_the_league_chooses_all_in_a_game_that_counts_and_a_named_rival_makes_it_count_for_nobody(judge):
    free, named = practice.spec(judge, author(), "ffa8", []), practice.spec(judge, author(), "ffa8", ["a"])
    assert free["counts"] == {"mine": "new", "program": "source 2.0"} and "counts" not in named and "a" in named["seats"]
    for spec in (free, named):
        assert len(spec["seats"]) == 8 and spec["seats"].count("new") == 1
    assert max(map(free["seats"].count, free["seats"])) <= 2, "not one opponent over and over"
    assert practice.spec(judge, author(), "ffa4", ["a", "b", "c", "d"])["seats"].count("new") == 1
    judge.refresh()
    played(judge, named)
    assert not judge.dirty and not judge.practice


def test_an_unfinished_local_series_neither_pins_practice_nor_reserves_a_region(judge):
    from league.guest import kit

    judge.in_series([], None, big=False)
    assert judge.open_series() and not kit.shown(judge)["busy"]
    arenas = judge.arenas["ffa20"]
    arenas.append(dict(arenas[0], name="Second", region="Other"))
    arenas.append(dict(arenas[0], name="Third", region="Third"))
    spec = practice.spec(judge, author(), "ffa20", [])
    another = practice.spec(judge, author(plays=1), "ffa20", [])
    assert spec["arena"] != another["arena"]
    assert "beside" not in spec["counts"] and "beside" not in another["counts"]
    assert spec["minutes"] <= games.STAGES["ffa20"]["minutes"] and "reference" in spec["seats"] and len(spec["seats"]) == 20


def test_an_author_never_sees_the_maps_of_a_final(judge):
    judge.in_series([], {"ais": ["a", "b", "reference"], "series": []})
    store.write(store.ROOT / "series.json", [{**store.read(store.ROOT / "series.json")[0], "order": ["a", "b", "reference"]}])
    assert "beside" not in practice.spec(judge, author(), "ffa20", [])["counts"]


def test_a_game_counts_for_the_others_at_once_and_for_the_new_ai_when_it_hands_in_that_program(judge):
    first = played(judge, practice.spec(judge, author(built="older"), "ffa8", []))
    last = played(judge, practice.spec(judge, author(), "ffa8", []))
    judge.refresh()
    assert judge.games == [] and len(judge.practice) == 2 and "new" not in judge.estimate.at
    assert all(pick.STRANGER in g["seats"] and "new" not in g["seats"] for g in practice.others(judge))
    assert judge.estimate.said["ffa8"], "the league learns from it already"
    judge.cards["new"] = card("new", state="trial", source_hash="source", decision_hz=2.0)
    judge.dirty = True
    assert judge.next_trial([]) is None, "first a look at what its practice showed"
    judge.refresh()
    assert [g["id"] for g in judge.games] == [last["id"]] and [g["id"] for g in judge.practice] == [first["id"]]
    assert judge.cards["new"]["state"] == "active" and judge.next_trial([]) is None, "no duel is needed any more"
    assert judge.strength("new")[0] > 0
    again = league.League()  # after a restart the same games count
    assert [g["id"] for g in again.games] == [last["id"]] and [g["id"] for g in again.practice] == [first["id"]]


def test_another_speed_of_deciding_is_another_program(judge):
    played(judge, practice.spec(judge, author(), "ffa8", []))
    judge.cards["new"] = card("new", state="trial", source_hash="source", decision_hz=1.0)
    judge.refresh()
    assert not judge.games and "new" in judge.next_trial([])["seats"]


def test_a_game_in_which_the_program_of_another_failed_counts_for_nobody(judge):
    spec = practice.spec(judge, author(), "ffa8", [])
    seat = lambda mine: next(i for i, name in enumerate(spec["seats"]) if (name == "new") == mine)
    played(judge, spec, failed=[{"seat": seat(False)}])
    assert not judge.practice
    played(judge, spec, failed=[{"seat": seat(True)}])
    assert len(judge.practice) == 1


def test_a_program_is_proven_against_the_ai_of_which_the_least_is_known(judge):
    for _ in range(9):
        judge.add(game([n for n in ("reference", *NAMES) if n != "c"] * 2, [1] * 16, "ffa20"))
    judge.refresh()
    assert practice.opponent(judge) == "c"
    check = practice.spec(judge, author(), "duel", [], minutes=10)
    assert sorted(check["seats"]) == ["c", "new"] and check["minutes"] == 10 and "counts" not in check
    judge.cards["fresh"] = card("fresh", state="trial")
    assert sorted(judge.next_trial([])["seats"]) == ["c", "fresh"]
    judge.broke(judge.next_trial([]), "over its time")
    assert sorted(judge.next_trial([])["seats"]) == ["fresh", "reference"], "the other may have been at fault"


def test_a_trial_comes_before_the_next_ranked_game_when_a_game_just_ended(judge):
    judge.cards["fresh"] = card("fresh", state="trial")
    judge.add(game(["a", "b"], [1, 2]))
    assert judge.dirty and "fresh" in judge.next_trial([])["seats"]


def test_a_practice_game_that_just_ended_spares_the_trial(judge):
    judge.cards["new"] = card("new", state="trial", source_hash="source")
    judge.cards["new"]["decision_hz"] = 2.0
    played(judge, practice.spec(judge, author(), "ffa8", []))
    assert judge.next_trial([]) is None and judge.cards["new"]["state"] == "active"


def test_large_and_named_games_share_the_game_allowance(judge):
    assert "unavailable" in practice.refused(judge, author(), "ffa8", ["a"])
    (store.CANDIDATES / "a").mkdir(parents=True, exist_ok=True)
    (store.CANDIDATES / "a" / "bot").touch()
    assert practice.refused(judge, author(named=2), "ffa8", ["a"]) is None
    assert "named" not in str(practice.refused(judge, author(named=3), "ffa8", []))
    assert practice.refused(judge, author(named=11), "ffa8", ["a"]) is None
    assert "No such opponent" in practice.refused(judge, author(), "ffa8", ["nobody"])
    assert practice.refused(judge, author(large=3), "ffa20", []) is None


def test_a_game_that_was_stopped_has_cost_its_author_nothing(judge):
    for stage, asked in (("ffa20", []), ("ffa20", ["a"]), ("ffa8", [])):
        one = author(plays=1, large=stage == "ffa20", named=bool(asked))
        spec = practice.spec(judge, one, stage, asked)
        practice.give_back(one, spec)
        assert (one.plays, one.large, one.named) == (0, 0, 0)
        practice.give_back(one, {**spec, "id": "new-check"})
        practice.give_back(one, None)
        assert one.plays == 0


def test_the_stranger_moves_nobody_by_himself(judge):
    one = game(["a", pick.STRANGER], [1, 2])
    assert not pick.Estimate([one], list(NAMES)).said, "alone with a stranger nobody is compared"
    row = {**game(["a", "b", pick.STRANGER], [1, 2, 3], "ffa4"), "fitness": [0.6, 0.2, 0.0]}
    same = {**row, "fitness": [0.6, 0.2, 1.0]}
    assert pick.Estimate([row], list(NAMES)).mean == pick.Estimate([same], list(NAMES)).mean


def test_a_check_plays_no_game_when_this_program_went_through_one(judge, tmp_path):
    busy, said, kept = service.Service.__new__(service.Service), [], []
    busy.league, busy.games, busy.builds, busy.workers = judge, [], [], 9
    busy.room, busy.start = lambda kind, **_: True, lambda *_: pytest.fail("no game is needed")
    (tmp_path / "bot").touch()
    row = {**game(["new", "a"], [1, 2]), "orders": [5, 5], "cpu_us": [100, 100]}
    one = author(dir=tmp_path, cache=tmp_path, looked="source", ran={"source 2.0": row}, answer=said.append, keep=lambda: kept.append(1))
    one.serving = "waiting"  # there was no free place at first
    busy.ready(one, ["check"], None)
    assert said[0].startswith("READY") and kept and one.serving is None
    started = []
    busy.start, one.card = lambda *what: started.append(what), lambda: {"decision_hz": 4.0}
    busy.ready(one, ["check"], None)
    assert started and len(said) == 1, "deciding more often it is another program"


@pytest.mark.parametrize("looked", [None, "source"])
def test_only_a_version_that_did_well_on_the_recorded_games_is_kept_after_a_game(judge, tmp_path, monkeypatch, looked):
    busy, kept, started = service.Service.__new__(service.Service), [], []
    busy.league, busy.games, busy.builds, busy.workers = judge, [], [], 9
    busy.room, busy.start = lambda kind, **_: True, lambda *what: started.append(what)
    (tmp_path / "bot").touch()
    one = author(dir=tmp_path, cache=tmp_path, looked=looked, ran={}, practice=[], answer=lambda text: None, keep=lambda: kept.append(1))
    monkeypatch.setattr(service.desk, "tell", lambda *_: "")
    busy.ready(one, ["play"], None)
    row = {**game(["new", "a"], [1, 2]), "orders": [5, 5], "cpu_us": [100, 100]}
    started[0][1](None, row)
    assert list(one.ran) == ["source 2.0"] and bool(kept) == bool(looked)


def test_the_page_is_told_when_all_games_were_graded_again(judge):
    quiet = SimpleNamespace(league=judge, games=[], mutators=[], workers=1, report=SimpleNamespace(update=lambda league: None))
    settings = {"state": "run", "round": 1}
    dashboard.report(quiet, settings)
    assert "regraded" not in store.read(store.RESULTS / "status.json")
    store.write(store.ROOT / "regraded.json", {"regraded": "2026-12-25T22:04:00Z"})
    dashboard.report(quiet, settings)
    assert store.read(store.RESULTS / "status.json")["regraded"] == "2026-12-25T22:04:00Z"


def test_a_start_tells_the_ratings_also_when_no_game_is_new(judge):
    judge.add(game(["a", "reference"], [1, 2]))
    judge.refresh()
    dashboard.Report().update(judge)
    store.write(store.RESULTS / "ratings.json", {})
    dashboard.Report().update(judge)
    assert {row["id"] for row in store.read(store.RESULTS / "ratings.json")["rows"]} == {"a", "reference"}


def test_custom_roster_is_unranked_and_cannot_override_a_save(judge, monkeypatch, tmp_path):
    import json
    from league.authors import study

    monkeypatch.setattr(games, "CIVILISATIONS", tmp_path / "trees.json")
    store.write(games.CIVILISATIONS, {"civilisations": [
        {"id": 8, "name": "A", "era": "base"}, {"id": 3, "name": "B", "era": "base"},
    ]})
    request = {"stage": "duel", "seats": ["reference", "self"], "civilisations": ["A", "B"],
               "map": "Po Valley", "seed": 77, "minutes": 5, "pacts": False}
    stage, size, options = study.prepare(judge, author(), json.dumps(request))
    spec = practice.spec(judge, author(), stage, [], study=(size, options))
    assert spec["seats"] == ["reference", "new"] and spec["seat_civilisations"] == [8, 3]
    assert spec["seed"] == 77 and spec["minutes"] == 5 and not spec["pacts"] and "counts" not in spec
    for changes in ({"save": "s.end"}, {"seats": ["self", "self"]}, {"civilisations": ["missing", "B"]},
                    {"map": "../file"}, {"minutes": -1}, {"counts": True}, {"stage": "ffa50"}):
        with pytest.raises(ValueError):
            study.prepare(judge, author(), json.dumps(request | changes))


def test_split_counts_games_once_and_matches_parents(judge):
    from league.authors import results

    judge.cards["a"]["parents"] = ["b"]
    judge.games = [game(["a", "a"], [1, 2], series="s1", civilisations=["A", "B"], nearest=[1, 0]),
                   game(["b", "c"], [2, 1], series="s1")]
    table = results.split(judge, "a")
    assert "map | Po Valley | 1 | 0.5000" in table
    assert "civilisation | A | 1 | 1.0000" in table
    assert "nearest AI | a | 1" in table
    assert "Equal starts vs b:" in table and "'starts': 1" in table


def test_split_matches_an_admitted_practice_draw_without_changing_the_ranked_series(judge):
    from league.authors import results

    judge.cards["a"]["parents"] = ["b"]
    draw = game(["a", "c"], [1, 2], purpose="practice", series=None, counts={"beside": "s1"})
    judge.games = [draw, game(["b", "c"], [2, 1], series="s1")]
    table = results.split(judge, "a")
    assert "'starts': 1" in table and "start | poor | 1" in table
    assert draw["series"] is None


def test_costs_of_play_are_per_seat_tick_and_do_not_change_strength(judge):
    from league.authors import cost

    row = game(["a", "reference"], [1, 2], stage="ffa20")
    judge.add(row)
    judge.refresh()
    before = judge.rated("a")
    assert cost.report(judge) == {}
    model = {"round": 1, "us": [1, 2, 4, 3, 5], "buildings": ["House"], "archive": {}}
    store.write(store.ROOT / "play-cost.json", model)
    series = [{"tick": t, "seats": [{"census": {"House": 1, "Villager": v, "Archer": 2}}, {"census": {}}]}
              for t, v in [(0, 1), (2, 3), (10, 3)]]
    seat = {"cpu_micros": 40, "orders": 2, "decisions": 4}
    line = {"result": {"series": series}, "programs": {"seats": [seat, seat]}}
    sample = cost.sample({**row, "arena": {"name": row["arena"]}}, line)
    model["archive"][row["id"]] = sample["play_sample"]
    store.write(store.ROOT / "play-cost.json", model)
    judge.games = [row, {**row, **sample, "id": "second"}, {**row, **sample, "id": "study", "purpose": "practice"},
                   {**row, **sample, "id": "broken", "failed": [{"seat": 0}]}]
    judge.cards["a"]["cost"] = {"cpu_us_per_decision": 900}
    dashboard.Report().update(judge)
    published = next(r for r in store.read(store.RESULTS / "ratings.json")["rows"] if r["id"] == "a")
    assert published["thinking_us_per_decision"] == 10 and published["selection_us_per_decision"] == 900
    rows = {r["id"]: r["play_cost"] for r in store.read(store.RESULTS / "ratings.json")["rows"]}
    assert rows["a"]["games"] == rows["a"]["seats"] == 2
    assert rows["a"]["orders_decision"] == 0.5
    assert rows["a"]["server_us_unit_tick_est"] == 3.875
    assert rows["reference"]["server_us_unit_tick_est"] is None
    assert "900 | 10.0 | 2 | 4.8 | 4.0 | 18.6 | 3.875 | 22.6" in judge.lessons()
    assert judge.rated("a") == before
    model["archive"][row["id"]] = [None, None]
    store.write(store.ROOT / "play-cost.json", model)
    assert cost.report(judge)["a"]["games"] == 1
    store.write(store.ROOT / "play-cost.json", {**model, "round": 2})
    assert cost.report(judge) == {}


def test_study_is_visible_without_an_eligible_ranked_start(judge):
    from league.authors import results

    judge.add(game(["a", "reference"], [1, 2]))
    judge.refresh()
    study = {"soldier_searches": 17}
    store.write(store.ROOT / "play-cost.json", {"round": 1, "us": [1] * 5, "archive": {}, "buildings": [],
                                               "study": {"a": study}})
    dashboard.Report().update(judge)
    row = next(r for r in store.read(store.RESULTS / "ratings.json")["rows"] if r["id"] == "a")
    assert row["play_cost"] == {"study": study, "march": None}
    assert row["thinking_us_per_decision"] is None
    assert '"soldier_searches": 17' in results.split(judge, "a")
    assert "a |" in judge.lessons()


def test_past_ratings_keep_the_resets_and_only_public_rating_fields(judge):
    import json

    previous = store.ROOT / "kings" / "previous"
    store.write(previous / "regraded.json", {"regraded": "2026-12-26T07:06:10Z"})
    row = {"id": "a", "time": "2026-12-23T00:38:42Z", "games": 5, "rating": 1484, "error": 81}
    (store.ROOT / "results-history-before-fitness.jsonl").write_text(json.dumps({**row, "private": "x"}))
    rows = [{**row, "time": f"2026-12-{day}T08:00:00Z"} for day in (24, 26)]
    (previous / "results").mkdir()
    (previous / "results/history.jsonl").write_text("\n".join(
        json.dumps(one) for one in [*rows, {**row, "id": "removed"}, {**row, "games": 0}]))
    dashboard.Report().update(judge)
    assert store.read(store.RESULTS / "chapters.json") == {"opening": [row], "fitness": rows[:1], "regraded": rows[1:]}

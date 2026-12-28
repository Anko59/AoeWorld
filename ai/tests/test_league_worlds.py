"""One recorded world, a restart between legs and one entry in the league's judgement."""

import gzip
import json
from collections import Counter

import pytest
from test_league import card, game, root
from test_league_settings import line

from league import dashboard, games, league, pick, store, worlds
from league.worlds import field, run

PACKAGE = "1" * 64


@pytest.fixture
def roster(root, monkeypatch):
    monkeypatch.setattr(games, "CIVILISATIONS", root / "civilisations.json")
    store.write(games.CIVILISATIONS, {})
    store.write(root / "worlds.json", [{"name": "Earth", "package": PACKAGE}])
    store.write(store.MAPS / f"{PACKAGE}.json", {"request": {"requested_side_meters": 20_000_000}, "source_locks": ["terrain"]})
    cards = {name: card(name) for name in "abcdefghijkl"}
    cards["a"]["state"] = "dropped"
    rows = [dict(id=name, rating=1700-i, error=5, games=int(i != 1)) for i, name in enumerate(cards)]
    store.write(store.RESULTS / "ratings.json", {"round": 1, "rows": rows})
    return cards


@pytest.mark.parametrize("count", [100, 200])
def test_world_is_one_seeded_deal_of_every_start_and_never_a_practice_or_routine_game(roster, count):
    spec = field.draw(count, 7, roster)
    assert Counter(spec["seats"]) == dict.fromkeys("cdefghijkl", count // 10)
    assert field.draw(count, 7, roster)["seats"] == spec["seats"] != field.draw(count, 8, roster)["seats"]
    assert spec["arena"]["water"] and spec["stage"] not in games.PRACTICE
    assert spec["stage"] in pick.RANKED and spec["stage"] not in pick.GAMES_PER_MAP
    assert pick.setting(spec) == f"ffa{count}-150"
    assert games.STAGES[spec["stage"]]["memory"] << 20 < 8_000_000_000
    assert "MemorySwapMax=0" in games.capped("world.scope", 7000, run.SLICE)


def test_no_saved_start_or_made_up_map_or_missing_civilisations(roster):
    store.set_control(pacts=0)
    with pytest.raises(ValueError, match="pact"):
        field.draw(100, 1, roster)
    store.set_control(pacts=1)
    games.CIVILISATIONS.unlink()
    with pytest.raises(ValueError, match="civilisation"):
        field.draw(100, 1, roster)
    store.write(games.CIVILISATIONS, {})
    store.write(store.ROOT / "worlds.json", [{"name": "Mine", "package": PACKAGE, "save": {"file": "x"}}])
    with pytest.raises(ValueError, match="public"):
        field.draw(100, 1, roster)
    store.write(store.ROOT / "worlds.json", [{"name": "Small", "package": PACKAGE}])
    store.write(store.MAPS / f"{PACKAGE}.json", {"request": {"requested_side_meters": 900_000}})
    with pytest.raises(ValueError, match="world package"):
        field.draw(100, 1, roster)


def test_each_smaller_size_predicts_separately_and_only_where_it_has_evidence():
    rows = [game(["a", "b"], places, stage) for stage, places in [("ffa20", [1, 2]), ("ffa50", [2, 1])]]
    rows.append(game(["a", "c"], [1, 2], "ffa50", no_pacts=True))
    forecasts = field.standings(rows, "abc")
    result = {"seats": ["a", "a", "b", "c"], "fitness": [0.0, 0.6, 0.2, 0.1]}
    names = {"a": "Alpha", "b": "Beta", "c": "Gamma"}
    comparison = field.compare(result, forecasts, names)
    assert "Alpha" in comparison["notable"]
    assert comparison["prediction"]["20"] == dict(right=1, pairs=1, games=1, ais=2)
    assert comparison["prediction"]["50"] == dict(right=0, pairs=1, games=1, ais=2)
    assert comparison["world_means"]["a"] == 0.3
    assert "no comparable pairs" in field.compare(result, field.standings(rows[:1], "abc"), names)["notable"]


def test_world_enters_ratings_and_page_once_even_after_crash_before_acknowledgement(root):
    judge = league.League()
    judge.cards["a"] = card("a")
    row = game(["a", "reference"] * 50, [1, 2] * 50, "ffa100", id="world-100-4", notable="20 realms predicted 4 of 6 pairs.")
    path = root / "worlds" / row["id"] / "ready.json"
    store.write(path, row)
    assert worlds.collect(judge)
    store.write(path, row)
    assert not worlds.collect(judge)
    assert judge.refresh() and len(judge.games) == 1
    assert judge.rated("a")[0] > 1500 and judge.counts["a"]["games"] == 1
    assert dashboard.by_kind(judge)["a"]["land-100"][0] == 50
    assert dashboard.game_row(judge.games[0])["notable"] == row["notable"]
    assert len(store.lines(root / "games.jsonl")) == 1


def leg(start, end):
    played = line(range(4), [0, 4, 3, 5], end)
    played.update(map_hash=PACKAGE, seed=7, cap_ticks=end-start)
    result = played["result"]
    result["condition"] = "tick_cap"
    result["series"].insert(0, {"tick": start, "seats": [s.copy() for s in result["series"][0]["seats"]]})
    for sample in result["series"]:
        for i, seat in enumerate(sample["seats"]):
            seat.update(player=i, closeness=0.1, features=dict(age=1, military=0, kills=0, losses=0))
        sample["seats"][2]["features"].update(kills=sample["tick"]//900, losses=sample["tick"]//3000)
    for seat in played["programs"]["seats"]:
        seat.update(cpu_micros=100, decisions=1, orders=1)
    played["programs"]["seats"][1]["forfeit"] = [end-20, "failed"]
    played["programs"].update(civilisations=["A", "B", "C", "D"], waste=[[0]*3, [0]*3, [4, 2, 1], [0]*3])
    return played


def test_restart_reuses_exact_draw_never_revives_a_forfeit_and_combines_the_whole_game(roster, monkeypatch):
    home = store.ROOT / "worlds/world-100-7"
    spec = dict(field.draw(100, 7, roster), seats=list("cdef"), minutes=30)
    store.write(home / "field/programs.json", [{"command": [name]} for name in spec["seats"]])
    monkeypatch.setattr(store, "free_memory", lambda: 10_000)
    monkeypatch.setattr(run.shutil, "disk_usage", lambda _: type("Disk", (), {"free": 20 << 30}))
    calls = []

    def launch(scope, limits, args, folder):
        calls.append(args)
        assert args[args.index("--cut")+1] == "world"
        if len(calls) == 2:
            raise RuntimeError("interrupted")
        start, end = (0, 9000) if len(calls) == 1 else (9000, 18000)
        if start:
            assert "--civilisations" not in args and args[args.index("--resume-world")+1].is_file()
            assert store.read(args[args.index("--resume-world")+2])[2] == [10, 3]
            seats = store.read(folder / "seats.json")
            assert seats[2]["command"] == ["e"] and "/usr/bin/false" in seats[1]["command"]
        else:
            assert "--civilisations" in args
        store.write(folder / "game.json", leg(start, end))
        film = folder / "film"
        film.mkdir()
        (film / "orders.jsonl").write_text(json.dumps({"header": {"start_tick": start}}) + "\n" + json.dumps({"end": {"tick": end}}) + "\n")
        (film / f"1-t{end}.save").write_bytes(b"save")
        store.write(film / f"1-t{end}.json", {"bytes": 4, "game_seconds": end//10, "map_hash": PACKAGE})
        with gzip.open(folder / "events.tsv.gz", "wt") as out:
            out.write(f"realms\t{start//600}\t1\norders\t{start}\t1\nrealms\t{end//600}\t1\n")
        return {"wall_seconds": 70, "memory_mb": 1000}

    monkeypatch.setattr(run, "run", launch)
    with pytest.raises(RuntimeError, match="interrupted"):
        run.advance(home, spec)
    (home / "pause").touch()
    run.advance(home, spec)
    assert len(calls) == 2 and not (home / "pause").exists()
    save = home / "minute-000/film/1-t9000.save"
    save.write_bytes(b"")
    with pytest.raises(ValueError, match="incomplete world save"):
        run.advance(home, spec)
    save.write_bytes(b"save")
    assert not (home / "ready.json").exists()
    run.advance(home, spec)
    assert len(calls) == 3
    row = store.read(home / "ready.json")
    assert row["wall_seconds"] == 140 and row["orders"] == [2]*4 and row["game_minutes"] == 30
    assert (row["kills"][2], row["lost"][2], row["waste"][2]) == (20, 6, [8, 4, 2])
    whole = games.stored(spec["id"])
    assert games.fallen(whole) == {0: 8990, 1: 8980}
    assert [s["tick"] for s in whole["result"]["series"]] == [0, 9000, 18000]
    assert [run.combat(s)[2] for s in whole["result"]["series"]] == [[0, 0], [10, 3], [20, 6]]
    with gzip.open(store.EVENTS / (spec["id"] + ".tsv.gz"), "rt") as text:
        assert text.read().splitlines() == ["realms\t0\t1", "orders\t0\t1", "realms\t15\t1", "orders\t9000\t1", "realms\t30\t1"]

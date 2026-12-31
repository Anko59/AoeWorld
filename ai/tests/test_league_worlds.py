"""One benchmark night, read from GitHub and counted once in the league."""
import io
import json
import zipfile

import pytest
from test_league import card, game, root
from test_league_settings import line

from league import dashboard, games, league, pick, store, worlds
from league.worlds import field, fetch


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
    row = game(["a", "reference"] * 49, [1, 2] * 49, "ffa100", id="world-100-4", notable="20 realms predicted 4 of 6 pairs.")
    path = root / "worlds" / row["id"] / "ready.json"
    store.write(path, row)
    assert worlds.collect(judge)
    store.write(path, row)
    assert not worlds.collect(judge)
    assert judge.refresh() and len(judge.games) == 1
    assert judge.rated("a")[0] > 1500 and judge.counts["a"]["games"] == 1
    assert dashboard.by_kind(judge)["a"]["night-100"][0] == 49
    assert dashboard.game_row(judge.games[0])["notable"] == row["notable"]
    assert len(store.lines(root / "games.jsonl")) == 1


def night():
    result = line(range(1, 100), [10, 4] * 49 + [0], fetch.TICKS)
    sample = result["result"]["series"][0]
    for i, seat in enumerate(sample["seats"], 1):
        seat.update(player=i, closeness=0.1, features=dict(age=1, military=0, kills=0, losses=0))
    result["result"].update(tick_hz=10, series=[dict(sample, tick=t) for t in range(0, fetch.TICKS + 1, 600)])
    result["programs"].update(civilisations=["Northers"]*99, waste=[[0]*3]*99)
    for seat in result["programs"]["seats"]:
        seat.update(cpu_micros=100, decisions=1, orders=1)
    result["programs"]["seats"][1]["forfeit"] = [900, "failure"]
    a = dict(id="a", name="Alpha", source="leader", version="a"*40)
    old = dict(id="reference", name="Reference", source="maintained", version="b"*40)
    return dict(result, field=[a, old]*49+[old], run=1, engine="b"*40, kit="a"*40, place="Danube",
                map_hash="1"*64, wall_seconds=7200, peak_bytes=512<<20, legs=2)


RUN = dict(databaseId=1, headSha="b"*40, createdAt="2026-12-27T15:47:00Z", updatedAt="2026-12-28T02:00:00Z",
           event="schedule", status="completed")


def test_no_scripted_player_wrong_engine_or_partial_game():
    cards = {"reference", "a"}
    sheet = night()
    with pytest.raises(ValueError, match="engine"):
        fetch.validate(dict(RUN, headSha="c"*40), sheet, cards)
    sheet["programs"]["seats"][0]["player"] = 0
    with pytest.raises(ValueError, match="scripted"):
        fetch.validate(RUN, sheet, cards)
    sheet["programs"]["seats"][0]["player"] = 1
    sheet["result"]["series"].pop(2)
    with pytest.raises(ValueError, match="incomplete"):
        fetch.validate(RUN, sheet, cards)


def test_morning_reads_only_dev_and_forecasts_before_the_draw_even_on_a_different_engine(root, monkeypatch):
    judge = league.League()
    judge.cards["a"] = card("a")
    store.save(judge.cards["a"])
    judge.add(game(["a", "reference"], [1, 2], "ffa20"))
    judge.add(game(["a", "reference"], [2, 1], "ffa50", finished_at=RUN["updatedAt"]))
    store.write(store.ENGINE / "engine.json", dict(installed_at="2026-12-29T00:00:00Z", round_started="2026-12-20T00:00:00Z", commit="c"*40))
    archive = io.BytesIO()
    with zipfile.ZipFile(archive, "w") as out:
        out.writestr("result.json", json.dumps(night()))
    calls = []

    def github(*args):
        calls.append(args)
        if args[:2] == ("run", "list"):
            assert args[args.index("--branch")+1] == "dev"
            assert args[args.index("--workflow")+1] == "benchmark-nightly.yml"
            return json.dumps([RUN])
        assert args[0] == "api"
        if args[1].endswith("/runs/1/artifacts"):
            return json.dumps({"artifacts": [dict(id=8, name="trial-league"), dict(id=9, name="nightly-league", expired=False)]})
        assert args[1].endswith("/artifacts/9/zip")
        return archive.getvalue()

    monkeypatch.setattr(fetch, "gh", github)
    fetch.morning()
    assert worlds.collect(judge) and judge.refresh()
    fetch.morning()
    assert len(calls) == 4 and not worlds.collect(judge)
    row = judge.games[-1]
    assert row["remote"] and row["legs"] == 2 and row["memory_mb"] == 512
    assert "round engine cccccccccccc differs" in dashboard.game_row(row)["notable"]
    assert row["engine"] == RUN["headSha"] and row["kit"] == "a"*40
    assert row["prediction"]["20"]["right"] == 1 and not row["prediction"]["50"]["games"]
    assert len(row["fitness"]) == 99 and row["failed"][0]["seat"] == 1
    assert games.fallen(games.stored(row["id"])) == {1: 900, 98: fetch.TICKS-10}
    assert pick.setting(row) == "ffa100-360"
    assert row["stage"] not in games.STAGES and row["stage"] not in pick.GAMES_PER_MAP
    assert dashboard.by_kind(judge)["a"]["night-100"][0] == 49


def test_a_night_without_civilisations_does_not_count(root):
    sheet = night()
    sheet["programs"]["civilisations"] = [None] * 99
    with pytest.raises(ValueError, match="without civilisations"):
        fetch.validate(dict(databaseId=1, headSha="b" * 40), sheet, {"a": {}, "reference": {}})


def test_one_rejected_night_does_not_hide_the_next(root, monkeypatch, capsys):
    store.write(store.ENGINE / "engine.json", dict(installed_at="2026-12-20T00:00:00Z", commit="c"*40))
    monkeypatch.setattr(fetch, "gh", lambda *args: json.dumps([dict(RUN,databaseId=2),RUN]))
    received = []

    def sheets(ident):
        if ident == 1:
            raise ValueError("bad roster")
        return {"run":ident}

    monkeypatch.setattr(fetch, "sheet", sheets)
    monkeypatch.setattr(fetch, "receive", lambda run, data, engine: received.append(data["run"]))
    fetch.morning()
    assert received == [2] and "Skipped night 1" in capsys.readouterr().err

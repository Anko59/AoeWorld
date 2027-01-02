"""How two ways of playing are told apart."""

import gzip
import json
import random

from test_league import card, game, minute, root  # noqa: F401 (a fixture)

from league import games, league, pick, store, style


def test_a_copy_is_the_same_style_and_a_different_plan_is_not():
    rush = [minute(m, Villager=8, Barracks=2, Militia=5 + m) for m in range(3, 30)]
    boom = [minute(m, Villager=20 + 3 * m, TownCenter=3, Steward=2, Market=1) for m in range(3, 30)]
    first, second = style.measure(rush, 0, 10), style.measure(boom, 0, 10)
    assert style.distance(first, style.measure(rush, 0, 10)) == 0
    assert style.distance(first, second) > 2 * style.NEAR


def test_a_new_style_survives_while_weak_and_of_two_alike_the_better_one_stays():
    rush = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)
    boom = style.measure([minute(m, Villager=90, TownCenter=3, Steward=2) for m in range(3, 30)], 0, 10)
    pool = [card("rush", "1", style=rush), card("copy", "2", style=rush), card("boom", "3", style=boom)]
    ahead = {"rush": (1600, 50), "copy": (1640, 50), "boom": (1200, 50)}
    assert style.keep(pool, ahead, 5) == ({"copy", "boom"}, {"rush": "copy"}), "being older is no merit"
    assert style.keep(pool, ahead, 5, known=lambda name: False)[1] == {}, "ahead after a few games only: both play on"
    kept, dropped = style.keep(pool, {**ahead, "copy": (1500, 50)}, 5, known=lambda name: False)
    assert kept == {"rush", "boom"} and dropped == {"copy": "rush"}, "clearly weaker already"
    assert style.keep(pool, ahead, 5, odds=lambda one, other: 0.1)[1] == {"copy": "rush"}, "what the games say of both together counts"
    kept, dropped = style.keep(pool, {"rush": (1600, 50), "copy": (1700, 50), "boom": (1200, 50)}, 5)
    assert kept == {"copy", "boom"} and dropped == {"rush": "copy"}
    near = [card("a", "1", style=rush, weight="middle"), card("b", "2", style=rush, weight="light"), card("c", "3", style=rush, weight="light")]
    told = lambda one, other: {one, other} == {"a", "c"}
    assert style.keep(near, {"a": (120, 50), "b": (110, 50), "c": (200, 50)}, 5, told=told) == ({"a", "c"}, {"b": "c"}), "one that goes itself ends nobody"


def test_a_copy_of_the_old_ai_goes_once_its_server_load_is_known(root):
    judge, play = league.League(), style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)
    judge.cards["copy"] = card("copy", style=play, style_games=style.SURE)
    judge.cards["reference"].update(style=play, style_games=style.SURE, cost={"server_us_per_tick": 150})
    judge.counts, judge.ahead = {"copy": {"games": 9, "wins": 0}}, {"copy": {"starts": league.KNOWN}}
    judge.weigh = lambda: setattr(judge, "odds", {"copy": (1, 1)})
    judge.estimate, judge.draws = pick.Estimate([], ["copy", "reference"]), [[0.0, 0.1], [0.0, 0.1], [0.1, 0.0]]
    judge.strength, judge.told = lambda name: (float(name == "reference"), 0.1), lambda *_: False
    judge.select()
    assert judge.cards["copy"]["state"] == "active", "it may be much lighter on the server"
    judge.cards["copy"]["cost"] = {"server_us_per_tick": 150}
    judge.select()
    assert judge.cards["copy"]["state"] == "duplicate", "the old AI is not in its own comparison, and known all the same"


def test_a_verdict_of_the_old_copy_rule_is_looked_at_once_more(root):
    judge = league.League()
    for name, why in (("newer", "plays like older and is not clearly better"), ("same", "the same source as older"), ("new", "plays like older, which thinks less")):
        judge.cards[name] = card(name, state="duplicate", why=why)
    judge.select()
    assert [judge.cards[name]["state"] for name in ("newer", "same", "new")] == ["active", "duplicate", "duplicate"]


def test_play_that_looks_alike_is_no_copy_when_single_starts_tell_it_apart(root):
    chance = random.Random(3)

    def starts(count, knights):
        rows = [[minute(m, Knight=chance.randrange(5, 15) + knights, Camel=chance.randrange(5, 15)) for m in range(3, 80)] for _ in range(count)]
        return [style.measure(row, 0, 10) for row in rows]

    one, same, other = starts(24, 0), starts(24, 0), starts(24, 9)
    assert not style.apart(one, same) and style.apart(one, other)
    assert style.apart(one, same[:19]), "too few starts to call it a copy"
    pool = [card("old", "1", style=style.mean(one)), card("new", "2", style=style.mean(other))]
    held = {"old": (0.1, 0.05), "new": (0.1, 0.05)}
    assert style.distance(pool[0]["style"], pool[1]["style"]) < style.NEAR and style.keep(pool, held, 5)[1] == {"new": "old"}
    judge = league.League()
    judge.styles = {"old": one, "new": other}
    assert style.keep(pool, held, 5, told=judge.told)[1] == {} and len(judge.differ) == 1


def test_the_noise_between_maps_is_no_style():
    # One AI whose army depends on the map, another that always rides.
    foot = [style.measure([minute(m, Militia=9) for m in range(3, 30)], 0, 10)]
    bows = [style.measure([minute(m, Archer=9) for m in range(3, 30)], 0, 10)]
    ride = [style.measure([minute(m, Knight=9) for m in range(3, 30)], 0, 10)]
    spread = style.spread({"mixed": (foot + bows) * 4, "rider": ride * 8})
    first, second = style.mean(foot * 5 + bows * 3), style.mean(foot * 3 + bows * 5)
    assert style.distance(first, second, spread, (8, 8)) < 0.75 * style.distance(first, second)
    assert style.distance(first, second, spread, (8, 8)) < style.NEAR
    assert style.distance(first, style.mean(ride), spread, (8, 8)) > style.NEAR


def test_buildings_are_no_soldiers():
    assert style.branch("ArcheryRange") is None and style.branch("WatchTower") is None
    assert style.branch("CavalryArcher") == "archers" and style.branch("CannonGalleon") == "navy"


def test_a_game_stored_with_other_numbers_is_measured_again(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "GAMES", tmp_path)
    series = [minute(m, Knight=9) for m in range(3, 30)]
    with gzip.open(tmp_path / "old.json.gz", "wt") as out:
        json.dump({"result": {"series": series}}, out)
    old = {"id": "old", "seats": ["a"], "styles": [{"uses_Nobody": 1.0}]}
    assert games.measured(old)["styles"] == [style.measure(series, 0, 10)]


def test_stored_slot_names_still_count_as_soldiers(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "GAMES", tmp_path)
    series = [minute(5, NativeUnit199=3, ImportedLand8=1, ImportedNaval2=1, Militia=5)]
    with gzip.open(tmp_path / "old.json.gz", "wt") as out:
        json.dump({"result": {"series": series}}, out)
    stale = {"id": "old", "seats": ["a"], "styles": [style.measure([minute(5, Militia=5)], 0, 10)]}
    refreshed = games.measured(stale)
    numbers = refreshed["styles"][0]
    assert numbers["army_unique"] == numbers["fine_0_own"] == 0.5
    assert games.measured(refreshed) is refreshed
    def unexpected_read(*args):
        raise AssertionError("a cached style should not reopen the archive")

    with monkeypatch.context() as patch:
        patch.setattr(gzip, "open", unexpected_read)
        assert games.measured(stale) == refreshed
    with gzip.open(tmp_path / "old.json.gz", "wt") as out:
        json.dump({"result": {"series": [minute(5, Militia=7)]}}, out)
    assert games.measured(stale)["styles"][0]["army_unique"] == 0


def test_civilisation_units_count_in_both_army_measures():
    measured = style.measure([minute(5, EliteBogHunter=5, Militia=5, BogFort=3)], 0, 10, {"EliteBogHunter"})
    assert measured["army_unique"] == measured["fine_0_own"] == 0.5
    assert measured["soldiers"] == 0.2


def test_league_starts_with_broken_archives_and_retries_repairs(root, capsys):
    store.GAMES.mkdir()
    sample = minute(5, Knight=3)
    sample["seats"] *= 2
    good = gzip.compress(json.dumps({"result": {"series": [sample]}}).encode())
    archives = {"short": good[:-5], "invalid": gzip.compress(b"{"), "empty": gzip.compress(b'{"result":{"series":[]}}'), "healthy": good}
    rows = [game(["reference", "example"], [1, 2], id=name) for name in archives]
    historical = rows[0]["styles"][0]
    del historical["uses_HighAdmiral"]
    historical["uses_General"] = 0.75
    historical["soldiers"] = 0.5
    (root / "games.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows))
    for name, data in archives.items():
        (store.GAMES / f"{name}.json.gz").write_bytes(data)

    judge = league.League()
    loaded = judge.games
    assert loaded[:-1] == rows[:-1]
    assert loaded[-1]["style_version"] == style.VERSION
    assert loaded[-1]["styles"][0] == style.measure([sample], 0, 10)
    reference = judge.cards["reference"]["style"]
    assert reference["soldiers"] == (0.5 + loaded[-1]["styles"][0]["soldiers"]) / 4
    assert reference["uses_HighAdmiral"] == 0 and "uses_General" not in reference
    log = capsys.readouterr().err
    for row in rows[:-1]:
        assert f"Game {row['id']} " in log
    assert "Game healthy " not in log

    (store.GAMES / "short.json.gz").write_bytes(good)
    assert league.League().games[0]["styles"] == loaded[-1]["styles"]

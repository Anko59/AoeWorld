"""Which kind of game is played next, and how well each kind predicts the biggest ones."""

import random

import pytest
from test_league import card

from league import dashboard, games, league, pick, store


@pytest.fixture
def judge(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(games, "hilly", lambda arena: True)
    monkeypatch.setattr(store, "RESULTS", tmp_path / "results")
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    place = lambda name, wet: {"name": name, "package": "x", "cut": [0, 0, 480, 480], "water": wet}
    store.write(tmp_path / "arenas.json", {stage: [place(f"{stage} strait", True), place(f"{stage} hills", False), place(f"{stage} plain", False)]
                                           for stage in games.STAGES})
    made = league.League()
    for name in "abcdef":
        made.cards[name] = card(name)
    return made


def played(stage, seats, strength, chance, minutes, luck):
    """A made-up game: every seat has its AI's strength, and luck."""
    return {"stage": stage, "series": None, "seats": seats, "fitness": [0.2 + strength[n] + chance.gauss(0, luck) for n in seats],
            "game_minutes": minutes, "ended": "time_limit", "wall_seconds": 900}


def test_the_biggest_game_comes_first_and_never_two_at_once(judge):
    first = judge.next_game([])
    assert (first["stage"], first["minutes"], len(first["seats"])) == ("ffa50", 150, 50)
    assert first["arena"]["water"] and "reference" in first["seats"]
    beside = judge.next_game([first])
    assert beside["stage"] == "ffa20" and beside["series"] != first["series"]
    store.write(store.ROOT / "series.json", [s for s in judge.open_series() if s["stage"] == "ffa20"])
    assert judge.next_game([beside])["stage"] == "ffa50", "an open small series does not hold up the first big ones"
    assert judge.next_game([{"purpose": "trial", "stage": "duel", "seats": []}])["stage"] == "ffa50", "a duel is no big game"
    assert judge.next_game([], big=False)["stage"] == "ffa20", "no room for a big one"
    assert judge.next_game([beside])["stage"] == "ffa50", "its series goes on, before the older small ones"


def test_half_of_the_series_have_water_between_the_realms():
    maps = [{"name": n, "water": n in "xy"} for n in "abcxy"]
    assert "".join(pick.in_turn(maps, turn)["name"] for turn in range(8)) == "xaybxcya"
    assert pick.in_turn(maps[:3], 4)["name"] == "b", "a size without such a map"


def test_what_small_games_tell_of_the_biggest_is_learned_from_games():
    chance, names = random.Random(5), "abcdefgh"
    big = {n: chance.gauss(0, 0.06) for n in names}

    def after(small):
        rows = [played("ffa50", [chance.choice(names) for _ in range(50)], {n: 0.65 * v for n, v in big.items()}, chance, 150, 0.1) for _ in range(20)]
        return pick.learned(rows + [played("ffa20", [chance.choice(names) for _ in range(20)], small, chance, 60, 0.12) for _ in range(60)])

    true, basis = after({n: 0.77 * v for n, v in big.items()})
    false, _ = after({n: chance.gauss(0, 0.06) for n in names})
    assert basis["ffa20-60"]["learned"] and basis["ffa50-150"]["games"] == 20
    assert true["ffa20-60"][3] < pick.SETTINGS["ffa20-60"][3] < false["ffa20-60"][3], "wrong for good only where they judge otherwise"
    assert true["ffa20-60"][2] == 900, "what such a game costs is what it took"
    few, basis = pick.learned([played("ffa20", ["a", "b"] * 10, big, chance, 60, 0.1)] * 3)
    assert few == pick.SETTINGS and not basis["ffa20-60"].get("learned"), "too few games: still a guess"


def test_the_page_hears_what_rests_on_games_and_what_is_a_guess(judge):
    judge.next_game([])
    rows = {row["setting"]: row for row in dashboard.settings_told(judge)}
    assert rows["ffa50-150"]["realms"] == 50 and rows["ffa50-150"]["games"] == 0 and rows["ffa20-90"]["gain"] > 0
    assert any("still a guess" in line for line in dashboard.limits(judge))
    judge.games = [{"stage": "ffa20", "purpose": "league", "water": True, "seats": ["a", "b"], "fitness": [0.3, 0.1]}]
    assert dashboard.by_kind(judge) == {"a": {"water-2": [1, 0.3, 1.5]}, "b": {"water-2": [1, 0.1, 0.5]}}


def test_every_eighth_series_has_any_setting(judge):
    judge.weigh()
    gains, able = {kind: kind == "ffa20-90" for kind in pick.SETTINGS}, {"ffa20-60", "ffa20-90", "ffa20-150", "ffa50-90"}
    kinds = [pick.next_setting(gains, judge.basis, able, random.Random(number), number) for number in range(160)]
    assert {kind for number, kind in enumerate(kinds) if number % 8} == {"ffa20-90"}
    assert set(kinds[::8]) == able, "by the number of the series, not of the games"


def test_small_games_after_the_last_biggest_one_are_learned_from_too(judge):
    chance, names = random.Random(5), "abcdef"
    same = {n: chance.gauss(0, 0.06) for n in names}
    row = lambda stage, count, minutes: {**played(stage, [chance.choice(names) for _ in range(count)], same, chance, minutes, 0.1), "id": "g"}
    judge.games = [row("ffa50", 50, 150) for _ in range(pick.KNOWN)]
    judge.weigh()
    judge.games.append(row("ffa20", 20, 60))
    judge.weigh()
    assert judge.basis["ffa20-60"]["games"] == 1 and not judge.basis["ffa20-60"].get("learned"), "counted at once"
    judge.games += [row("ffa20", 20, 60) for _ in range(pick.KNOWN - 1)]
    judge.weigh()
    assert judge.basis["ffa20-60"]["learned"] and judge.settings["ffa20-60"][2] == 900


def test_a_game_won_early_counts_as_long_as_it_could_have_been():
    won = {"stage": "ffa20", "ended": "won", "game_minutes": 31, "seats": ["a", "b"] * 10, "fitness": [1.0] + [0.0] * 19, "series": "s"}
    assert pick.setting(won) == "ffa20-150" and pick.setting({**won, "planned": 60}) == "ffa20-60"
    said = pick.Estimate([won, {**won, "ended": "time_limit", "game_minutes": 60}], "ab").said
    assert all(precision[0][0] > 0 for precision, _ in said.values()), "the start's luck is taken out where its games are"


def test_no_game_is_played_on_a_map_without_heights(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    reliefs = {"Hills": {"0": 70, "1": 20, "2": 10}, "Suffolk": {"0": 100}, "Plateau": {"4": 95, "5": 5}, "Broken": {}}
    arenas = [{"name": name, "package": name, "cut": [0, 0, 480, 480]} for name in reliefs]
    store.write(tmp_path / "arenas.json", {"ffa20": arenas, "final": arenas[1:]})
    assert games.maps() == {"ffa20": [], "final": []}, "nobody has looked at them yet"
    asked, said = [], []
    monkeypatch.setattr(games, "relief", lambda arena: asked.append(arena["name"]) or reliefs[arena["name"]])
    for note in (said.append, lambda text: None):
        with pytest.raises(SystemExit, match="is left for final"):
            games.measure_maps(note)
    assert asked == [*reliefs, *["Broken"] * 3], "a map is measured once, and again when that failed"
    assert games.maps() == {"ffa20": arenas[:1], "final": []}
    assert any("Suffolk" in text for text in said) and not any("Hills" in text for text in said)
    store.write(tmp_path / "series.json", [{"id": n, "arena": a} for n, a in enumerate(arenas)])
    assert [s["arena"]["name"] for s in league.League.open_series(None)] == ["Hills"], "a series begun on a flat map ends"

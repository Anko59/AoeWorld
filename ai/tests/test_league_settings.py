"""Which kind of game is played next, and how well each kind predicts the biggest ones."""

import random

import pytest
from test_league import card

from league import dashboard, games, league, pick, store


@pytest.fixture
def judge(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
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

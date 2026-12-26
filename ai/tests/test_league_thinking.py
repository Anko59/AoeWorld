"""What an AI's thinking time decides, and what it never does."""

import random

from test_league import card, game, minute, root  # noqa: F401 (a fixture)

from league import dashboard, league, pick, rating, style
from league.authors import briefs


def large(names, places, cost):
    return game(names, places, "ffa20", cpu_us=[cost[n] for n in names])


def test_the_level_is_what_a_decision_takes_at_two_a_second():
    def level(cost, hz=2.0):
        one = card("a", decision_hz=hz)
        rating.thinking(one, [], [({"cpu_us": [cost]}, 0)])
        return one["weight"]

    assert [level(cost) for cost in (600, 601, 1200, 1201, 30000)] == ["light", "middle", "middle", "heavy", "heavy"]
    assert level(600, 4.0) == "middle" and level(1200, 1.0) == "light", "who decides twice as often thinks twice as much"
    assert rating.REALMS * 2 * rating.LEVELS["middle"] / 1e6 < 0.5, "199 middle ones leave half of a thread to the game"


def test_large_games_say_what_thinking_costs_and_duels_only_before_them():
    one, duel, big = card("a", cost={"server": 7}), {"cpu_us": [9, 5000]}, {"cpu_us": [300, 9]}
    rating.thinking(one, [], [(duel, 1)])
    assert one["cost"]["cpu_us_per_decision"] == 5000
    rating.thinking(one, [(big, 0)], [(duel, 1), (duel, 1), (big, 0)])
    assert one["cost"]["cpu_us_per_decision"] == 300 and one["cost"]["server"] == 7


def test_the_best_light_ai_stays_beside_stronger_heavy_ones_and_a_weak_heavy_one_goes(root):  # noqa: F811
    judge = league.League()
    judge.told = lambda *_: True  # none is a copy
    heavy = [f"heavy{n}" for n in range(6)]
    judge.cards.update({name: card(name) for name in ("quick", "clumsy", *heavy)})
    names = ["quick", "reference", "clumsy", *heavy]
    cost = {"quick": 400, "reference": 400, **dict.fromkeys(["clumsy", *heavy], 9000)}
    worth = {"quick": 0.3, "reference": 0.2, "clumsy": 0.1, **dict.fromkeys(heavy, 0.9)}
    for _ in range(40):
        judge.add({**large(names * 2, [1] * 18, cost), "fitness": [worth[n] for n in names * 2]})
    judge.refresh()
    assert judge.cards["quick"]["weight"] == "light" and judge.cards["heavy0"]["weight"] == "heavy"
    assert judge.cards["quick"]["state"] == "active" and judge.odds["quick"][1] > 0.9, "the best of those that think as little"
    assert judge.cards["clumsy"]["state"] == "dropped" and judge.cards["clumsy"]["why"].startswith(league.WEAK)
    best = rating.best(judge)
    assert best["light"] == "quick" and best["heavy"] in heavy and "middle" not in best
    assert dashboard.shown(judge.cards["quick"], None)["weight"] == "light"
    seats = pick.seats(judge.estimate, judge.living(), judge.draws, random.Random(1), 20, pools=judge.pools)
    assert len(judge.pools) == 2 and len(seats) == 20 and max(map(seats.count, seats)) <= pick.MOST_SEATS


def test_a_lighter_copy_takes_the_place_only_when_it_is_as_strong():
    play = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)

    def kept(points, share, level="light"):
        first = card("first", "1", style=play, cost={"thread_of_199": 0.3}, weight="light")
        copy = card("copy", "2", style=play, cost={"thread_of_199": share}, weight=level)
        return style.keep([first, copy], {"first": (0.1, 0.05), "copy": (points, 0.05)}, 5)[0]

    assert kept(0.1, 0.15) == {"copy"}
    assert kept(0.09, 0.15) == {"first"}, "weaker"
    assert kept(0.1, 0.25) == {"first"}, "hardly lighter"
    assert kept(0.1, 0) == {"first"}, "never measured"
    assert kept(0.4, 2.0, "heavy") == {"first", "copy"}, "a stronger one that thinks more does not end it"
    assert kept(0.12, 2.0, "heavy") == {"first"}, "no better for all that thinking"


def test_a_lighter_copy_that_is_as_strong_ends_the_heavier_original():
    play = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)
    pool = [card("old", "1", style=play, weight="heavy"), card("new", "2", style=play, weight="light")]
    assert style.keep(pool, {"old": (0.1, 0.05), "new": (0.1, 0.05)}, 5) == ({"new"}, {"old": "new"})
    assert style.keep(pool, {"old": (0.2, 0.05), "new": (0.1, 0.2)}, 5)[0] == {"old", "new"}, "hardly known yet, it ends nothing"


def test_the_brief_for_an_ai_that_is_not_light_asks_for_less_thinking():
    assert briefs.lighter(card("a", weight="light", cost={"thread_of_199": 0.2})) == ""
    assert "31% of a processor thread" in briefs.lighter(card("a", weight="middle", cost={"thread_of_199": 0.31}))


def test_every_fourth_job_asks_for_a_heavy_ai_and_says_its_budget(root):  # noqa: F811
    judge, model = league.League(), {"name": "m", "cli": "claude", "family": "m", "jobs": 1, "on": True}
    judge.cards.update({name: card(name, weight="heavy", cost={"thread_of_199": 2.0}) for name in "abc"})
    briefs_ = [judge.next_job([model], [model])[0]["brief"] for _ in range(8)]
    assert ["12 ms" in text for text in briefs_] == [False, False, False, True] * 2
    assert not any("12 ms" in text and "same play for less" in text for text in briefs_), "never both wishes at once"

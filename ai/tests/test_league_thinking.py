"""What an AI's thinking time decides, and what it never does."""

import gzip
import json
import random

from test_league import card, game, minute, root  # noqa: F401 (a fixture)

from league import dashboard, games, league, pick, rating, store, style
from league.authors import briefs, cost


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


def test_a_heavier_copy_stays_only_when_it_is_clearly_stronger():
    play = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)

    def kept(points, share, level="light"):
        first = card("first", "1", style=play, cost={"thread_of_199": 0.3}, weight="light")
        copy = card("copy", "2", style=play, cost={"thread_of_199": share}, weight=level)
        return style.keep([first, copy], {"first": (0.1, 0.05), "copy": (points, 0.05)}, 5)[0]

    assert kept(0.1, 0.15) == {"copy"}
    assert kept(0.07, 0.15) == {"copy"}, "a little behind, but much lighter"
    assert kept(-0.1, 0.15) == {"first", "copy"}, "clearly weaker and much lighter: each is the better one in something"
    assert kept(0.1, 0.25) == {"first"}, "hardly lighter"
    assert kept(0.12, 0.45) == {"first"}, "a little ahead is not enough for so much more thinking"
    assert kept(0.1, 0) == {"first"}, "never measured"
    assert kept(0.4, 2.0, "heavy") == {"first", "copy"}, "a stronger one that thinks more does not end it"
    assert kept(0.12, 2.0, "heavy") == {"first"}, "no better for all that thinking"


def test_of_two_alike_the_one_lighter_on_the_server_stays():
    play = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)

    def kept(old, new, points=0.1, **more):
        pair = [card(name, created, style=play, cost={"server_us_per_tick": us, **rest})
                for name, created, us, rest in (("old", "1", old, {"thread_of_199": 0.1}), ("new", "2", new, more))]
        return style.keep(pair, {"old": (0.1, 0.05), "new": (points, 0.05)}, 5)

    assert kept(800, 600) == ({"new"}, {"old": "new"}) and kept(600, 800) == ({"old"}, {"new": "old"})
    assert kept(600, 800, 0.3)[0] == {"old", "new"}, "stronger by more work for the server"
    assert kept(800, 700)[0] == {"old"}, "hardly lighter"
    assert kept(0, 700)[0] == {"old"}, "one was never measured"
    assert kept(800, 600, thread_of_199=0.2)[0] == {"old", "new"}, "one thinks less, the other is lighter on the server"


def test_the_strongest_that_is_light_on_the_server_stays_beside_stronger_ones(root):  # noqa: F811
    judge = league.League()
    judge.told = lambda *_: True  # none is a copy
    strong = [f"strong{n}" for n in range(6)]
    judge.cards.update({name: card(name) for name in ("calm", "clumsy", *strong)})
    names = ["calm", "reference", "clumsy", *strong]
    work = {"calm": 200, "reference": 50, **dict.fromkeys(["clumsy", *strong], 900)}
    worth = {"calm": 0.3, "reference": 0.2, "clumsy": 0.1, **dict.fromkeys(strong, 0.9)}
    for _ in range(40):
        judge.add({**large(names * 2, [1] * 18, dict.fromkeys(names, 400)), "fitness": [worth[n] for n in names * 2],
                   "load": [[work[n] * 36000, 36000] for n in names * 2]})
    judge.refresh()
    calm = judge.cards["calm"]
    assert (calm["load"], calm["cost"]["server_us_per_tick"], calm["cost"]["server_load"]) == ("light", 200, 4.0)
    assert calm["state"] == "active" and judge.cards["clumsy"]["state"] == "dropped" and judge.cards["strong0"]["load"] == "heavy"
    assert rating.best(judge, "load")["light"] == "calm" and rating.best(judge, "load")["heavy"] in strong
    assert {frozenset(pool) for pool in judge.pools} >= {frozenset(["calm", "reference"])}


def test_what_play_costs_the_server_is_read_from_the_first_hour():
    seat = lambda alive=True, **census: {"census": census, "alive": alive}
    frames = [{"tick": 600 * m, "seats": [seat(Villager=50, Champion=100, GuardTower=5, House=5), seat(m < 30, Knight=10)]} for m in range(91)]
    line = {"result": {"series": frames, "ended_at_tick": 54000}, "programs": {"seats": [{"orders": 900}, {"orders": 60}]}}
    spec = {"stage": "ffa20", "arena": {}}
    (spent, ticks), (fell, lived) = cost.load(spec, line)
    assert ticks == 36000 and spent == round(36000 * (100 * cost.UNIT + 10 * cost.BUILDING) + 600 * cost.ORDER), "Villagers are free, a third of the orders came later"
    later = [{"tick": 600 * m, "seats": [seat(Knight=10), seat(m < 61, Knight=10)]} for m in range(151)]
    long = {"result": {"series": later, "ended_at_tick": 90000}, "programs": {"seats": [{"orders": 1000}, {"orders": 1000}]}}
    stood, fell_late = (round((us - 36000 * 10 * cost.UNIT) / cost.ORDER) for us, _ in cost.load(spec, long))
    assert (stood, fell_late) == (400, 984), "one sent its orders in 150 minutes, the other in 61"
    assert lived == 29 * 600 and fell == round(lived * 10 * cost.UNIT + 60 * cost.ORDER), "nothing after it fell, and all of its orders"
    assert not cost.load({**spec, "stage": "duel"}, line) and not cost.load({**spec, "arena": {"save": {"minute": 3}}}, line)
    assert not cost.load(spec, {**line, "result": {**line["result"], "series": frames[:50]}}), "over before the hour"
    assert cost.site("StoneWall") and cost.site("TownCenter") and not cost.site("SiegeTower") and not cost.site("Champion")


def test_games_on_other_computers_tell_thinking_by_the_old_ais_share():
    one = card("a")
    away = {"cpu_us": [300, 200, 100], "seats": ["a", "reference", "reference"], "stage": "ffa20", "remote": True, "lender": store.GITHUB}
    rating.thinking(one, [(away, 0)], [], 400)
    assert one["cost"]["cpu_us_per_decision"] == 800, "twice the old AI there, so twice the old AI here"
    shut = {**away, "cpu_us": [0, 0, 0]}
    other = card("b")
    rating.thinking(other, [(shut, 0), ({**away, "stage": "ffa100"}, 0)], [({"cpu_us": [700]}, 0)], 400)
    assert other["cost"]["cpu_us_per_decision"] == 700, "a clock that was shut says nothing, nor does the night"


def test_a_guest_cannot_make_a_rival_heavy():
    guest = {**large(["a", "reference"], [1, 2], {"a": 9000, "reference": 300}), "remote": True, "lender": "somebody", "load": [[9e18, 36000]] * 2}
    ours = {**guest, "lender": store.GITHUB, "cpu_us": [300, 300], "load": [[200 * 36000, 36000]] * 2}
    one = card("a")
    rating.thinking(one, [(guest, 0)], [(guest, 0)], 300)
    rating.burden(one, [(guest, 0)] * rating.SEEN)
    assert "weight" not in one and "load" not in one, "a replay compares the result, never what a guest counted"
    rating.thinking(one, [(guest, 0), (ours, 0)], [], 300)
    rating.burden(one, [(guest, 0)] * 9 + [(ours, 0)] * rating.SEEN)
    assert (one["weight"], one["load"]) == ("quick", "light")


def test_a_game_stored_before_server_loads_were_counted_gets_its_own(root, monkeypatch):  # noqa: F811
    frames = [{"tick": 600 * m, "seats": [{"census": {"Knight": 10}}]} for m in range(61)]
    line = {"spec": {"stage": "ffa20", "arena": {}}, "result": {"series": frames, "ended_at_tick": 36000}, "programs": {"seats": [{"orders": 60}]}}
    store.GAMES.mkdir()
    with gzip.open(store.GAMES / "old.json.gz", "wt") as out:
        json.dump(line, out)
    old = {**game(["reference"], [1], "ffa20"), "id": "old"}
    wanted = [[round(36000 * 10 * cost.UNIT + 60 * cost.ORDER), 36000]]
    assert games.measured(old)["load"] == wanted
    monkeypatch.setattr(gzip, "open", None)
    assert games.measured(old)["load"] == wanted, "the recording is read once"
    assert "load" not in games.measured({**old, "id": "gone"}), "no recording, so nothing is known"
    (store.GAMES / "cut.json.gz").write_bytes(b"cut")
    assert "load" not in games.measured({**old, "id": "cut"}), "nor of a broken one"


def test_a_lighter_copy_that_is_as_strong_ends_the_heavier_original():
    play = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)
    pool = [card("old", "1", style=play, weight="heavy"), card("new", "2", style=play, weight="light")]
    assert style.keep(pool, {"old": (0.1, 0.05), "new": (0.1, 0.05)}, 5) == ({"new"}, {"old": "new"})
    assert style.keep(pool, {"old": (0.2, 0.05), "new": (0.1, 0.2)}, 5, known=lambda n: n == "old")[0] == {"old", "new"}, "hardly known yet, it ends nothing"


def test_all_jobs_have_the_same_brief_and_the_same_thinking_classes(root):  # noqa: F811
    assert "0.6 ms" in briefs.GUIDE and "1.2 ms" in briefs.GUIDE
    assert "25 ms" in briefs.GUIDE and "more thought" not in briefs.GUIDE
    judge, model = league.League(), {"name": "m", "cli": "claude", "family": "m", "jobs": 1, "on": True}
    judge.cards.update({name: card(name, weight="heavy", cost={"thread_of_199": 2.0}) for name in "abc"})
    briefs_ = [judge.next_job([model], [model])[0]["brief"] for _ in range(8)]
    assert len(set(briefs_)) == 1
    assert "12 ms" not in briefs_[0] and "same play for less" not in briefs_[0]

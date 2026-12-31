"""Which kind of game is played next, and how well each kind predicts the biggest ones."""

import json
import random
from types import SimpleNamespace

import pytest
from test_league import card

from league import dashboard, games, league, pick, rating, store, style


@pytest.fixture
def judge(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "ENGINE", tmp_path / "engine")
    monkeypatch.setattr(games, "has_heights", lambda arena: True)
    monkeypatch.setattr(store, "RESULTS", tmp_path / "results")
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    place = lambda name, wet: {"name": name, "region": "here", "package": "x", "cut": [0, 0, 480, 480], "water": wet}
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
    maps = [{**m, "region": "here"} for m in maps]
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
    judge.basis["ffa100-360"] = {"games": 4}
    night = {row["setting"]: row for row in dashboard.settings_told(judge)}["ffa100-360"]
    assert (night["realms"], night["minutes"], night["games"], night.get("core_seconds")) == (99, 360, 4, None), "the nightly games are listed, their cost is not known here"
    assert any("still a guess" in line for line in dashboard.limits(judge))
    assert "ffa20-90-wide" not in rows, "it has no maps here"
    judge.games = [{"stage": "ffa20", "purpose": "league", "water": True, "seats": ["a", "b"], "fitness": [0.3, 0.1]}]
    assert dashboard.by_kind(judge) == {"a": {"water-2": [1, 0.3, 1.5]}, "b": {"water-2": [1, 0.1, 0.5]}}


def test_every_eighth_series_has_any_setting(judge):
    judge.weigh()
    judge.basis = {kind: {"games": 9} for kind in pick.SETTINGS}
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


def test_a_map_must_carry_heights_and_may_be_flat(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "MAPS", tmp_path / "maps")
    store.write(tmp_path / "maps" / "flat.json", {"environment": {"elevation": {"levels": [1]}}})
    store.write(tmp_path / "maps" / "bare.json", {"environment": {}})
    arenas = [{"name": name, "package": name, "cut": [0, 0, 480, 480]} for name in ("flat", "bare", "gone")]
    store.write(tmp_path / "arenas.json", {"ffa20": arenas})
    assert games.maps() == {"ffa20": arenas[:1]}
    store.write(tmp_path / "series.json", [{"id": n, "arena": a} for n, a in enumerate(arenas)])
    assert [s["arena"]["name"] for s in league.League.open_series(None)] == ["flat"]


def test_land_and_water_alternate_in_each_region_on_its_own():
    maps = [{"name": f"{r} {k}", "region": r, "water": k == "sea"} for r in "ab" for k in ("sea", "land")]
    for cycle in range(4):
        drawn = [pick.in_turn(maps, turn) for turn in (2 * cycle, 2 * cycle + 1)]
        assert sum(a["water"] for a in drawn) == 1, "not every region on water at once"
    for name in "ab":
        wet = [a["water"] for t in range(8) if (a := pick.in_turn(maps, t))["region"] == name]
        assert wet in ([True, False] * 2, [False, True] * 2)


def test_a_broken_list_of_maps_keeps_the_last_good_one(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "MAPS", tmp_path / "maps")
    store.write(tmp_path / "maps" / "flat.json", {"environment": {"elevation": {"levels": [1]}}})
    arena = {"name": "flat", "package": "flat", "cut": [0, 0, 480, 480]}
    good = {"duel": [arena], "ffa20": [arena]}
    store.write(tmp_path / "arenas.json", good)
    assert games.reloaded({}) == (good, None)
    bad = ({"name": "x", "cut": arena["cut"]}, {**arena, "cut": "abcd"}, {**arena, "cut": [None] * 4}, {"name": "x"})
    broken = ['{"ffa20": [', "{}", "[1]", json.dumps({"ffa20": [arena]}), json.dumps({**good, "duel": []})]
    for text in broken + [json.dumps({**good, "ffa20": [arena, one]}) for one in bad]:
        (tmp_path / "arenas.json").write_text(text)
        lists, warning = games.reloaded(good)
        assert lists == good and "last good list" in warning, text
    assert "no list is loaded" in games.reloaded({})[1]


def test_a_broken_list_of_maps_is_said_once_and_again_after_a_repair(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "MAPS", tmp_path / "maps")
    store.write(tmp_path / "maps" / "flat.json", {"environment": {"elevation": {"levels": [1]}}})
    arena = {"name": "flat", "package": "flat", "cut": [0, 0, 480, 480]}
    good = {"duel": [arena], "ffa20": [arena]}
    said = []
    runner = SimpleNamespace(league=SimpleNamespace(arenas={"duel": [{"name": "unchecked"}]}), note=said.append)
    assert games.reload(runner) and not said, "no file, nothing to say"
    seen = []
    for text in ("{", "{", json.dumps(good), "{", "{", json.dumps(good), "{"):
        (tmp_path / "arenas.json").write_text(text)
        seen.append((games.reload(runner), runner.league.arenas, len(said)))
    assert seen[:2] == [(False, {}, 1)] * 2, "a restart on a broken file plays nothing"
    assert seen[2:] == [(True, good, 1), (True, good, 2), (True, good, 2), (True, good, 2), (True, good, 3)]


def test_every_region_is_drawn_once_before_any_comes_again():
    maps = [{"name": f"r{i}", "region": f"r{i}"} for i in range(9)] + [{"name": f"home {i}", "region": "home"} for i in range(5)]
    drawn = [pick.region(pick.in_turn(maps, turn)) for turn in range(200)]
    assert all(sorted(drawn[at : at + 10]) == sorted({*drawn}) for at in range(0, 200, 10))
    assert all(len({*drawn[at : at + 4]}) == 4 for at in range(197)), "none of the last three comes again"
    assert len({pick.in_turn(maps, turn)["name"] for turn in range(200) if drawn[turn] == "home"}) == 5


def line(players, ends, ticks, winners=()):
    """A result as the engine writes it, for the realms `players`, each with that many Villagers at the end."""
    rows = [{"features": {"military": 0}, "census": {"Villager": n}, "alive": n > 0} for n in ends]
    return {"seats": len(players), "programs": {"seats": [{"player": p} for p in players]},
            "result": {"ended_at_tick": ticks, "winners": list(winners), "series": [{"tick": ticks, "seats": rows}],
                       "elimination_order": [{"player": p, "tick": ticks - 10} for p, n in zip(players, ends) if not n]}}


def test_a_realm_of_a_game_that_goes_on_is_not_its_seat():
    left = line([3, 7, 12], [30, 0, 10], 60000)
    assert games.places(left) == [1, 3, 1]
    assert games.fitness(left)[1] == 0 and games.fitness(left)[0] > games.fitness(left)[2] > 0
    assert games.places(line([3, 7, 12], [0, 30, 0], 60000, winners=[7])) == [2, 1, 2]


def test_a_game_that_goes_on_is_written_down_with_the_numbers_of_its_realms(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ENGINE", tmp_path)
    store.write(tmp_path / "engine.json", {"commit": "a" * 40})
    left = line([3, 7, 12], [30, 0, 10], 90000)  # from minute 90 to 150: not one sample of its first 45 minutes
    for row in left["result"]["series"][0]["seats"]:
        row |= {"closeness": 0.5, "features": {"military": 0, "age": 2, "kills": 1, "losses": 0}}
    for seat in left["programs"]["seats"]:
        seat |= {"cpu_micros": 900, "decisions": 3}
    left["programs"] |= {"waste": [], "civilisations": []}
    arena = {"name": "m", "package": "x", "cut": [0, 0, 480, 480], "save": {"file": "s1.end", "minute": 90, "realms": 3}}
    spec = {"id": "s2-00", "round": 3, "stage": "ffa20", "arena": arena, "seed": 1, "seats": ["a", "b", "c"], "minutes": 60}
    left["realm_names"] = {"7": "İzmir", "12": "Bursa", "3": "Ankara"}
    row = games.summary(spec, left, 5, "")
    assert dashboard.game_row(row)["engine"] == "a" * 40
    assert dashboard.game_row(row)["realms"] == ["Ankara", "İzmir", "Bursa"]
    assert (row["game_minutes"], row["from_minute"], row["players"]) == (60, 90, [3, 7, 12])
    assert set(row["styles"][0]) == style.NAMES and not style.whole(row), "it is measured, and no AI is compared by it"
    assert [games.realm(row, seat) for seat in range(3)] == [3, 7, 12]
    begun = games.summary({**spec, "arena": {"name": "m"}}, left, 5, "")
    assert "players" not in begun and games.realm(begun, 2) == 2


def test_games_go_on_from_the_ends_of_others(judge, tmp_path):
    def end(name, left, minute=90, stage="ffa20"):
        folder = tmp_path / "run"
        folder.mkdir(exist_ok=True)
        (folder / "end").write_text(name)
        store.write(folder / "end.json", {"tick": minute * 600, "seats": list(range(left))})
        arena = {"name": f"map of {name}", "package": "x", "cut": [0, 0, 480, 480], "water": True}
        games.keep_end({"id": name, "stage": stage, "arena": arena}, line([0], [1], 1), folder)

    end("s0001-00", 5)
    assert games.ends("ffa20") == [], "too few realms are left"
    end("s0001-01", 11)
    judge.next_game([])
    known = {kind: {"games": 9} for kind in pick.SETTINGS if kind != "ffa20-60-save"}
    chance = random.Random(1)
    assert pick.next_setting(judge.gains, known, set(pick.SETTINGS), chance, 1) == "ffa20-60-save", "each kind is played once before it is judged"
    judge.setting = lambda number, big: ("ffa20-60-save", games.ends("ffa20"))
    store.write(store.ROOT / "series.json", [])
    judge.basis[pick.BIGGEST]["games"] = pick.KNOWN
    spec = judge.next_game([])
    assert spec["arena"]["save"] == {"file": "s0001-01.end", "minute": 90, "realms": 11} and len(spec["seats"]) == 11
    assert pick.setting({"stage": "ffa20", "game_minutes": 60, "from_minute": 90}) == "ffa20-60-save"
    assert pick.setting({"stage": "ffa20", "game_minutes": 60}) == "ffa20-60"
    for n in range(2, 20):
        end(f"s{n:04}-00", 12)
    kept = [e["save"]["file"] for e in games.ends("ffa20")]
    assert len(kept) == games.ENDS + 1 and "s0001-01.end" in kept, "a series still plays on the oldest"
    assert all((games.ends_kept() / file).exists() for file in kept)
    assert [s["arena"]["save"]["file"] for s in judge.open_series()] == ["s0001-01.end"]
    store.write(store.ENGINE / "engine.json", {"commit": "another engine"})
    assert judge.open_series() == [], "only the engine that wrote an end goes on from it: the series is over, nobody is blamed"


def test_a_game_that_goes_on_takes_the_catalogue_its_end_names(judge, tmp_path, monkeypatch):
    started = []
    for name in ("RUN", "MAPS", "EVENTS"):
        monkeypatch.setattr(store, name, tmp_path / name.lower())
    monkeypatch.setattr(games, "CIVILISATIONS", tmp_path / "civilisations.json")
    monkeypatch.setattr(games, "seat", lambda one: {})
    monkeypatch.setattr(games.subprocess, "Popen", lambda command, **_: started.append(command))

    def play(name, arena, purpose="league"):
        spec = {"id": name, "stage": "ffa20", "arena": arena, "seed": 1, "seats": ["a", "b"], "purpose": purpose}
        games.Game(spec, judge.cards)
        folder = store.RUN / name
        (folder / "end").write_text(name)
        store.write(folder / "end.json", {"tick": 600, "seats": list(range(11))})
        games.keep_end(spec, line([0], [1], 1), folder)
        return games.ends("ffa20")[-1], "--civilisations" in started[-1]

    arena = {"name": "m", "package": "x", "cut": [0, 0, 480, 480]}
    general, _ = play("s0001-00", arena, "practice")  # a counted game is never played without the file
    games.CIVILISATIONS.write_text("{}")
    assert not play("s0002-00", general)[1], "an end without civilisations takes no catalogue"
    named, given = play("s0003-00", arena)
    assert given
    again, given = play("s0004-00", named)
    assert given and again["save"]["civilisations"], "and so does the end of the game that went on"


def test_a_setting_with_more_room_has_its_own_maps_and_its_own_numbers(judge):
    judge.weigh()
    assert "ffa20-90-wide" not in {judge.setting(n, True)[0] for n in range(1, 40)}, "it has no maps yet"
    judge.arenas["ffa20-wide"] = [{"name": "Wide Valley", "package": "x", "cut": [0, 0, 960, 960], "wide": True}]
    judge.basis = {kind: {"games": 9} for kind in pick.SETTINGS if kind != "ffa20-90-wide"}
    assert judge.setting(1, True) == ("ffa20-90-wide", judge.arenas["ffa20-wide"])
    judge.setting = lambda number, big: ("ffa20-90-wide", judge.arenas["ffa20-wide"])
    judge.weigh()
    judge.basis[pick.BIGGEST]["games"] = pick.KNOWN
    spec = judge.next_game([])
    assert (spec["stage"], spec["minutes"], spec["arena"]["name"], len(spec["seats"])) == ("ffa20", 90, "Wide Valley", 20)
    assert pick.setting({"stage": "ffa20", "planned": 90, "wide": True}) == "ffa20-90-wide"
    assert pick.setting({"stage": "ffa20", "planned": 90, "wide": False}) == "ffa20-90"
    assert [pick.pool(kind) for kind in ("ffa20-90-wide", "ffa50-60-save", "ffa20-90")] == ["ffa20-wide", "ffa50-save", "ffa20"]


def test_relatives_that_were_allied_do_not_count_in_that_game_and_the_others_do(judge):
    seats, fitness = [*"abcdef", "reference"], [0.9, 0.9, 0.3, 0.2, 0.2, 0.2, 0.1]
    game = {"stage": "ffa20", "series": "s1", "arena": "x", "seats": seats, "fitness": fitness, "pacts": ["a", "b"]}
    masked, plain = rating.counted([game, {**game, "pacts": []}, {**game, "no_pacts": True}])
    assert masked["seats"] == ["", "", *"cdef", "reference"] and plain["seats"] == seats, "a game without any pact counts for its final only"
    turned = {**game, "seats": [*seats[1:], seats[0]]}
    assert "" not in rating.starts(rating.counted([game, turned])) and "" not in rating.versus(rating.counted([game, turned]))
    estimate = pick.Estimate([{**masked, "game_minutes": 60}], [*seats, ""])
    judge.games = [{**game, "id": "s1-00", "purpose": "league", "places": [1] * 7, "ended": "time_limit", "cpu_us": [9] * 7, "styles": [{}] * 7, "game_minutes": 60, "wall_seconds": 9}]
    assert set(dashboard.by_kind(judge)) == {*"cdef", "reference"}
    assert estimate.mean[estimate.at["c"]] > estimate.mean[estimate.at["reference"]] and abs(estimate.mean[estimate.at["a"]]) < 1e-9, "nothing is known of an ally"


def test_a_family_goes_back_to_its_first_ancestors(judge):
    for name, parents in {"a": ["reference"], "b": ["a"], "c": ["d", "b"], "d": []}.items():
        judge.cards[name]["parents"] = parents
    assert [games.ancestors(judge.cards, name) for name in "abcd"] == [["a"], ["a"], ["d", "a"], ["d"]]
    assert games.ancestors(judge.cards, "reference") == ["reference"] and judge.family("c") == "d"


def test_a_game_has_two_seats_of_a_family_where_there_are_enough(judge):
    families = [[*"abcdef"][i % 6] for i in range(24)]
    names = [f"{family}{i}" for i, family in enumerate(families)]
    estimate = pick.Estimate([], [*names, "reference"])
    draws = estimate.draws(50)
    for count, most in ((8, 2), (20, 4)):  # six families fill the nineteen seats beside the old AI
        seats = pick.seats(estimate, names, draws, random.Random(3), count, ["reference"], family=lambda name: name[0])
        held = [seat[0] for seat in seats[1:]]
        assert len(seats) == count and max(map(held.count, held)) <= most


def test_the_page_says_who_may_ally_with_whom(judge):
    judge.weigh()
    assert any("not with one of their own family" in said for said in dashboard.limits(judge))
    store.set_control(pacts=0)
    assert any(said.startswith("Alliances rest") for said in dashboard.limits(judge))
    judge.dirty = True
    final = {"ais": [*"abc", "reference"], "since": store.now(), "series": [], "of_games": 8, "round": 1, "pacts": 0}
    store.write(store.ROOT / "final.json", final)
    assert judge.next_game([])["pacts"] == 0

"""The league's judgement: ratings, places, styles, trials and the source check."""

import gzip
import json
import random

import pytest

from league import authors, build, dashboard, games, league, rating, service, store, style


@pytest.fixture
def root(tmp_path, monkeypatch):
    for name in ("CANDIDATES", "WORK", "ENGINE", "MAPS", "GAMES", "RESULTS", "RUN"):
        monkeypatch.setattr(store, name, tmp_path / name.lower())
    monkeypatch.setattr(store, "ROOT", tmp_path)
    arena = {"name": "Po Valley", "package": "x", "cut": [0, 0, 160, 160]}
    store.write(tmp_path / "arenas.json", {k: [arena] for k in league.SHARES})
    return tmp_path


def game(seats, places, stage="duel", **more):
    calm = dict.fromkeys(style.measure([minute(0)], 0, 10), 0.0)
    return {
        "id": f"g{random.random()}", "seats": seats, "places": places, "stage": stage, "purpose": "league",
        "round": 1, "arena": "Po Valley", "finished_at": "2026-12-22T00:00:00Z", "game_minutes": 30,
        "ended": "won", "failed": [], "cpu_us": [100] * len(seats), "wall_seconds": 10,
        "score": [0.5] * len(seats), "kills": [0] * len(seats), "lost": [0] * len(seats),
        "styles": [calm] * len(seats), **more,
    }


def minute(number, **census):
    features = {"age": 0, "kills": 0, "losses": 0}
    return {"tick": number * 600, "seats": [{"census": census, "features": features}]}


def card(name, created="1", **more):
    return {
        "id": name, "name": name, "idea": "", "family": name, "kind": "scratch", "parents": [],
        "author": {"cli": "claude", "model": "m", "effort": "low"}, "round": 1, "created": created, "state": "active", "style_games": 9,
        "why": "", **more,
    }


def test_the_better_ai_gets_the_better_rating_from_duels_and_large_games():
    duels = [game(["a", "reference"], [1, 2]) for _ in range(9)] + [game(["a", "reference"], [2, 1])]
    large = [game(["a", "b", "c", "reference"], [1, 4, 3, 2], "ffa4") for _ in range(6)]
    points = rating.rate(duels + large)
    assert points["reference"][0] == 1500
    assert points["a"][0] > 1650 > 1500 > points["c"][0] > points["b"][0]
    assert points["b"][1] > points["reference"][1], "fewer games leave more doubt"


def test_equal_play_is_equal_rating_and_ties_count_half():
    points = rating.rate([game(["a", "reference"], [1, 1]) for _ in range(20)])
    assert abs(points["a"][0] - 1500) < 1
    # The same AI on several seats of a game says nothing about itself.
    assert rating.pairs([game(["a", "a"], [1, 2])]) == {}


def line(falls, forfeits=(), winners=(), seats=4, end=900):
    return {
        "seats": seats,
        "programs": {"seats": [{"forfeit": [dict(forfeits)[i], "ended"]} if i in dict(forfeits) else {} for i in range(seats)]},
        "result": {
            "elimination_order": [{"player": p, "tick": t} for p, t in falls],
            "winners": list(winners), "ended_at_tick": end,
        },
    }


def test_places_follow_how_long_a_realm_lasted():
    assert games.places(line([(2, 300), (0, 600)])) == [3, 1, 4, 1], "survivors at the limit are tied"
    assert games.places(line([(2, 300)], forfeits=[(1, 100)])) == [1, 4, 3, 1], "a failed program is out"
    assert games.places(line([], winners=[3])) == [2, 2, 2, 1], "a relic victory beats the living"


def test_a_copy_is_the_same_style_and_a_different_plan_is_not():
    rush = [minute(m, Villager=8, Barracks=2, Militia=5 + m) for m in range(3, 30)]
    boom = [minute(m, Villager=20 + 3 * m, TownCenter=3, Steward=2, Market=1) for m in range(3, 30)]
    first, second = style.measure(rush, 0, 10), style.measure(boom, 0, 10)
    assert style.distance(first, style.measure(rush, 0, 10)) == 0
    assert style.distance(first, second) > 2 * style.NEAR


def test_a_new_style_survives_while_weak_and_a_copy_must_clearly_win():
    rush = style.measure([minute(m, Barracks=2, Militia=5 + m) for m in range(3, 30)], 0, 10)
    boom = style.measure([minute(m, Villager=90, TownCenter=3, Steward=2) for m in range(3, 30)], 0, 10)
    pool = [card("rush", "1", style=rush), card("copy", "2", style=rush), card("boom", "3", style=boom)]
    kept, dropped = style.keep(pool, {"rush": (1600, 50), "copy": (1640, 50), "boom": (1200, 50)}, 5)
    assert kept == {"rush", "boom"} and dropped == {"copy": "rush"}
    kept, dropped = style.keep(pool, {"rush": (1600, 50), "copy": (1700, 50), "boom": (1200, 50)}, 5)
    assert kept == {"copy", "boom"} and dropped == {"rush": "copy"}


def test_two_losses_to_the_example_end_a_trial_early(root):
    judge = league.League()
    judge.cards["weak"] = card("weak", state="trial")
    for expected in ("example", "example"):
        spec = judge.next_trial([])
        assert set(spec["seats"]) == {"weak", expected}
        seats = spec["seats"]
        judge.add({**game(seats, [2 if s == "weak" else 1 for s in seats]), "purpose": "trial"})
        judge.refresh()
    assert judge.cards["weak"]["state"] == "dropped"
    assert judge.next_trial([]) is None


def test_league_games_fill_their_seats_and_the_page_gets_each_line_once(root):
    judge = league.League()
    for name in "abcde":
        judge.cards[name] = card(name)
    spec = judge.next_game([], {"duel": 900, "ffa4": 900, "ffa8": 900})
    assert spec["stage"] == "ffa20" and len(spec["seats"]) == 20
    assert set("abcde") <= set(spec["seats"])
    judge.add(game(["a", "b"], [1, 2]))
    judge.refresh()
    first = game(["a", "reference"], [1, 2])
    judge.add(first)
    assert first["notable"] == "a beats today's AI for the first time"
    judge.add({**game(["a", "reference"], [1, 2]), "id": "again"})
    assert "notable" not in judge.games[-1]
    judge.refresh()
    page = dashboard.Report()
    page.update(judge)
    page.update(judge)
    assert len(store.lines(root / "results" / "games.jsonl")) == len({g["id"] for g in judge.games})
    assert dashboard.Report().games == page.games
    rows = store.read(root / "results" / "ratings.json")["rows"]
    assert {row["id"] for row in rows} >= {"a", "b"}
    assert store.read(root / "results" / "candidates" / "a" / "candidate.json")["state"] in ("active", "champion")


def test_the_source_check_names_what_an_ai_may_not_use(tmp_path):
    source = tmp_path / "ai.rs"
    source.write_text("// std::fs is not used\npub fn new() {}")
    assert build.problems(tmp_path) is None
    before = build.digest(tmp_path)
    source.write_text("// another comment\npub  fn new() {}")
    assert build.digest(tmp_path) == before
    source.write_text("use std::fs;")
    assert "files" in build.problems(tmp_path)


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


def test_an_error_in_one_step_ends_nothing(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(service.time, "sleep", lambda seconds: None)
    broken = service.Service.__new__(service.Service)
    broken.step = lambda: 1 // 0
    assert broken.go() is True
    assert "ZeroDivisionError" in (tmp_path / "log.txt").read_text()


def test_grouped_imports_are_found_too(tmp_path):
    (tmp_path / "ai.rs").write_text("use std::{collections::BTreeMap, time::Instant};")
    assert "clocks" in build.problems(tmp_path)
    (tmp_path / "ai.rs").write_text("use std::{cmp::Ordering, collections::BTreeMap};\nlet time = 1;")
    assert build.problems(tmp_path) is None


def test_an_author_cannot_change_its_tool(tmp_path):
    allowed = authors.command(authors.MODELS[0], tmp_path)
    allowed = allowed[allowed.index("--allowedTools") + 1]
    assert f"Bash({authors.TOOL}:*)" in allowed and "./tool" not in allowed
    assert tmp_path not in authors.TOOL.parents


def test_an_ai_whose_trials_never_end_is_out(root):
    store.save(card("slow", state="trial"))
    judge = league.League()
    for _ in range(2):
        judge.broke({"seats": ["slow", "example"]}, "it took too long")
    assert judge.cards["slow"]["state"] == "failed"


def test_an_ai_without_a_program_never_plays_as_another(root):
    with pytest.raises(FileNotFoundError):
        games.seat(card("example"))


def test_an_author_waits_for_a_free_place(root):
    busy = service.Service.__new__(service.Service)
    busy.league, busy.games, busy.builds, busy.workers = league.League(), [], [], 0
    author = type("Author", (), {"job": {"id": "new", "plays": 3}, "plays": 0})()
    busy.ready(author, ["play"], None)
    assert author.serving == "waiting" and author.plays == 0 and not busy.games


def test_a_brief_whose_subscription_was_out_comes_again(root):
    judge = league.League()
    first, _ = judge.next_job(authors.MODELS, authors.NUMBERS_MODEL, ["claude", "codex"])
    judge.postpone(first)
    other, _ = judge.next_job(authors.MODELS, authors.NUMBERS_MODEL, ["codex"])
    assert other["model"]["cli"] == "codex" and other["id"] != first["id"]
    again, _ = judge.next_job(authors.MODELS, authors.NUMBERS_MODEL, ["claude", "codex"])
    assert again == first


def test_the_machine_is_free_only_after_five_minutes_without_a_game_server(root, monkeypatch):
    clock, server = [1000.0], [False]
    monkeypatch.setattr(service.time, "time", lambda: clock[0])
    monkeypatch.setattr(service, "guest", lambda: server[0])
    idle = service.Service.__new__(service.Service)
    idle.guest, idle.workers, idle.seen, idle.looked, idle.games = True, 0, clock[0], 0.0, []
    settings = {"workers": 8, "beside": 0}

    def after(seconds):
        clock[0] += seconds
        idle.width(settings)
        return idle.workers

    assert after(100) == 0 and after(250) == 8
    server[0] = True
    assert after(10) == 0
    server[0] = False  # it restarts, or loads a save
    assert after(60) == 0 and after(300) == 8


def test_beside_a_game_server_not_even_the_example_is_built(root):
    still = service.Service.__new__(service.Service)
    still.league, still.games, still.builds, still.workers, still.guest = league.League(), [], [], 0, True
    assert still.basics() is False and not still.builds

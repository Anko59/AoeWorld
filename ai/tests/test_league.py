"""The league's judgement: ratings, places, styles, trials and the source check."""
import gzip
import json
import random
import time

import pytest
from league import build, dashboard, games, league, mutators, rating, service, store, style


@pytest.fixture
def root(tmp_path, monkeypatch):
    for name in ("CANDIDATES", "WORK", "ENGINE", "MAPS", "GAMES", "RESULTS", "RUN"):
        monkeypatch.setattr(store, name, tmp_path / name.lower())
    monkeypatch.setattr(store, "ROOT", tmp_path)
    arena = {"name": "Po Valley", "package": "x", "cut": [0, 0, 160, 160]}
    store.write(tmp_path / "arenas.json", {k: [arena] for k in games.STAGES})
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


def test_one_duel_shows_whether_a_program_works_and_losing_it_ends_nothing(root):
    judge = league.League()
    judge.cards["weak"], judge.cards["bad"] = card("weak", state="trial"), card("bad", "2", state="trial")
    spec = judge.next_trial([])
    assert set(spec["seats"]) == {"weak", "reference"}
    assert "bad" in judge.next_trial([spec])["seats"], "one at a time of each"
    judge.add({**game(["weak", "reference"], [2, 1]), "purpose": "trial"})
    for _ in range(2):
        judge.add({**game(["bad", "reference"], [2, 1]), "purpose": "trial", "failed": [{"seat": 0, "minute": 1, "reason": "panic"}]})
    judge.refresh()
    assert judge.cards["weak"]["state"] == "active" and judge.cards["bad"]["state"] == "failed"
    assert judge.next_trial([]) is None


def test_league_games_fill_their_seats_and_the_page_gets_each_line_once(root):
    judge = league.League()
    for name in "abcde":
        judge.cards[name] = card(name)
    spec = judge.next_game([])
    assert spec["stage"] == "ffa20" and len(spec["seats"]) == 20
    assert "reference" in spec["seats"] and spec["minutes"] == 90 and len(set(spec["seats"])) >= 4
    judge.add(game(["a", "b"], [1, 2], "ffa20"))
    judge.refresh()
    first = game(["a", "reference"], [1, 2])
    judge.add(first)
    assert first["notable"] == "a beats today's AI for the first time"
    judge.add(game(["a", "reference"], [1, 2]))
    assert "notable" not in judge.games[-1]
    judge.refresh()
    (page := dashboard.Report()).update(judge)
    page.update(judge)
    assert len(store.lines(root / "results" / "games.jsonl")) == len({g["id"] for g in judge.games})
    assert {row["id"] for row in store.read(root / "results" / "ratings.json")["rows"]} >= {"a", "b"}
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


def entry(name, cli="claude", **more):
    return {"name": name, "cli": cli, "model": "m", "effort": "low", "family": cli, "jobs": 9, "on": True, **more}


def test_a_mutator_cannot_change_its_tool(tmp_path):
    allowed = mutators.command(entry("Claude"), tmp_path)
    allowed = allowed[allowed.index("--allowedTools") + 1]
    assert f"Bash({mutators.TOOL}:*)" in allowed and "./tool" not in allowed
    assert tmp_path not in mutators.TOOL.parents


def test_an_ai_whose_trials_never_end_is_out(root):
    store.save(card("slow", state="trial"))
    judge = league.League()
    for _ in range(2):
        judge.broke({"seats": ["slow", "example"]}, "it took too long")
    assert judge.cards["slow"]["state"] == "failed"


def test_an_ai_without_a_program_never_plays_as_another(root):
    with pytest.raises(FileNotFoundError):
        games.seat(card("example"))


def test_a_mutator_waits_for_a_free_place(root, tmp_path):
    busy = service.Service.__new__(service.Service)
    busy.league, busy.games, busy.builds, busy.workers = league.League(), [], [], 0
    one = type("Mutator", (), {"job": {"id": "new", "plays": 3}, "plays": 0, "dir": tmp_path})()
    (tmp_path / "bot").touch()
    busy.ready(one, ["play"], None)
    assert one.serving == "waiting" and one.plays == 0 and not busy.games


def test_a_brief_whose_subscription_was_out_comes_again(root):
    judge, both = league.League(), [entry("Claude"), entry("Codex", "codex")]
    first, _ = judge.next_job(both, both)
    judge.postpone(first)
    left = [m for m in both if m["name"] != first["model"]["name"]]
    other, _ = judge.next_job(both, left)
    assert other["model"]["name"] != first["model"]["name"] and other["id"] != first["id"]
    assert judge.next_job(both, both)[0] == first


def test_a_round_gives_every_job_once_and_a_model_never_the_same_parent_twice(root):
    judge = league.League()
    for name in "abcde":
        judge.cards[name] = card(name)
    roster = [entry("Opus", jobs=16), entry("Codex", "codex", jobs=8), entry("Off", "pi", jobs=4, on=False)]
    jobs = [judge.next_job(roster, roster[:2])[0] for _ in range(24)]
    assert judge.next_job(roster, roster[:2])[0] is None
    kinds = [job["kind"] for job in jobs]
    assert [kinds.count(k) for k in ("improve", "combine", "scratch")] == [14, 5, 5]
    assert sum(job["model"]["name"] == "Opus" for job in jobs) == 16
    firsts = [job["parents"][0] for job in jobs if job["parents"] and job["model"]["name"] == "Codex"][:3]
    assert len(set(firsts)) == 3


def test_a_model_without_an_ai_has_a_trial_first_and_its_family_takes_over_when_it_fails(root):
    judge = league.League()
    roster = [entry("Opus", jobs=2), entry("Haiku", jobs=2, trial=True)]
    trial = judge.next_job(roster, roster)[0]
    assert trial["trial"] and trial["model"]["name"] == "Haiku" and trial["minutes"] == league.TRIAL_MINUTES
    assert judge.next_job(roster, roster)[0]["model"]["name"] == "Opus", "no job before the trial has ended"
    judge.cards[trial["id"]] = {**card(trial["id"]), "state": "trial"}
    assert judge.next_job(roster, roster)[0]["model"]["name"] == "Haiku"
    assert judge.trial_failed("Haiku"), "a second try"
    assert judge.next_job(roster, roster)[0]["id"] == trial["id"] + "_again"
    assert not judge.trial_failed("Haiku")
    rest = [judge.next_job(roster, roster)[0] for _ in range(3)]
    assert [job and job["model"]["name"] for job in rest] == ["Opus", "Opus", None]


def test_every_ai_plays_every_start_of_a_final_once(root):
    judge = league.League()
    for name in "abcd":
        judge.cards[name] = card(name)
    store.write(root / "final.json", {"ais": [*"abcd", "reference"], "since": ""})
    specs = []
    for _ in range(5):  # four and today's AI
        specs.append(judge.next_game(specs))
    assert len({(s["series"], s["seed"], s["arena"]["name"]) for s in specs}) == 1
    for seat in range(20):
        assert {s["seats"][seat] for s in specs} == {*"abcd", "reference"}
    judge.arenas["final"] = [{"name": "Unseen", "package": "y", "cut": [0, 0, 480, 480]}]
    assert judge.next_game(specs)["arena"]["name"] == "Unseen" != specs[0]["arena"]["name"], "the next series, on a map of its own"
    judge.broke(specs[2], "it took too long")
    judge.add({**game(specs[0]["seats"], [1] * 20, "ffa20"), "series": specs[0]["series"], "turn": 0})
    assert judge.next_game([])["turn"] == 1, "a game a pause ended is played again, a broken one is not"
    assert 2 in judge.open_series()[0]["broken"]


def test_ais_are_compared_from_the_same_start():
    rows = [
        {**game(["a", "b", "c"], [1, 2, 3], "ffa20"), "series": "s", "turn": 0},
        {**game(["b", "c", "a"], [3, 2, 1], "ffa20"), "series": "s", "turn": 1},
    ]
    told = rating.starts(rows)
    assert told["a"]["best"]["score"] == told["a"]["worst"]["score"] == 1.0 and told["a"]["starts"] == 2
    assert told["b"]["worst"]["score"] == 0.0 and told["b"]["best"]["score"] == 0.5
    assert told["a"]["lead"] == 1.0 and told["b"]["lead"] == -0.5


def test_only_the_large_games_make_the_ranking(root):
    judge = league.League()
    judge.cards["a"] = card("a")
    for _ in range(9):
        judge.add(game(["a", "reference"], [1, 2]))
    judge.refresh()
    assert "a" not in judge.ratings and judge.played("a") == 9


def test_a_mutator_that_costs_money_never_starts_without_a_cap(root):
    paid = entry("Paid", "pi", provider="openrouter")
    idle = service.Service.__new__(service.Service)
    idle.closed, idle.mutators = {}, []
    assert not idle.may_start(paid, {}) and not idle.may_start({**paid, "cap_usd": 0}, {})
    assert idle.may_start({**paid, "cap_usd": 5}, {"Paid": 4.0})
    assert not idle.may_start({**paid, "cap_usd": 5}, {"Paid": 4.9})
    assert idle.may_start(entry("Claude"), {})
    idle.mutators = [type("Mutator", (), {"job": {"model": paid}})()]
    assert not idle.may_start({**paid, "cap_usd": 5}, {}), "two would count on the same money"
    assert not idle.may_start(entry("Other", "pi", cap_usd=5), {}), "one of a family at a time"
    assert all(not m["on"] and not m["cap_usd"] for m in mutators.roster() if m["cli"] == "pi")


def test_only_the_owners_switch_lets_a_model_cost_money(root, tmp_path):
    ends = lambda *words: pytest.raises(SystemExit, mutators.allow, *words)
    assert ends("Opus 5.6 high", 1) and ends("DeepSeek", 4.5) and ends("DeepSeek", -1)
    mutators.allow("DeepSeek", 4)
    paid = {m["name"]: m for m in mutators.roster() if m["cli"] == "pi"}
    assert paid["DeepSeek"]["on"] and mutators.left(paid["DeepSeek"], {"DeepSeek": 1.5}) == 2.5
    assert not paid["Mistral"]["on"]
    one = mutators.Mutator.__new__(mutators.Mutator)
    one.job, one.dir, one.budget, one.kill = {"model": paid["DeepSeek"], "minutes": 9, "price": [0, 1, 0]}, tmp_path, 4.0, lambda: None
    one.process, one.started, one.waited = type("Process", (), {"poll": lambda self: None})(), time.time(), 0
    assert not one.done()
    mutators.allow("DeepSeek", 0)
    assert one.done() and not next(m for m in mutators.roster() if m["name"] == "DeepSeek")["on"]


def test_the_cap_ends_a_mutator_while_two_dear_answers_still_fit(tmp_path):
    one = mutators.Mutator.__new__(mutators.Mutator)
    one.job, one.dir, one.budget = {"model": entry("Paid", "pi"), "price": [0, 1, 0]}, tmp_path, 1.0
    out = tmp_path / "agent.out"
    out.write_text("")
    assert not one.near_cap()

    def said(*costs):
        usage = [{"type": "message_end", "message": {"usage": {"input": 5, "output": c}}} for c in costs]
        out.write_text("\n".join(map(json.dumps, usage)) + '\n{"type":"message_end","mess')

    said(0.1, 0.2)
    assert not one.near_cap() and one.usd() == pytest.approx(0.3) and one.tokens()["input"] == 10
    said(0.1, 0.2, 0.2, 0.2)
    assert one.near_cap() and one.usd() < 1.0
    one.process = type("Process", (), {"returncode": -9, "poll": lambda self: None})()
    one.started, one.checks, one.kill = time.time(), 0, lambda: None
    assert one.done() and not one.refused(), "our own limit is no refusal: its family goes on"


def test_only_the_provider_of_a_mutator_gets_its_key(monkeypatch):
    asked = []
    monkeypatch.setenv("OPENAI_API_KEY", "x")
    monkeypatch.setattr(mutators.subprocess, "run", lambda words, **_: asked.append(words) or type("R", (), {"returncode": 0, "stdout": "k\n"}))
    assert not any("KEY" in name for name in mutators.clean_environment(entry("Claude"))) and not asked
    paid = mutators.clean_environment(entry("Paid", "pi", provider="openrouter"))
    assert paid["OPENROUTER_API_KEY"] == "k" and "OPENAI_API_KEY" not in paid
    assert "k" not in mutators.command(entry("Paid", "pi", provider="openrouter"), "/x")


def test_what_one_mutator_writes_down_all_can_read(root, tmp_path):
    talk = service.Service.__new__(service.Service)
    talk.league, heard = league.League(), []
    one = type("Mutator", (), {"job": {"id": "m1", "plays": 0, "parents": []}, "plays": 0, "dir": tmp_path, "answer": lambda self, text: heard.append(text)})()
    talk.answer(one, ["note", "Farms on slopes\n# are refused"])
    talk.answer(one, ["notes"])
    assert "`m1`: Farms on slopes # are refused" in heard[-1]
    talk.answer(one, ["losses"])
    assert heard[-1] == "No lost game of that AI yet."


def test_a_check_says_first_whether_the_ai_is_ready():
    told = service.Service.__new__(service.Service)
    row = {"seats": ["reference", "m1"], "failed": [], "cpu_us": [100, 200], "orders": [9, 9]}
    assert "no orders" in told.verdict({**row, "orders": [9, 0]}, "m1", 40)
    assert told.verdict(row, "m1", 40).startswith("READY")
    assert "over 25 is out" in told.verdict({**row, "cpu_us": [100, 30_000]}, "m1", 40)
    assert told.verdict({**row, "failed": [{"seat": 1}]}, "m1", 40).startswith("NOT READY")
    assert told.verdict(None, "m1", 40).startswith("NOT READY")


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


def test_money_spent_before_a_crash_still_counts(root):
    home = store.WORK / "m1"
    home.mkdir(parents=True)
    store.write(home / "job.json", {"id": "m1", "model": entry("Paid", "pi"), "price": [0, 1, 0]})
    (home / "agent.out").write_text(json.dumps({"type": "message_end", "message": {"usage": {"output": 0.7}}}))
    again = service.Service.__new__(service.Service)
    again.league = league.League()
    again.adopt()
    again.adopt()
    assert again.league.spent() == {"Paid": pytest.approx(0.7)}


def test_a_new_ai_is_not_dropped_before_it_had_its_games():
    cards = [{**card(n), "style": None, "style_games": 0} for n in "abc"]
    ratings = {"a": (1600, 40.0), "b": (1450, 40.0), "c": (1400, 350.0)}
    assert style.keep(cards, ratings, 2)[0] == {"a", "c"}


def test_a_model_that_says_nothing_is_ended_and_its_brief_comes_again(tmp_path):
    one = mutators.Mutator.__new__(mutators.Mutator)
    one.job, one.dir, one.budget, one.checks = {"model": entry("Paid", "pi"), "price": [0, 1, 0]}, tmp_path, 1.0, 0
    one.started, one.waited, one.kill = time.time() - mutators.SILENT_SECONDS - 1, 0.0, lambda: None
    one.process = type("Process", (), {"returncode": -9, "poll": lambda self: None})()
    (tmp_path / "agent.out").write_text('{"type":"session","error":"bad sk-or-123 key"}\n')
    (tmp_path / "agent.err").write_text("")
    assert one.last_words() == '"bad (a key) key"'
    assert one.done() and one.refused()


def test_the_page_hears_of_limits_and_of_jobs_that_gave_no_ai(root):
    judge = league.League()
    said = " ".join(dashboard.limits(judge))
    assert "same civilization" in said and "20 realms" in said
    job = {"id": "j1", "title": "a brief", "model": entry("Opus")}
    store.write(store.ROOT / "jobs.json", {"again": [job]})
    store.write(store.WORK / "j2" / "job.json", {**job, "id": "j2", "ended": "failed its trial"})
    assert [row["why"][:7] for row in dashboard.postponed(judge)] == ["put off", "failed "]


def test_a_build_ended_from_outside_runs_again_and_is_no_fault_of_the_ai(root):
    one = build.Build.__new__(build.Build)
    one.home, one.target, one.late, one.name, one.kill = root, root / "bot", False, "aoe-league-a", lambda: None
    one.process = type("Process", (), {"returncode": 137})()
    (root / "log").write_text("   Compiling aoe-sdk v0.1.0\n")
    assert one.finish() == build.STOPPED
    (root / "log").write_text("   Compiling bot\nerror[E0308]: mismatched types\n")
    assert one.finish().startswith("error[E0308]")
    (root / "log").write_text("   Compiling aoe-sdk v0.1.0\n")
    work = service.Service.__new__(service.Service)
    work.league, work.games, work.mutators, one.done = league.League(), [], [], lambda: True
    work.league.cards["a"] = {**card("a"), "state": "building"}
    work.builds = [(one, lambda error: pytest.fail("told the AI"))]
    work.collect()
    assert work.league.cards["a"]["state"] == "new"


def test_a_game_stopped_from_outside_is_played_again_and_charged_to_nobody(root):
    game = games.Game.__new__(games.Game)
    game.spec, game.dir, game.kill = {"id": "s0000-00", "purpose": "league"}, root / "gone", lambda: None
    game.done, game.record = lambda: True, lambda: None
    game.process = type("Process", (), {"returncode": -15})()
    work = service.Service.__new__(service.Service)
    work.league, work.builds, work.mutators = league.League(), [], []
    work.league.broke = lambda *_: pytest.fail("charged")
    work.games = [(game, lambda *_: pytest.fail("told the AI"))]
    work.collect()
    assert work.games == [] and "played again" in (root / "log.txt").read_text()
    game.process.returncode = -9
    assert not game.interrupted()


def test_beside_a_game_server_league_games_freeze_and_go_on_later(monkeypatch):
    class Game:
        def __init__(self, purpose):
            self.spec, self.frozen = {"id": purpose, "purpose": purpose}, None
            self.freeze, self.thaw = lambda: setattr(self, "frozen", 1.0), lambda: setattr(self, "frozen", None)

    room, dropped = service.Service.__new__(service.Service), []
    one, two, check = Game("league"), Game("league"), Game("practice")
    room.games, room.drop = [(one, None), (check, None), (two, None)], dropped.append
    room.guest, room.seen, room.looked, room.note = False, 0.0, 0.0, lambda text: None
    server, free = [True], [9000]
    monkeypatch.setattr(service, "guest", lambda: server[0])
    monkeypatch.setattr(service, "free_memory", lambda: free[0])

    def later(seconds=0):
        room.looked, room.seen = 0.0, room.seen - seconds
        room.width({"workers": 3, "beside": 0})

    later()
    assert one.frozen and two.frozen and dropped == [check] and len(room.games) == 2
    free[0] = 2000  # the owner's game needs the memory
    later()
    assert dropped == [check, two] and [g for g, _ in room.games] == [one]
    free[0], server[0] = 9000, False
    later()
    assert one.frozen, "it may only restart"
    later(400)
    assert not one.frozen and dropped == [check, two]

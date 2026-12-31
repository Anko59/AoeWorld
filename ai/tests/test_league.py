"""The league's judgement: ratings, places, styles, trials and the source check."""
import gzip
import json
import random
import time

import pytest
from league import build, dashboard, games, league, rating, service, store, style
from league.authors import desk, mutators


@pytest.fixture
def root(tmp_path, monkeypatch):
    for name in ("CANDIDATES", "WORK", "ENGINE", "MAPS", "GAMES", "EVENTS", "RESULTS", "RUN"):
        monkeypatch.setattr(store, name, tmp_path / name.lower())
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(games, "has_heights", lambda arena: True)
    arena = {"name": "Po Valley", "package": "x", "cut": [0, 0, 160, 160]}
    store.write(tmp_path / "arenas.json", {k: [arena] for k in games.STAGES})
    return tmp_path


def game(seats, places, stage="duel", **more):
    calm = dict.fromkeys(style.measure([minute(0)], 0, 10), 0.0)
    return {
        "id": f"g{random.random()}", "seats": seats, "places": places, "stage": stage, "purpose": "league",
        "fitness": [float(p == 1) / places.count(1) ** 0.5 for p in places],
        "round": 1, "arena": "Po Valley", "finished_at": "2026-12-22T00:00:00Z", "game_minutes": 30,
        "ended": "won", "failed": [], "cpu_us": [100] * len(seats), "wall_seconds": 10,
        "score": [0.5] * len(seats), "kills": [0] * len(seats), "lost": [0] * len(seats),
        "styles": [calm] * len(seats), "civilisations": ["North"] * len(seats), **more,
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


def test_the_better_ai_gets_the_better_rating_and_todays_stays_at_1500(root):
    judge = league.League()
    judge.cards.update({name: card(name) for name in "abc"})
    for _ in range(9):
        judge.add(game(["a", "reference"], [1, 2]))
    for _ in range(6):
        judge.add(game(["b", "c", "reference", "b"], [1, 4, 3, 1], "ffa4"))
    judge.refresh()
    points = judge.ratings
    assert points["reference"] == (1500, 0)
    assert points["a"][0] > 1500 and points["b"][0] > points["c"][0]
    assert judge.rated("unknown")[0] == 1500 and points["a"][1] < judge.rated("unknown")[1], "games take doubt away"


def line(falls, forfeits=(), winners=(), seats=4, end=900):
    return {
        "seats": seats,
        "programs": {"seats": [{"player": i, **({"forfeit": [dict(forfeits)[i], "ended"]} if i in dict(forfeits) else {})} for i in range(seats)]},
        "result": {
            "elimination_order": [{"player": p, "tick": t} for p, t in falls],
            "winners": list(winners), "ended_at_tick": end,
        },
    }


def test_places_follow_how_long_a_realm_lasted():
    assert games.places(line([(2, 300), (0, 600)])) == [3, 1, 4, 1], "survivors at the limit are tied"
    assert games.places(line([(2, 300)], forfeits=[(1, 100)])) == [1, 4, 3, 1], "a failed program is out"
    assert games.places(line([], winners=[3])) == [2, 2, 2, 1], "a relic victory beats the living"


def lived(minutes, **more):
    """The fitness of a game whose realms held (soldiers, Villagers) at each of `minutes`, the last one at tick 900."""
    out = line(**{"falls": [], **more})
    row = lambda held: [{"alive": w + v > 0, "features": {"military": w}, "census": {"Villager": v}} for w, v in held]
    first = 900 - 100 * (len(minutes) - 1)
    out["result"]["series"] = [{"tick": first + 100 * i, "seats": row(held)} for i, held in enumerate(minutes)]
    return games.fitness(out)


def test_a_realm_that_fell_counts_by_how_strong_it_was_and_how_long():
    even, none = [(100, 0)] * 4, (0, 0)
    early = lived([even, [none] + [(100, 0)] * 3, *[[none] + [(100, 0)] * 3] * 8], falls=[(0, 100)])
    late = lived([*[even] * 9, [none] + [(100, 0)] * 3], falls=[(0, 900)])
    strong = lived([*[[(900, 0), *[(33, 0)] * 3]] * 9, [none] + [(100, 0)] * 3], falls=[(0, 900)])
    assert 0 < early[0] < late[0] < strong[0] < strong[1], "longer is better, stronger is better, and they still stand"
    assert early[0] == pytest.approx(0.5 * 0.5 / 10) and late[0] == pytest.approx(0.5 * 0.5 * 9 / 10)
    # A rush that holds half of all until the middle and dies, against one that grows and holds that much at the end.
    rush = lived([*[[(300, 0), *[(100, 0)] * 3]] * 5, *[[none, (300, 0), (100, 0), (100, 0)]] * 5], falls=[(0, 500)])
    assert rush[0] < rush[2] < rush[1]


def test_falling_never_pays_and_the_fallen_of_a_conquest_count_too():
    beaten = [[(900, 0), *[(33, 0)] * 3]] * 8
    stands = lived([*beaten, *[[(1, 0), *[(300, 0)] * 3]] * 2])
    falls = lived([*beaten, *[[(0, 0), *[(300, 0)] * 3]] * 2], falls=[(0, 800)])
    assert stands[0] >= falls[0] > 0.3, "what it held counts, whether its last Villager lives or not"
    won = lived([[(100, 0)] * 4, [(300, 0), (100, 0), (0, 0), (0, 0)], [(300, 0)] + [(0, 0)] * 3], falls=[(1, 850), (2, 750), (3, 750)], winners=[0])
    assert won[0] == 1 and won[1] > won[2] == won[3] > 0


def test_fitness_is_the_conquest_or_the_root_of_the_share_of_all_strength():
    def ended(held, **more):
        return lived([held], **more)

    held = [(900, 0), (0.1, 2), (3000, 0), (0, 0)]
    assert ended([(850, 1), (50, 1), (3000, 0), (0, 0)], falls=[(3, 300)]) == pytest.approx([0.4743, 0.1581, 0.866, 0])
    assert ended(held, falls=[(3, 300)], forfeits=[(2, 800)])[2] == 0, "a realm without its program is worth nothing"
    assert ended(held, falls=[(3, 300)], winners=[1])[1] == 1, "who has won has all, however small"
    assert ended(held, falls=[(3, 300), (1, 400), (2, 500)]) == [1, 0, 0, 0], "the last one standing too"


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
    spec = judge.next_game([], big=False)
    assert spec["stage"] == "ffa20" and len(spec["seats"]) == 20
    assert "reference" in spec["seats"] and spec["minutes"] in (60, 90, 150) and len(set(spec["seats"])) >= 4
    judge.add(game(["a", "b"], [1, 2], "ffa20"))
    judge.refresh()
    first = game(["a", "reference"], [1, 2])
    judge.add(first)
    assert first["notable"] == "a beats the old AI for the first time"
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
    assert "Bash" in allowed.split(",") and "Bash(" not in allowed and "./tool" not in allowed
    assert tmp_path not in mutators.box.PREFIX.parents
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


def test_the_jobs_never_end_and_follow_the_shares_without_assigning_parents(root):
    judge = league.League()
    for name in "abcde":
        judge.cards[name] = card(name)
    roster = [entry("Opus", jobs=2), entry("Codex", "codex", jobs=1), entry("Off", "pi", jobs=4, on=False)]
    jobs = [judge.next_job(roster, roster[:2])[0] for _ in range(48)]
    assert {job["kind"] for job in jobs} == {"open"}
    assert len({job["brief"] for job in jobs}) == 1
    assert sum(job["model"]["name"] == "Opus" for job in jobs) == 32
    assert all(job["parents"] == [] for job in jobs)
    assert len({job["id"] for job in jobs}) == 48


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
    assert [job["model"]["name"] for job in rest] == ["Opus"] * 3


def test_every_ai_plays_every_start_of_a_final_once(root):
    judge = league.League()
    for name in "abcd":
        judge.cards[name] = card(name)
    store.write(root / "final.json", {"ais": [*"abcd", "reference"], "series": [], "of_games": 75, "since": ""})
    specs = []
    for _ in range(5):  # four and the old AI
        specs.append(judge.next_game(specs + [{"purpose": "league", "series": "other"}] * 9))
    assert len({(s["series"], s["seed"], s["arena"]["name"]) for s in specs}) == 1
    for seat in range(20):
        assert {s["seats"][seat] for s in specs} == {*"abcd", "reference"}
    judge.arenas["final"] = [{"name": "Unseen", "package": "y", "cut": [0, 0, 480, 480]}]
    assert judge.next_game(specs + [{"purpose": "league", "series": "other"}] * 9)["arena"]["name"] == "Unseen", "the next series, on a map of its own"
    judge.broke(specs[2], "it took too long")
    judge.add({**game(specs[0]["seats"], [1] * 20, "ffa20"), "series": specs[0]["series"], "turn": 0})
    assert judge.next_game([{"purpose": "league", "series": "other"}])["turn"] == 1, "a game a pause ended is played again, a broken one is not"
    assert 2 in judge.open_series()[0]["broken"]


def test_ais_are_compared_from_the_same_start():
    rows = [
        {**game(["a", "b", "c"], [1, 2, 3], "ffa20"), "series": "s", "turn": 0},
        {**game(["b", "c", "a"], [3, 2, 1], "ffa20"), "series": "s", "turn": 1},
    ]
    told = rating.starts(rows)
    assert told["a"]["best"]["score"] == told["a"]["worst"]["score"] == 1.0 and told["a"]["starts"] == 2
    assert told["b"]["worst"]["score"] == 0.0 and told["b"]["best"]["score"] == 0.0
    assert told["a"]["lead"] == 1.0 and told["b"]["lead"] == -0.5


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
    assert not idle.may_start({**paid, "cap_usd": 5, "at_once": 5}, {}), "never two that cost money"
    idle.mutators = [type("Mutator", (), {"job": {"model": {"family": "claude"}}})()] * 4
    several = {**entry("Claude"), "family": "claude", "at_once": 5}
    assert idle.may_start(several, {}) and not idle.may_start({**several, "at_once": 1}, {})
    idle.mutators *= 2
    assert not idle.may_start(several, {})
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
    told = lambda row: desk.verdict(row, "m1", 40, 25_000)
    row = {"seats": ["reference", "m1"], "failed": [], "cpu_us": [100, 200], "orders": [9, 9]}
    assert "no orders" in told({**row, "orders": [9, 0]})
    assert told(row).startswith("READY")
    assert "over 25 is out" in told({**row, "cpu_us": [100, 30_000]})
    assert told({**row, "failed": [{"seat": 1}]}).startswith("NOT READY")
    assert told(None).startswith("NOT READY")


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
    store.write(store.checkpoint("m1"), {"id": "m1", "model": entry("Paid", "pi"), "price": [0, 1, 0]})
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
    store.write(store.checkpoint("j2"), {**job, "id": "j2", "ended": "failed its trial"})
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


def test_a_league_that_goes_on_shows_the_built_in_ais_as_they_are_called_now(root):
    store.save({**league.League().cards["reference"], "name": "Another name", "family": "another", "idea": "x", "style_games": 7})
    now = league.League().cards["reference"]
    assert (now["name"], now["family"], now["style_games"]) == ("The old AI", "old AI", 7)
    assert store.candidates()["reference"] == now, "what the page reads"


def test_notebook_excludes_central_notes_without_truncating_author_records(root):
    authored = "- 2026-12-24T11:00:00Z `r3_002`: " + "x" * 41000 + "\n"
    central = "- (the league) advice\n- 2026-12-26T20:49:47Z `league`: suggestion\n"
    path = root / "notebook.md"
    path.write_text(central + authored)
    assert league.League().notebook() == authored.replace("`r3_002`", "[engine 8da675b131ce+51c77dfd] `r3_002`")
    assert path.read_text() == central + authored

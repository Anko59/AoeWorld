"""A fork returns data for a game already chosen here. No score until its batch passes."""
import base64
import gzip
import json
from types import SimpleNamespace

import pytest
from league import games, pick, store
from league.guest.lending import intake, plan, worker


@pytest.fixture
def home(monkeypatch, tmp_path):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "GAMES", tmp_path / "games")
    monkeypatch.setattr(store, "ENGINE", tmp_path / "engine")
    store.GAMES.mkdir()
    store.write(tmp_path / "guests.json", ["Guest"])
    (tmp_path / "kit").mkdir()
    (tmp_path / "kit/engine.txt").write_text("0123456789abcdef")
    store.write(store.ENGINE / "engine.json", {"commit": "abc"})
    store.write(tmp_path / "kit/matched.json", plan.identity()[:2])
    monkeypatch.setattr(plan, "catalogue", lambda: "a" * 64)
    monkeypatch.setattr(intake, "played_with", lambda name: "a" * 64)  # test_ranked_civilisations reads the recording
    return tmp_path


def test_public_series_use_league_picker_without_finals_or_saves(home, monkeypatch):
    cards = {"reference": {"author": {}}, "one": {"author": {}}}
    league = SimpleNamespace(weigh=lambda: None, living=lambda: list(cards), cards=cards, basis={}, estimate=None,
                             games=[], draws=[], family=str, pools=[], arenas={"ffa20": [{"name": "public"}], "final": [{}]})
    monkeypatch.setattr(pick, "gains", lambda *args: {"ffa20-90": 1, "ffa20-60-save": 10})
    monkeypatch.setattr(pick, "seats", lambda *args: list(cards) * 10)
    public = plan.upcoming(league)
    assert len(public["games"]) == 50
    assert all(s["arena"]["name"] == "public" and s["minutes"] == 90 and s["record"] for s in public["games"].values())
    plan.publish(home, public, {"one"})
    assert not store.read(home / "upcoming.json")["games"]


def bundle(save="123-start", city="Diyarbakır"):
    def encoded(data):
        return base64.b64encode(data).decode()

    files = {"orders.jsonl": encoded(json.dumps({"header": {"save": save}}).encode()),
             save + ".json": encoded(json.dumps({"id": save, "civilisations": {"catalogue": "a" * 64, "seats": [[0, 1]]}}).encode()),
             save + ".save": encoded(b"snapshot")}
    seat = dict(player=0, orders=1, decisions=2, cpu_micros=3)
    programs = dict(seats=[seat], waste=[[0, 0, 0]], civilisations=["Northers"])
    line = dict(programs=programs, seats=1, result=dict(ended_at_tick=60, series=[dict(seats=[{}])]))
    line.update(realm_names={"0": city}, provinces=[dict(name="Malatya", area=12, at=dict(x=1, y=2))])
    return gzip.compress(json.dumps([line, files]).encode())


def test_guest_places_stay_outside_the_verified_result(home, monkeypatch):
    monkeypatch.setattr(games, "summary", lambda spec, line, *_: dict(realms=list(line["realm_names"].values())))
    spec = dict(seats=["ai"], minutes=1)
    line, row, _, _ = intake.unpack(bundle(), spec)
    assert row["realms"] == ["Diyarbakır"] and line["provinces"][0]["name"] == "Malatya"
    assert line["result"] == intake.unpack(bundle(city="London"), spec)[0]["result"]
    with pytest.raises(ValueError, match="invalid place name"):
        intake.unpack(bundle(city="London\nRome"), spec)


def test_no_branch_path_is_extracted(home):
    with pytest.raises(ValueError, match="unexpected recording"):
        intake.unpack(bundle("../123-start"), {})
    assert not (home / "123-start.save").exists()


def test_only_allowlisted_fork_and_locally_issued_blobs_are_read(home, monkeypatch):
    public = dict(batch="issued", engine=plan.identity()[0], games={"expected": dict(id="expected", seats=["ai"], minutes=1)})
    plan.publish(home, public, set())
    plan.remember(home)
    asked = []

    def api(path):
        asked.append(path)
        if path.endswith("AoeWorld-ais"):
            return dict(owner=dict(login="Guest"), parent=dict(full_name=worker.REPO))
        if "/trees/" in path:
            return dict(tree=[dict(path=name, mode="100644", sha=name, size=1) for name in ("extra", "expected")])
        return dict(content=base64.b64encode(bundle()).decode())

    monkeypatch.setattr(worker, "api", api)
    monkeypatch.setattr(games, "summary", lambda spec, *_: dict(id=spec["id"]))
    login, _, returned = intake.fetch(set())
    assert login == "Guest" and list(returned) == ["expected"]
    assert asked == ["repos/Guest/AoeWorld-ais" + suffix for suffix in ("", "/git/trees/lend-issued", "/git/blobs/expected")]
    asked.clear()
    assert intake.fetch({"expected"}) is None and not asked
    store.write(home / "guests.json", [])
    assert intake.fetch(set()) is None and not asked


@pytest.mark.parametrize("match", [True, False])
def test_one_random_replay_and_all_own_games_gate_the_whole_batch(home, monkeypatch, match):
    monkeypatch.setattr(games, "summary", lambda spec, *_: dict(id=spec["id"]))
    monkeypatch.setattr(intake.random.SystemRandom, "choice", lambda self, names: "0")
    cards = {"guest": {"author": {"by": "guest"}}, "other": {"author": {}}}
    returned = {str(i): (dict(id=str(i), seats=["guest" if i == 9 else "other"], minutes=1), bundle(), dict(id=str(i))) for i in range(10)}
    batch = intake.Batch("Guest", plan.identity(), returned, cards)
    assert batch.checks == {"0", "9"}
    accepted = []
    service = SimpleNamespace(league=SimpleNamespace(games=[], add=accepted.append), checking=batch, note=lambda text: None)
    line = intake.unpack(bundle(), returned["0"][0])[0]
    monkeypatch.setattr(games, "stored", lambda name: line if name == "0" or match else {"result": {}})
    for name in ("0", "9"):
        assert not accepted
        batch.finish(service, SimpleNamespace(spec=returned[name][0]), dict(id=name, failed=[]))
    assert service.checking is None
    if match:
        assert len(accepted) == 10 and (home / "recordings/abc/1/orders.jsonl").exists()
        assert intake.allowed() == ["Guest"]
    else:
        assert not accepted and not intake.allowed() and not list(store.GAMES.iterdir())


def test_no_guest_program_without_landlock(monkeypatch):
    from league.guest import serve

    monkeypatch.setattr(serve, "prepare", lambda: None)
    monkeypatch.setattr(serve, "confined", refuse)
    monkeypatch.setattr(worker, "queue", lambda: pytest.fail("read game before confinement"))
    with pytest.raises(SystemExit, match="Landlock"):
        worker.inside("x")


def refuse():
    raise SystemExit("Landlock unavailable")


def test_stopped_worker_never_starts_another_container(tmp_path, monkeypatch):
    import threading

    stopped = threading.Event()
    stopped.set()
    monkeypatch.setattr(worker.subprocess, "Popen", lambda *a: pytest.fail("started after stop"))
    assert worker.play((tmp_path, "slot"), "game", "engine", stopped, float("inf"), tmp_path / "civilisations.json") is None


def test_fork_branch_preserves_the_previous_tree_and_never_forces(monkeypatch):
    sent = []

    def api(path, body=None, method="POST"):
        if path == "user":
            return dict(login="Guest", id=42)
        if path.endswith("ref/heads/lend-a"):
            return dict(object=dict(sha="commit"))
        if path.endswith("trees/commit"):
            return dict(sha="tree", tree=[dict(path="first")])
        sent.append((path, body, method))
        return dict(sha="new", object=dict(sha="new"))

    monkeypatch.setattr(worker, "api", api)
    branch = worker.Branch("a")
    assert branch.done == {"first"}
    branch.send("second", b"report")
    assert sent[1][1]["base_tree"] == "tree" and sent[2][1]["parents"] == ["commit"]
    assert sent[-1] == ("repos/Guest/AoeWorld-ais/git/refs/heads/lend-a", dict(sha="new", force=False), "PATCH")


def test_lent_games_cannot_recalibrate_local_costs():
    from league import rating

    card = {}
    local, remote = {"cpu_us": [150]}, {"cpu_us": [9000], "remote": True}
    rating.thinking(card, [(remote, 0)], [(remote, 0), (local, 0)])
    assert card["weight"] == "quick"
    rows = [dict(stage="ffa20", planned=90, seats=[], remote=True, wall_seconds=0)] * 10
    assert pick.learned(rows)[0]["ffa20-90"] == pick.SETTINGS["ffa20-90"]


def test_broken_local_replay_is_not_requested_again(home, monkeypatch):
    name = "lend-issued-0-00"
    plan.publish(home, dict(batch="issued", engine=plan.identity()[0], games={name: dict(id=name, seats=["ai"])}), set())
    plan.remember(home)
    batch = intake.Batch("Guest", plan.identity(), {name: (dict(seats=["ai"]), None, None)}, {})
    service = SimpleNamespace(checking=batch, note=lambda _: None)
    batch.finish(service, SimpleNamespace(spec=dict(id=name)), None)
    monkeypatch.setattr(worker, "api", lambda *_: pytest.fail("fetched a broken game again"))
    assert service.checking is None and intake.allowed() == ["Guest"] and intake.fetch(set()) is None


def issued_games(home, count=50):
    batch = "a" * 16
    games = {}
    for i in range(count):
        name = f"lend-{batch}-3-{i:02}"
        games[name] = dict(id=name, round=plan.identity()[2], seats=["ai"] * 20, minutes=60, stage="ffa20", arena={}, public=True, final=False)
    return dict(batch=batch, engine=plan.identity()[0], games=games, revision=plan.identity()[1],
                identity=plan.identity(), pilot=False, lanes=6, commit="b" * 40)


def test_pilot_and_six_disjoint_lanes_reject_private_games(home):
    from league.guest.lending import ranked

    issued = issued_games(home)
    names = list(issued["games"])
    args = issued, issued["engine"], issued["batch"]
    assert ranked.assigned(*args, True, 0) == names[:2]
    assert sorted(n for i in range(6) for n in ranked.assigned(*args, False, i)) == names
    issued["games"][names[0]]["arena"]["save"] = {"file": "private"}
    with pytest.raises(ValueError):
        ranked.assigned(*args, False, 0)


def test_only_the_issued_main_dispatch_can_supply_an_artifact(home, monkeypatch):
    from league.guest.lending import hosted

    issued = issued_games(home)
    store.write(hosted.root() / "a.issued", issued)
    run = dict(head_sha=issued["commit"], head_branch="dev", event="workflow_dispatch", head_repository={"full_name": "Anko59/AoeWorld"},
               path=".github/workflows/ranked-games.yml", id=3, status="in_progress")
    queries = []
    bad = [dict(run, **change) for change in (dict(head_branch="main"), dict(head_sha="other"), dict(event="pull_request"),
                                              dict(path="other"), dict(head_repository={"full_name": "fork"}))]
    monkeypatch.setattr(worker, "api", lambda url: queries.append(url) or dict(workflow_runs=bad, artifacts=[]))
    assert hosted.fetch(set(), intake.unpack) == (False, None)
    assert len(queries) == 1
    bad.append(run)
    store.write(hosted.root() / "verified.json", plan.identity())
    assert hosted.fetch(set(), intake.unpack) == (True, None)
    assert queries[-1].endswith("/runs/3/artifacts?per_page=100&page=1")


def test_no_zip_paths_wrong_lane_or_half_pilot(home):
    import io
    import zipfile
    from league.guest.lending import hosted

    issued = issued_games(home)
    first, second = list(issued["games"])[:2]

    def read(names):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as archive:
            for name in names:
                archive.writestr(name, b"report")
        return hosted.read_group(data.getvalue(), issued, 0, set(), lambda data, spec: (None, spec, None, None))

    for name in ("../outside", second):
        with pytest.raises(ValueError):
            read([name])
    issued["pilot"] = True
    with pytest.raises(ValueError):
        read([first])
    assert list(read([first, second])) == [first, second]


@pytest.mark.parametrize("match", [True, False])
def test_hosted_replay_checks_one_game_without_blocking_a_guest(home, monkeypatch, match):
    from league.guest.lending import hosted

    issued = issued_games(home, 2)
    report = {"result": {"series": [1]}}
    monkeypatch.setattr(intake, "unpack", lambda *_: (report, {}, {}, "start"))
    monkeypatch.setattr(games, "stored", lambda _: report if match else {"result": {"series": [2]}})
    group = {n: (spec, b"report", dict(id=n)) for n, spec in issued["games"].items()}
    batch = intake.Batch(hosted.ORIGIN, plan.identity(), group, {}, 0)
    assert len(batch.checks) == 1
    accepted, said = [], []
    service = SimpleNamespace(league=SimpleNamespace(games=[], add=accepted.append), checking=batch, note=said.append)
    name = next(iter(batch.checks))
    monkeypatch.setattr(store, "RESULTS", home / "results")
    sample = dict(id=name, ticks=1234, rows={"size.units": 120})
    group[name][2].update(engine=issued["revision"], observation=sample, stages={6000: "bad"})
    batch.finish(service, SimpleNamespace(spec=group[name][0]), dict(id=name, failed=[]))
    assert store.lines(store.RESULTS / "observations.jsonl") == ([sample] if match else [])
    if match:
        checked = next(row for row in accepted if row["id"] == name)
        assert checked["engine"] == issued["revision"]
        assert not {"observation", "stages"}.intersection(checked)
    assert service.checking is None and intake.allowed() == ["Guest"]
    assert not (home / "lending/stopped.json").exists()
    assert len(accepted) == (2 if match else 0)
    assert hosted.proven() == match and ("BUG" in said[0]) != match


def test_a_proven_engine_counts_the_next_waves_without_a_replay(home, monkeypatch):
    from league.guest.lending import hosted

    (home / "lending").mkdir()
    issued = issued_games(home, 2)
    group = {n: (spec, None, dict(id=n)) for n, spec in issued["games"].items()}
    accepted, played = [], []
    service = SimpleNamespace(league=SimpleNamespace(games=[], add=accepted.append, cards={}), note=lambda _: None,
                              beside=lambda work, then: then(work[0](*work[1:])))
    waiting = [(issued, 1, group), (issued, 1, group), None]
    monkeypatch.setattr(hosted, "fetch", lambda *_: (False, waiting.pop(0)))
    intake.look(service)
    assert service.checking and not accepted, "the first group of an engine waits for its replay"
    service.checking = None
    store.write(hosted.root() / "verified.json", plan.identity())
    intake.look(service)
    assert service.checking and not accepted, "a paused league, or one short of memory, takes nothing in"
    service.start = lambda spec, _: played.append(spec["id"])
    assert intake.start(service, [], True) and played and not accepted, "an AI without a large game here is replayed once"
    service.league.games.append(dict(id="small", stage="ffa8", seats=["ai"] * 8))
    assert intake.start(service, [], True) and len(played) == 2, "a smaller game does not tell how much it thinks"
    service.league.games.append(dict(id="here", stage="ffa20", seats=["ai"] * 20))
    assert not intake.start(service, [dict(public=True)], True) and service.checking and not accepted, "a running replay keeps its group"
    intake.start(service, [], True)
    assert service.checking is None and [row["id"] for row in accepted] == list(group)
    assert not waiting, "the next look for a group follows at once"
    batch = next(iter(group)).split("-")[1]
    assert store.read(hosted.root() / f"{batch}.lane1")["accepted"] == list(group)


@pytest.mark.parametrize("proven", [True, False])
def test_a_replay_that_fails_holds_up_only_an_unproven_engine(home, proven):
    from league.guest.lending import hosted

    issued = issued_games(home, 2)
    group = {n: (spec, None, dict(id=n)) for n, spec in issued["games"].items()}
    batch, accepted = intake.Batch(hosted.ORIGIN, plan.identity(), group, {}, 3), []
    if proven:
        store.write(hosted.root() / "verified.json", plan.identity())
    service = SimpleNamespace(checking=batch, league=SimpleNamespace(games=[], add=accepted.append), note=lambda _: None)
    name = next(iter(group))
    batch.finish(service, SimpleNamespace(spec=group[name][0]), None)
    assert service.checking is None and len(accepted) == (2 if proven else 0)
    assert (hosted.root() / f"{name.split('-')[1]}.lane3").exists() == proven


def test_one_match_proves_the_engine_even_when_the_next_replay_fails(home, monkeypatch):
    from league.guest.lending import hosted

    issued, accepted = issued_games(home, 2), []
    report = {"result": {"series": [1]}}
    monkeypatch.setattr(intake, "unpack", lambda *_: (report, {}, {}, "start"))
    monkeypatch.setattr(games, "stored", lambda _: report)
    group = {n: (spec, None, dict(id=n)) for n, spec in issued["games"].items()}
    batch = intake.Batch(hosted.ORIGIN, plan.identity(), group, {}, 3)
    for seat, name in zip(("one", "two"), group):
        group[name][0]["seats"] = [seat]
    service = SimpleNamespace(checking=batch, league=SimpleNamespace(games=[], add=accepted.append), note=lambda _: None)
    first, second = sorted(group, key=lambda name: name not in batch.checks)
    batch.finish(service, SimpleNamespace(spec=group[first][0]), dict(id=first, failed=[]))
    assert hosted.proven() and service.checking and not accepted
    batch.finish(service, SimpleNamespace(spec=group[second][0]), None)
    assert service.checking is None and len(accepted) == 2


def test_every_ai_without_a_ranked_game_here_is_in_a_replay(home):
    seats = {"1": ["old", "new"], "2": ["old", "newer"], "3": ["old"], "4": ["old", "new"]}
    batch = intake.Batch("GitHub", plan.identity(), {n: (dict(seats=s, stage="ffa20"), None, {}) for n, s in seats.items()}, {}, 0)
    games_here = [dict(stage="ffa20", seats=["old"]), dict(stage="ffa20", seats=["new"], remote=True), dict(stage="ffa8", seats=["newer"])]
    new = batch.unmeasured(games_here)
    assert new == {"new", "newer"}
    tried = set()
    for _ in range(64):
        batch.cover(new)
        assert len(batch.checks) == 2 and "2" in batch.checks and "3" not in batch.checks
        tried |= batch.checks
    assert tried == {"1", "2", "4"}, "another game is tried when one cannot be replayed"
    batch.here = {"1", "2"}
    assert not batch.unmeasured(games_here)
    batch.here, batch.checks = set(), {"3"}
    service = SimpleNamespace(checking=batch, league=SimpleNamespace(games=games_here), start=lambda *_: None)
    assert intake.start(service, [], True) and batch.checks == {"3"}, "any game proves an engine first"
    store.write(intake.hosted.root() / "verified.json", plan.identity())
    assert intake.start(service, [], True) and len(batch.checks) == 2, "then its first group measures the new AIs"


@pytest.mark.parametrize("conclusion", ["success", "failure"])
def test_completed_runs_return_games_but_reserve_no_slots(home, monkeypatch, conclusion):
    from league.guest.lending import hosted

    issued = issued_games(home)
    store.write(hosted.root() / "a.issued", issued)
    store.write(hosted.root() / "verified.json", plan.identity())
    run = dict(head_sha=issued["commit"], head_branch="dev", event="workflow_dispatch", head_repository={"full_name": "Anko59/AoeWorld"},
               path=".github/workflows/ranked-games.yml", id=3, status="completed", conclusion=conclusion)
    monkeypatch.setattr(worker, "api", lambda url: dict(workflow_runs=[run], artifacts=[dict(name="ranked-0", expired=False)]))
    monkeypatch.setattr(hosted, "download", lambda *_: b"artifact")
    monkeypatch.setattr(hosted, "read_group", lambda *_: {"game": "returned"})
    busy, (_, lane, returned) = hosted.fetch(set(), intake.unpack)
    assert not busy and lane == 0 and returned == {"game": "returned"}


def test_actions_outage_keeps_guest_intake_without_starting_local_ranked_games(home, monkeypatch):
    from league.guest.lending import hosted

    def outage(*_):
        raise RuntimeError("HTTP 403")

    (home / "lending").mkdir()
    league = SimpleNamespace(games=[], cards={})
    service = SimpleNamespace(league=league, note=lambda _: None, ranked_until=float("inf"),
                              beside=lambda work, then: then(work[0](*work[1:])))
    monkeypatch.setattr(hosted, "fetch", outage)
    monkeypatch.setattr(intake, "fetch", lambda _: ("Guest", plan.identity(), {"one": ({"seats": []}, None, {})}))
    intake.look(service)
    assert service.checking.login == "Guest" and not hosted.local(service, [])


@pytest.mark.parametrize("until", [0, float("inf")])
def test_ranked_games_stay_on_github_even_without_an_active_runner(home, until):
    from league.guest.lending import hosted

    assert not hosted.local(SimpleNamespace(ranked_until=until), [])


@pytest.mark.parametrize("until", [0, float("inf")])
def test_running_final_only_uses_a_local_slot_when_due(home, monkeypatch, until):
    from league.guest.lending import hosted

    final = dict(series=["f"], since="yesterday", of_games=10)
    service = SimpleNamespace(league=SimpleNamespace(games=[], open_series=lambda: []), ranked_until=until)
    monkeypatch.setattr(hosted.finals, "running", lambda: final)
    monkeypatch.setattr(hosted.finals, "turns", lambda _: 2)
    assert hosted.local(service, [])
    played = [dict(purpose="league", series="f")]
    assert not hosted.local(service, played)
    # No local substitute for the ordinary game between two final games.
    service.league.games = [dict(played[0], finished_at="z")]
    assert not hosted.local(service, [])
    service.league.games.append(dict(purpose="league", series="github", finished_at="z"))
    assert hosted.local(service, [])


@pytest.mark.parametrize("busy, expected", [(0, 6), (4, 6), (5, 4), (7, 3), (9, 2), (10, 2), (18, 2), (19, 0), (20, 0)])
def test_shared_runner_capacity(monkeypatch, busy, expected):
    from league.guest.lending import capacity

    def api(path):
        if "/jobs?" in path:
            count = 1 if "-ais/" in path else busy - 1
            return dict(total_count=count, jobs=[dict(status="in_progress", runner_name="runner")] * count)
        runs = [dict(id=1)] if busy and "status=in_progress" in path else []
        return dict(total_count=len(runs), workflow_runs=runs)

    monkeypatch.setattr(worker, "api", api)
    assert capacity.ranked_allowance() == expected


@pytest.mark.parametrize("free, expected", [(2, 0), (10, 0), (11, 1)])
def test_captains_trial_still_reserves_ten_for_ci(monkeypatch, free, expected):
    from league.guest.lending import capacity

    monkeypatch.setattr(capacity, "free_runners", lambda: free)
    assert capacity.allowance() == expected


def test_a_pending_site_run_uses_no_runner(monkeypatch):
    from league.guest.lending import capacity

    def api(path):
        assert "/jobs?" not in path
        runs = [dict(id=2, path=".github/workflows/site.yml")] if "status=pending" in path else []
        return dict(total_count=len(runs), workflow_runs=runs)

    monkeypatch.setattr(worker, "api", api)
    assert capacity.ranked_allowance() == 6


@pytest.mark.parametrize("queued, expected", [(1, 6), (7, 2), (9, 2), (17, 2), (18, 0), (20, 0)])
def test_queued_jobs_share_capacity_with_running_jobs(monkeypatch, queued, expected):
    from league.guest.lending import capacity

    def api(path):
        if "/jobs?" in path:
            jobs = [dict(status="queued")] * queued if "-ais/" in path else [
                dict(status="in_progress"), dict(status="waiting"), dict(status="completed")]
            return dict(total_count=len(jobs), jobs=jobs)
        state = "queued" if "-ais/" in path else "in_progress"
        runs = [dict(id=1)] if f"status={state}" in path else []
        return dict(total_count=len(runs), workflow_runs=runs)

    monkeypatch.setattr(worker, "api", api)
    assert capacity.ranked_allowance() == expected


def test_collect_only_this_games_observation(home, monkeypatch):
    from league.guest.lending import ranked

    monkeypatch.chdir(home)
    source = home / ".work/observation.json"
    sample = dict(id="one", engine="abc", ticks=41)
    store.write(source, sample)
    ranked.collect(home, "two", "abc")
    ranked.collect(home, "one", "def")
    assert not (home / "observations").exists()
    ranked.collect(home, "one", "abc")
    assert store.read(home / "observations/one.json") == sample

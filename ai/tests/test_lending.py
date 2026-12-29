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
             save + ".json": encoded(json.dumps({"id": save}).encode()), save + ".save": encoded(b"snapshot")}
    seat = dict(player=0, orders=1, decisions=2, cpu_micros=3)
    programs = dict(seats=[seat], waste=[[0, 0, 0]], civilisations=[None])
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
    assert worker.play((tmp_path, "slot"), "game", "engine", stopped, float("inf")) is None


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
    assert card["weight"] == "light"
    rows = [dict(stage="ffa20", planned=90, seats=[], remote=True, wall_seconds=0)] * 10
    assert pick.learned(rows)[0]["ffa20-90"] == pick.SETTINGS["ffa20-90"]


def session(tmp_path, monkeypatch, count, cores=1):
    batch = "0123456789abcdef"
    names = [f"lend-{batch}-0-0{i}" for i in range(count)]
    monkeypatch.chdir(tmp_path)
    (tmp_path / "engine.txt").write_text(batch)
    monkeypatch.setattr(worker, "queue", lambda: dict(engine=batch, batch=batch, games={n: dict(id=n) for n in names}))
    monkeypatch.setattr(worker.sys, "argv", ["worker", "--cores", str(cores), "--hours", "1"])
    monkeypatch.setattr(worker.signal, "signal", lambda *_: None)
    monkeypatch.setattr(worker.random, "shuffle", lambda todo: todo.sort(reverse=True))
    return names


@pytest.mark.parametrize("failure", ["game", "upload"])
def test_one_failed_game_does_not_cancel_other_slots_or_the_queue(tmp_path, monkeypatch, failure):
    import threading

    names = session(tmp_path, monkeypatch, 3, cores=2)
    sent, last = [], threading.Event()

    def send(name, data):
        if name == names[0]:
            raise ValueError("Recording too large")
        sent.append(name)

    monkeypatch.setattr(worker, "Branch", lambda _: SimpleNamespace(done=set(), send=send))

    def play(slot, name, engine, stop, deadline):
        if name == names[0]:
            if failure == "game":
                raise RuntimeError("AI forfeited")
            return b"oversized"
        if name == names[2]:
            last.set()
        assert last.wait(5) and not stop.is_set()
        return b"game"

    monkeypatch.setattr(worker, "play", play)
    worker.main()
    assert sorted(sent) == names[1:]


def test_broken_local_replay_is_not_requested_again(home, monkeypatch):
    name = "lend-issued-0-00"
    plan.publish(home, dict(batch="issued", engine=plan.identity()[0], games={name: dict(id=name, seats=["ai"])}), set())
    plan.remember(home)
    batch = intake.Batch("Guest", plan.identity(), {name: (dict(seats=["ai"]), None, None)}, {})
    service = SimpleNamespace(checking=batch, note=lambda _: None)
    batch.finish(service, SimpleNamespace(spec=dict(id=name)), None)
    monkeypatch.setattr(worker, "api", lambda *_: pytest.fail("fetched a broken game again"))
    assert service.checking is None and intake.allowed() == ["Guest"] and intake.fetch(set()) is None


def test_upload_failures_skip_only_that_game_and_success_resets_the_streak(tmp_path, monkeypatch, capsys):
    names = session(tmp_path, monkeypatch, 6)
    attempts, sent, delays = [], [], []
    stop = SimpleNamespace(is_set=lambda: False, wait=delays.append, set=lambda: None)
    monkeypatch.setattr(worker, "threading", SimpleNamespace(Event=lambda: stop))

    def send(name, data):
        attempts.append(name)
        if name in (names[0], names[3]):
            raise ValueError("Recording too large")
        if name in (names[1], names[4]) or (name == names[2] and attempts.count(name) == 1):
            raise RuntimeError("network\noffline")
        sent.append(name)

    monkeypatch.setattr(worker, "Branch", lambda _: SimpleNamespace(done=set(), send=send))
    monkeypatch.setattr(worker, "play", lambda *_: b"game")
    worker.main()
    assert sent == [names[2], names[5]]
    assert delays == [1, 2, 1, 1, 2]
    assert [attempts.count(name) for name in names] == [1, 3, 2, 1, 3, 1]
    assert [line.split()[1] for line in capsys.readouterr().err.splitlines()] == [
        names[i] + ":" for i in (0, 1, 3, 4)
    ]


def test_unavailable_docker_stops_after_consecutive_failures(tmp_path, monkeypatch):
    names = session(tmp_path, monkeypatch, 10)
    played = []

    def fail(slot, name, *args):
        played.append(name)
        raise FileNotFoundError("docker")

    monkeypatch.setattr(worker, "Branch", lambda _: SimpleNamespace(done=set()))
    monkeypatch.setattr(worker, "play", fail)
    with pytest.raises(SystemExit, match="3 consecutive failures.*Docker"):
        worker.main()
    assert played == names[:3]


def test_retry_reconciles_an_upload_whose_reply_was_lost(monkeypatch):
    writes = []

    def api(path, body=None, method="POST"):
        if path == "user":
            return dict(login="Guest", id=42)
        if path.endswith("ref/heads/lend-a"):
            return dict(object=dict(sha="commit")) if writes else None
        if path.endswith("trees/commit"):
            return dict(sha="tree", tree=[dict(path="first")])
        if path.endswith("refs"):
            writes.append(body)
            raise worker.subprocess.TimeoutExpired("gh", 60)
        return dict(sha="commit")

    monkeypatch.setattr(worker, "api", api)
    branch = worker.Branch("a")
    stop = SimpleNamespace(is_set=lambda: False, wait=lambda _: False)
    assert worker.upload(branch, "first", b"report", stop, float("inf"))
    assert branch.done == {"first"} and len(writes) == 1


def test_retry_respects_stop_and_deadline():
    import threading

    calls = []
    stop = threading.Event()

    def send(name, data):
        calls.append(name)
        stop.set()
        raise RuntimeError("offline")

    branch = SimpleNamespace(send=send)
    assert not worker.upload(branch, "expired", b"data", stop, 0)
    assert not worker.upload(branch, "stopped", b"data", stop, float("inf"))
    assert calls == ["stopped"]


def issued_games(home, count=50):
    batch = "a" * 16
    games = {}
    for i in range(count):
        name = f"lend-{batch}-3-{i:02}"
        games[name] = dict(id=name, round=plan.identity()[2], seats=["ai"] * 20, minutes=60, stage="ffa20", arena={}, public=True, final=False)
    return dict(batch=batch, engine=plan.identity()[0], games=games, identity=plan.identity(), pilot=False, commit="b" * 40)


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


def test_dispatch_begins_with_a_pilot_and_checks_the_engine_again(home, monkeypatch):
    from league.guest.lending import hosted

    issued = issued_games(home)
    store.write(home / "ranked.json", issued)
    sent = []
    monkeypatch.setattr(hosted.subprocess, "run", lambda *a, **k: sent.append(json.loads(k["input"])) or SimpleNamespace(returncode=0))
    hosted.dispatch(home, issued["commit"])
    assert sent[-1] == dict(ref="main", inputs=dict(batch=issued["batch"], pilot=True))
    store.write(hosted.root() / "verified.json", plan.identity())
    hosted.dispatch(home, issued["commit"])
    assert not sent[-1]["inputs"]["pilot"]
    store.write(store.ENGINE / "engine.json", {"commit": "new"})
    assert not hosted.proven()


def test_only_the_issued_main_dispatch_can_supply_an_artifact(home, monkeypatch):
    from league.guest.lending import hosted

    issued = issued_games(home)
    store.write(hosted.root() / "a.issued", issued)
    run = dict(head_sha=issued["commit"], head_branch="main", event="workflow_dispatch", head_repository={"full_name": worker.REPO},
               path=".github/workflows/ranked.yml", id=3, status="in_progress")
    queries = []
    bad = [dict(run, **change) for change in (dict(head_branch="dev"), dict(head_sha="other"), dict(event="pull_request"),
                                              dict(path="other"), dict(head_repository={"full_name": "fork"}))]
    monkeypatch.setattr(worker, "api", lambda url: queries.append(url) or dict(workflow_runs=bad, artifacts=[]))
    assert hosted.fetch(set(), intake.unpack) == (False, None)
    assert len(queries) == 1
    bad.append(run)
    store.write(hosted.root() / "verified.json", plan.identity())
    assert hosted.fetch(set(), intake.unpack) == (True, None)
    assert queries[-1].endswith("/runs/3/artifacts")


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
    batch.finish(service, SimpleNamespace(spec=group[name][0]), dict(id=name, failed=[]))
    assert service.checking is None and intake.allowed() == ["Guest"]
    assert not (home / "lending/stopped.json").exists()
    assert len(accepted) == (2 if match else 0)
    assert hosted.proven() == match and ("BUG" in said[0]) != match


def test_changed_round_prevents_dispatch_of_stale_games(home, monkeypatch):
    from league.guest.lending import hosted

    issued = issued_games(home)
    store.write(home / "ranked.json", issued)
    monkeypatch.setattr(store, "control", lambda: {"round": issued["identity"][2] + 1})
    monkeypatch.setattr(hosted.subprocess, "run", lambda *a, **k: pytest.fail("stale dispatch"))
    with pytest.raises(ValueError, match="round"):
        hosted.dispatch(home, issued["commit"])


@pytest.mark.parametrize("conclusion", ["success", "failure"])
def test_completed_runs_return_games_but_reserve_no_slots(home, monkeypatch, conclusion):
    from league.guest.lending import hosted

    issued = issued_games(home)
    store.write(hosted.root() / "a.issued", issued)
    store.write(hosted.root() / "verified.json", plan.identity())
    run = dict(head_sha=issued["commit"], head_branch="main", event="workflow_dispatch", head_repository={"full_name": worker.REPO},
               path=".github/workflows/ranked.yml", id=3, status="completed", conclusion=conclusion)
    monkeypatch.setattr(worker, "api", lambda url: dict(workflow_runs=[run], artifacts=[dict(name="ranked-0", expired=False)]))
    monkeypatch.setattr(hosted, "download", lambda *_: b"artifact")
    monkeypatch.setattr(hosted, "read_group", lambda *_: {"game": "returned"})
    busy, (_, lane, returned) = hosted.fetch(set(), intake.unpack)
    assert not busy and lane == 0 and returned == {"game": "returned"}


def test_actions_outage_keeps_guest_intake_and_local_games(home, monkeypatch):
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
    assert service.checking.login == "Guest" and hosted.local(service, [])


def test_running_final_only_uses_a_local_slot_when_due(home, monkeypatch):
    from league.guest.lending import hosted

    final = dict(series=["f"], since="yesterday", of_games=10)
    service = SimpleNamespace(league=SimpleNamespace(games=[], open_series=lambda: []), ranked_until=float("inf"))
    monkeypatch.setattr(hosted.finals, "running", lambda: final)
    monkeypatch.setattr(hosted.finals, "turns", lambda _: 2)
    assert hosted.local(service, [])
    assert not hosted.local(service, [dict(purpose="league", series="f")])

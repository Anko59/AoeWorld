"""Public ranked runs decide without a host. Only main's finished draws are collected."""
import base64
import json
from pathlib import Path
from types import SimpleNamespace

import pytest
from league import pick
from league.guest.lending import archive, automatic, plan, returns, worker


REPOSITORY = Path(__file__).resolve().parents[3]
LOADS = returns.sources


@pytest.fixture(autouse=True)
def this_draw(monkeypatch):
    """A run's commit draws with the files of this checkout."""
    texts = tuple((REPOSITORY / path).read_bytes() for path in returns.DRAWS)
    monkeypatch.setattr(returns, "sources", lambda _: texts)
    return texts


def row(name="one", engine="new"):
    return dict(id=name, stage="ffa20", seats=["reference", "ai"] * 10, planned=90, fitness=[0.1, 0.2] * 10,
                ended="time_limit", finished_at="2026-12-29T12:00:00Z", engine=engine, civilisations=["N"] * 20)


def source():
    # As it comes back from the published file: JSON has lists, no tuples.
    return json.loads(json.dumps(dict(
        engine="1234567890abcdef", revision="new", families={"ai": ["ai"], "reference": ["reference"]},
        settings=pick.SETTINGS, round=1, pacts=True, busy=[], scores=[], catalogue="c" * 64)))


@pytest.fixture(autouse=True)
def catalogue(monkeypatch):
    monkeypatch.setattr(plan, "catalogue", lambda: "c" * 64)
    monkeypatch.setattr(archive.ranked, "pinned", lambda: "c" * 64)


def test_no_failed_cancelled_duplicate_or_incomplete_score():
    game = row()
    assert automatic.combine([game, dict(row("bad"), failed=[1]), dict(row("cut"), cancelled=True)],
                             [dict(game, engine="old"), dict(row("missing"), fitness=[])]) == [game]


def test_top_ten_pairs_and_joint_membership():
    names = list("abcdefghijk")
    strengths = [0.2 - i / 20 for i in range(len(names))]
    model = SimpleNamespace(mean=strengths, names=names, at={n: i for i, n in enumerate(names)})
    wrong = strengths.copy()
    wrong[0], wrong[1] = wrong[1], wrong[0]
    wrong[9], wrong[10] = wrong[10], wrong[9]
    assert automatic.questions(model, [strengths] * 9 + [wrong], names, names) == ([], [])
    assert automatic.questions(model, [strengths] * 8 + [wrong] * 2, names, names) == ([["a", "b"]], ["j", "k"])
    strengths[0] = strengths[1] + 0.029
    assert automatic.questions(model, [strengths, wrong], names, names)[0] == []


def test_new_ai_and_engine_reopen_a_settled_draw():
    data = source()
    rows = [dict(row(), fitness=[0.16] * 20)]
    arenas = {"ffa20": [dict(name="wet", region="east"), dict(name="dry", region="west")]}
    assert automatic.decide(data, rows, arenas, "a" * 16)["certain"]
    older = dict(data, revision="changed")
    before = automatic.assess(data, rows)[0]
    after = automatic.assess(older, rows)[0]
    assert before.doubts()[0] < after.doubts()[0]
    assert automatic.decide(older, rows, arenas, "a" * 16)["games"]
    data["families"]["extra"] = ["extra"]
    result = automatic.decide(data, rows, arenas, "a" * 16)
    assert result["rivals"] == ["extra"]
    assert all("extra" in g["seats"] for g in result["games"].values())


def test_most_series_are_an_hour_and_wide_maps_keep_their_share():
    arenas = {"ffa20": [dict(name=f"land{i}", region=f"r{i}") for i in range(7)],
              "ffa20-wide": [dict(name=f"wide{i}", region=f"r{i}", wide=True) for i in range(7)]}
    lengths = {}
    for number in range(60):
        for game in automatic.decide(source(), [], arenas, f"{number:016x}")["games"].values():
            lengths.setdefault(game["series"], set()).add((game["minutes"], bool(game["arena"].get("wide"))))
    assert all(len(kinds) == 1 for kinds in lengths.values()), "one length for all games of a series"
    kinds = [kind for (kind,) in lengths.values()]
    assert set(kinds) == {(60, False), (150, False), (90, True)}
    wide = kinds.count((90, True))
    assert 0.35 < wide / len(kinds) < 0.65, "a region with both kinds of map plays both as often"
    assert 0.6 < kinds.count((60, False)) / (len(kinds) - wide) < 0.9


def test_issued_draw_reconstructed_only_for_its_published_main_run(monkeypatch):
    data = source()
    arenas = {"ffa20": [dict(name="west"), dict(name="east")]}
    public = dict(data=data, arenas=arenas)
    decision = dict(automatic.decide(data, [], arenas, "0" * 15 + "1"), **public, history=[], lanes=6)
    run = dict(id=1, head_branch="dev", head_repository={"full_name": archive.HOME}, head_sha="a" * 40,
               path=archive.PATH, event="schedule", status="completed", conclusion="success")
    monkeypatch.setattr(plan, "identity", lambda: [data["engine"], "new", 1])
    assert returns.checked(run, decision, public)["lanes"] == 6
    for change in (dict(event="pull_request"), dict(head_branch="main"), dict(conclusion="cancelled"),
                   dict(head_repository={"full_name": "fork"}), dict(conclusion="skipped")):
        assert not archive.trusted({**run, **change})
    decision["games"][next(iter(decision["games"]))]["minutes"] = 1000
    with pytest.raises(ValueError, match="public draw"):
        returns.checked(run, decision, public)
    monkeypatch.setattr(plan, "identity", lambda: [data["engine"], "new", 2])
    with pytest.raises(ValueError, match="round"):
        returns.checked(run, decision, public)


def test_the_laptop_draws_with_the_code_of_the_runs_commit(monkeypatch, this_draw):
    data = source()
    arenas = {"ffa20": [dict(name="west"), dict(name="east")]}
    theirs = automatic.decide(data, [], arenas, "a" * 16)
    later = (this_draw[0], this_draw[1] + b"\nBATCH, LANES = 1, 2\n")
    monkeypatch.setattr(returns, "sources", lambda commit: later if commit == "b" * 40 else this_draw)
    assert returns.draw("a" * 40, data, [[]], arenas, "a" * 16) == [theirs, automatic.LANES]
    drawn, lanes = returns.draw("b" * 40, data, [[]], arenas, "a" * 16)
    assert lanes == 2 and len(drawn["games"]) == 1
    monkeypatch.setattr(returns, "sources", lambda _: (this_draw[0], b"raise SystemExit(1)"))
    with pytest.raises(returns.Failed, match="ended with 1"):
        returns.draw("a" * 40, data, [[]], arenas, "a" * 16)


def test_an_accepted_run_writes_what_it_says(monkeypatch, tmp_path):
    from league import store
    monkeypatch.setattr(store, "ROOT", tmp_path)
    data = source()
    arenas = {"ffa20": [dict(name="west")]}
    sha = "a" * 40
    monkeypatch.setattr(plan, "identity", lambda: [data["engine"], "new", 1])
    decision = dict(automatic.decide(data, [], arenas, f"{5:016x}"), data=data, arenas=arenas, kit=sha, history=[], lanes=0)
    store.write(returns.directory() / (sha + ".public"), dict(data=data, arenas=arenas))
    run = dict(id=5, head_branch="dev", head_repository={"full_name": archive.HOME}, head_sha=sha,
               path=archive.PATH, event="schedule", status="completed", conclusion="success")
    monkeypatch.setattr(archive, "recent", lambda: [run])
    monkeypatch.setattr(archive, "artifacts", lambda _: {"decision": 1})
    monkeypatch.setattr(archive, "read", lambda *_: decision)
    returns.collect()
    written = store.read(returns.directory() / "progress.json", {})
    assert written["run"] == 5 and written["text"] == archive.status(automatic.decide(data, [], arenas, f"{5:016x}"))


def drawn(monkeypatch, this_draw, body):
    """The answer of a run's commit whose draw is `body`."""
    child = f"LANES = 0\ndef combine(*_): pass\ndef decide(*_):\n{body}\n".encode()
    monkeypatch.setattr(returns, "sources", lambda _: (this_draw[0], child))
    return returns.draw("a" * 40, {}, [], {}, "a" * 16)[0]


def test_the_draw_reads_its_own_files_and_nothing_else_writes_nothing_and_opens_no_socket(monkeypatch, tmp_path, this_draw):
    secret = tmp_path / "secret"
    secret.write_text("key")
    body = f"""
    import os, socket
    def tried(act):
        try:
            act()
            return "done"
        except PermissionError:
            return "refused"
        except OSError as error:
            return "failed " + str(error.errno)
    return dict(own=tried(lambda: open(__file__).read()), secret=tried(lambda: open({str(secret)!r}).read()),
                mode=tried(lambda: os.chmod({str(secret)!r}, 0o600)),
                time=tried(lambda: os.utime({str(secret)!r}, (1, 1))),
                attr=tried(lambda: os.setxattr({str(secret)!r}, "user.test", b"changed")),
                etc=tried(lambda: open("/etc/hostname").read()),
                beside=tried(lambda: open(os.path.join(os.path.dirname(__file__), "new"), "w")),
                over=tried(lambda: open({str(secret)!r}, "w")), tcp=tried(socket.socket),
                udp=tried(lambda: socket.socket(socket.AF_INET, socket.SOCK_DGRAM)),
                local=tried(lambda: socket.socket(socket.AF_UNIX)))"""
    try:
        said = drawn(monkeypatch, this_draw, body)
    except returns.Unconfined as error:
        pytest.skip(str(error))
    assert said.pop("own") == "done" and set(said.values()) == {"refused"} and secret.read_text() == "key"


def test_the_draw_gets_no_environment(monkeypatch, this_draw):
    monkeypatch.setenv("GH_TOKEN", "made-up")
    names = drawn(monkeypatch, this_draw, "    import os\n    return sorted(os.environ)")
    assert set(names) <= {"LC_CTYPE"}  # Python's own, when it gets none


def test_a_draw_over_its_time_is_stopped(monkeypatch, this_draw):
    monkeypatch.setattr(returns, "LIMIT", 2)
    with pytest.raises(returns.Failed, match="took over 2 s"):
        drawn(monkeypatch, this_draw, "    while True: pass")


def test_nothing_of_the_run_runs_where_it_cannot_be_shut_in(monkeypatch, tmp_path, this_draw, capsys):
    from league import store
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(returns, "CONFINE", tmp_path)  # no confine.py there
    with pytest.raises(returns.Unconfined):
        drawn(monkeypatch, this_draw, "    return 1")
    store.write(returns.directory() / ("a" * 40 + ".public"), {})
    monkeypatch.setattr(archive, "recent", lambda: [{"id": 1}])
    monkeypatch.setattr(archive, "artifacts", lambda _: {"decision": 1})
    monkeypatch.setattr(returns, "receive", lambda *_: drawn(monkeypatch, this_draw, "    return 1"))
    returns.collect()
    assert not store.read(returns.directory() / "collected.json", []) and "No ranked run" in capsys.readouterr().err


@pytest.mark.parametrize("body", ["    raise MemoryError", "    import os\n    os.kill(os.getpid(), 9)", "    raise KeyError(1)",
                                  "    raise RuntimeError(__file__)"])
def test_a_draw_that_fails_three_times_is_set_aside_and_the_others_go_on(monkeypatch, tmp_path, this_draw, capsys, body):
    from league import store
    monkeypatch.setattr(store, "ROOT", tmp_path)
    store.write(returns.directory() / ("a" * 40 + ".public"), {})
    runs, received = [{"id": 1}], []
    monkeypatch.setattr(archive, "recent", lambda: runs)

    def receive(run, number, folder):
        received.append(number)
        if number == 1:
            drawn(monkeypatch, this_draw, body)

    monkeypatch.setattr(archive, "artifacts", lambda _: {"decision": 1})
    monkeypatch.setattr(returns, "receive", receive)
    for newer in (2, 3, 4, 5):
        runs.insert(0, {"id": newer})
        returns.collect()
    assert received == [2, 1, 1, 3, 1, 4, 5]  # run 1 three times, then never again
    assert capsys.readouterr().err.count("aside") == 1 and not store.read(returns.directory() / "failed.json", {})


@pytest.mark.parametrize("status", ["ahead", "identical", "diverged", "behind", None])
def test_only_a_commit_that_dev_holds_gives_its_code(monkeypatch, status):
    asked = []

    def api(url):
        asked.append(url)
        if "/compare/" in url:
            return status and dict(status=status)
        return dict(content=base64.encodebytes(url.encode()).decode())

    monkeypatch.setattr(worker, "api", api)
    LOADS.cache_clear()
    if status in ("ahead", "identical"):
        pick_text, draw_text = LOADS("c" * 40)
        assert b"pick.py?ref=" + b"c" * 40 in pick_text and b"automatic.py" in draw_text
        assert asked[0].endswith(f"compare/{'c' * 40}...dev?per_page=1")
    else:
        with pytest.raises(ValueError, match="not on dev"):
            LOADS("c" * 40)
        assert len(asked) == 1
    LOADS.cache_clear()


def test_last_engine_keeps_playing_until_the_new_image_is_ready(monkeypatch, tmp_path):
    import json

    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("KIT_SHA", "f" * 40)
    monkeypatch.setenv("GITHUB_RUN_ID", "301")
    monkeypatch.setenv("GITHUB_OUTPUT", str(tmp_path / "output"))
    old = source()
    arenas = {"ffa20": [dict(name="west"), dict(name="east")]}
    (tmp_path / "automatic.json").write_text(json.dumps(dict(old, engine="a" * 16)))
    (tmp_path / "arenas.json").write_text("{}")
    prior = dict(data=old, kit="b" * 40, engine=old["engine"], history=[row()], arenas=arenas)
    monkeypatch.setattr(archive, "previous", lambda: (prior, [row()]))
    monkeypatch.setattr(archive.ranked, "available", lambda _, engine: engine == old["engine"])
    monkeypatch.setattr(archive, "runners", lambda _: 0)
    archive.choose()
    result = json.loads((tmp_path / "decision.json").read_text())
    assert result["kit"] == prior["kit"] and result["history"] == [row()]
    assert result["lanes"] == 0 and result["engine"] == old["engine"]


def test_artifact_scores_must_belong_to_their_lane(monkeypatch):
    decision = automatic.decide(source(), [], {"ffa20": [dict(name="west")]}, "0" * 16)
    decision["lanes"] = 2
    games = list(decision["games"])
    score = dict(id=games[0], fitness=row()["fitness"], civilisations=["N"] * 20, ended="won", finished_at=row()["finished_at"])
    monkeypatch.setattr(archive, "read", lambda artifact, _: [score] if artifact == 1 else [])
    files = {"scores-0": 1, "ranked-0": 3}
    assert [r["id"] for r in archive.score_rows(decision, files)] == [games[0]]
    score["id"] = games[1]
    with pytest.raises(ValueError):
        list(archive.score_rows(decision, files))


def test_stale_run_does_not_block_older_or_newer_results(monkeypatch, tmp_path):
    from league import store
    monkeypatch.setattr(store, "ROOT", tmp_path)
    folder = returns.directory()
    store.write(folder / "test.public", {})
    seen = []

    def receive(run, number, directory):
        seen.append(number)
        if number == 2:
            raise ValueError("Different kit or round")

    monkeypatch.setattr(archive, "artifacts", lambda _: {"decision": 1})
    monkeypatch.setattr(returns, "receive", receive)
    monkeypatch.setattr(archive, "recent", lambda: [{"id": i} for i in [3, 2, 1]])
    returns.collect()
    returns.collect()
    assert seen == [3, 2, 1]
    assert store.read(folder / "collected.json") == [1, 2, 3]


def test_practice_only_kit_omits_automatic_inputs(monkeypatch, tmp_path):
    from league import store
    from league.guest import kit
    monkeypatch.setattr(plan, "identity", lambda: ["engine", "new", 1])
    store.write(tmp_path / "revision.json", ["older", "new"])
    kit.automatic(tmp_path, {}, set(), set())
    assert not (tmp_path / "automatic.json").exists()


def test_tenth_and_eleventh_need_ninety_percent_even_when_nearly_tied():
    names = list("abcdefghijk")
    strengths = [0.2 - i / 20 for i in range(len(names))]
    strengths[10] = strengths[9] - 0.001
    model = SimpleNamespace(mean=strengths, names=names, at={n: i for i, n in enumerate(names)})
    wrong = strengths.copy()
    wrong[9], wrong[10] = wrong[10], wrong[9]
    assert automatic.questions(model, [strengths, wrong], names, names) == ([], ["j", "k"])
    assert automatic.questions(model, [strengths] * 9 + [wrong], names, names) == ([], [])
    # Repeated starts can resolve that small a lead in twenty-realm games.
    games = [dict(row(str(i)), series=str(i)) for i in range(500)]
    few = automatic.assess(source(), games[:10])[0]
    many = automatic.assess(source(), games)[0]
    assert many.doubts()[0] < few.doubts()[0]


def test_scheduled_run_only_reserves_local_seats_after_proof_and_on_matching_kit(tmp_path, monkeypatch):
    from league import store
    from league.guest.lending import hosted
    monkeypatch.setattr(store, "ROOT", tmp_path)
    data = source()
    identity = [data["engine"], "new", 1]
    monkeypatch.setattr(plan, "identity", lambda: identity)
    folder = hosted.root()
    sha = "a" * 40
    run = dict(id=10, head_branch="dev", head_repository={"full_name": archive.HOME}, head_sha=sha,
               path=archive.PATH, event="schedule", status="in_progress")
    decision = dict(kit=sha, data=data, batch=f"{10:016x}", lanes=6)
    store.write(folder / (sha + ".public"), dict(data=data))
    monkeypatch.setattr(worker, "api", lambda url: dict(workflow_runs=[run]))
    monkeypatch.setattr(archive, "artifacts", lambda run: {"decision": 1})
    monkeypatch.setattr(archive, "read", lambda *args: decision)
    assert not hosted.playing()
    store.write(folder / "verified.json", identity)
    assert hosted.playing()
    decision["kit"] = "b" * 40
    assert not hosted.playing()
    decision["kit"] = sha
    store.write(folder / (sha + ".public"), dict(data=dict(data, round=2)))
    assert not hosted.playing()


def test_completed_scheduled_draw_reaches_replay_queue(tmp_path, monkeypatch):
    from league import store
    from league.guest.lending import hosted
    monkeypatch.setattr(store, "ROOT", tmp_path)
    data = source()
    monkeypatch.setattr(plan, "identity", lambda: [data["engine"], "new", 1])
    arenas = {"ffa20": [dict(name="west")]}
    sha, batch = "a" * 40, f"{12:016x}"
    decision = dict(automatic.decide(data, [], arenas, batch), data=data, kit=sha, history=[], lanes=2, arenas=arenas)
    store.write(hosted.root() / (sha + ".public"), dict(data=data, arenas=arenas))
    run = dict(id=12, head_branch="dev", head_repository={"full_name": archive.HOME}, head_sha=sha,
               path=archive.PATH, event="schedule", status="completed", conclusion="failure")
    monkeypatch.setattr(archive, "recent", lambda: [run])
    monkeypatch.setattr(archive, "artifacts", lambda run: {"decision": 1})
    monkeypatch.setattr(archive, "read", lambda *args: decision)
    monkeypatch.setattr(worker, "api", lambda url: dict(artifacts=[dict(name="ranked-0", expired=False)])
                        if "/artifacts?" in url else run)
    monkeypatch.setattr(hosted, "download", lambda *_: b"artifact")
    monkeypatch.setattr(hosted, "read_group", lambda *_: {"game": "returned"})
    busy, (issued, lane, returned) = hosted.fetch(set(), None)
    assert not busy and issued["run"] == 12 and lane == 0 and returned == {"game": "returned"}


def test_each_wave_rechecks_capacity_and_uses_the_previous_scores_and_new_kit(tmp_path, monkeypatch):
    from league import store
    monkeypatch.chdir(tmp_path)
    out = tmp_path / "out"
    monkeypatch.setenv("GITHUB_REPOSITORY", archive.HOME)
    monkeypatch.setenv("GITHUB_RUN_ID", "301")
    monkeypatch.setenv("GITHUB_OUTPUT", str(out))
    monkeypatch.setenv("KIT_SHA", "a" * 40)
    monkeypatch.setattr(archive, "previous", lambda: ({}, []))
    monkeypatch.setattr(archive.ranked, "available", lambda *_: True)
    monkeypatch.setattr(worker, "api", lambda url: {"object": {"sha": "a" * 40}})
    capacity = iter([0, 0, 1, 2])
    waits = []
    monkeypatch.setattr(archive.capacity, "ranked_allowance", lambda: next(capacity))
    monkeypatch.setattr(archive.time, "sleep", waits.append)
    data = source()
    store.write(tmp_path / "automatic.json", data)
    store.write(tmp_path / "arenas.json", {"ffa20": [dict(name="west")]})
    archive.choose(1)
    first = store.read(tmp_path / "decision.json")
    assert waits == [300, 300] and first["lanes"] == 1 and "again=true" in out.read_text()
    score = row(next(iter(first["games"])))
    files = {"decision": first, "ranked-0": True, "scores-0": [score]}
    monkeypatch.setattr(archive, "artifacts", lambda run: files)
    monkeypatch.setattr(archive, "read", lambda artifact, _: artifact)
    data["families"]["newcomer"] = ["newcomer"]
    store.write(tmp_path / "automatic.json", data)
    monkeypatch.setenv("KIT_SHA", "b" * 40)
    out.unlink()
    archive.choose(2)
    second = store.read(tmp_path / "decision.json")
    assert second["lanes"] == 2 and second["kit"] == "b" * 40
    assert second["started"] == first["started"] and first["batch"] != second["batch"]
    assert [g["id"] for g in second["history"]] == [score["id"]]
    assert second["last"] == score["finished_at"] and "newcomer" in second["rivals"]
    assert any("newcomer" in g["seats"] for g in second["games"].values())
    assert "prefix=w02-" in out.read_text()
    files["w02-decision"] = second
    out.unlink()
    with pytest.raises(RuntimeError, match="No lane returned"):
        archive.choose(3)
    files["w02-ranked-0"] = True
    files["w02-scores-0"] = [row(next(iter(second["games"])))]
    monkeypatch.setattr(automatic, "questions", lambda *_: ([], []))
    archive.choose(3)
    assert store.read(tmp_path / "decision.json")["certain"]
    assert "again=false" in out.read_text() and "matrix=" not in out.read_text()


def test_a_long_run_stops_dispatching_at_its_deadline(monkeypatch):
    clock = [0]
    monkeypatch.setattr(archive.time, "time", lambda: clock[0])
    monkeypatch.setattr(archive.time, "sleep", lambda seconds: clock.__setitem__(0, clock[0] + seconds))
    monkeypatch.setattr(archive.capacity, "ranked_allowance", lambda: 0)
    assert archive.runners(600) == 0 and clock == [600]


def test_an_active_run_delivers_each_finished_wave_once(monkeypatch, tmp_path):
    from league import store
    monkeypatch.setattr(store, "ROOT", tmp_path)
    data = source()
    arenas = {"ffa20": [dict(name="west")]}
    sha = "a" * 40
    monkeypatch.setattr(plan, "identity", lambda: [data["engine"], "new", 1])
    folder = returns.directory()
    store.write(folder / (sha + ".public"), dict(data=data, arenas=arenas))
    run = dict(id=19, head_branch="dev", head_repository={"full_name": archive.HOME}, head_sha=sha,
               path=archive.PATH, event="schedule", status="in_progress")
    files = {}
    monkeypatch.setattr(archive, "recent", lambda: [run])
    monkeypatch.setattr(archive, "artifacts", lambda _: files)
    monkeypatch.setattr(archive, "read", lambda artifact, _: artifact)
    for wave in (1, 2):
        batch = archive.batch_id(19, wave)
        start = archive.prefix(wave)
        decision = dict(automatic.decide(data, [], arenas, batch), data=data, kit=sha, history=[], lanes=1, arenas=arenas)
        files[start + "decision"] = decision
        returns.collect()
        assert store.read(folder / "active-wave.json") == batch
        assert not (folder / (batch + ".issued")).exists()
        files[start + "ranked-0"] = True
        files[start + "scores-0"] = [row(next(iter(decision["games"])))]
        returns.collect()
        assert store.read(folder / (batch + ".issued"))["wave"] == wave
        assert store.read(folder / "progress.json")["wave"] == wave
    monkeypatch.setattr(returns, "draw", lambda *_: pytest.fail("drawn twice"))
    run.update(status="completed", conclusion="success")
    returns.collect()
    assert store.read(folder / "collected.json") == [19]
    assert store.read(folder / "active-wave.json") is None


def test_wave_artifacts_cross_pages_without_mixing_lanes(monkeypatch):
    pages = [[dict(name=f"w02-file-{i}", expired=False) for i in range(99)] + [dict(name="ranked-0", expired=False)],
             [dict(name="w02-ranked-0", expired=False), dict(name="w02-decision", expired=False)]]
    monkeypatch.setattr(worker, "api", lambda url: dict(artifacts=pages[int(url.split("=")[-1]) - 1]))
    files = archive.artifacts(dict(id=1))
    assert archive.waves(files) == [2]
    assert archive.wave_files(files, 1)["ranked-0"]["name"] == "ranked-0"
    assert archive.wave_files(files, 2)["ranked-0"]["name"] == "w02-ranked-0"


def test_a_new_kit_during_a_wait_needs_a_fresh_draw(monkeypatch):
    free = iter([0, 2])
    monkeypatch.setattr(archive.capacity, "ranked_allowance", lambda: next(free))
    monkeypatch.setattr(archive.time, "sleep", lambda _: None)
    monkeypatch.setenv("KIT_SHA", "a" * 40)
    monkeypatch.setattr(worker, "api", lambda _: {"object": {"sha": "b" * 40}})
    assert archive.runners(float("inf")) == 0


def test_the_next_run_uses_the_last_nonempty_wave(monkeypatch):
    run = dict(id=19, head_branch="dev", head_repository={"full_name": archive.HOME}, head_sha="a" * 40,
               path=archive.PATH, event="schedule", status="completed", conclusion="success")
    artifact = dict(expired=False, size_in_bytes=5000, workflow_run=run)
    monkeypatch.setattr(worker, "api", lambda url: dict(artifacts=[artifact]) if "name=decision" in url else run)
    files = {"decision": dict(lanes=0), "w02-decision": dict(lanes=0, history=[row()]), "w03-decision": {}}
    monkeypatch.setattr(archive, "artifacts", lambda _: files)
    monkeypatch.setattr(archive, "read", lambda artifact, _: artifact)
    assert archive.previous() == (files["w02-decision"], [])

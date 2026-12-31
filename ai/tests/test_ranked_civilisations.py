"""Counted games play the civilisations, and their private file stays private. Made-up data only."""
import base64
import gzip
import io
import json
import subprocess
import threading
from pathlib import Path
from types import SimpleNamespace

import pytest
from league import build, games, pick, service, store
from league.worlds import daily
from league.guest.lending import archive, automatic, capacity, intake, plan, ranked, returns, worker

ROOT = Path(__file__).parents[2]
QUOTE = "Made-up folk of the north, fond of lanterns."
NAME = "Lantern Bearer"
MADE_UP = json.dumps({"civilisations": [{"name": "Northers", "description": QUOTE + "\nShort.",
                                          "tree": [{"name": NAME}, {"name": "Lamp Oil"}]}]}).encode()
PIN = "b" * 64


@pytest.fixture
def private(monkeypatch, tmp_path):
    path = tmp_path / "civilisations.json"
    path.write_bytes(MADE_UP)
    monkeypatch.setattr(games, "CIVILISATIONS", path)
    monkeypatch.delenv("AOE_CATALOGUE", raising=False)
    return path


def test_no_counted_games_without_the_file(private, monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    with pytest.raises(SystemExit, match="cannot play counted games"):
        worker.catalogue()
    monkeypatch.setenv("AOE_CATALOGUE", str(private))
    assert worker.catalogue() == private


def test_no_ai_program_can_read_the_file(private):
    """The real confinement of a guest's container and of the runners (guest/confine.py)."""
    def confined(*words):
        return subprocess.run(["python3", "-I", str(games.CONFINE), *words], capture_output=True)

    control = confined("/usr/bin/head", "-c", "1", "/usr/bin/head")
    assert control.returncode == 0, control.stderr  # else the refusal below proves nothing
    refused = confined("/usr/bin/head", "-c", "100", str(private))
    assert refused.returncode != 0 and b"Permission denied" in refused.stderr and not refused.stdout


def test_a_counted_game_never_starts_without_the_file(monkeypatch, tmp_path):
    monkeypatch.setattr(games, "CIVILISATIONS", tmp_path / "absent")
    monkeypatch.setattr(store, "RUN", tmp_path / "run")
    for alone, spec in ((False, dict(purpose="league")), (True, dict(purpose="league", public=True))):
        monkeypatch.setattr(store, "ALONE", alone)
        with pytest.raises(RuntimeError, match="never played without"):
            games.Game(dict(spec, id="x", stage="duel", arena={}), {})


def test_ais_are_compiled_without_the_file(private):
    with pytest.raises(SystemExit, match="never compiled beside"):
        worker.build("any")


class Containers:
    """Stands in for docker: notes the command lines and writes what the game would return."""

    def __init__(self, folder, returned):
        self.commands, self.outputs, self.folder, self.returned = [], [], folder, returned

    def __call__(self, args, **output):
        self.commands.append(args)
        self.outputs.append(output)
        if "--inside" in args:
            (self.folder / ".work/return.gz").write_bytes(self.returned)
        return self

    def __enter__(self):
        return self

    def __exit__(self, *_):
        return False

    returncode = 0

    def poll(self):
        return 0


def returned(report=None, save=b"snapshot Northers \x04Rome", realm="Rome"):
    files = {"x.save": base64.b64encode(save).decode()}
    return gzip.compress(json.dumps([{"realm_names": {"0": realm}, **(report or {})}, files]).encode())


def played(private, tmp_path, monkeypatch, data):
    fake = Containers(tmp_path, data)
    monkeypatch.setattr(worker.subprocess, "Popen", fake)
    return worker.play((tmp_path, "c"), "game", "engine", threading.Event(), float("inf"), private), fake


def test_only_the_second_container_sees_the_file_and_the_public_log_hears_nothing(private, monkeypatch, tmp_path):
    monkeypatch.setenv("AOE_QUIET", "1")
    data, fake = played(private, tmp_path, monkeypatch, returned({"civilisations": ["Northers"], "result": {"own_units": [NAME]}}))
    assert data == fake.returned  # names of what is in the game may be said
    build, game = fake.commands
    assert build[-2:] == ["--build", "game"] and not any(str(private) in word for word in build)
    assert game[-2:] == ["--inside", "game"] and f"{private}:/league/civilisations.json:ro" in game
    for command in fake.commands:
        assert command[command.index("--network") + 1] == "none"
    assert all(out == dict(stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) for out in fake.outputs)


def saved(text):
    return bytes([len(text)]) + text.encode()


@pytest.mark.parametrize("leak", [
    dict(save=b"\x04Rome\x01\x02" + saved(NAME) + b"\x07"),  # a save that kept its realm's rules: no field names at all
    dict(save=b"\x04Rome" + saved("Lamp Oil")), dict(save=b"\x04Rome" + QUOTE.encode()), dict(report={"said": [QUOTE]}),
    dict(save=b"\x04Rome before" + gzip.compress(saved(NAME) * 50) + b"after")])
def test_a_return_that_quotes_the_file_stays_here(private, monkeypatch, tmp_path, leak):
    with pytest.raises(RuntimeError, match="quotes the private file"):
        played(private, tmp_path, monkeypatch, returned(**leak))


PACKED = gzip.compress(b"".join(saved("Rome") + saved(NAME) + str(n).encode() for n in range(2000)))


@pytest.mark.parametrize("data", [returned(save=PACKED), returned(save=b"Rome, but not as a save writes it"), returned(realm="")])
def test_a_save_the_check_cannot_read_stays_here(private, monkeypatch, tmp_path, data):
    with pytest.raises(worker.Failed, match="cannot read the save"):
        played(private, tmp_path, monkeypatch, data)


def test_a_runner_says_where_a_game_broke_and_nothing_else(private, monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    (tmp_path / ".work").mkdir()
    monkeypatch.setattr(worker, "STEP", ["playing"])
    with pytest.raises(KeyError):
        worker.reported(lambda _: {}[QUOTE], "game")
    assert (tmp_path / ".work/failed").read_text() == "KeyError at playing"

    class Broken(Containers):
        returncode = 1

    for left, where in (("KeyError at playing", "KeyError at playing"), (QUOTE, "no reason left, in build")):
        (tmp_path / ".work/failed").write_text(left)
        monkeypatch.setattr(worker.subprocess, "Popen", Broken(tmp_path, b""))
        with pytest.raises(worker.Failed) as broken:
            worker.play((tmp_path, "c"), "game", "engine", threading.Event(), float("inf"), private)
        assert broken.value.where == where and QUOTE not in str(broken.value)


def test_the_check_reads_packed_streams_inside_a_file(private):
    packed = b"before" + gzip.compress(QUOTE.encode()) + b"after"
    twice = b"x" + gzip.compress(b"y" + gzip.compress(QUOTE.encode())) + b"z"
    for part in (packed, twice, packed[:-13]):  # a cut stream still gives what it holds
        assert QUOTE.encode() not in part and worker.quotes(private, [part])
    assert not worker.quotes(private, [b"before" + gzip.compress(b"Rome") + b"\x1f\x8b\x08 not a stream"])


def test_a_scene_that_describes_a_civilisation_stays_here(private):
    scene = base64.b64encode(gzip.compress(json.dumps({"note": QUOTE}).encode())).decode()
    assert worker.leaks(private, returned(), json.dumps({"scenes": {"6000": scene}}).encode())
    assert not worker.leaks(private, returned(), json.dumps({"scenes": {}}).encode())


def recording(card):
    def encoded(data):
        return base64.b64encode(data).decode()

    files = {"orders.jsonl": encoded(json.dumps({"header": {"save": "1-start"}}).encode()),
             "1-start.json": encoded(json.dumps(card).encode()), "1-start.save": encoded(b"snapshot")}
    programs = dict(seats=[dict(player=0, orders=1, decisions=2, cpu_micros=3)], waste=[[0, 0, 0]], civilisations=["Northers"])
    line = dict(programs=programs, seats=1, result=dict(ended_at_tick=60, series=[dict(seats=[{}])], own_units=["Lantern Bearer"]),
                realm_names={"0": "A"}, provinces=[])
    return line, files


def test_every_seat_of_a_return_has_a_civilisation(monkeypatch):
    monkeypatch.setattr(games, "summary", lambda *_: {})
    monkeypatch.setattr(plan, "catalogue", lambda: PIN)
    drawn = dict(catalogue=PIN, seats=[[0, 7]])
    spec = dict(seats=["ai"], minutes=1)

    def unpack(line, files):
        return intake.unpack(gzip.compress(json.dumps([line, files]).encode()), spec)

    unpack(*recording(dict(id="1-start", civilisations=drawn)))
    for card in (dict(id="1-start"), dict(id="1-start", civilisations=dict(drawn, seats=[])),
                 dict(id="1-start", civilisations=dict(drawn, catalogue="c" * 64))):
        with pytest.raises((ValueError, KeyError), match="civilisations|seats"):
            unpack(*recording(card))
    line, files = recording(dict(id="1-start", civilisations=drawn))
    line["programs"]["civilisations"] = [None]
    with pytest.raises(ValueError, match="without a civilisation"):
        unpack(line, files)
    with pytest.raises(ValueError, match="Wrong observation"):
        worker.observation(spec, "r", line, dict(ticks=60))


def test_games_without_civilisations_count_like_an_old_engine(monkeypatch):
    seen = []
    model = pick.Estimate

    def estimate(rows, names, settings, weight):
        seen.extend(weight(row) for row in rows)
        return model(rows, names, settings=settings, weight=weight)

    def row(engine, civilisations):
        return dict(id=f"{engine}{civilisations}", engine=engine, civilisations=civilisations, stage="ffa20",
                    seats=["a", "b"], fitness=[0.5, 0.2], planned=90)

    monkeypatch.setattr(pick, "Estimate", estimate)
    data = dict(families={"a": ["a"], "b": ["b"]}, revision="now", settings=pick.SETTINGS)
    rows = [row("now", ["N", "S"]), row("now", [None, None]), row("now", None), row("before", ["N", "S"])]
    automatic.assess(data, rows)
    assert seen == [1, pick.OLD_WEIGHT, pick.OLD_WEIGHT, pick.OLD_WEIGHT]


def test_only_the_games_own_workflow_on_dev_is_believed():
    run = dict(head_repository={"full_name": "Anko59/AoeWorld"}, head_branch="dev",
               path=".github/workflows/ranked-games.yml", event="schedule", status="completed", conclusion="success")
    assert archive.trusted(run)
    for change in (dict(head_branch="main"), dict(event="pull_request"), dict(event="push"),
                   dict(path=".github/workflows/ci.yml"), dict(head_repository={"full_name": "Anko59/AoeWorld-ais"})):
        assert not archive.trusted(dict(run, **change)), change


@pytest.mark.parametrize("repository, catalogue, why", [
    ("Anko59/AoeWorld", None, "does not yet play"), ("Anko59/AoeWorld-ais", PIN, "plays them"),
    ("Anko59/AoeWorld-ais", None, "plays them")])
def test_each_workflow_plays_only_its_own_kits(monkeypatch, tmp_path, capsys, repository, catalogue, why):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("GITHUB_REPOSITORY", repository)
    monkeypatch.setenv("GITHUB_OUTPUT", str(tmp_path / "out"))
    store.write(tmp_path / "automatic.json", dict(catalogue=catalogue))
    archive.choose()
    assert "lanes=[]" in (tmp_path / "out").read_text() and why in capsys.readouterr().out


def test_the_laptop_takes_only_games_of_its_own_file(private, monkeypatch, tmp_path):
    monkeypatch.setattr(archive, "trusted", lambda run: True)
    monkeypatch.setattr(store, "ENGINE", tmp_path / "engine")
    pin = store.ENGINE / "src/gates/benchmark/civilisations.blake3"
    pin.parent.mkdir(parents=True)
    pin.write_text(PIN + "\n")
    assert plan.catalogue() == PIN
    for other in (None, "0" * 64):
        with pytest.raises(ValueError, match="Other civilisations"):
            returns.checked({}, {}, dict(data=dict(catalogue=other)))
    monkeypatch.setattr(games, "CIVILISATIONS", tmp_path / "absent")
    assert plan.catalogue() is None and plan.upcoming(None) == {}


def test_a_runner_plays_only_the_pinned_file(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(ranked, "pinned", lambda: PIN)
    store.write(tmp_path / "ranked.json", dict(data=dict(catalogue="0" * 64)))
    with pytest.raises(SystemExit, match="pinned here"):
        ranked.play(worker, "engine")


def test_the_workflow_gives_the_key_to_one_step_that_only_downloads():
    workflow = (ROOT / ".github/workflows/ranked-games.yml").read_text()
    text = "\n".join(line for line in workflow.splitlines() if not line.lstrip().startswith("#"))
    assert "pull_request" not in text and "actions/cache" not in text
    assert text.count("secrets.") == 1 and text.count("environment: night-art") == 1
    assert ("- run: make night-catalogue NIGHT_CATALOGUE=.cache/private/civilisations.json\n"
            '        env: { NIGHT_ART_TOKEN: "${{ secrets.NIGHT_ART_TOKEN }}" }\n') in text
    assert text.count("actions/checkout@") == text.count("persist-credentials: false") == 4
    assert "if: github.repository == 'Anko59/AoeWorld' && github.ref == 'refs/heads/dev'" in text
    assert "python3 -m league.guest.lending.archive" in text  # dev's code, never the public kit's
    assert "group: ranked-games\n  cancel-in-progress: false" in text
    uploaded = [line.split("path: ")[1] for line in text.splitlines() if line.strip().startswith("path: ")]
    assert uploaded == ["kit", "kit/decision.json", "kit", "kit/returns/lend-*", "kit/scores.json", "kit/observations/"]


def test_a_replay_with_another_file_judges_nobody(private, monkeypatch, tmp_path):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(plan, "catalogue", lambda: PIN)
    card = tmp_path / "recordings/abc/game/1-start.json"
    store.write(card, {"civilisations": {"catalogue": "9" * 64}})
    monkeypatch.setattr(games, "stored", lambda name: {"result": {}})
    monkeypatch.setattr(intake, "unpack", lambda data, spec: ({"result": {"other": 1}}, None, None, None))
    said = []
    batch = intake.Batch.__new__(intake.Batch)
    batch.lane, batch.returned, batch.login, batch.valid = None, {"game": ({}, b"", {})}, "Guest", lambda: True
    service = SimpleNamespace(checking=batch, note=said.append)
    batch.finish(service, SimpleNamespace(spec={"id": "game"}), dict(failed=[]))
    assert service.checking is None and "not the pinned one" in said[0] and not (tmp_path / "lending").exists()
    assert intake.played_with("game") == "9" * 64 and intake.played_with("other") is None


def test_a_kit_drawn_by_other_code_plays_nothing(monkeypatch, tmp_path, capsys):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("GITHUB_REPOSITORY", archive.HOME)
    monkeypatch.setenv("GITHUB_OUTPUT", str(tmp_path / "out"))
    store.write(tmp_path / "automatic.json", dict(catalogue=PIN, draw="other", engine="e"))
    store.write(tmp_path / "arenas.json", {})
    monkeypatch.setattr(archive, "previous", lambda: ({}, []))
    monkeypatch.setattr(archive.ranked, "available", lambda *_: True)
    monkeypatch.setenv("KIT_SHA", "f" * 40)
    archive.choose()
    assert "lanes=[]" in (tmp_path / "out").read_text() and "other code" in capsys.readouterr().out


def test_idle_runs_cost_the_next_one_no_request(monkeypatch):
    run = dict(head_repository={"full_name": archive.HOME}, head_branch="dev", path=archive.PATH, event="schedule",
               status="completed", conclusion="success", id=7)
    rows = [dict(expired=False, size_in_bytes=150, workflow_run=dict(id=n, head_branch="dev")) for n in range(100)]
    last = dict(expired=False, size_in_bytes=5000, workflow_run=dict(id=7, head_branch="dev"))
    asked = []

    def api(path):
        asked.append(path)
        if "name=decision" in path:
            return dict(artifacts=rows if path.endswith("&page=1") else [last])
        return run

    monkeypatch.setattr(worker, "api", api)
    monkeypatch.setattr(archive, "artifacts", lambda _: {"decision": 1})
    monkeypatch.setattr(archive, "read", lambda *_: {"lanes": 0})
    assert archive.previous() == ({"lanes": 0}, []) and len(asked) == 3


def test_a_pending_run_of_our_own_leaves_the_lanes(monkeypatch):
    def api(path):
        runs = [dict(id=2, path=archive.PATH)] if "status=pending" in path and "-ais/" not in path else []
        assert "/jobs?" not in path
        return dict(total_count=len(runs), workflow_runs=runs)

    monkeypatch.setattr(worker, "api", api)
    assert capacity.allowance() == 6


def test_a_build_out_of_memory_twice_lets_others_go_first(monkeypatch, tmp_path):
    monkeypatch.setattr(build, "PUT_OFF", {})
    one = build.Build.__new__(build.Build)
    one.name, one.retried, one.late = "aoe-league-big", True, False
    one.process, one.home, one.target = SimpleNamespace(returncode=137), tmp_path, tmp_path / "bot"
    (tmp_path / "log").write_text("")
    assert one.finish() == build.NO_MEMORY and build.put_off("big") and not build.put_off("small")
    asked = []
    judge = service.Service.__new__(service.Service)
    judge.basics, judge.admit = lambda: True, lambda card: asked.append(card["id"])
    judge.league = SimpleNamespace(cards={name: dict(id=name, state="new") for name in ("big", "small")})
    judge.admit_new()
    assert asked == ["small"]


def test_a_kit_of_another_pin_plays_nothing(monkeypatch, tmp_path, capsys):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setenv("GITHUB_REPOSITORY", archive.HOME)
    monkeypatch.setenv("GITHUB_OUTPUT", str(tmp_path / "out"))
    store.write(tmp_path / "automatic.json", dict(catalogue="9" * 64, draw=automatic.code(), engine="e"))
    store.write(tmp_path / "arenas.json", {})
    monkeypatch.setattr(archive, "previous", lambda: ({}, []))
    monkeypatch.setattr(archive.ranked, "available", lambda *_: True)
    monkeypatch.setattr(archive.ranked, "pinned", lambda: PIN)
    monkeypatch.setenv("KIT_SHA", "f" * 40)
    archive.choose()
    assert "lanes=[]" in (tmp_path / "out").read_text() and "pinned" in capsys.readouterr().out


def test_an_ai_without_memory_three_times_is_set_aside_in_the_open(monkeypatch, tmp_path):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    monkeypatch.setattr(build, "SHORT", {"big": build.TIMES - 1})
    card = dict(id="big", state="building", why="being compiled")
    judge = SimpleNamespace(cards={"big": card}, set=lambda card, state, why: card.update(state=state, why=why))
    daily.set_aside(judge, "aoe-league-big")
    assert card["state"] == "building"  # twice is not yet too often
    build.SHORT["big"] = build.TIMES
    daily.set_aside(judge, "aoe-league-big")
    assert (card["state"], card["why"], card["before_pause"][0]) == ("paused", build.SET_ASIDE, "new")


def test_the_daily_install_goes_on_without_an_ai_that_finds_no_memory(monkeypatch, tmp_path):
    built = []

    class Starved:
        late = False

        def __init__(self, name, *_):
            built.append(name)

        def done(self):
            return True

        def finish(self):
            return build.NO_MEMORY

    monkeypatch.setattr(build, "Build", Starved)
    assert daily.compile_one("big", tmp_path, tmp_path / "bot") == build.NO_MEMORY and len(built) == build.TIMES
    monkeypatch.setattr(store, "CANDIDATES", tmp_path)
    cards = {name: dict(state="active", why="") for name in ("big", "small")}
    answers = {name: dict(source="s", orders="o", error=build.NO_MEMORY if name == "big" else None) for name in cards}
    rows = daily.changes(cards, answers, lambda _: "s")
    assert (rows["big"]["state"], rows["big"]["why"]) == ("paused", build.SET_ASIDE) and rows["small"]["state"] == "active"

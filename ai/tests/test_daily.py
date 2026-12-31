"""Only a trusted successful nightly can replace the installed pair."""
from types import SimpleNamespace

import pytest

from league import store
from league.worlds import daily


@pytest.mark.parametrize("commit, same_binary", [("old", True), ("current", False), ("current", True)])
def test_direct_install_checks_compiled_ais_before_changing_the_engine(tmp_path, monkeypatch, commit, same_binary):
    import hashlib
    from league import engine
    from league.history import patches

    monkeypatch.setattr(store, "ENGINE", tmp_path / "engine")
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    bot = store.CANDIDATES / "one" / "bot"
    bot.parent.mkdir(parents=True)
    bot.write_bytes(b"compiled")
    binary = tmp_path / "harness"
    binary.write_bytes(b"same" if same_binary else b"new")
    store.write(store.ENGINE / "engine.json", dict(commit=commit, harness_sha256=hashlib.sha256(b"same").hexdigest()))
    monkeypatch.setattr(engine, "git", lambda *_: "current")

    def reviewed(*_):
        raise RuntimeError("reached patch review")

    monkeypatch.setattr(patches, "reviewed", reviewed)
    if commit == "current" and same_binary:
        with pytest.raises(RuntimeError, match="reached patch review"):
            engine.install(binary)
    else:
        with pytest.raises(SystemExit, match=r"league.worlds.daily prepare.*league.worlds.daily activate"):
            engine.install(binary)
    assert bot.read_bytes() == b"compiled"
    bot.parent.rename(store.CANDIDATES / "example")
    with pytest.raises(RuntimeError, match="reached patch review"):
        engine.install(binary)


def test_green_scheduled_dev_only():
    current = {"commit": "a" * 40, "installed_at": "2026-12-29T01:00:00Z"}
    run = dict(event="schedule", head_branch="dev", head_repository={"full_name": "Anko59/AoeWorld"},
               path=".github/workflows/nightly.yml", status="completed", conclusion="success",
               head_sha="b" * 40, created_at="2026-12-29T02:00:00Z")
    assert daily.target(run, current) == "b" * 40
    for changes in (dict(event="workflow_dispatch"), dict(head_branch="feature"), dict(path="other.yml"),
                    dict(head_repository={"full_name": "other/repo"}), dict(status="in_progress"),
                    dict(head_sha=current["commit"]), dict(conclusion="failure"), dict(created_at=current["installed_at"])):
        assert daily.target({**run, **changes}, current) is None


def test_handoff_waits_for_every_author_game_and_background_job(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    settings = dict(state="run", mutators=5)
    request = tmp_path / "daily/request.json"
    idle = request.with_name("idle.json")
    store.write(request, dict(ticket="handoff", expires=daily.time.time() + 60))
    service = SimpleNamespace(mutators=[1], games=[2], looks=[3], builds=[4], width=lambda _: None, collect=lambda: None)
    assert not daily.draining(service, settings) and settings["mutators"] == 0
    for active in (service.mutators, service.games, service.looks, service.builds):
        assert not idle.exists()
        active.clear()
        assert daily.draining(service, settings)
    assert store.read(idle)["ticket"] == "handoff"
    store.write(request, dict(ticket="gone", expires=0))
    assert not daily.draining(service, dict(state="run", mutators=5))


def test_only_failed_bot_pauses_and_rejoins_with_previous_state():
    cards = {key: dict(state=state, why="eligible", rating=12) for key, state in [("a", "active"), ("b", "trial")]}
    ok = dict(source="same", orders="hash", error=None)
    rows = daily.changes(cards, {"a": ok, "b": dict(ok, error="compile error")}, lambda _: "same")
    assert rows["a"]["state"] == "active" and rows["b"]["state"] == "paused"
    restored = daily.changes(rows, {"a": ok, "b": ok}, lambda _: "same")
    assert restored["b"] == dict(cards["b"], orders_hash="hash")
    with pytest.raises(ValueError):
        daily.changes(rows, {"a": ok, "b": ok}, lambda _: "new")


def test_failed_swap_restores_both_engine_and_kit(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    stage = tmp_path / "stage"
    stage.mkdir()
    for path in ["engine", "kit"]:
        (tmp_path / path).write_text("live")
    (stage / "engine").write_text("new")
    with pytest.raises(FileNotFoundError):
        daily.swap(stage, tmp_path / "backup", ["engine", "kit"])
    assert (stage / "engine").read_text() == "new"
    assert (tmp_path / "engine").read_text() == (tmp_path / "kit").read_text() == "live"


def test_paused_guest_gets_an_answer():
    from league import guests

    assert "next engine" in guests.answer(dict(state="paused", name="Elm", why="compiler error"))


def test_prune_keeps_one_backup_and_leaves_unrelated_files(tmp_path):
    keep = tmp_path / ("before-" + "c" * 40)
    keep.mkdir()
    (tmp_path / "lock").touch()
    (tmp_path / ("before-" + "b" * 40)).mkdir()
    (tmp_path / ("a" * 40)).mkdir()
    daily.prune(tmp_path, keep)
    assert set(tmp_path.iterdir()) == {keep, tmp_path / "lock"}


def test_prestart_reverses_partial_switch(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    home = tmp_path / "daily"
    backup, stage = home / "before", home / "stage"
    backup.mkdir(parents=True)
    stage.mkdir()
    store.write(home / "switch.json", dict(stage="stage", backup="before", paths=["engine", "kit"]))
    (backup / "engine").write_text("live")
    (tmp_path / "engine").write_text("next")
    (backup / "kit").write_text("live")
    (stage / "kit").write_text("next")
    daily.recover(home)
    daily.recover(home)
    for path in ("engine", "kit"):
        assert (tmp_path / path).read_text() == "live"
        assert (stage / path).read_text() == "next"


def test_late_hand_in_uses_new_compiler_before_its_next_game():
    cards = {"late": dict(state="trial", why="trial duel")}
    row = daily.changes(cards, {}, lambda _: None)["late"]
    assert row["state"] == "new" and row["before_pause"] == ["trial", "trial duel"]


def test_a_recovered_bot_can_be_added_back_after_retirement(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    stage = tmp_path / "stage"
    path = "candidates/one/bot"
    (stage / path).parent.mkdir(parents=True)
    (tmp_path / path).parent.mkdir(parents=True)
    (stage / path).write_text("works")
    daily.swap(stage, tmp_path / "backup", [path])
    assert (tmp_path / path).read_text() == "works"


def test_mid_swap_error_rolls_back_and_permits_retry(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    stage = tmp_path / "stage"
    stage.mkdir()
    for path in ["engine", "kit"]:
        (tmp_path / path).write_text("live")
        (stage / path).write_text("next")
    with pytest.raises(FileNotFoundError):
        daily.swap(stage, tmp_path / "backup", ["engine", "kit"], ["missing"])
    assert (tmp_path / "engine").read_text() == "live"
    daily.swap(stage, tmp_path / "backup", ["engine", "kit"])
    assert (tmp_path / "kit").read_text() == "next"


def test_every_playable_program_switches_even_an_old_opponent(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "CANDIDATES", tmp_path)
    cards = {key: dict(state=key, why="reason") for key in ["active", "duplicate", "dropped", "replaced", "failed"]}
    for key in cards:
        (tmp_path / key).mkdir()
        (tmp_path / key / "bot").touch()
    answers = {key: dict(source="same", orders="next", error=None) for key in cards}
    rows = daily.changes(cards, answers, lambda _: "same")
    assert set(rows) == set(cards)
    assert all(row["state"] == key and row["orders_hash"] == "next" for key, row in rows.items())


def test_activate_after_idle_keeps_round_and_retires_broken_bot(tmp_path, monkeypatch):
    import os
    import subprocess

    sha = "b" * 40
    home = tmp_path / "daily"
    stage = home / sha
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    monkeypatch.setattr(store, "ENGINE", tmp_path / "engine")
    monkeypatch.setattr(daily, "latest", lambda: sha)
    monkeypatch.setattr(daily, "exact", lambda _: "src")
    monkeypatch.setattr(store, "control", lambda: {"state": "run"})
    for root in (tmp_path, stage):
        for path in ["kit", "code", "candidates/example", "candidates/reference", "candidates/a", "candidates/b"]:
            (root / path).mkdir(parents=True)
    store.write(tmp_path / "engine/engine.json", dict(installed_at="start"))
    store.write(stage / "engine/engine.json", dict(commit=sha, changed=False, installed_at="staged"))
    (stage / "engine/PATCHNOTES.md").write_text("## staged · sha · Summary")
    store.write(stage / "kit/matched.json", ["kit", sha])
    (stage / "kit/engine.txt").write_text("kit")
    for key in ("a", "b"):
        store.save(dict(id=key, state="active", why="ready"))
        (store.CANDIDATES / key / "bot").write_text("old")
    (stage / "candidates/a/bot").write_text("new")
    store.write(stage / "ready.json", {key: dict(source="src", error=key == "b", orders="next") for key in ("a", "b")})
    calls = []

    def respond(_):
        store.write(home / "idle.json", dict(ticket=store.read(home / "request.json")["ticket"], pid=os.getpid()))

    monkeypatch.setattr(daily.time, "sleep", respond)
    monkeypatch.setattr(subprocess, "check_output", lambda _: str(os.getpid()))
    monkeypatch.setattr(subprocess, "run", lambda args, **kw: calls.append(args[-2]))
    daily.activate(sha)
    assert calls == ["stop", "start"]
    installed = store.read(tmp_path / "engine/engine.json")["installed_at"]
    assert (tmp_path / "engine/PATCHNOTES.md").read_text() == f"## {installed} · sha · Summary"
    assert store.read(tmp_path / "engine/engine.json")["round_started"] == "start"
    assert (store.CANDIDATES / "a/bot").read_text() == "new"
    assert not (store.CANDIDATES / "b/bot").exists()
    assert store.candidates()["b"]["state"] == "paused"

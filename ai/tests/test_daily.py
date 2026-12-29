"""Only a trusted successful nightly can replace the installed pair."""
from types import SimpleNamespace

import pytest

from league import store
from league.worlds import daily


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

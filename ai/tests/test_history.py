"""Engine changes, notebook dates and order usage for authors."""

import gzip
from types import SimpleNamespace

import pytest

from league import dashboard, engine, store
from league.history import orders, patches
from league.league import League


@pytest.fixture
def home(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ENGINE", tmp_path / "engine")
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "EVENTS", tmp_path / "events")
    store.write(store.ENGINE / "engine.json", {"commit": "abc"})
    return tmp_path


def test_review_between_engines(home, monkeypatch):
    source = "crates/sdk/src/orders.rs"
    log = (f"\x1edef New order (#15)\n\n{source}\n"
           "\x1eaaa Tests (#14)\ncrates/simulation/src/tests/check.rs\n"
           "\x1ebbb Display (#13)\nweb/app.js\ncrates/harness/src/main.rs")
    (store.ENGINE / "PATCHNOTES.md").write_text("## 2026-12-28 · abc · Earlier.\n")

    def git(*args):
        assert args[-1] == "abc..def"
        return log

    monkeypatch.setattr(engine, "git", git)
    body = "## Why\nReason\n### 🛠️ What\n\nOld text.\n\n## For AI\nHidden"
    monkeypatch.setattr(patches, "subprocess", SimpleNamespace(check_output=lambda *a, **k: body))
    with pytest.raises(ValueError):
        patches.reviewed(home, "def")
    draft = store.read(home / "patches/def.draft.json")
    change, = draft["changes"]
    assert change["text"] == "Old text." and change["source"] == source
    draft["short"] = "One new order."
    change["text"] = ""
    reviewed = home / "patches/def.reviewed.json"
    store.write(reviewed, draft)
    with pytest.raises(ValueError):
        patches.reviewed(home, "def")
    change["text"] = "An order can now be cancelled."
    store.write(reviewed, draft)
    history = patches.reviewed(home, "def")
    assert history.index("cancelled. (#15,") < history.index("Earlier.")
    assert source in history and "Hidden" not in history
    assert patches.reviewed(home, "abc").count("Earlier.") == 1


def test_engine_on_each_note_and_candidate(home):
    legacy = "- 2026-12-28T07:00:00Z `first`: observation\n"
    (home / "notebook.md").write_text(legacy)
    League.write_down(None, "next", "A later note")
    assert League.notebook().splitlines() == [
        legacy.rstrip().replace("observation", "[engine ce54080755d1] observation"),
        (home / "notebook.md").read_text().splitlines()[-1],
    ]
    assert "[engine abc] A later note" in League.notebook()
    card = dict(id="first", name="first", family="", idea="", kind="scratch", parents=[], author=dict(cli="", model="", effort=""),
                created="2026-12-28T07:00:00Z", state="active", why="")
    assert dashboard.shown(card, None)["written_on"] == "ce54080755d1"
    assert patches.written(dict(card, written_on="def")) == "def"


def test_order_counts_are_per_game_and_realm(home):
    store.EVENTS.mkdir()
    source = store.ENGINE / "src/crates/server/src/gameplay/commands/pending_action.rs"
    source.parent.mkdir(parents=True)
    source.write_text("enum PendingAction {\n    Move {\n    Stop(EntityId),\n    Each(Vec<PendingAction>),\n}")
    games = [dict(id=str(i), engine=rev) for i, rev in enumerate(["abc", "abc", "def", "lost"])]
    for game in games[:3]:
        with gzip.open(store.EVENTS / (game["id"] + ".tsv.gz"), "wt") as out:
            for player in [1, 1, 2]:
                out.write(f"orders\t0\t{player}\tMove\tAccepted\t1\n")
            out.write("orders\t1\t1\tMove\tFailed\t1\n")
    result = orders.table([*games, games[0]])
    assert result.splitlines()[2:] == ["abc | Move | 2 | 4 | 2", "abc | Stop | 0 | 0 | 0", "def | Move | 1 | 2 | 1"]
    assert orders.table(games) == result

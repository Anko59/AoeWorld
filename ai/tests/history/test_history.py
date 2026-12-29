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
        legacy.rstrip().replace("`first`", "[engine ce54080755d1] `first`"),
        (home / "notebook.md").read_text().splitlines()[-1],
    ]
    assert "[engine abc] `next`: A later note" in League.notebook()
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


def test_bad_event_log_and_first_game_on_new_build(home):
    from league.authors import desk

    source = store.ENGINE / "src/crates/server/src/gameplay/commands/pending_action.rs"
    source.parent.mkdir(parents=True)
    source.write_text("enum PendingAction {\n    Stop(EntityId),\n}")
    store.EVENTS.mkdir()
    with gzip.open(store.EVENTS / "bad.tsv.gz", "wt") as out:
        out.write("orders\t0\n")
    calls, answers = [], []
    service = SimpleNamespace(league=SimpleNamespace(games=[{"id": "bad"}]), beside=lambda *args: calls.append(args))
    for _ in range(2):
        desk.query(service, SimpleNamespace(answer=answers.append), ["orders"])
    (work, told), = calls
    told(work[0](*work[1:]))
    assert len(answers) == 2 and all("abc | Stop | 0 | 0 | 0" in text for text in answers)


def test_same_revision_different_binary(home):
    meta = dict(commit=patches.DAWN, changed=True, harness_sha256="b" * 64, installed_at="2026-12-30")
    store.write(store.ENGINE / "engine.json", meta)
    text = patches.installed(patches.notes(), meta)
    assert text.startswith("## 2026-12-30 · a30cca4cb367+bbbbbbbb")
    assert patches.written({"written_on": patches.current()}) == "a30cca4cb367+bbbbbbbb"

"""AIs of other people: what is taken from their branch, and what the kit on their computer answers."""

import gzip
import json
import subprocess
import tarfile
from pathlib import Path

import pytest
from league import build, dashboard, games, guests, store
from league.guest import kit as kit_maker
from league.guest import serve

TOOL = Path(serve.__file__).parent / "tool"
CODE = "pub fn new() -> impl Player { Mine }"


@pytest.fixture
def kit(tmp_path, monkeypatch):
    for name, place in {"KIT": tmp_path, "WORK": tmp_path / ".work", "MINE": tmp_path / "mine"}.items():
        monkeypatch.setattr(serve, name, place)
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "ais")
    (tmp_path / ".work").mkdir()
    (tmp_path / "mine" / "src").mkdir(parents=True)
    (tmp_path / "mine" / "src" / "ai.rs").write_text(CODE)
    store.write(tmp_path / "arenas.json", {size: [{"name": "Hills", "package": "p", "cut": [0, 0, 9, 9]}] for size in games.STAGES})
    store.write(tmp_path / "ranking.json", [{"id": "best", "rating": 1700}])
    store.write(tmp_path / "ais" / "best" / "candidate.json", {"id": "best", "decision_hz": 9})
    return serve.Desk()


class Fake:
    def __init__(self):
        self.cards = {"old": {"id": "old", "family": "siege", "author": {}, "created": "2026-01-01"}}


def entry(path, size=10, mode="100644"):
    return {"path": path, "type": "blob", "mode": mode, "size": size, "sha": path}


def test_only_the_source_and_the_card_are_taken_from_a_branch(monkeypatch):
    monkeypatch.setattr(guests, "text", lambda sha: f"text of {sha}")
    names = ("ai.rs", "ai/war.rs", "ai/war/siege.rs", "card.json", "main.rs", "build.rs", "Cargo.toml", "ai/../x.rs", "ai/run.sh", ".cargo/config.toml")
    tree = [entry(f"submission/{p}") for p in names] + [entry("submission/ai/link.rs", mode="120000"), entry("ai.rs"), entry("ais/old/src/ai.rs")]
    assert set(guests.files({"tree": tree})) == {"ai.rs", "ai/war.rs", "ai/war/siege.rs", "card.json"}
    with pytest.raises(ValueError):
        guests.files({"tree": [entry("submission/ai.rs", size=10**7)]})


def test_only_named_people_and_new_commits_are_looked_at(monkeypatch):
    pulls = [{"number": n, "user": {"login": login}, "head": {"sha": sha}} for n, login, sha in ((4, "ann", "1"), (5, "bob", "2"), (6, "eve", "3"))]
    asked = []
    monkeypatch.setattr(guests, "get", lambda path: asked.append(path) or (pulls if path.startswith("pulls") else {"tree": []}))
    assert [row[:3] for row in guests.fetch({"2"}, ["ann", "bob"])] == [("ann", 4, "1")]
    assert asked == ["pulls?state=open&per_page=100", "git/trees/1?recursive=1"], "nothing of a stranger is fetched"


def test_a_guest_is_answered_once_when_it_is_known_how_his_ai_does(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    store.write(tmp_path / "guests.json", ["ann"])
    league, told = Fake(), []
    new = {"id": "g", "name": "Lance", "author": {"by": "ann"}, "pull": 4, "commit": "1", "created": "2026-01-01", "state": "trial", "why": "in its trial duels"}
    league.cards["g"] = new
    service = type("S", (), {"league": league, "beside": lambda self, work, then: then(work[0]())})()
    monkeypatch.setattr(guests, "get", lambda path, body=None: told.append((path, body)) if body else [])
    for state in ("trial", "failed", "failed"):
        new["state"], service.asked = state, 0
        guests.look(service)
    assert [path for path, _ in told] == ["issues/4/comments"] and "does not take part: in its trial duels" in told[0][1]["body"]


def test_a_guest_has_six_ais_a_day(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    store.write(tmp_path / "guests.json", ["ann", "bob"])
    league, asked = Fake(), []
    league.cards |= {str(n): {"id": str(n), "author": {"by": "ann"}, "commit": str(n), "created": store.now()} for n in range(6)}
    service = type("S", (), {"league": league, "beside": lambda self, work, then: work[0]()})()
    monkeypatch.setattr(guests, "fetch", lambda known, allowed: asked.append((known, allowed)))
    guests.look(service)
    guests.look(service)  # not again at once
    assert asked == [({None, *"012345"}, ["bob"])]


def test_a_guests_ai_becomes_a_candidate_that_names_him(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    monkeypatch.setattr(store, "ROOT", tmp_path)
    league = Fake()
    card = json.dumps({"name": "Long\nLance", "idea": "x" * 900, "assistant": "gpt", "decision_hz": 99, "parents": ["old", "no", 3], "id": "../x"})
    made = guests.enter(league, "Ann-B", 4, "abcdef0123", {"ai.rs": CODE, "ai/war.rs": "", "card.json": card}, None)
    assert (made["id"], made["name"], made["decision_hz"], made["parents"], made["state"]) == ("g_annb_abcdef01", "Long Lance", 4.0, ["old"], "new")
    assert len(made["idea"]) == 600 and league.cards[made["id"]] is made
    assert [f.name for f in build.sources(tmp_path / "candidates" / made["id"] / "src")] == ["ai.rs", "war.rs"]
    shown = dashboard.shown(made, None)
    # The page's reader (crates/harness/src/site/tournament/read.rs) looks for the name in `author`.
    assert (shown["commit"], shown["author"]) == ("abcdef0123", {"cli": "guest", "model": "gpt", "effort": "", "by": "Ann-B"})
    broken = guests.enter(league, "bob", 5, "0123456789", {"card.json": "[]"}, None)
    assert (broken["name"], broken["family"], broken["author"]["model"]) == ("An AI by bob", "by bob", "unknown")


def test_only_a_version_that_was_checked_is_sent(kit, monkeypatch):
    sent = []
    monkeypatch.setattr(kit, "outside", lambda what: sent.append(what) or (True, "https://github.com/a/b/pull/3\ncommit " + "a" * 40))
    assert "card.json" in kit.submit()
    store.write(serve.MINE / "card.json", {"name": "Lance", "idea": "Charge.", "assistant": "gpt", "secret": "no"})
    assert "./tool check" in kit.submit() and not sent
    store.write(serve.WORK / "checked.json", {"digest": build.digest(serve.MINE / "src"), "ready": True})
    (serve.MINE / "notes.txt").write_text("private")
    assert "has not beaten today's AI" in kit.submit() and not sent
    assert kit.submit("anyway").startswith("Sent: Lance") and sent == ["submit"]
    store.write(serve.WORK / "better.json", {"digest": build.digest(serve.MINE / "src")})
    assert kit.submit().startswith("Sent: Lance") and len(sent) == 2
    tree = {e["path"]: e["content"] for e in store.read(serve.WORK / "send.json")["tree"]}
    assert set(tree) == {"submission/ai.rs", "submission/card.json"} and "secret" not in tree["submission/card.json"]
    assert store.read(serve.WORK / "sent.json")[0]["commit"] == "a" * 40
    monkeypatch.setattr(kit, "outside", lambda what: (False, "no fork"))
    assert "submission.tar.gz" in kit.submit() and tarfile.open(serve.KIT / "submission.tar.gz").getnames() == ["submission/ai.rs", "submission/card.json"]
    (serve.MINE / "src" / "ai.rs").write_text(CODE + "\nstruct Mine;")
    assert "./tool check" in kit.submit()


def test_a_copy_and_a_file_that_would_be_ignored_are_named(kit, monkeypatch):
    kit.cards = {"best": {"id": "best"}}
    theirs = store.CANDIDATES / "best" / "src"
    (theirs / "ai").mkdir(parents=True)
    (theirs / "ai.rs").write_text("mod war; " + CODE)
    (theirs / "ai" / "war.rs").write_text("struct War;")
    assert "Which one?" in kit.copy("../best") and "now holds the code of best" in kit.copy("best")
    assert (serve.MINE / "src" / "ai" / "war.rs").exists() and next(serve.WORK.glob("before-copy-*/ai.rs")).read_text() == CODE
    store.write(serve.MINE / "card.json", {"name": "Lance", "idea": "Charge.", "assistant": "gpt"})
    store.write(serve.WORK / "checked.json", {"digest": build.digest(serve.MINE / "src"), "ready": True})
    assert "unchanged code of best" in kit.submit("anyway")
    (serve.MINE / "src" / "src").mkdir()
    (serve.MINE / "src" / "src" / "ai.rs").write_text(CODE)
    assert kit.mine().startswith("mine/src/src/ai.rs would be ignored")


def test_only_a_whole_game_won_against_todays_ai_counts(kit, monkeypatch):
    monkeypatch.setattr(serve.desk, "tell", lambda *_: "told")
    monkeypatch.setattr(serve.desk, "verdict", lambda *_: "")
    monkeypatch.setattr(serve.events, "keep", lambda: None)
    for fitness, checking, better in (([0.4, 0.9], False, False), ([0.9, 0.4], True, False), ([0.9, 0.4], False, True)):
        row = {"seats": ["mine", serve.TODAY], "fitness": fitness}
        monkeypatch.setattr(kit, "game", lambda spec, row=row: (type("P", (), {"dir": serve.WORK / "none"})(), row))
        kit.tried({}, checking)
        assert (serve.WORK / "better.json").exists() == better


def test_status_tells_the_place_and_what_is_not_taken_up_yet():
    ais = [{"name": "Lance", "by": "Ann", "commit": "1", "state": "active", "rating": 1600.0, "games": 9, "why": "its program works"},
           {"name": "Top", "state": "champion", "rating": 1700.0, "games": 30}]
    said = serve.told("ann", [{"name": "Lance", "commit": "1", "at": "today"}, {"name": "Bow", "commit": "2", "at": "today"}], {"ais": ais, "updated": "now"})
    assert "Lance: active, place 2 of 2 with a rating of 1600 after 9 large games" in said
    assert "Bow, sent today: the league has not taken it up yet" in said and said.count("Lance") == 1


def test_a_game_has_the_guests_ai_once_and_known_opponents(kit, monkeypatch):
    played = []
    monkeypatch.setattr(kit, "mine", lambda: None)
    monkeypatch.setattr(kit, "tried", lambda spec, checking: played.append(spec) or "Place 1")
    kit.play()
    kit.play("reference", "duel")
    assert sorted(played[0]["seats"]) == sorted(["mine", *["best", "reference"] * 3, "best"]) and sorted(played[1]["seats"]) == ["mine", "reference"]
    assert "No such opponent" in kit.play("../best") and len(played) == 2
    assert kit.card("best")["decision_hz"] == 4.0


def test_the_tool_leaves_a_request_and_says_when_nobody_answers(tmp_path):
    tool = tmp_path / "tool"
    tool.write_text(TOOL.read_text())
    run = lambda *words: subprocess.run(["sh", str(tool), *words], capture_output=True, text=True)
    asked = run("query", "mine-1", "SELECT 'a b'\nFROM events")
    assert asked.returncode == 1 and "./tool start" in asked.stdout
    request = tmp_path / ".work" / "request"
    assert request.read_text().split("\0")[:-1] == ["query", "mine-1", "SELECT 'a b'\nFROM events"]
    assert "still running" in run("check").stdout
    request.unlink()
    (tmp_path / ".work" / "answer").write_text("READY\n")
    assert run("wait").stdout == "READY\n"
    assert "usage" in run("rm").stdout


def test_nothing_private_is_published(tmp_path):
    (tmp_path / "fine.md").write_text("Written by gpt, see https://github.com/a/b, me@users.noreply and /home/someone/x")
    assert kit_maker.found(tmp_path) == []
    with gzip.open(tmp_path / "game.gz", "wt") as out:
        out.write("log of /home/kim/x")
    for name, text in {"key": "ghp_" + "a" * 30, "mail": "a.b@example.com", "civ": '{"dat_blake3": "1"}'}.items():
        (tmp_path / name).write_text(text)
    assert [line.split(":")[0] for line in kit_maker.found(tmp_path)] == ["civ", "game.gz", "key", "mail"]

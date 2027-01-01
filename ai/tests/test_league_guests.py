"""AIs of other people: what is taken from their branch, and what the kit on their computer answers."""

import gzip
import json
import os
import subprocess
import sys
import tarfile
import time
from pathlib import Path
from types import SimpleNamespace

import pytest
from league import build, dashboard, games, guests, store
from league.guest import confine
from league.guest import kit as kit_maker
from league.guest import serve, watch

TOOL = Path(serve.__file__).parent / "tool"
CODE = "pub fn new() -> impl Player { Mine }"


@pytest.fixture
def kit(tmp_path, monkeypatch):
    places = {"KIT": tmp_path, "WORK": tmp_path / ".work", "MINE": tmp_path / "mine", "BOX": tmp_path / "box", "TAKEN": tmp_path / "taken"}
    for name, place in places.items():
        monkeypatch.setattr(serve, name, place)
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "ais")
    (tmp_path / ".work").mkdir()
    (tmp_path / "box").mkdir()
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
    names = ("ai.rs", "ai/war.rs", "ai/war/Siege.rs", "card.json", "main.rs", "build.rs", "Cargo.toml", "ai/../x.rs", "ai/run.sh", ".cargo/config.toml")
    tree = [entry(f"submission/{p}") for p in names] + [entry("submission/ai/link.rs", mode="120000"), entry("ai.rs"), entry("ais/old/src/ai.rs")]
    assert set(guests.files({"tree": tree})) == {"ai.rs", "ai/war.rs", "ai/war/Siege.rs", "card.json"}
    with pytest.raises(ValueError):
        guests.files({"tree": [entry("submission/ai.rs", size=10**7)]})


def test_only_named_people_and_new_commits_are_looked_at(monkeypatch):
    pulls = [{"number": n, "user": {"login": login}, "head": {"sha": sha}} for n, login, sha in ((4, "ann", "1"), (5, "bob", "2"), (6, "eve", "3"))]
    asked = []
    monkeypatch.setattr(guests, "get", lambda path: asked.append(path) or (pulls if path.startswith("pulls") else {"tree": []}))
    assert [row[:3] for row in guests.fetch({"2"}, {"ann": 6, "bob": 6})] == [("ann", 4, "1")]
    assert asked == ["pulls?state=open&per_page=100", "git/trees/1?recursive=1"], "nothing of a stranger is fetched"


@pytest.mark.parametrize("head", ["1", "2"])
def test_a_guest_is_answered_once_when_it_is_known_how_his_ai_does(tmp_path, monkeypatch, head):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    store.write(tmp_path / "guests.json", ["ann"])
    league, told = Fake(), []
    new = {"id": "g", "name": "Lance", "author": {"by": "ann"}, "pull": 4, "commit": "1", "created": "2026-01-01", "state": "trial", "why": "in its trial duels"}
    league.cards["g"] = new
    service = type("S", (), {"league": league, "beside": lambda self, work, then: then(work[0]())})()
    monkeypatch.setattr(guests, "get", lambda path, body=None, method="POST": told.append((path, body)) if body
                        else {"head": {"sha": head}} if path == "pulls/4" else [])
    for state in ("trial", "paused", "failed", "failed"):
        new["state"], service.asked = state, 0
        guests.look(service)
    assert [path for path, _ in told] == ["issues/4/comments", "issues/4/comments", *(["pulls/4"] if head == "1" else [])], "only a finished one without a newer commit closes"
    assert "does not take part: in its trial duels" in told[1][1]["body"]
    assert all(body == {"state": "closed"} for _, body in told[2:])


def test_a_guest_has_six_ais_a_day(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    store.write(tmp_path / "guests.json", ["ann", "bob"])
    league, asked = Fake(), []
    league.cards |= {str(n): {"id": str(n), "author": {"by": "ann"}, "commit": str(n), "created": store.now()} for n in range(6)}
    service = type("S", (), {"league": league, "beside": lambda self, work, then: work[0]()})()
    monkeypatch.setattr(guests, "fetch", lambda known, left: asked.append((known, left)))
    guests.look(service)
    guests.look(service)  # not again at once
    assert asked == [({None, *"012345"}, {"ann": 0, "bob": 6})]


def test_many_pull_requests_at_once_are_not_more_than_six_a_day(monkeypatch):
    pulls = [{"number": n, "user": {"login": "ann"}, "head": {"sha": str(n)}} for n in range(20)]
    monkeypatch.setattr(guests, "get", lambda path: pulls if path.startswith("pulls") else {"tree": []})
    assert len(guests.fetch(set(), {"ann": 6})) == 6 and len(guests.fetch(set(), {"ann": 1})) == 1 and not guests.fetch(set(), {"ann": 0})


def test_a_strange_card_is_a_plain_one(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    monkeypatch.setattr(store, "ROOT", tmp_path)
    for number, card in enumerate(('{"decision_hz": 1' + "0" * 400 + "}", "[" * 100_000, '{"decision_hz": NaN, "name": "a"}', '{"name": "x\\ud800\\u0000\\u001b[31my"}')):
        made = guests.enter(Fake(), "ann", 4, f"{number:010}", {"ai.rs": CODE, "card.json": card}, None)
        assert 0.2 <= made["decision_hz"] <= 4 and made["state"] == "new"
        (tmp_path / "note").write_text(made["name"])
    assert made["name"] == "x [31my"


def test_the_public_repository_is_brought_up_to_date_every_few_hours(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(kit_maker, "shown", lambda league: "as it is now")
    monkeypatch.setattr(kit_maker, "refresh", lambda there: f"published {there}")
    said = []
    roster = ["one"]
    service = SimpleNamespace(league=SimpleNamespace(living=lambda: roster), note=said.append,
                              beside=lambda work, then: then(work[0]()))
    guests.share(service)
    assert not said, "there is no kit here"
    (tmp_path / "kit").mkdir()
    (tmp_path / "kit" / "engine.txt").write_text("1")
    guests.share(service)
    guests.share(service)
    assert said == ["published as it is now"]
    os.utime(tmp_path / "kit" / "shared", (0, 0))
    guests.share(service)
    assert len(said) == 2
    roster.append("new")
    guests.share(service)
    guests.share(service)
    assert len(said) == 3


def test_hand_ins_share_one_publication_per_active_wave(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    kit = tmp_path / "kit"
    kit.mkdir()
    (kit / "engine.txt").write_text("1")
    wave = tmp_path / "lending" / "actions" / "active-wave.json"
    store.write(wave, "first")
    roster, published = ["one"], []
    monkeypatch.setattr(kit_maker, "shown", lambda league: list(league.living()))
    monkeypatch.setattr(kit_maker, "refresh", published.append)
    service = SimpleNamespace(league=SimpleNamespace(living=lambda: roster), note=lambda _: None,
                              beside=lambda work, then: then(work[0]()))
    guests.share(service)
    roster.extend(["two", "three"])
    guests.share(service)
    assert published == [["one"]] and (kit / "deferred").exists()
    store.write(wave, "second")
    monkeypatch.setattr(guests.intake, "look", lambda _: None)
    guests.look(service)
    assert published == [["one"], roster] and not (kit / "deferred").exists()


def test_failed_kit_publication_waits_before_rebuilding(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    kit = tmp_path / "kit"
    kit.mkdir()
    (kit / "engine.txt").write_text("1")
    attempts = []
    service = SimpleNamespace(league=SimpleNamespace(living=lambda: ["new"]), note=lambda _: None,
                              beside=lambda work, then: then(work[0]()))

    def fail(_):
        raise RuntimeError("unavailable")

    monkeypatch.setattr(kit_maker, "shown", attempts.append)
    monkeypatch.setattr(kit_maker, "refresh", fail)
    guests.share(service)
    guests.share(service)
    assert len(attempts) == 1 and not (kit / "shared").exists()
    os.utime(kit / "publishing", (0, 0))
    monkeypatch.setattr(kit_maker, "refresh", lambda _: "published")
    guests.share(service)
    assert len(attempts) == 2 and store.read(kit / "shared") == ["new"]
    assert not (kit / "publishing").exists()


def test_an_ai_with_a_mail_address_in_it_is_left_out_and_the_others_are_published(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "CANDIDATES", tmp_path / "candidates")
    for name, code in {"fine": CODE, "mail": "// ask kim@example.com\n" + CODE}.items():
        (tmp_path / "candidates" / name / "src").mkdir(parents=True)
        (tmp_path / "candidates" / name / "src" / "ai.rs").write_text(code)
    rows = [{"id": name, "name": name, "rating": 1500, "author": {}} for name in ("fine", "mail")]
    (tmp_path / "kit").mkdir()
    out = kit_maker.ais({"cards": rows, "living": {"fine", "mail"}, "rated": rows, "games": []}, tmp_path / "kit")
    assert out == "mail is left out: src/ai.rs: a mail address" and [f.name for f in (tmp_path / "kit" / "ais").iterdir()] == ["fine"]
    assert [row["id"] for row in store.read(tmp_path / "kit" / "ranking.json")] == ["fine"] and kit_maker.found(tmp_path / "kit") == []


def test_a_confined_program_reads_and_writes_nothing_else(tmp_path):
    (tmp_path / "file").write_text("private")
    run = lambda *words: subprocess.run([sys.executable, "-I", str(games.CONFINE), *words], capture_output=True, text=True)
    if confine.MISSING in run("/usr/bin/true").stderr:
        pytest.skip("this kernel has no Landlock")
    assert run("/usr/bin/echo", "runs").stdout == "runs\n"
    for words in (["cat", "file"], ["touch", "new"], ["ln", "-s", "/etc", "link"], ["mkdir", "dir"], ["mv", "file", "other"], ["truncate", "-s0", "file"]):
        assert run(f"/usr/bin/{words[0]}", *[str(tmp_path / w) if w in ("file", "new", "link", "dir", "other") else w for w in words[1:]]).returncode, words
    assert [f.name for f in tmp_path.iterdir()] == ["file"] and (tmp_path / "file").read_text() == "private"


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
    assert "has not beaten the old AI" in kit.submit() and not sent
    assert kit.submit("anyway").startswith("Sent: Lance") and sent == ["submit"]
    store.write(serve.WORK / "better.json", {"digest": build.digest(serve.MINE / "src")})
    assert kit.submit().startswith("Sent: Lance") and len(sent) == 2
    tree = {e["path"]: e["content"] for e in store.read(serve.BOX / "send.json")["tree"]}
    assert set(tree) == {"submission/ai.rs", "submission/card.json"} and "secret" not in tree["submission/card.json"]
    assert store.read(serve.WORK / "sent.json")[0]["commit"] == "a" * 40
    monkeypatch.setattr(kit, "outside", lambda what: (False, "no fork"))
    assert "submission.tar.gz" in kit.submit() and tarfile.open(serve.MINE / "submission.tar.gz").getnames() == ["submission/ai.rs", "submission/card.json"]
    (serve.MINE / "src" / "ai.rs").write_text(CODE + "\nstruct Mine;")
    assert "./tool check" in kit.submit()


def test_what_was_played_counts_not_what_was_written_meanwhile(kit, monkeypatch):
    monkeypatch.setattr(serve, "compiled", lambda source, *_: played.append((source / "ai.rs").read_text()))

    def tried(spec, checking):
        (serve.MINE / "src" / "ai.rs").write_text("fn broken(")
        return "READY"

    played = []
    monkeypatch.setattr(kit, "tried", tried)
    store.write(serve.MINE / "card.json", {"name": "Lance", "idea": "Charge.", "assistant": "gpt"})
    assert kit.check() == "READY" and played == [CODE]
    assert "was not found READY yet" in kit.submit("anyway")


def test_a_copy_and_a_file_that_would_be_ignored_are_named(kit, monkeypatch):
    kit.cards = {"best": {"id": "best"}}
    theirs = store.CANDIDATES / "best" / "src"
    (theirs / "ai").mkdir(parents=True)
    (theirs / "ai.rs").write_text("mod war; " + CODE)
    (theirs / "ai" / "war.rs").write_text("struct War;")
    assert "Which one?" in kit.copy("../best") and "now holds the code of best" in kit.copy("best")
    assert (serve.MINE / "src" / "ai" / "war.rs").exists() and next(serve.MINE.glob("before-copy-*/ai.rs")).read_text() == CODE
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


def test_the_newest_whole_games_can_be_watched(kit, monkeypatch):
    monkeypatch.setattr(serve, "RECORDINGS", 2)
    assert kit.spec("duel", ["reference"])["record"] and "record" not in kit.spec("duel", ["reference"], serve.CHECK_MINUTES)
    for number in (1, 2, 3):
        place = serve.WORK / "recordings" / "ab12" / f"mine-{number}"
        place.mkdir(parents=True)
        (place / "orders.jsonl").write_text('{"header":{"cut":{"min":{"x":5,"y":5},"max":{"x":165,"y":165}}}}\n')
        assert serve.recorded(place.name)
    assert not serve.recorded("mine-4") and sorted(p.name for p in place.parent.iterdir()) == ["mine-2", "mine-3"]
    assert [p.name for p in place.iterdir()] == ["orders.jsonl.gz"]
    game = watch.unpacked(place, serve.WORK / "copy")
    assert watch.page(game).endswith("#x=80&y=80&zoom=0.0625") and (place / "orders.jsonl.gz").exists()


def test_the_art_is_the_pack_that_brings_the_others(tmp_path):
    assert watch.pack(tmp_path) is None
    for path in ("a", "b", "b/buildings", "c", "c/buildings", "c/civilisations"):
        (tmp_path / path).mkdir()
        (tmp_path / path / "manifest.json").write_text("{}")
    assert watch.pack(tmp_path).name == "c"


def test_watch_shows_a_game_to_this_computer_only_and_follows_no_link(tmp_path):
    (tmp_path / "bin").mkdir()
    # What docker was asked, and a server that ends when it was looked at three times.
    (tmp_path / "bin" / "docker").write_text(
        'case "$1" in run) shift; printf "%s\\n" "$@" > "$KIT/asked" ;; image) echo 00ff; echo ab12cd34ef567890 ;; logs) echo "ART yes"; echo "PAGE /?play=1" ;;\n'
        'inspect) echo x >> "$KIT/looked"; [ $(wc -l < "$KIT/looked") -lt 3 ] && echo true ;; esac\nexit 0\n'
    )
    for name in ("open", "xdg-open"):
        (tmp_path / "bin" / name).write_text("exit 0\n")
    for file in (tmp_path / "bin").iterdir():
        file.chmod(0o755)
    kit, art = tmp_path / "kit", tmp_path / "my art"
    for folder in (kit / "maps", kit / ".work" / "recordings" / "ab12cd34ef56" / "mine-3", art / "local-assets" / "packs"):
        folder.mkdir(parents=True)
    (kit / "tool").write_text(TOOL.read_text())
    (kit / "engine.txt").write_text("ab12cd34ef567890\n")
    (kit / ".work" / "recordings" / "ab12cd34ef56" / "mine-3" / "orders.jsonl.gz").write_text("")
    surroundings = {**os.environ, "PATH": f"{tmp_path / 'bin'}:/usr/bin:/bin", "HOME": str(tmp_path), "KIT": str(kit)}
    run = lambda *words: subprocess.run(["sh", "kit/tool", "watch", *words], cwd=tmp_path, env=surroundings, capture_output=True, text=True).stdout
    assert "mine-3" in run("../mine-9") and "no folder packs" in run("mine-3", "kit") and not (kit / "asked").exists()
    assert "READY: http://127.0.0.1:8377/?play=1" in run("mine-3", "my art")
    asked = (kit / "asked").read_text().splitlines()
    assert [asked[n + 1] for n, word in enumerate(asked) if word == "-p"] == ["127.0.0.1:8377:8377"]
    mounts = [asked[n + 1] for n, word in enumerate(asked) if word == "-v"]
    assert mounts[-1] == f"{art}/local-assets:/league/watch/local-assets:ro" and all(m.endswith(":ro") for m in mounts) and "aoeworld-ai-kit:ab12cd34ef567890" in asked
    (kit / ".work" / "civilisations.json").write_text("{}")
    run("mine-3", "my art")
    asked = (kit / "asked").read_text().splitlines()
    assert f"{kit}/.work/civilisations.json:/civilisations.json:ro" in asked and f"{art}/local-assets:/league/watch/local-assets:ro" in asked
    here = tmp_path / "watch"
    (here / "local-assets" / "packs").mkdir(parents=True)
    (here / "web").mkdir()
    assert watch.beside(here, tmp_path / "none", tmp_path) == here
    home = watch.beside(here, kit / ".work" / "civilisations.json", tmp_path)
    assert (home / "local-assets" / "civilisations.json").read_text() == "{}" and (home / "web").resolve() == here / "web"
    assert (home / "local-assets" / "packs").resolve() == here / "local-assets" / "packs"
    (kit / "asked").unlink()
    (kit / ".work" / "recordings" / "ab12cd34ef56" / "mine-4").symlink_to(art)
    (art / "orders.jsonl.gz").write_text("")
    assert "link to another place" in run("mine-4") and not (kit / "asked").exists()


def test_a_trial_of_the_kit_leaves_the_guests_branch_alone(tmp_path, monkeypatch):
    asked = []
    monkeypatch.setattr(kit_maker, "api", lambda method, path, body=None: asked.append((method, path)) or {"object": {"sha": "p"}, "tree": [], "sha": "c"})
    monkeypatch.setattr(kit_maker.subprocess, "run", lambda *_, **__: type("R", (), {"stdout": '{"login": "a", "id": 1}'})())
    (tmp_path / "README.md").write_text("fine")
    kit_maker.publish(tmp_path, "trial-1")
    assert asked[-1] == ("POST", "git/refs") and not any(method == "PATCH" for method, _ in asked)


def test_a_long_list_of_files_goes_up_in_parts_and_starts_from_nothing(tmp_path, monkeypatch):
    trees, commits = [], []

    def api(method, path, body=None):
        if path == "git/trees":
            trees.append(body)
            return {"sha": f"t{len(trees)}"}
        if path == "git/commits":
            commits.append(body)
        return {"object": {"sha": "p"}, "tree": [], "sha": "c"}

    monkeypatch.setattr(kit_maker, "api", api)
    monkeypatch.setattr(kit_maker, "TREE_PART", 2)
    monkeypatch.setattr(kit_maker.subprocess, "run", lambda *_, **__: type("R", (), {"stdout": '{"login": "a", "id": 1}'})())
    for name in "abcde":
        (tmp_path / name).write_text(name)
    kit_maker.publish(tmp_path)
    assert [[entry["path"] for entry in body["tree"]] for body in trees] == [["a", "b"], ["c", "d"], ["e"]]
    assert [body.get("base_tree") for body in trees] == [None, "t1", "t2"], "a file of the last time does not stay"
    assert commits[0]["tree"] == "t3"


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


def test_a_slow_computer_gets_more_time_and_a_stopped_game_says_so(tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ALONE", True)
    asked = [sys.executable, "-c", "from league import games; print(games.PATIENCE)"]
    paths = {**os.environ, "PYTHONPATH": str(Path(games.__file__).parents[1])}
    assert [int(subprocess.run(asked, capture_output=True, text=True, env={**paths, **more}).stdout) for more in ({}, {"AOE_LEAGUE_ALONE": "1"})] == [1, 6]
    played = games.Game.__new__(games.Game)
    played.dir, played.memory, played.scope, played.frozen, played.late = tmp_path, 0, "none", None, False
    played.started, played.limit = time.time() - 61, 60
    with open(tmp_path / "log", "wb") as played.log:
        played.process = subprocess.Popen(["sleep", "60"], start_new_session=True)
        assert played.done() and played.late
    assert "stopped, because it took over 1 minutes of real time" in serve.desk.tell(played, None, "mine", None)


def test_kit_order_table_and_engine_on_the_hand_in(kit, monkeypatch):
    (serve.KIT / "ORDERS.md").write_text("order counts")
    assert kit.do(["orders"]) == "order counts"
    monkeypatch.setattr(kit, "outside", lambda what: (True, "commit " + "a" * 40))
    store.write(serve.MINE / "card.json", dict(name="AI", assistant="model", idea="sea"))
    monkeypatch.setenv("AOE_ENGINE", "a" * 16)
    store.write(serve.WORK / "checked.json", dict(digest=build.digest(serve.MINE / "src"), ready=True))
    for image, expected in [("b" * 16, "unknown"), ("a" * 16, "e" * 40)]:
        store.write(serve.KIT / "revision.json", [image, "e" * 40])
        assert kit.submit("anyway").startswith("Sent:")
        tree = store.read(serve.BOX / "send.json")["tree"]
        card = next(json.loads(e["content"]) for e in tree if e["path"] == "submission/card.json")
        assert guests.revision(card) == expected


def test_public_report_travels_with_guest_submission_once(kit, tmp_path, monkeypatch):
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "GAMES", tmp_path / "games")
    monkeypatch.setattr(store, "EVENTS", tmp_path / "events")
    monkeypatch.setenv("AOE_ENGINE", "a" * 16)
    store.write(tmp_path / "revision.json", ["a" * 16, "e" * 40])
    store.GAMES.mkdir()
    store.EVENTS.mkdir()
    (store.GAMES / "mine-1.json.gz").write_bytes(b"practice notes")
    (store.EVENTS / "mine-1.tsv.gz").write_bytes(b"practice events")
    kit.practice = [dict(id="mine-1", seed=3, arena="bay", engine="e" * 40, stage="duel", game_minutes=10,
                         seats=["mine", "reference"], places=[2, 1], civilisations=[None, None])]
    assert "public" in kit.do(["report", "bug", "claim", "mine-1", "tick=32", "1", "34"])
    monkeypatch.setattr(kit, "outside", lambda what: (True, "commit " + "a" * 40))
    store.write(serve.MINE / "card.json", dict(name="AI", assistant="model", idea="sea"))
    store.write(serve.WORK / "checked.json", dict(digest=build.digest(serve.MINE / "src"), ready=True))
    store.write(tmp_path / "revision.json", ["a" * 16, "f" * 40])  # the hand-in may come on a later engine
    assert kit.submit("anyway").startswith("Sent:")
    payload = {e["path"]: e["content"] for e in store.read(serve.BOX / "send.json")["tree"]}
    assert "submission/reports.jsonl" in payload
    claim = json.loads(payload["submission/reports.jsonl"])
    payload["submission/reports.jsonl"] = 'null\n' + json.dumps(dict(claim, author="other", evidence=["../x"], closed=True))
    monkeypatch.setattr(guests, "text", payload.__getitem__)
    for commit in ["b", "c"]:
        files = guests.files({"tree": [entry(path) for path in payload]})
        card = guests.enter(Fake(), "ann", 5, commit * 40, files, None)
        assert not (store.CANDIDATES / card["id"] / "src/reports.jsonl").exists()
    row, = store.lines(tmp_path / "bugs/reports.jsonl")
    assert (row["guest"], row["author"], row["engine"], row["tick"], row["unit"]) == ("ann", "g_ann_bbbbbbbb", "e" * 40, 32, 34)
    assert row["notes"]["seed"] == 3 and not row["evidence"] and "closed" not in row
    assert row["notes"]["civilisations"] == [None, None]
    notes, = (serve.WORK / "bugs/evidence").iterdir()
    assert notes.read_bytes() == b"practice notes"


def test_guest_report_transfer_continues_on_the_next_hand_in(tmp_path, monkeypatch):
    from league.history import reports

    for text in ["one", "two"]:
        reports.record(["balance", text], "mine", [], tmp_path, guest=True, engine="a" * 40)
    first, second = reports.hand_in(tmp_path).splitlines()
    monkeypatch.setattr(reports, "TRANSFER", len(first) + 1)
    assert reports.hand_in(tmp_path) == first
    reports.sent(tmp_path, first)
    assert reports.hand_in(tmp_path) == second
    reports.sent(tmp_path, second)
    assert reports.hand_in(tmp_path) == ""

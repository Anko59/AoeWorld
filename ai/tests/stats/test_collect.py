"""The statistics of a finished game: what the minutes say, what the event log adds, and that a
game is summarised once."""

import gzip
import json
import os

import pytest
from league import stats, store
from league.authors import events
from league.stats import land, names

ROWS = """events\t0\t4\tstart\tTownCenter\t1\t10\t20\t\t\t
events\t0\t9\tstart\tTownCenter\t2\t90\t20\t\t\t
events\t0\t4\tstart\tSteward\t3\t11\t20\t\t\t
events\t0\t4\tresearched\tWheelbarrow\t\t\t\t\t\t
events\t900\t9\ttrained\tSteward\t60\t90\t20\t\t\t
events\t700\t4\ttrained\tArcher\t4\t11\t21\t\t\t
events\t700\t4\ttrained\tArcher\t5\t11\t22\t\t\t
events\t1300\t9\tlost\tVillager\t6\t90\t21\t4\t4\tArcher
events\t1300\t9\tlost\tHouse\t7\t90\t22\t4\t4\tArcher
events\t1300\t9\tlost\tVillager\t8\t90\t23\t\t\t
events\t1500\t4\tconverted\tArcher\t30\t50\t50\t9\t\t
events\t1500\t9\ttaken\tArcher\t31\t50\t50\t4\t\t
events\t1600\t4\tconverted\tVillager\t40\t50\t50\t9\t\t
events\t1600\t9\ttaken\tVillager\t40\t50\t50\t4\t\t
events\t1600\t4\tcaptured\tTownCenter\t2\t90\t20\t9\t\t
events\t3100\t4\tlost\tSteward\t3\t11\t20\t9\t12\tVillager
events\t3200\t4\tresearched\tLoom\t\t\t\t\t\t
orders\t20\t4\tStewardSettings\tAccepted\t1\t3\t\t\t\t{}
units\t5\t4\t10\tVillager\tFarming\t30\t33\t25\t25\t\t\tFood
units\t6\t4\t10\tVillager\tIdle\t30\t33\t25\t25\t\t
realms\t5\t4\t1\tFeudal\t100\t50\t30\t20\t20\t25\t18\t3\t90\t2\t400\t200\t100\t60\t40
"""


@pytest.fixture
def root(tmp_path, monkeypatch):
    for name in ("MAPS", "GAMES", "EVENTS", "RESULTS"):
        monkeypatch.setattr(store, name, tmp_path / name.lower())
    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "ENGINE", tmp_path / "engine")
    names.catalogue.cache_clear()


def sample(minute, *census):
    def seat(units, at):
        features = {"age": 1.0 if minute >= 10 else 0.0, "kills": float(minute if at == 0 else 0), "losses": 0.0}
        return {"alive": bool(units), "census": units, "closeness": 0.9 if at == 0 else 0.1, "features": features}

    return {"tick": minute * 600, "seats": [seat(units, i) for i, units in enumerate(census)]}


def played(name="g1", log=True):
    series = [sample(m, {"Villager": 12, "Archer": m, "TownCenter": 1}, {"Villager": 5} if m < 20 else {}) for m in range(41)]
    line = {
        "seats": 2,
        "spec": {"id": name, "stage": "ffa20", "purpose": "league", "seats": ["ann", "bob"], "seed": 7,
                 "arena": {"name": "Po Valley", "package": "abc", "cut": [0, 0, 4, 4], "water": True}},
        "programs": {"civilisations": ["Maya", None], "seats": [{"player": 4}, {"player": 9}]},
        "result": {"series": series, "winners": [4], "ended_at_tick": 24000,
                   "elimination_order": [{"player": 9, "tick": 12000}]},
    }
    for folder in (store.GAMES, store.EVENTS):
        folder.mkdir(exist_ok=True)
    with gzip.open(store.GAMES / f"{name}.json.gz", "wt") as out:
        json.dump(line, out)
    if log:
        with gzip.open(store.EVENTS / f"{name}.tsv.gz", "wt") as out:
            out.write(ROWS)


def kept(name="g1"):
    return store.read(store.RESULTS / "statistics" / f"{name}.json")


def test_the_minutes_say_who_lived_and_what_stood(root):
    played(log=False)
    assert stats.collect([{"id": "g1", "finished_at": "2026-12-30T10:00:00Z", "engine": "abc123"}]) == 1
    row = kept()
    assert row["finished"] == "2026-12-30T10:00:00Z" and "events" not in row and row["engine"] == "abc123"
    assert row["alive"][0] == 2 and row["alive"][20] == 1 and row["lead"] == 0 and row["won"]
    assert row["at"][:3] == [0, 5, 10] and row["census"][1] == {"Villager": 17, "Archer": 5, "TownCenter": 1}
    ann, bob = row["seats"]
    assert (ann["civ"], ann["place"], ann["out"], ann["ages"], ann["army"]) == ("Maya", 1, None, [10, None, None], 40)
    assert (bob["civ"], bob["place"], bob["out"], bob["army"]) == (None, 2, 20.0, 0)


def test_trained_and_lost_between_samples_is_a_soldier(root):
    played()
    with gzip.open(store.EVENTS / "g1.tsv.gz", "at") as out:
        out.write("events\t24100\t4\ttrained\tBogHunter\t99\t11\t21\t\t\t\n")
        out.write("events\t24110\t4\tlost\tBogHunter\t99\t11\t21\t9\t1\tArcher\n")
    stats.collect([])
    row = kept()
    assert "BogHunter" in row["own"]
    assert row["events"]["razed"] == {"0": 1}


def test_the_event_log_adds_kills_conquests_and_managers(root):
    played()
    stats.collect([])
    row = kept()
    said = row["events"]
    assert [seat["start"] for seat in row["seats"]] == [[10, 20], [90, 20]]
    assert said["trained"] == {"Archer": {"0": 2}, "Steward": {"0": 1}}
    assert said["duels"] == {"Archer>Villager": 1, "Archer>House": 1, "Villager>Steward": 1}
    assert said["alone"] == {"Villager": 1}, "one died of nobody's hand"
    assert said["monks"] == {"0": 1} and said["changed"] == {"0": 1}, "a convert has a new number"
    assert said["razed"] == {"0": 1}, "a unit that died is no razed building"
    assert said["towns"] == {"0": 1} and said["first_research"] == {"Loom": 1}, "what a realm holds at the start was not researched"
    assert said["gathers"] == {"5": {"Food": 1}} and said["delivered"] == {"5": [1, 200, 100, 60, 40]}
    assert said["tasks"] == {"5": {"Farming": 1}}
    assert said["realms"] == {"5": [1, 100, 50, 30, 20, 400]}
    assert said["managers"]["Steward"] == {"made": 2, "lost": 1, "lived": 8, "first": [0, 1], "trained": 1, "trainers": 1,
                                           "orders": {"StewardSettings": 1}}


def test_a_game_is_read_again_only_for_a_log_it_has_not_seen(root):
    played(log=False)
    assert stats.collect([]) == 1 and stats.collect([]) == 0
    with gzip.open(store.EVENTS / "g1.tsv.gz", "wt") as out:
        out.write(ROWS)
    assert stats.collect([]) == 1 and stats.collect([]) == 0
    (store.EVENTS / "g1.tsv.gz").unlink()
    assert stats.collect([]) == 0 and "events" in kept(), "what was read stays when the log goes"


def test_a_log_that_has_to_go_is_read_first(root, monkeypatch):
    played()
    monkeypatch.setattr(events, "MOST_BYTES", 10)
    monkeypatch.setattr(events.games, "keep_recordings", lambda: None)
    events.keep()
    assert not (store.EVENTS / "g1.tsv.gz").exists() and kept()["events"]["towns"] == {"0": 1}


def test_a_broken_game_or_log_stops_nothing(root):
    played("g1", log=False)
    played("g2")
    (store.GAMES / "g1.json.gz").write_bytes(b"not gzip")
    (store.EVENTS / "g2.tsv.gz").write_bytes((store.EVENTS / "g2.tsv.gz").read_bytes()[:-20])
    told = []
    assert stats.collect([], note=told.append) == 1
    assert len(told) == 1 and "g1" in told[0]
    assert kept("g2")["events"] is None and stats.collect([]) == 0


def test_nothing_that_fails_stops_the_league(root, monkeypatch):
    played()

    def broken(*_):
        raise ZeroDivisionError("made up")
    monkeypatch.setattr(land, "keep", broken)
    stats.summarise_before_removal("g1")
    told = []
    stats.beside_the_league([], told.append)
    stats.WORKER.join(timeout=30)
    assert len(told) == 1 and "made up" in told[0]
    monkeypatch.setattr(stats, "collect", broken)
    stats.beside_the_league([], told.append)
    stats.WORKER.join(timeout=30)
    assert len(told) == 2


def test_the_land_of_a_map_is_drawn_from_its_water(root, monkeypatch):
    monkeypatch.setattr(land, "SIZE", 4)
    level = {"samples_per_axis": 64}
    store.write(store.MAPS / "abc.json", {"estimate": {"tiles_per_side": 128}, "environment": {"water": {"levels": [level]}}})
    west = [100 if x < 4 else 0 for _ in range(64) for x in range(64)]
    store.write(store.MAPS / "pages/abc/water/0-0-0.json",
                {"width": 64, "ocean_coverage_percent": west, "inland_coverage_percent": [0] * 4096})
    land.keep(store.RESULTS / "maps", {"name": "Po Valley", "package": "abc", "cut": [0, 0, 16, 16]})
    assert store.read(store.RESULTS / "maps/abc-0-0-16-16.json")["water"] == ["1100"] * 4


def test_an_old_name_of_a_civilisations_unit_is_read_from_the_catalogue(root):
    units = [{"id": 900, "name": "Made-up Bowman", "kind": "unit", "available": True, "building": 87},
             {"id": 800, "name": "Made-up Raft", "kind": "unit", "available": True, "building": 45}]
    row = {"unit_class": 0, "locations": []}
    store.write(store.ROOT / "civilisations.json", {"civilisations": [
        {"name": "Maya", "era": "one", "tree": units, "objects": {"900": row, "800": row}}]})
    name = names.namer(["Maya"], {"King"})
    built_in = len(names.roster())
    assert name("ImportedLand000") == name(f"NativeUnit{built_in}") == "MadeUpBowman"
    assert name("ImportedNaval000") == "MadeUpRaft" and names.navy() == {"MadeUpRaft"}
    assert name("Archer") == "Archer" and name("ImportedLand007") == "ImportedLand007"
    before = names.namer(["Maya"], set())
    assert before(f"NativeUnit{built_in - 1}") == "MadeUpBowman", "one kind less before the King"
    assert name("Captain") == "Captain" and name("Admiral") == "Admiral"
    old = names.namer(["Maya"], {"General"})
    assert [old(k) for k in ("General", "Captain", "Admiral")] == ["Captain", "Admiral", "HighAdmiral"]
    played(log=False)
    with gzip.open(store.GAMES / "g1.json.gz", "rt") as text:
        line = json.load(text)
    for sample_ in line["result"]["series"]:
        sample_["seats"][0]["census"]["ImportedLand000"] = 2
    with gzip.open(store.GAMES / "g1.json.gz", "wt") as out:
        json.dump(line, out)
    stats.collect([])
    said = kept()
    assert said["own"] == ["MadeUpBowman"] and said["own_ships"] == []
    assert said["census"][0]["MadeUpBowman"] == 2
    seat = said["seats"][0]
    assert (seat["soldier_minutes"], seat["own_minutes"]) == (820 + 82, 82)


def test_broken_games_neither_stop_the_others_nor_are_told_twice(root):
    for name in ("a1", "a2", "b"):
        played(name, log=False)
    for name in ("a1", "a2"):
        whole = bytearray((store.GAMES / f"{name}.json.gz").read_bytes())
        whole[20:40] = bytes(20)
        (store.GAMES / f"{name}.json.gz").write_bytes(bytes(whole))
    told = []
    assert stats.collect([], most=1, note=told.append) == 1 and kept("b")
    assert stats.collect([], most=1, note=told.append) == 0 and len(told) == 2


def test_a_game_played_again_or_an_old_summary_is_made_anew(root, monkeypatch):
    played(log=False)
    stats.collect([])
    monkeypatch.setattr(stats, "VERSION", 99)
    stats.COMPLETE.clear()
    assert stats.collect([]) == 1 and kept()["v"] == 99
    played(log=False)
    later = (store.RESULTS / "statistics/g1.json").stat().st_mtime_ns + 1_000_000
    os.utime(store.GAMES / "g1.json.gz", ns=(later, later))
    assert stats.collect([]) == 1


def test_what_a_log_said_stays_when_the_summary_is_older_than_the_code(root, monkeypatch):
    played()
    stats.collect([])
    (store.EVENTS / "g1.tsv.gz").unlink()
    monkeypatch.setattr(stats, "VERSION", 99)
    stats.COMPLETE.clear()
    assert stats.collect([]) == 0 and kept()["events"]

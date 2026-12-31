"""Observations are separate from accepted league results."""
import pytest
from league.guest.lending import worker


def test_measure_only_a_public_game_with_a_reference_seat():
    revision = "a" * 40
    spec = dict(id="game", seats=["reference", "other"], arena={"name": "hill"}, public=True,
                final=False, purpose="league", record=True)
    worker.check_draw(spec, revision)
    worker.check_draw(dict(spec, seats=["reference", "other", "reference"]), revision)
    for change in (dict(final=True), dict(public=False), dict(purpose="practice"), dict(arena={"save": "old"}),
                   dict(seats=["other"]), dict(seat_civilisations=[1])):
        with pytest.raises(ValueError):
            worker.check_draw({**spec, **change}, revision)
    with pytest.raises(ValueError):
        worker.check_draw(spec, revision[:16])
    line = dict(result={"ended_at_tick": 750}, programs={"civilisations": ["North", "South"]})
    sample = worker.observation(spec, revision, line, {"ticks": 750, "rows": {"size.units": 30}})
    assert len(sample.pop("result")) == 64 and sample.pop("scenes") == {}
    assert sample == dict(id="game", size=2, engine=revision, ais=spec["seats"], map="hill",
                          game_minutes=1.25, ticks=750, rows={"size.units": 30})
    with pytest.raises(ValueError):
        worker.observation(spec, revision, line, {"ticks": 751})


def test_only_matching_verified_games_reach_the_public_scene_draw(tmp_path, monkeypatch):
    import io
    import json
    import tarfile
    import zipfile
    from league import store
    from league.guest.lending import hosted, observations, draw

    monkeypatch.setattr(store, "ROOT", tmp_path)
    monkeypatch.setattr(store, "RESULTS", tmp_path / "results")
    revision = "a" * 40
    package = "b" * 64
    arena = dict(name="hill", package=package, cut=[64, 32, 480, 480])
    spec = dict(id="lend-0123456789abcdef-4-00", seats=["other", "reference"], arena=arena, public=True,
                final=False, purpose="league", record=True)
    line = dict(result={"ended_at_tick": 6000}, programs={"civilisations": ["North", "South"]})
    stage = dict(version=1, tick=6000, resources=None, units=[], buildings=[], players=[{}, {}], civilisations={})
    sample = worker.observation(spec, revision, line, dict(ticks=6000, scenes=[stage],
                                rows={"size.units": 30}, reference={"size.units": 7}, phase_us={"movement": 42}))
    digest = hosted.digest(line["result"])
    name = spec["id"]
    for entry in ("../" + name, "wrong", name):
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w") as data:
            data.writestr(entry + ".json", json.dumps(sample))
        if entry != name:
            with pytest.raises(ValueError):
                observations.samples(archive.getvalue(), [name])
    saved = observations.samples(archive.getvalue(), [name])[name]
    for wrong in (dict(ais=spec["seats"][::-1]), dict(engine="c" * 40), dict(result="0" * 64),
                  dict(map="elsewhere"), dict(reference={"size.units": "text"})):
        with pytest.raises(ValueError):
            observations.attach({}, {**saved, **wrong}, spec, revision, line["result"], digest)
    row = dict(engine=revision)
    observations.attach(row, saved, spec, revision, line["result"], digest)
    assert row["observation"]["reference"] == {"size.units": 7}
    assert observations.recent() == []
    observations.keep(row, spec)
    assert row == {"engine": revision}
    counters, = store.lines(store.RESULTS / "observations.jsonl")
    assert counters["id"] == name and counters["reference"] == {"size.units": 7}
    kit = tmp_path / "kit"
    (kit / "maps").mkdir(parents=True)
    observations.publish(kit, {"ranked": [dict(arena, save="private")]})
    assert draw.draw(kit, tmp_path, 1) is None
    arenas = {"ranked": [arena]}
    (kit / "arenas.json").write_text(json.dumps(arenas))
    observations.publish(kit, arenas)
    with tarfile.open(kit / f"maps/{package[:12]}.tar.xz", "w:xz") as archive:
        archive.addfile(tarfile.TarInfo("../nightly.json"))
    with pytest.raises(ValueError, match="Unexpected kit map entry"):
        draw.draw(kit, tmp_path, 1)
    assert not (tmp_path / "nightly.json").exists()
    with tarfile.open(kit / f"maps/{package[:12]}.tar.xz", "w:xz") as archive:
        archive.addfile(tarfile.TarInfo(package + ".json"))
    assert draw.draw(kit, tmp_path, 1) == dict(stage="early", package=package, seats=2)
    result = json.loads((tmp_path / "ranked/early.json").read_text())
    assert result["list"] == stage and result["commit"] == revision
    assert result["cut"] == dict(min=dict(x=64, y=32), max=dict(x=544, y=512))


def test_bad_counters_do_not_cost_a_valid_ranked_score():
    import io
    import zipfile
    from league.guest.lending import hosted

    def bundle(file, contents):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as archive:
            archive.writestr(file, contents)
        return data.getvalue()

    batch = "a" * 16
    name = f"lend-{batch}-3-00"
    game = dict(id=name, seats=["reference"] * 20, stage="ffa20", arena={"name": "hill"}, public=True,
                final=False, purpose="league", record=True)
    issued = dict(batch=batch, engine="e", revision="a" * 40, games={name: game}, lanes=1, pilot=False)

    def unpack(data, spec):
        assert data == b"score" and spec == game
        return dict(result={"ended_at_tick": 40}), dict(id=name), {}, None

    for bad in (b"bad zip", bundle(name + ".json", b"{}"), bundle("../wrong.json", b"{}")):
        group = hosted.read_group(bundle(name, b"score"), issued, 0, set(), unpack, bad)
        assert group[name][2] == dict(engine=issued["revision"], id=name)

"""Observations are separate from accepted league results."""
import pytest
from league.guest.lending import worker


def test_measure_only_a_public_game_with_a_reference_seat():
    revision = "a" * 40
    spec = dict(id="game", seats=["reference", "other"], arena={"name": "hill"}, public=True,
                final=False, purpose="league", record=True)
    worker.check_draw(spec, revision)
    for change in (dict(final=True), dict(public=False), dict(purpose="practice"), dict(arena={"save": "old"}),
                   dict(seats=["other"]), dict(seat_civilisations=[1])):
        with pytest.raises(ValueError):
            worker.check_draw({**spec, **change}, revision)
    with pytest.raises(ValueError):
        worker.check_draw(spec, revision[:16])
    line = dict(result={"ended_at_tick": 750}, programs={"civilisations": [None, None]})
    sample = worker.observation(spec, revision, line, {"ticks": 750, "rows": {"size.units": 30}})
    assert sample == dict(id="game", size=2, engine=revision, ais=spec["seats"], map="hill",
                          game_minutes=1.25, ticks=750, rows={"size.units": 30})
    with pytest.raises(ValueError):
        worker.observation(spec, revision, line, {"ticks": 751})

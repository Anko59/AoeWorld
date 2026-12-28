import time

import aoeworld
import pytest


def observe(client, needs):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        decision = client.wait_decision(timeout=2)
        if decision is not None and needs(decision.world):
            return decision.world
    pytest.fail("production state did not arrive")


def test_mixed_production_orders_and_entry_id_cancellation(server, secret):
    info = aoeworld.start_match(server, secret, ["ai"], tiles_per_side=500, seed=3)
    villager = aoeworld.UnitKind.VILLAGER
    loom = aoeworld.Tech.LOOM
    with aoeworld.connect(server, info.slots[0].token, decision_hz=5) as client:
        world = observe(client, lambda world: world.town_center() is not None)
        center = world.town_center()
        assert world.economy.spies_gold == 0
        assert world.economy.spies_targets == []
        assert world.economy.spies_kings == []
        gold = world.economy.gold
        client.train(center.id, villager)
        client.research(center.id, loom)
        client.train(center.id, villager)
        world = observe(client, lambda world: world.town_center().queue_length == 3)
        queue = world.town_center().production_queue
        assert [entry[1:3] for entry in queue] == [
            (villager, None),
            (None, loom),
            (villager, None),
        ]
        assert world.town_center().queued_technologies == [loom]
        assert world.town_center().researching is None
        assert world.economy.gold == gold - 50

        client.cancel_production(center.id, queue[1][0])
        world = observe(client, lambda world: world.town_center().queue_length == 2)
        assert [entry[0] for entry in world.town_center().production_queue] == [
            queue[0][0],
            queue[2][0],
        ]
        assert world.economy.gold == gold


def test_catalogue_includes_the_same_lines_classes_and_prices_as_the_game():
    catalog = aoeworld.Catalogue(b"", b"")
    site = aoeworld.BuildingKind.BARRACKS
    unit = aoeworld.UnitKind
    tower = aoeworld.BuildingKind.WATCH_TOWER
    assert catalog.current_building(tower, []) == tower
    assert catalog.current_building(tower, [aoeworld.Tech.GUARD_TOWER]) == aoeworld.BuildingKind.GUARD_TOWER
    assert site in catalog.buildings()
    assert catalog.building(site)[0] == "Barracks"
    assert unit.MILITIA in catalog.trainable(site)
    options = catalog.training_options(site, aoeworld.Age.FEUDAL, [aoeworld.Tech.MAN_AT_ARMS])
    assert unit.MILITIA not in options
    assert unit.MAN_AT_ARMS in options
    name, portrait, profile = catalog.unit(unit.MAN_AT_ARMS)
    assert name and portrait
    assert profile.soldier and profile.class_name == "Infantry"
    assert profile.line == unit.MILITIA
    assert profile.strength > 0
    assert catalog.current(unit.MILITIA, [aoeworld.Tech.MAN_AT_ARMS]) == unit.MAN_AT_ARMS
    assert catalog.build_place(site) is not None
    cell = catalog.train_place(site, unit.MILITIA)
    assert cell is not None and cell == catalog.train_place(site, unit.MAN_AT_ARMS)
    assert catalog.unit_cost(unit.MILITIA, []) == aoeworld.unit_cost(unit.MILITIA)
    with pytest.raises(ValueError):
        aoeworld.Catalogue(b"broken", b"")

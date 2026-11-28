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

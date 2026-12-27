import math
import threading
import time

import pytest

import aoeworld
from aoeworld import BuildingKind, ResourceKind, UnitKind


def new_match(server, secret, slots, seed=3):
    return aoeworld.start_match(server, secret, slots, tiles_per_side=500, seed=seed)


def test_start_match_assigns_tokens_and_spread_start_positions(server, secret):
    info = new_match(server, secret, ["human", "ai", "ai"])
    assert [slot.kind for slot in info.slots] == ["human", "ai", "ai"]
    assert [slot.player for slot in info.slots] == [0, 1, 2]
    assert len({slot.token for slot in info.slots}) == 3
    assert all(len(slot.token) == 48 for slot in info.slots)
    assert info.tiles_per_side == 500
    starts = [slot.start_tile for slot in info.slots]
    for i, a in enumerate(starts):
        for b in starts[i + 1 :]:
            assert max(abs(a[0] - b[0]), abs(a[1] - b[1])) > 60, starts


def test_match_requires_the_secret_and_valid_slots(server, secret):
    with pytest.raises(aoeworld.AoeError):
        aoeworld.start_match(server, "wrong-secret-wrong-secret", ["ai"])
    with pytest.raises(ValueError):
        aoeworld.start_match(server, secret, ["robot"])


def test_a_wrong_token_is_refused(server, secret):
    info = new_match(server, secret, ["ai"])
    bad = ("00" if info.slots[0].token[:2] != "00" else "01") + info.slots[0].token[2:]
    with pytest.raises(aoeworld.Refused):
        aoeworld.connect(server, bad)
    with pytest.raises(aoeworld.Refused):
        aoeworld.connect(server, "not-a-token")


def test_first_decision_exposes_a_typed_world(server, secret):
    info = new_match(server, secret, ["ai"])
    with aoeworld.connect(server, info.slots[0].token) as client:
        decision = client.wait_decision(timeout=10)
        assert decision is not None
        world = decision.world
        assert world.me == 0
        assert world.map_size == (500, 500)
        assert world.tick_hz == 10
        villagers = world.my_units(UnitKind.VILLAGER)
        assert len(villagers) == 3
        assert all(u.home_castle is None and u.managed_by is None for u in villagers)
        assert all(unit.mine and unit.kind == UnitKind.VILLAGER for unit in villagers)
        assert len(world.my_units(UnitKind.SCOUT)) == 1
        center = world.town_center()
        assert center is not None and center.kind == BuildingKind.TOWN_CENTER and center.complete
        assert world.king is not None
        king, capital, deadline = world.king
        assert king != center.id and capital == center.id and deadline is None
        assert [b.id for b in world.domain_seats()] == [center.id]
        assert world.conquests() == []
        assert UnitKind.KING != UnitKind.STEWARD
        economy = world.economy
        assert (economy.food, economy.wood, economy.gold, economy.stone) == (200, 200, 100, 200)
        # Three villagers, a scout and the start-kit Steward (#1976).
        assert economy.population == 5
        assert economy.can_afford(food=50) and not economy.can_afford(gold=1000)
        assert world.visible_enemies() == []
        assert world.known_enemy_buildings() == []
        assert isinstance(world.visibility(*center.center), aoeworld.Visibility)
        assert repr(villagers[0]).startswith("Unit(")


def test_orders_get_verdicts_as_events(server, secret):
    info = new_match(server, secret, ["ai"])
    with aoeworld.connect(server, info.slots[0].token, decision_hz=5) as client:
        first = client.wait_decision(timeout=10)
        center = first.world.town_center()
        villager = first.world.my_units(UnitKind.VILLAGER)[0]
        accepted = client.train(center.id, UnitKind.VILLAGER)
        rejected = client.attack(villager.id, 999_999)
        client.stop(villager.id)
        verdicts = {}
        deadline = time.time() + 15
        while time.time() < deadline and len(verdicts) < 3:
            decision = client.wait_decision(timeout=2)
            for event in decision.events if decision else []:
                if event.kind == "order_result":
                    verdicts[event.sequence] = event.result
        assert verdicts[accepted] == aoeworld.CommandResult.ACCEPTED
        assert decision.world.town_center().queued_units == [UnitKind.VILLAGER]
        assert verdicts[rejected] != aoeworld.CommandResult.ACCEPTED
        assert len(verdicts) == 3


def test_reseed_sdk_uses_authoritative_ordinary_orders(server, secret):
    info = new_match(server, secret, ["ai"])
    with aoeworld.connect(server, info.slots[0].token, decision_hz=5) as client:
        first = client.wait_decision(timeout=10)
        center = first.world.town_center()
        assert center.farm_reseeds == 0
        # Only a completed Mill may hold prepaid reseeds. The browser covers
        # a successful Mill queue; here the real server must refuse a TC.
        sequence = client.farm_reseed(center.id)
        deadline = time.time() + 10
        while time.time() < deadline:
            decision = client.wait_decision(timeout=2)
            verdict = next((e for e in decision.events if e.kind == "order_result" and e.sequence == sequence), None) if decision else None
            if verdict is not None:
                assert verdict.result == aoeworld.CommandResult.REJECTED_FARM_UNAVAILABLE
                # The start-kit Steward may spend wood on its own; the refusal
                # itself must not prepay a reseed.
                assert decision.world.town_center().farm_reseeds == 0
                return
        pytest.fail("reseed order was not acknowledged")


def test_bulk_market_trade_receives_the_server_verdict(server, secret):
    info = new_match(server, secret, ["ai"])
    with aoeworld.connect(server, info.slots[0].token, decision_hz=5) as client:
        first = client.wait_decision(timeout=10)
        center = first.world.town_center()
        sequence = client.market_trade(center.id, aoeworld.TradeResource.WOOD, False, 32)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            decision = client.wait_decision(timeout=2)
            if decision is None:
                continue
            for event in decision.events:
                if event.kind == "order_result" and event.sequence == sequence:
                    assert event.result == aoeworld.CommandResult.REJECTED_NO_MARKET
                    # No trade happened: no gold paid and no wood bought. The
                    # start-kit Steward may spend wood on its own meanwhile.
                    assert decision.world.economy.gold == first.world.economy.gold
                    assert decision.world.economy.wood <= first.world.economy.wood
                    return
        pytest.fail("bulk market trade was not acknowledged")


def test_scout_sdk_toggles_the_server_owned_exploration_state(server, secret):
    info = new_match(server, secret, ["ai"])
    with aoeworld.connect(server, info.slots[0].token, decision_hz=5) as client:
        first = client.wait_decision(timeout=10)
        scout = first.world.my_units(UnitKind.SCOUT)[0]
        assert not scout.auto_scout
        for enabled in (True, False):
            sequence = client.auto_scout(scout.id, enabled)
            accepted = False
            deadline = time.time() + 10
            while time.time() < deadline:
                decision = client.wait_decision(timeout=2)
                if decision is None:
                    continue
                accepted |= any(e.kind == "order_result" and e.sequence == sequence and e.result == aoeworld.CommandResult.ACCEPTED for e in decision.events)
                current = decision.world.my_units(UnitKind.SCOUT)[0]
                if accepted and current.auto_scout == enabled:
                    break
            else:
                pytest.fail("auto-scout did not reach its authoritative toggle state")


def test_waiting_releases_the_gil(server, secret):
    info = new_match(server, secret, ["ai"])
    # One decision every five game seconds: the wait below really blocks.
    with aoeworld.connect(server, info.slots[0].token, decision_hz=0.2) as client:
        assert client.wait_decision(timeout=10) is not None
        counted = []
        stop = threading.Event()

        def count():
            total = 0
            while not stop.is_set():
                total += 1
            counted.append(total)

        thread = threading.Thread(target=count)
        thread.start()
        started = time.time()
        client.wait_decision(timeout=1.0)
        waited = time.time() - started
        stop.set()
        thread.join()
        assert waited >= 0.5
        # A thread holding the GIL through the wait would count almost nothing.
        assert counted[0] > 10_000, counted


def test_queued_moves_expose_authoritative_destinations_and_stop_clears_them(server, secret):
    info = new_match(server, secret, ["ai"])
    with aoeworld.connect(server, info.slots[0].token, decision_hz=20) as client:
        first = client.wait_decision(timeout=10)
        scout = first.world.my_units(UnitKind.SCOUT)[0]
        x, y = scout.tile
        client.move(scout.id, x + 12, y)
        client.queue_move(scout.id, x + 12, y - 8)
        deadline = time.time() + 10
        observed = []
        while time.time() < deadline:
            decision = client.wait_decision(timeout=2)
            if decision:
                observed = decision.world.move_queue(scout.id)
                if len(observed) == 2:
                    break
        assert observed == [((x + 12) * 1024 + 512, y * 1024 + 512),
                            ((x + 12) * 1024 + 512, (y - 8) * 1024 + 512)]
        client.stop(scout.id)
        while time.time() < deadline:
            decision = client.wait_decision(timeout=2)
            if decision and not decision.world.move_queue(scout.id):
                return
        pytest.fail("Stop did not clear the authoritative movement queue")


def test_two_ai_players_grow_through_the_callback_loop(server, secret):
    info = new_match(server, secret, ["ai", "ai"])
    results = {}

    def play(slot):
        waypoints = []
        state = {"next": 0, "first": None, "trained": set(), "log": [], "taken": False, "sent": None}

        def on_tick(client, decision):
            world = decision.world
            # A villager with a new id was trained by this loop: nothing else trains for the seat. The number
            # alive proves less, since a wolf can kill one of the first three before the next is trained.
            alive = {unit.id for unit in world.my_units(UnitKind.VILLAGER)}
            if state["first"] is None and alive:
                state["first"] = alive
            state["trained"] |= alive - (state["first"] or set())
            state["log"] += [f"{world.tick}: {event!r}" for event in decision.events
                             if event.kind in ("unit_spawned", "unit_died", "under_attack", "order_result")]
            if world.tick >= 1500 and state["trained"]:
                return False
            center = world.town_center()
            economy = world.economy
            if center is None or economy is None:
                return
            if not waypoints:
                cx, cy = center.center
                for radius in (10, 20, 30, 40):
                    for step in range(10):
                        angle = 6.2832 * step / 10
                        waypoints.append((cx + int(radius * math.cos(angle)), cy + int(radius * math.sin(angle))))
            for scout in world.idle_units(UnitKind.SCOUT):
                if state["next"] < len(waypoints):
                    client.move(scout.id, *waypoints[state["next"]])
                    state["next"] += 1
            # The seat starts with five of five people, and its Steward sends the villagers to lay a House. An order
            # that reaches them after that takes them off the Steward's work, so take them all then, every time:
            # whether it happened used to depend on the speed of the machine (#2774).
            hands = world.idle_units(UnitKind.VILLAGER)
            if not state["taken"]:
                if not world.my_buildings(BuildingKind.HOUSE):
                    assert world.tick < 1000, "the Steward laid no House"
                    return
                state["taken"] = True
                hands = world.my_units(UnitKind.VILLAGER)
            for villager in hands:
                node = world.nearest_resource(ResourceKind.WOOD, *villager.tile)
                if node is not None:
                    client.gather(villager.id, node.id)
            # No room, no training: whoever takes the villagers finishes the House with one of them, asked again
            # every 300 ticks in case he was killed or the order was refused.
            house = next((b for b in world.my_buildings(BuildingKind.HOUSE) if not b.complete), None)
            if house and alive and economy.free_population == 0 and (state["sent"] is None or world.tick >= state["sent"] + 300):
                state["sent"] = world.tick
                builder = min(alive)
                state["log"].append(f"{world.tick}: construct {client.construct([builder], house.id)}, villager {builder}")
            if center.queue_length == 0 and economy.food >= 50:
                sequence = client.train(center.id, UnitKind.VILLAGER)
                state["log"].append(f"{world.tick}: train {sequence}, {economy.food} food, {len(alive)} villagers")

        with aoeworld.connect(server, slot.token, decision_hz=2) as client:
            summary = client.run(on_tick, until_tick=4500)
            state["log"].append(f"{summary.decisions} decisions to tick {summary.last_tick}, connection {client.connection_stats}")
            results[slot.slot] = (summary, client.world, state)

    threads = [threading.Thread(target=play, args=(slot,)) for slot in info.slots]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(timeout=120)
    assert len(results) == 2
    for summary, world, state in results.values():
        assert summary.last_tick >= 1500 and not summary.closed
        assert len(state["first"]) == 3
        assert state["trained"], "no villager was trained:\n" + "\n".join(state["log"][:40] + ["..."] + state["log"][-40:])
        assert world.visible_enemies() == []


def test_a_fleet_drives_many_bots_from_one_thread(server, secret):
    info = new_match(server, secret, ["ai"] * 6)
    clients = [aoeworld.connect(server, slot.token, decision_hz=4) for slot in info.slots]
    try:
        fleet = aoeworld.Fleet(clients)
        assert len(fleet) == 6
        seen = [0] * 6
        deadline = time.time() + 20
        while time.time() < deadline and min(seen) < 3:
            for index, decision in fleet.wait(timeout=1.0):
                assert decision is not None
                seen[index] += 1
                assert decision.world.me == index
        assert min(seen) >= 3, seen
    finally:
        for client in clients:
            client.close()


def test_a_closed_connection_is_reported_once_and_never_busy_spins_the_fleet(server, secret):
    info = new_match(server, secret, ["ai"] * 2)
    clients = [aoeworld.connect(server, slot.token, decision_hz=4) for slot in info.slots]
    try:
        fleet = aoeworld.Fleet(clients)
        clients[0].close()
        reports = []
        deadline = time.time() + 20
        while time.time() < deadline and not any(i == 0 and d is None for i, d in reports):
            reports += fleet.wait(timeout=1.0)
        assert [i for i, d in reports if d is None] == [0], reports
        # Only the live bot is heard from now; a wait is never instant forever.
        started = time.time()
        later = []
        for _ in range(8):
            later += fleet.wait(timeout=0.25)
        assert all(i == 1 and d is not None for i, d in later), later
        clients[1].close()
        reports = []
        while time.time() < deadline and not reports:
            reports = fleet.wait(timeout=1.0)
        assert [(i, d) for i, d in reports] == [(1, None)]
        idle = time.time()
        for _ in range(4):
            assert fleet.wait(timeout=0.25) == []
        assert time.time() - idle >= 0.9, "waiting on a fully closed fleet must not spin"
    finally:
        for client in clients:
            client.close()


def test_rally_round_trip_survives_reconnecting(server, secret):
    info = new_match(server, secret, ["ai"])
    token = info.slots[0].token
    with aoeworld.connect(server, token, decision_hz=5) as client:
        first = client.wait_decision(timeout=10)
        center = first.world.town_center()
        # Terrain/catalog delivery follows the first authoritative unit snapshot.
        nodes = first.world.resources(ResourceKind.FOOD)
        deadline = time.time() + 10
        while not nodes and time.time() < deadline:
            decision = client.wait_decision(timeout=2)
            if decision is not None:
                nodes = decision.world.resources(ResourceKind.FOOD)
        assert nodes, "visible starting food must arrive through the SDK catalog"
        node = min(nodes, key=lambda n: (n.x-center.x)**2 + (n.y-center.y)**2)
        sequence = client.set_rally_resource(center.id, node.id)
        deadline = time.time() + 10
        accepted = False
        while time.time() < deadline:
            decision = client.wait_decision(timeout=2)
            accepted |= any(e.sequence == sequence and e.result == aoeworld.CommandResult.ACCEPTED for e in decision.events if e.kind == "order_result")
            if accepted and decision.world.town_center().rally_resource == node.id:
                break
        assert accepted
        assert client.world.town_center().rally_position == node.tile
    with aoeworld.connect(server, token, decision_hz=5) as resumed:
        decision = resumed.wait_decision(timeout=10)
        assert decision.world.town_center().rally_resource == node.id
        assert decision.world.town_center().rally_position == node.tile


def test_town_center_construction_rules_are_exposed():
    assert aoeworld.building_buildable(BuildingKind.TOWN_CENTER)
    assert aoeworld.building_required_age(BuildingKind.TOWN_CENTER) == aoeworld.Age.CASTLE
    assert aoeworld.building_cost(BuildingKind.TOWN_CENTER) == (0, 275, 0, 100)
    assert aoeworld.build_seconds(BuildingKind.TOWN_CENTER) == 150


def test_production_planning_uses_current_rules():
    castle = aoeworld.Age.CASTLE
    imperial = aoeworld.Age.IMPERIAL
    workshop = aoeworld.BuildingKind.SIEGE_WORKSHOP
    tech = aoeworld.Tech
    unit = aoeworld.UnitKind
    assert unit.SCORPION in aoeworld.training_options(workshop, castle, [])
    assert unit.BOMBARD_CANNON not in aoeworld.training_options(workshop, imperial, [])
    assert unit.BOMBARD_CANNON in aoeworld.training_options(workshop, imperial, [tech.CHEMISTRY])
    assert aoeworld.unit_profile(unit.SIEGE_ONAGER).line == unit.MANGONEL
    assert aoeworld.unit_counter_bonus(unit.CAMEL_RIDER, unit.KNIGHT) > 0
    assert aoeworld.unit_building_bonus(unit.PETARD, aoeworld.BuildingKind.CASTLE) > 0
    chemistry = next(r for r in aoeworld.technologies() if r.tech == tech.CHEMISTRY)
    assert unit.HAND_CANNONEER in chemistry.unlocks
    assert unit.BOMBARD_CANNON in chemistry.unlocks

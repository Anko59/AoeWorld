"""Two clients use only their own decision stream to negotiate a truce."""
import time

import pytest

import aoeworld


def wait_for(client, condition, timeout=15):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        decision = client.wait_decision(timeout=2)
        if decision and condition(decision.world):
            return decision.world
    pytest.fail("the expected diplomacy update did not arrive")


def test_two_realms_counter_and_accept_the_exact_exchange(server, secret):
    info = aoeworld.start_match(server, secret, ["ai", "ai"], tiles_per_side=128, seed=3)
    with aoeworld.connect(server, info.slots[0].token) as first, \
            aoeworld.connect(server, info.slots[1].token) as second:
        wait_for(first, lambda w: w.me == 0)
        wait_for(second, lambda w: w.me == 1)
        for client, slot in zip((first, second), info.slots):
            assert not client.world.met_realms()
            client.move(slot.primary_unit_id, 60, 65)
        wait_for(first, lambda w: w.met_realms() == [1], timeout=30)
        wait_for(second, lambda w: w.met_realms() == [0])
        first.list_deal_seats(1)
        observed = wait_for(first, lambda w: w.listed_seats() is not None)
        assert observed.listed_seats() == (1, [])
        assert second.world.listed_seats() is None
        with pytest.raises(ValueError):
            first.offer_deal(1, give=aoeworld.DealClauses(domains=[5, 5]))
        with pytest.raises(ValueError):
            first.offer_deal(1, truce_seconds=60, stance="enemy")

        goods = aoeworld.DealClauses(resources=(0, 0, 10, 0))
        first.offer_deal(1, give=goods, truce_seconds=60)
        incoming, = wait_for(second, lambda w: w.deals()).deals()
        assert (incoming.sender, incoming.recipient) == (0, 1)
        assert incoming.give.resources == (0, 0, 10, 0)
        assert incoming.give.domains == incoming.want.provinces == []
        assert incoming.domain_counts == (0, 0)
        assert incoming.seconds_left > 0
        second.offer_deal(0, want=incoming.give, truce_seconds=120, stance="neutral")
        counter, = wait_for(first, lambda w: any(o.sender == 1 for o in w.deals())).deals()
        assert counter.id != incoming.id
        assert counter.stance == "neutral"
        assert counter.want.resources == goods.resources
        first.accept_deal(1, counter.id)
        final = wait_for(second, lambda w: w.truce_seconds(0) > 0)
        assert not final.deals()
        assert final.deal_events()[-1][1:] == (0, 1, counter.id, "accepted")
        assert 60 < final.truce_seconds(0) <= 120

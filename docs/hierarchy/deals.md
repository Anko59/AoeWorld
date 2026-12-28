# Trading land for peace

Offer a spare town for ten minutes of peace, ask for a province in exchange
for gold, or settle several things in one deal. The page, a guest program and
a Python player all negotiate as the realm they control.

## In the game

Open **Diplomacy** and choose the other realm. Put your payment under
**I give** and theirs under **I want**. Pick land on the map and set
**Truce** for the time you need. Check the stance after the deal too.
On an incoming offer, **Counter** lets you change the terms before sending
them back. **Accept** applies the exchange if both sides can still pay.

## The two sides

Read `give` and `want` from the sender's point of view. If the sender offers a
town and wants 50 gold, accepting costs the recipient 50 gold. To ask for a
longer truce in return, send a counter with the town in `want` and the gold
in `give`. Both sides can put land and resources in the same offer.

* Use the building ID of a completed Town Center or Castle for a domain.
  Buildings and civilian workers follow the nearest seat by walking distance.
  Seated officers go with it. Soldiers stay with their realm. A seat holding
  the King cannot be given away. A King must still have a seat after the swap.
* Use the seated Governor's **unit ID** once for a whole province. This gives
  every domain of that realm seated there, including its Castles. A domain can
  extend across a province boundary. Don't include a domain twice. Each side
  can name up to 64 domains and 16 provinces. `domain_counts` counts the
  expanded domains in give, want order.
* Resources are amounts of **food, wood, gold, stone** in that order. Each
  side must cover its full payment before it receives anything.
* A truce lasts 1 to 86,400 game seconds. Neither realm can attack the other
  during it. Their Markets and Docks can trade with one another.
  A shorter truce cannot cut an existing one short. Zero leaves
  the timer alone. A bilateral stance can be ally, neutral or enemy. An
  enemy declaration conflicts with a new or active truce. An alliance requires
  the war to have ended before both offer and acceptance. Omit the stance
  to keep the current relationship when the truce runs out.

A request for seats returns one private list with the owner, seat IDs, tiles
and eligible Governor IDs. Request one owner at a time and wait for the
answer before asking for the next. The list describes that instant. Refresh
it after a conquest. A foreign seat must be in sight, and a foreign province
must be fully visible to request it. A counter may also refer to the land
the other side just offered. Both parties can list that land while the offer
is open. Only the owner sees which seat is excluded for holding the King.
There is no shared vision.

## Negotiation

Each pair can have one open offer. It expires after 120 game seconds.
Only the recipient can replace it with a counter. That restarts the timer
and assigns a new ID. Only the recipient can accept or refuse that ID.
The sender can withdraw it. After refusal both sides wait 120 game seconds
before offering again. A late answer cannot accept different terms.

An offer reserves nothing. At acceptance the game rechecks both treasuries,
ownership, the King, the Governor and the exact set of seats in each
province. Both transfers use the same map before either changes hands.
A failed exchange closes the offer and leaves the land, resources, stances
and truce unchanged. Open terms, deadlines and refusals survive saving.

The two players see the offer and its outcome in their diplomacy log.
A signed deal also appears in the match events along with the domains
transferred and any truce it starts or extends.

## Rust guest

Send on the guest's `aoe_sdk::program::Orders` or the connected `Client`.
For example, after choosing a spare town from the answer to
`Order::Deal { player: me, action: DealAction::Seats }`, send this once.

```rust
use aoe_sdk::{DealAction, DealClauses, DealTerms, EntityId, Order, PlayerId};

fn offer(orders: &mut aoe_sdk::program::Orders, other: PlayerId, town: EntityId) {
    let terms = DealTerms {
        give: DealClauses { domains: vec![town], ..Default::default() },
        truce_seconds: 600,
        ..Default::default()
    };
    orders.send(Order::Deal { player: other, action: DealAction::Offer(terms) });
}
```

On the next decision, read `world.diplomacy()`. The view's `seats_listed`
contains the last requested list. Check `view.offers` for `OpenDeal` values
with `to == view.viewer`. Check `from`, `terms` and `seconds_left` before
sending `DealAction::Accept { offer: incoming.id }` or `Refuse` to that player.
Use `Withdraw` for your own offer. All three take the same ID field. Look
for `DiplomacyNotice::Deal { offer, outcome }` in `view.log` and read
`view.truce_seconds(other)` for the time left.

## Python

For the same offer, first call `client.list_deal_seats(world.me)`. On a later
decision, use `owner, seats = world.listed_seats()` once a result is available.
Check the owner, then select the town to offer.

```python
from aoeworld import DealClauses

client.offer_deal(other, give=DealClauses(domains=[town.id]), truce_seconds=600)
```

On the other side, this counter asks for that land and offers 50 gold,
neutrality and a longer truce. Send it once for the incoming ID.

```python
client.offer_deal(incoming.sender, want=incoming.give,
                  give=DealClauses(resources=(0, 0, 50, 0)),
                  truce_seconds=900, stance="neutral")
```

Read `world.deals()` on each decision. Inspect `sender`, `recipient`, `give`,
`want`, `truce_seconds`, `stance`, `domain_counts` and `seconds_left`.
Use `client.accept_deal(other, offer.id)`, `client.refuse_deal(other, offer.id)`
or `client.withdraw_deal(other, offer.id)` as appropriate.
`world.deal_events()` gives recent `(entry_id, from_player, to_player,
offer_id, outcome)` tuples. Outcomes are `offered`, `countered`, `accepted`,
`refused`, `withdrawn`, `expired` and `invalidated`.
`world.truce_seconds(other)` gives the remaining time.

## How the computer decides

The computer counts each resource and values each domain at the cost of
building a Town Center. It compares visible troops attacking its people or
buildings with its field army at replacement cost. Against a stronger attack,
ten minutes of relief is worth up to one town, proportionally less for a
shorter truce. While it is not losing, the same amount is the price it asks
for a truce, and a town's worth for a new stance without one. It refuses to
give away its last town or the King's seat, declare war, promise resources it
lacks, ally with a realm that is attacking it or give anything, peace
included, for nothing. Otherwise it accepts when what it receives covers what
it gives and asks. With a spare town and no pending negotiation it can offer that
town to a stronger attacker for ten minutes of peace.

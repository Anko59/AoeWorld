# Plan: Shift-queued production (5 units) takes a long time to register

Story: [#1646](https://github.com/Anko59/AoeWorld/issues/1646) · Goal: [#1585](https://github.com/Anko59/AoeWorld/issues/1585) Gameplay and content of AoE2 DE · Size: M · Drafted 2026-12-09

## The owner's words

> > Owner playtest 11-19 evening (Anatolia 2 v4, build play18). #909 merged: Shift-click and Shift+Q issue up to five affordable train orders and fill the queue slots. Registration latency itself was not measured
>
> From: `docs/roadmap/gameplay.md:20`
>
> ---
> Migrated from `docs/roadmap*` onto the issue tree (#1544).

## What the owner will notice

Shift-click on a training button (or Shift+Q) fills the building's queue with up to five
tokens on the same frame, and the resources leave the stockpile at once, however slowly the
game is ticking. Today the tokens appear only when the next tick comes back from the server.

## Success measure

Playtest check, owner-runnable: in a game running at 2 ticks/s or slower (a big save), select a
Town Center, Shift-click Villager with food for five: five queue tokens show before the next
tick arrives (under 100 ms after the click, one frame), grey until the server confirms, then
solid in place. Same for Shift+Q. A cancelled or rejected order leaves no ghost token.
A browser test pins it: the mock server withholds every tick for 3 s, and the five tokens
must be on screen within 150 ms of the click (headless SwiftShader, so the bound is loose).
Story metric: none set; the playtest check above is it.

## Measured first (2026-12-09, `aoe-server` in-process, 10 Hz world, fresh village, dev 92885812d)

- `queue_train` x5 (the same pending-action path `TrainBatchOrder` takes) costs 0.015 ms on the
  server before the tick; the five orders apply in the very next tick, never spread over
  several. Four were accepted and one refused (food was 200): the server applies each order
  against the stockpile as the batch advances, as intended.
- The `CommandAck` leaves at once with `applied_tick` = the current tick; the changed building
  with its new queue (`production_queue` length 4) arrives in `Tick 1`, the first tick after
  the command. A one-tick tick cost 1.5 ms in this small village.
- So the registration latency is exactly: wait for the next tick + that tick's compute +
  delivery. At the default 10 Hz that is 0 to 100 ms plus compute. On the owner's saves the
  live rates were 1.5 to 4 ticks/s (playtests 11-19, 12-07, 12-08), so one tick is 250 to 650 ms
  and five orders can look dead for most of a second. Not a bug in batching: the UI shows
  nothing until the building delta comes back.
- Read from code, not yet timed live: the web queue is built only from
  `GameplayBuildingState.production_queue` (`crates/client/src/village/hud.rs`). The client
  already holds each unsent-or-unconfirmed order in `PendingTraining` and deducts its price
  (`unspent`), so the stockpile reacts before the queue does, which is why it feels broken.
- Not the cause: the human command rate (256 orders/s, burst 1,024; a batch takes one token),
  the Shift key handling (read per click in `web/interface/buildings.js`), the batch size
  (one `TrainBatchOrder` message, at most `MAX_TRAIN_BATCH` = 5).
- Not measured (Task 1 does, with a log line in its test): real wall click-to-token time in a
  live 61k-unit game. The plan's claim is the model above; Task 1's PR reports before/after
  in ticks and ms on the held-tick browser test.

## Design

One owner of the truth stays: the server's `production_queue`. The client adds a presentation
layer over it, no new protocol and no server change.

- `PendingTraining` (`crates/client/src/village/production/mod.rs`) already records, per sent
  order, the sequence, the building and the price, and drops it once the tick that applied it
  has been observed (`observe`, the same condition `unspent` uses). It gains the unit kind.
- When the HUD builds the queue values for a producing building (`village/hud.rs`), it appends
  one entry per still-pending order of that building after the server's entries, marked
  pending by a reserved id (the sequence with the top bit set). The condition to show one is
  exactly the condition under which `unspent` still holds its price, so the token and the
  deducted food appear and disappear together, and on the tick that carries the real entry the
  ghost is gone in the same frame: no flash of ten tokens.
- A rejected ack drops the order in `acknowledge`, so its ghost goes with it.
- `web/interface/menu/production.js` renders an entry with the pending id as a dimmed token that
  cannot be cancelled (no `data-production`, no click), and the group rows show them too.
  The "waiting for housing" and progress labels keep reading the server head entry only.
- Capacity: the existing 15-slot cap check already counts `pending.count(b.id)`; unchanged.
- Unchanged: wire format, server apply, tick cadence, the rate limit, research and cancel.

## Alternatives rejected

- Send the batch and also push a server "queue changed" message between ticks: adds a protocol
  message and a second source of truth, and still waits for a round trip.
- Raise the tick rate or tick sooner on command: the tick cost is the real problem and has its
  own stories (#978); it would not help a 1.5 ticks/s save.
- Show a toast or spinner on Shift-click: hides the wait instead of removing it.
- Apply the training immediately in the client simulation: the client does not simulate.

## Risks

- Off-by-one on which tick retires a ghost: a frame with ghost and real token both, or neither.
  Task 1 tests the three orders (ack first, tick first, rejected) in a Rust client unit test
  and the held-tick browser test counts tokens each frame.
- A building destroyed or captured while orders are pending: its ghosts vanish with the
  building, since the HUD only reads buildings that exist.
- The 150 ms bound is loose on SwiftShader: if it flakes the Task sets the mock tick hold to
  3 s and compares to the hold, not an absolute number, never raising the bound silently.
- Cost: a few entries per selected building per HUD update; bounded by
  `MAX_PENDING_COMMANDS_PER_CONNECTION`. The scale row below shows no change.

## Tasks

- [ ] #1737 Show unconfirmed training as dimmed queue tokens at once (M). Blocks nothing. Rust client
  (`PendingTraining` kind, HUD queue values), `production.js` render, Rust unit tests, the
  held-tick browser test in `browser/tests/village/production/queue.play.spec.ts`, and a
  showcase video of Shift-click at a throttled tick rate, before and after.

The scale row: this changes presentation only, and the server tick (`cost.counted.per_tick`)
is untouched, so no `gates/benchmark/rows.json` row moves; the PR shows the HUD update cost
line from the existing client perf comment instead.

## Out of scope

- Measuring or improving the tick rate itself (#978 owns it).
- Optimistic display for research, upgrades, Steward or Vassal orders, and cancel.
- Protocol or server changes, and rate-limit changes.
- Cancelling a not-yet-registered token (the click does nothing until it is real).

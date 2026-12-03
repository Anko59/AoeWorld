# AI SDK session scaling

Design: a compact binary protocol (postcard, no JSON on the hot path); an interest-limited view
per connection (own units always, foreign units, fog and wildlife only in the bot's window);
per-player vision revisions and per-viewer economy and building views built once per tick; idle
`Tick` messages dropped for AI slots (a heartbeat every half second); AI fog views at most once a
second; one Rust runtime with two network threads for every connection of a Python process;
`Fleet.wait` serving all bots from one Python thread. Capacities are sized per seat: 8,192
buildings and 65,536 gatherer, builder, hunter and projectile slots per seat
([capacities](capacity.md)). A refused order says why: `REJECTED_WORLD_LIMIT` when a world
capacity is reached, `REJECTED_ORDER_TOO_LARGE` for an oversized group or wall, and
`REJECTED_QUEUE_FULL` only for a full order queue.

Measured on the development machine (12 cores, shared with other work, release
server, flat 900-tile map, `aoe-ai` bots at 2 decisions a second, one Python
process):

| | 30 AI + passive | 99 AI + 1 human slot, playing |
| --- | --- | --- |
| match creation (`POST /match`) | 28 s | 76-98 s |
| all bots connected | under 1 s | 2.5-3.9 s |
| server CPU for the sessions alone | 0.05 core, no missed ticks | |
| 60 game seconds | | 91 s wall, server 1.0 core, Python 0.29 core |
| errors, closed connections | | 0 |

Reading it honestly: connecting and serving 100 slots is cheap (the networking layer is not the
bottleneck: 30 connected passive clients cost 0.05 core), but with 99 AIs issuing orders the
single-threaded simulation tick did not keep 20 Hz here (619 missed deadlines in 1,200 ticks, 0.66x
real time); that cost is movement planning and gathering, which the simulation-scale work owns.
Match creation spends about a second per village on site certification. The run covers a young
economy (about four villagers each), so it demonstrates capacity and connection handling, not
finished RTS performance or dedicated hardware qualification. Ad hoc scripts produced the numbers;
they are not a gate.

Limits: capacities and design are for 100 players; larger matches need larger
maps (about 40x40 tiles per player) and a faster simulation tick. See
[architecture](../architecture.md) for the server and [performance](../performance.md)
for what is gated.

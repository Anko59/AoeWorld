# AI decision cost

The league sets each program’s answer deadline. See the [league](../ai-league.md)
for how seats run. The separate decision cost probe has been retired.

## SDK comparison with 199 computer players (#2977)

On 27 December 2026 the SDK changes through `133f38eaf` were measured on
`a4ddfa38a` and again on the tournament mix from `45a6122db` (local merge
`944d1a194`). The SDK diff was identical in the two pairs. The first pair
seated 100 default players and 99 Harvest Ledger players. The second used
the game's mix with seed 3. Slot zero stayed inactive.

Mean thread CPU in milliseconds per game tick includes processing observations,
thinking and requesting terrain. Each program row counts just its own seats.

| Seats | Opening before → after | Late before → after |
| --- | ---: | ---: |
| Original 199 | 3.661 → 2.624 | 100.76 → 74.99 |
| Mix of 199 | 2.428 → 2.061 | 95.03 → 68.01 |
| 49 Iron Castle Tide | 0.460 → 0.368 | 17.91 → 12.89 |
| 50 Wind behind the Swords | 0.463 → 0.368 | 19.56 → 12.95 |
| 50 Knight Wave Harvest | 0.748 → 0.667 | 27.84 → 20.69 |
| 50 Harvest Ledger | 0.757 → 0.657 | 29.72 → 21.48 |

In the late mix, terrain requests fell from 13.21 to 1.65 ms per tick.
Total instructions per field unit per tick fell from 1,410 to 1,034.
The estimated private mirrors averaged 121.33 MB before and 91.82 MB
after. Cloning the final views and detaching their fog and catalogue
indices gave 128.79 MB before and 92.79 MB after. The latter counts
live allocation bytes for the copies, excluding shared terrain.

The opening ran for 1,200 ticks and the converted World 23 save for 200
from tick 140365, with 255,569 units in the field at the start. Both games used
the same regenerated map. Conversion omitted 390 resource edits that no
longer fit the relief. Costs exclude the first 200 and 40 ticks respectively.
The equality check includes every tick. Each pair matched the outgoing
messages, ordered terrain keys, processed orders and verdicts (41,086
original, 54,377 mix), and all 199 serialized final views in each game. A separate
four-worker check with timers off matched both one-worker runs in each pair.

These are single instrumented runs on a shared Ryzen 5 4600H with one
Rayon worker. The busiest of five phases in the late mix averaged 76.50 ms
of AI CPU after the change. The whole stepped tick averaged 481 ms elapsed.
Live server speed and the nightly Callgrind row require separate measurements.

# AI scaling measurements

Use [scale-match](scale/match.md) for the Rust server and [decision cost](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/scale/ai-cost.md)
for individual seats. The long-run benchmark below is archived. Its runner
has been retired. The figures describe the revisions named in each section.

## Historical workload

Required samples are 30, 60 and 120 game minutes, including eliminated slots.
A missing checkpoint/timing record, bot error, lost connection or timeout makes the
run incomplete; a partial game is never a completed baseline. The seed, package
hash, start anchors, actual starts, configuration and source revision identify
the workload. Network delivery remains a source of variation in the lockstep
arena, so comparisons require the same inputs and should report that limit.

For every slot and checkpoint record population, completed Town Centers, age,
researched technologies, banked food/wood/gold/stone, military units and kills.
`settled_cells` is a development footprint: the number of distinct 64-by-64 tile
cells containing a completed Town Center, Castle or military production
building. It measures spatial expansion, not exclusive ownership of terrain.
Record the building positions as well so the footprint is auditable.

Hard starts use explicit local anchors in `POST /match`. These retain the
normal village kit and bounded local village search, but omit the main-continent
and distant fallback searches. The response records actual scout positions and
the coarse hydrology main-land classification. A forest start must additionally
have at least 200 natural trees within 32 tiles of its starting village; the twelve kit trees
alone do not establish a forest start. A package name alone proves neither a
forest nor an island start.

Record tick cost distributions over the full run, per-bot CPU decision cost,
order totals and maximum orders per decision. Lockstep wall speed is diagnostic;
it does not establish the live server's tick rate or qualify dedicated hardware.
A p95 tick over 50 ms is outside the 20 Hz tick budget on the measured host.

Keep full JSON measurements, map packages, geodata and recordings outside Git.
Only the reproducible workload definition and measured summary belong here.

The checked-in [France workload](../qa/ai-scaling.json) fixes four starts:

| slot | case | anchor | actual scout start | natural trees within 32 tiles |
| --- | --- | --- | --- | --- |
| 0 | island (off the main land mass) | 66, 51 | 63, 48 | 241 |
| 1 | forest | 1200, 600 | 1200, 600 | 576 |
| 2 | inland forest | 1000, 1200 | 1000, 1200 | 752 |
| 3 | open land | 700, 850 | 700, 850 | 0 |

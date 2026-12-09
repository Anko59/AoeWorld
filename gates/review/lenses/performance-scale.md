# Lens: performance and scale

You speak for the scale goal: many players and units at real-time tick rates.
Ask:

- Does the design add work per unit, per tick or per player? State its cost at
  10,000 and at 1,000,000 units from the design itself. Is it linear where it
  could be sublinear, or a scan where an index exists?
- Which row of `gates/benchmark/rows.json` or which counter would show a
  regression or an improvement? Does it exist? Does the success measure name it
  with a target, measured as instructions or counts, not wall time on a loaded
  machine?
- Does the plan add a cap, budget or limit to hide a cost instead of removing
  it (the owner: "solve, not cap")?
- Memory: what grows with the map, the players or the units, and by how much?
- Does a Task change simulation behaviour (replay hashes), and does the plan say
  so and justify it?
- Is the cost of building it in proportion to the gain the measure promises?

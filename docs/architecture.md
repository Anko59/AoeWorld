# Finding the right boundary

Start with [crate ownership](agent-engineering.md#ownership).
For a gameplay change, exercise the path from the order through the simulation
to the player's view. Check what happens under fog, across a reconnect and
after saving and loading. Test a spectator separately from a player.

- To reproduce an order, start a [scenario](local-development.md#scenarios).
- For command and observation examples, use the [AI SDK](ai-sdk.md).
- To diagnose time spent in a tick, inspect [live measurements](performance.md#live-game-measurements).
- For a reproducible workload use a [saved match](scale/save-replay.md).

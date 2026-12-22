# 0007: AI evolution

The result of finished games alone decides strength, as one Elo-like rating.
There are no penalties for how an AI plays: they would only teach it our taste.
Waste counters are recorded for reading. Decision cost and server load are
separate measures and hard limits; they never enter the rating.

Games are played on cuts of real maps with elevation, at every size. A
synthetic map would reward an AI for ground that no player meets.

Most of the effort goes to AIs written from scratch with different strategies,
not to tuning today's AI, which is one opponent among several. The best AI of
each distinct style of play survives, so that a round does not end with many
copies of one idea. Style is measured from how an AI plays, never from its code.

An AI is a program of its own, not code linked into the server: unreviewed code
runs without network, files or other processes, and a crash or a hang costs only
its own game. Candidates stay outside Git; only winners are reviewed and merged.

How it works: [the AI league](../ai-league.md).

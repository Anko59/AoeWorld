# 0007: AI evolution

The result of finished games alone decides strength, as one Elo-like rating.
There are no penalties for how an AI plays: they would only teach it our taste.
Waste counters are recorded for reading. Decision cost and server load are
separate measures and hard limits; they never enter the rating.

Games are played on cuts of real maps with elevation, at every size. A
synthetic map would reward an AI for ground that no player meets.

The ranking comes from large free-for-all games only, the way the game is meant to be played. Every AI plays every start
of a map with the same seed, with any civilisation, and is compared with the others from the same start.
Poor starts count in full: getting something out of a bad place is part of playing well.

Most jobs improve an existing AI, some join two, some start from scratch, so that good ideas add up and
new ones still come in. The coding agents (mutators) work together: code, games, losses and notes are open to
all of them. Which model does best is recorded, but it is the second question. The best AI of each distinct
style of play survives, so that a round does not end with many copies of one idea. Style is measured
from how an AI plays, never from its code.

An AI is a program of its own, not code linked into the server: unreviewed code
runs without network, files or other processes, and a crash or a hang costs only
its own game. Candidates stay outside Git; only winners are reviewed and merged.

How it works: [the AI league](../ai-league.md).

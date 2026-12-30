# Daily engine handoff

The user timer checks once an hour. It has a stable copy of the controller outside
the directories it switches. Set `PYTHONPATH` to that copy and `AOE_LEAGUE_ROOT`
to the live directory. Run `python3 -m league.worlds.daily recover` from the
stable copy in the service pre-start hook. It reverses an interrupted switch.
The controller needs an exclusive build turn only for the staging step.

1. Run `python3 -m league.worlds.daily latest`. An empty result ends the job.
   Only the newest scheduled validation on dev qualifies. Its creation must
   follow the installed revision. A manual rerun of a scene cannot promote it.
2. Fetch dev. In a clean detached worktree at the returned SHA, verify that
   commit belongs to dev. Complete the patch review below before requesting
   a build turn. During the build turn, run
   `make CARGO_BUILD_JOBS=1 ai-games AI_GAMES_ARGS=--help` and then
   `PYTHONPATH=$PWD/ai AOE_LEAGUE_ROOT=$live/daily/$sha python3 -m league.worlds.daily prepare "$live" "$sha"`.
   Keep the staging area on the same filesystem as the league. Remove the
   temporary checkout after the turn. Staging never changes the running kit.
3. From the stable controller, with the live root, run
   `python3 -m league.worlds.daily activate "$sha"`. The controller holds the
   lock until all hand-ins, games and background checks finish. It checks the
   nightly again before stopping the user service. It leaves controls, roster,
   games and standings in place. A final defers the update. Late hand-ins
   use the league compiler before taking their next seat. The next normal publication
   supplies the public kit. GitHub chooses the next draw, and the laptop
   keeps playing until one runner group on that engine passes its replay check.
4. Keep one previous installation. The next successful switch removes it.
   A failed stage can be rebuilt in the next turn. Do not start two timer
   instances on the same root.

## Review before installation

In the clean worktree for the new engine, before the build turn, run
`PYTHONPATH=$PWD/ai AOE_LEAGUE_ROOT=$live python3 -m league.history.patches`.
The command uses Git and authenticated read access through gh. It writes
`$live/patches/<sha>.draft.json`. The first run continues the reviewed history
from 22 December in `history/december.md`. Dates are UTC installation times
from the engine manifests. A plus suffix identifies a modified build by the
start of its binary digest. Older author dates are matched to these intervals.

A person or reviewing agent reads every candidate against its changed paths.
Keep only changes visible in play, orders, values, civilisations, managers or
the SDK. Delete speed, art, test and harness entries. Replace missing or wrong
text with one or two plain factual sentences about what changed. Select the
relevant source path from paths. Fill short with a public summary, including
when nothing changed in play. Give no advice or hints about usage. Save as
`<sha>.reviewed.json` beside the draft. Installation checks the revisions and
paths before copying the engine. Without a review it leaves a draft and stops.
The live league continues on the previous build.

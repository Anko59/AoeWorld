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
   commit belongs to dev. During the build turn, run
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
   supplies the public kit and a new two-game pilot.
4. Keep one previous installation. The next successful switch removes it.
   A failed stage can be rebuilt in the next turn. Do not start two timer
   instances on the same root.

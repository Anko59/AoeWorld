# The film of the nightly game

Every morning the first page of the [site](../site.md) shows the film of last
night's game (#2588): 73 seconds, drawn from small notes the game leaves while
it plays. It holds no original art, so nobody has to give a key for it.
Both films use the city names of the opening game. The score sheet pairs
each AI with its realm by player number, so repeated starts stay distinct.
The scripted player keeps seat zero. Both jobs use the game already played on GitHub.

1. **The notes.** [`benchmark-stages`](benchmark-stages.md) writes
   `notes.jsonl` beside its stage lists
   (`crates/harness/src/game_score/stages/notes.rs`): a first line with the
   land (water and relief only), the realms' names and colours, then a line every 100 ticks. A line
   says which realm holds which square of 16 tiles (only what changed), where
   three or more soldiers of a realm stand, where they fight, and each realm's
   people, soldiers and score. The end of each leg prints what the notes cost
   of the game's time and how large the file is.
2. **The film.** The `film` job of
   [`benchmark-nightly.yml`](../../.github/workflows/benchmark-nightly.yml)
   runs `make nightly-film`: a page (`browser/night/page.js`) draws one exact
   picture after the other in the pinned browser, and ffmpeg makes `film.mp4`
   of them. `browser/night/story.js` chooses the five realms and the sentences;
   every sentence is a fact of the notes.
3. **The site.** The `pages` job takes the newest `nightly-film-checked` artifact
   from `dev` (`crates/harness/src/site/night.rs`). An older workflow may still
   finish after the checks change. Of the original `nightly-film` uploads, only
   the [reviewed Thrace film](https://github.com/Anko59/AoeWorld/actions/runs/52590616182)
   can appear while waiting for the first checked film.

The land shows water, coasts and heights and nothing that grows: forests, fields
and ground come from the CC BY-SA layer of the maps, which is never published
([licences](../geodata/licences.md)). So all land has one dry, neutral tone, in
a desert as in a meadow. The page credits the other sources.

The notes stay in the Actions cache, like the stage lists; only `film.mp4`,
`still.jpg` and `film.json` (place, day and one line) leave the run. The
summary job deletes the notes before it stores the lists for pull requests.

Draw a film again, for example after a change of the page:

```sh
make nightly-film NIGHT_NOTES=<notes.jsonl> NIGHT_FILM_OUT=<folder>
```

The game is planned for 15:47 UTC. GitHub starts this repository's planned runs
five to eight hours late, so it plays the evening's `dev` and the film is there
in the morning.

## The film of the game itself

Once the owner has set his key to the original art, the nightly film is filmed in
the game: the real client of the night's commit, without its panels, as in the
films of the tournament. The drawn film above goes away when the first one is up.

1. **The moments.** With the switch `NIGHT_ART` on, `benchmark-stages --moments`
   saves the game at its start, every hour, before its end and at its five largest
   battles (`notes/moments.rs`, `notes/battles.rs`). A battle counts by its second
   side. The saves stay in the caches of the run, like the stage lists; they name
   their map and hold neither the map nor any art. A battle is kept once, at its height.
2. **The choice.** The same map at each hour traces changes in borders.
   The camera goes down to separate battlefields. At the end it tries the
   winner's busiest gathering sites, then its town. The close-up needs at
   least three working villagers in the middle half on every filmed tick.
   Otherwise the film ends on the map.
   A failed battle frees its place for another candidate.
3. **The fight.** The camera looks for the strongest opposing forces near
   the kept battle. The arena plays six seconds under a close camera before
   filming. Each side needs at least five fighters inside the actual picture
   at both ends. The caption names the sides without counting attack orders
   as everyone in view. The log measures
   held battles, watched and individually played units, largest step in
   tiles and melee killing distances on each tick.
4. **The filming.** The job `game-film` runs `make night-game-film`. An
   authenticated, loopback-only arena reopens each save without new orders.
   The film steps it through `/match/step`, waiting at each game tick and
   each 40 ms exposure for the actual client presentation. A slow runner
   takes longer to film the same five seconds. The page needs painted
   terrain and names before a whole view. Warnings veto the picture even
   if they arrive during capture. At 250 minutes no scene starts. At 300
   minutes the cut takes the finished scenes if there are at least three.
5. **The cut.** In [Thrace](https://github.com/Anko59/AoeWorld/actions/runs/52533911783),
   colourful icons passed the old contrast check over missing land.
   Before encoding, `cut.js` checks every source picture for the warning
   strip and empty views. It also checks the map and approach views for
   dark or missing ground. Any failure here rejects the entire cut before
   upload. A scheduled run keeps its drawn map instead. A failed film-only
   run leaves the previous publication in place.

A game that went on in another job counts its own clock from there; the film hides
that clock, also in the spectator's panel, and says the true time in its sentence.

*Actions*, *AoeWorld nightly benchmark game*, *Run workflow* with `film_trial` tries
all of it on any branch, with a short game and the made-up art of the browser tests.
Supply `trial_chain` alongside `film_trial` to test the very same saves with
made-up art, without starting a game or accessing the art key.

To film a cached game again on `dev`, give `film_chain` the original run and attempt,
for example `52492044889-1`. Only the game film runs. It reads `night-map-<run>` and the
last `benchmark-chain-<run>-<attempt>-<leg>`. The map digest on every save card must
match the same manifest. The runner rebuilds a missing province atlas from the terrain
pages, verifies the package and converts older snapshots on the runner’s copy. It reports
the number of saves and whether the art arrived. No cache is written by the film job.

## Civilisations

Every realm of the game plays its own civilisation. The catalogue with their
rules is private game data, `civilisations.json` at the root of the art's
repository, with its hash pinned in `gates/benchmark/civilisations.blake3`.
Each leg of the game downloads it in one step (`make night-catalogue`), and the
game deletes the file before it builds or starts an AI. A leg takes the key on
`dev` only. A ranked night without the catalogue fails.

Saves, stage lists and checkpoints name each realm's civilisation by id and the
catalogue by hash, never its rules; loading them takes the same catalogue, and nothing
is played or measured with a general civilisation in its place. An ordinary server's own
saves keep their rules. The nightly fidelity job, the speed runs on `dev`, the spread of
the night's lists, the film of the game and the frozen reference game download the
catalogue the same way; `make measure` lends its copy to the merge base. A pull request
has no key and needs none: `ci.yml` runs its speed jobs on `dev` only. The fidelity
comparison with an older revision fails when that revision cannot name civilisations.
The key stays on `dev`, so a fidelity run of a feature branch gets no catalogue and
cannot load a night with civilisations: a branch is compared on a night without them, or
after the merge.

Two things stay without civilisations, by decision. Recorded fights take no
catalogue, because they are uploaded with their unit numbers, so they cannot be
recorded from a night with civilisations. The film trial has no key, so it plays
a new game of its own at the place of the last night, with the general
civilisation, and cannot open a night's saves.

To change the catalogue, upload it and pin its hash in one change.

## The key to the original art

The art lies in a private repository, and this one is public. Its newest release
must hold the art of the current game, packed as `*.tar.zst` or its parts, with
`local-assets/` at the top; the name of the release does not matter. The key can be
tried alone ([`night-art.yml`](../../.github/workflows/night-art.yml)).

Only the owner sets it up, in his browser:

1. GitHub, his picture, *Settings*, *Developer settings*, *Personal access
   tokens*, *Fine-grained tokens*, *Generate new token*. *Only select
   repositories*: the art's repository and no other. *Repository permissions*:
   *Contents*, *Read-only*. Generate, and copy the token.
2. This repository, *Settings*, *Environments*, *New environment*,
   `night-art`. *Deployment branches and tags*: *Selected branches and tags*,
   add `dev`. *Add environment secret*: name `NIGHT_ART_TOKEN`, value the token.
3. Last, on the same settings page: *Secrets and variables*, *Actions*,
   *Variables*, *New repository variable*: `NIGHT_ART`, value `on`.

The variable comes last on purpose. A job that names an unknown environment
makes GitHub create it without any protection, so the job is skipped until the
variable is there. Then *Actions*, *AoeWorld night art key*, *Run workflow*:
green says that the key works, reads one private repository only, and that the
art arrived whole.

The rules, each held by a test: the trial of the key runs by hand and the film by
schedule or by hand, both on `dev` only, never for a pull request or a fork; one
step gets the key, after everything is built; nothing but the finished film and the
small pictures of the contests' scenes ([captains.md](captains.md)) is uploaded, nothing
is cached, and the logs hold only counts, no name. To take the key
back, delete the token on GitHub.

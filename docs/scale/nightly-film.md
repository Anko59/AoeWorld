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
3. **The site.** The `pages` job takes the newest artifact `nightly-film` of a
   run on `dev` (`crates/harness/src/site/night.rs`). A night without a new
   game keeps the last film, with its date.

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
the game: the real client of the night's commit, with its interface, as in the
films of the tournament. The drawn film above goes away when the first one is up.

1. **The moments.** With the switch `NIGHT_ART` on, `benchmark-stages --moments`
   saves the game at its start, every hour, before its end and at its five largest
   battles (`notes/moments.rs`, `notes/battles.rs`). A battle counts by its second
   side. The saves stay in the caches of the run, like the stage lists; they name
   their map and hold neither the map nor any art. A battle is kept once, at its height.
2. **The choice.** `browser/night/game/plan.js` takes up to seven of them: the start,
   up to three battles, the winner on its way up, and the end. For one that cannot be
   filmed it takes another.
3. **The fight.** A server looks through two minutes of a battle in steps of five
   seconds for the largest fight between two realms at war, by its smaller side and
   rather in the open than behind trees (`fights.js`). When the pictures end and one
   side is gone from them, the battle is not shown. The server tells only the middle
   of a fight, which can be an empty field between two crowds: the camera tries the
   middle and eight places round it, and takes the first where 8 % of the picture moves,
   or else the liveliest. Where under 3 % move, another battle is filmed.
4. **The filming.** The job `game-film` runs `make night-game-film`. A server shows
   each saved moment as a recording without new orders, and `shoot.mjs` takes the
   whole map, pictures each twice as near, and eight seconds on the ground. A runner
   draws in software, so the game and the page's clock run at a tenth of the speed
   there; the film plays them at the game's own speed.
   The start, the end and the battles come first, and each finished scene is saved at
   once. 200 minutes after the start of the job no scene begins any more, at 260 the
   one being filmed is given up, and the film is made of those it has, at least three.
   With fewer the drawn film stays, and the page says that it is drawn.
5. **The cut.** `cut.js` puts it together with the pacing of the tournament's films.
   When anything fails, the job says why and the last film stays, with its date.

A game that went on in another job counts its own clock from there; the film hides
that clock, also in the spectator's panel, and says the true time in its sentence.

*Actions*, *AoeWorld nightly benchmark game*, *Run workflow* with `film_trial` tries
all of it on any branch, with a short game and the made-up art of the browser tests.

To film a cached game again on `dev`, give `film_chain` the original run and attempt,
for example `52492044889-1`. Only the game film runs. It reads `night-map-<run>` and the
last `benchmark-chain-<run>-<attempt>-<leg>`. The map digest on every save card must
match the same manifest. The runner rebuilds a missing province atlas from the terrain
pages, verifies the package and converts older snapshots on the runner’s copy. It reports
the number of saves and whether the art arrived. No cache is written by the film job.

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
step gets the key, after everything is built; nothing but the finished film is
uploaded, nothing is cached, and the logs hold only counts, no name. To take the key
back, delete the token on GitHub.

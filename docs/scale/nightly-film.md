# The film of the nightly game

Every morning the first page of the [site](../site.md) shows the film of last
night's game (#2588): 73 seconds, drawn from small notes the game leaves while
it plays. It holds no original art, so nobody has to give a key for it.

1. **The notes.** [`benchmark-stages`](benchmark-stages.md) writes
   `notes.jsonl` beside its stage lists
   (`crates/harness/src/game_score/stages/notes.rs`): a first line with the
   land, the realms' names and colours, then a line every 100 ticks. A line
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

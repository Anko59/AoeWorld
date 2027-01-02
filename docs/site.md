# The site

GitHub Pages publishes CI results ([#1544](https://github.com/Anko59/AoeWorld/issues/1544)).
It is served at `anko59.github.io/AoeWorld`. Maps and stage lists stay
private: they are never part of it.

```sh
make site                                         # pages of .cache/site-data into reports/site
make site SITE_DATA=<dir> SITE_OUT=<dir>          # another history or output
```

The logic is the `site` module of `aoe-harness`; one style
(`look/site.css`) and one chart script (`look/site.js`) serve every page. The pages load
nothing from another place (but the AI tournament's and the first one, which read the tournament's results, and a film of what changed, once it is played), follow the light or dark theme and read at 375 px.

## Pages

| Page | Shows |
|---|---|
| Today | are we getting better: four figures with their movement (server work for one unit, the browser's download, units alive, pushes that pass CI), the largest steps with what was merged at each, what the frozen late games cost from night to night, what moved most this week, then the key rows on the three stages with their like-for-like change and the places of the nightly game |
| Early, Middle, Late game | the important rows of `gates/benchmark/rows.json` large, the others folded by theme, those that never moved in one table, and the rows with no history on that stage |
| Cost by part | instructions per tick by part of the tick, from the daily run, per stage |
| Browser | the client bundle and the browser counters on `dev` |
| CI health | how pushes to `dev` ended, minutes per run and per job |
| Delivery | pull requests merged per day, hours from opening to merge, by review tier, review grades, rounds and reships |
| What changed | every merged pull request with its why, its what and its videos ([below](#what-changed)) |
| Unseen land | what simplified play of land nobody looks at costs ([below](#unseen-land)); written and linked from the first measurement on |
| AI tournament | the AIs that coding agents write and how they fare ([below](#the-ai-tournament)) |
| Contributors | per agent runtime and model, and per human: merged pull requests, sessions, lines, grades, reverts; the share of merges whose trailer says `Agent-Model: unknown` |

"Like for like" is the change inside each stretch of one place and size, multiplied
over the stretches: a new place is a different game, so a change across a
place change means nothing. It is left out when a stretch starts at zero or,
for counts, under 20.

## The band

Every page starts with a dark band in the colours and heading letters (Cinzel)
of the game's start menu. On the first page `look/face.js` puts the newest film
of the tournament that has a still and the strongest AI with its arms into it,
from the tournament's results. The strongest is the first in the order of the
tournament's page. No film loads before it is played, and without results both
are left out.

## Latest measurements

Early, Middle and Late show the latest game size and deliveries. Cost compares
the five largest parts of a tick at each stage. Browser shows the latest test
scene readings. Work compares push results and merged pull requests. The
period and scale switches apply to the historical charts below these summaries.
Open the tables for all parts, review tiers and contributors.

## Charts

`look/mod.rs` writes a chart's words and latest number into the page and its
points into one JSON block; `site.js` draws them. Dots are games, the line is
the middle of each five. A pointer, a touch or the arrow keys show value, date,
place and pull request. The reader chooses a period, and on the stage pages:

- **Same scale for all places.** The nightly game changes place almost daily and
  each place costs something else. `scale.rs` gives each place one factor. Two
  things link places: a place played again is measured against its own first
  games, and two places played within 36 hours of each other are taken as equal
  at that moment. The factors with the smallest squared leaps fit both; the
  latest place keeps its own numbers. Places nothing links stay apart and the
  line breaks. Numbers with a zero, or counts under 20, have no common scale. It is a
  rough guide: a change that lands exactly at a move is partly taken for a
  difference between the places until they are played again.
- **Per 1,000 units.** Divides a count of the whole game by the units alive.

As measured, a line breaks where the map or the starting list changes. Reports from before
29 December do not name their list: there it breaks where the units alive change by 6%. The break
carries the new place's name; the newest is always named, an older one where it fits.
A line of instructions also breaks, on every scale, where the counted ticks are
spread over another span (`cost.counted.over_ticks`: side by side until 27 December
2026, over 210 since); the nightly replays show only nights counted like the newest.

The change beside a number compares only the latest stretch between two such breaks:
the middle of its last three games against the middle of its first three, with the
place it holds for. After a move it says that the place is too new until the
fourth. Zeros and counts under 20 give no percent. The first page's list of the week
multiplies the changes of all visits of four games or more. Plain names, units and themes stand in `plain.rs`; a tracked row without one shows its own label.

## The history

The `site-data` branch holds one JSON-lines file per source under `data/`,
one row per line, each with a key: `stage_rows` (`id`: commit and stage),
`ci_runs` (`run`), `ci_jobs` (`id`: day and job), `client_rows` (`id`: commit
and metric), `daily_counts` (`id`: day, stage and part), `pulls` and `notes`
(both `number`), `unseen` (`id`: commit and scenario), and `nights` (`id`: run and
place). A new row replaces the stored row with the same key; rows are
kept in time order. The tracked rows and the places are derived at build time
from `gates/benchmark/rows.json` and `gates/benchmark/pool.json`.

The history starts with the data behind the owner's first metrics page,
collected from 3 December 2026.

## The collector

`make site-collect` (`site collect`) checks out `site-data` into `SITE_DATA`
(default `.cache/site-data`, an orphan branch when `origin` has none), adds
what GitHub knows now, and, in GitHub Actions only, commits and pushes the
branch; anywhere else it leaves the result for `make site`. It runs in the
`collect` job of `.github/workflows/site.yml`: after each push to `dev`, after a run of `ci.yml` or the
nightly on `dev` ends (never a pull request's run), once a day, and by hand;
one run at a time, never cancelled halfway. The job checks out `dev` and its
token can write contents (to push `site-data`) and read the rest.

| Source | Read from | Bound |
|---|---|---|
| `ci_runs` | runs of `ci.yml` on `dev` since a day before the newest stored run, and their jobs | runs stored with a final result are not read again |
| `ci_jobs` | the stored runs' jobs: median minutes per job and day on pushes | a day computed from runs with jobs replaces the backfill's row of that day |
| `stage_rows` | the `game-score-*` artifacts (`entry.json`) of new runs on pushes | 30-day artifact retention; the later report of a commit wins |
| `daily_counts` | the `game-stage-<stage>` artifacts (`outcome.json`) of new scheduled runs | 7-day retention |
| `client_rows` | the browser, WASM and pressure files of each finished dev push's `performance-report` | `dev`'s commit must be on `origin/dev` |
| `pulls` | pull requests into `dev` merged since a day before the newest row; their merge commit's lines and trailers from `git`; the delivery line of their trusted review-marker comment | one comments call per new pull request |
| `notes` | pull requests into any branch, changed since a day before the newest row: the part of the description for people, its attachments, and the files of the merge commit | all of them when nothing is stored |
| `data/stills/` | the first 4 MB of each attached video without a still picture, newest first | no new batch after four minutes; the next run goes on |
| `unseen` | the artifacts named `fidelity` (`fidelity.json`) of any workflow's run on `dev`, never of a pull request or a fork | created since a day before the newest row; a scenario that breaks a bound is said and left out |
| `nights` | the nightly workflow's own comments on [#978](https://github.com/Anko59/AoeWorld/issues/978) with a hidden `late-game-night` line ([the frozen late games](scale/benchmark-stages.md#the-frozen-late-games)) | updated since two days before the newest row |

An empty history starts with what GitHub still keeps. A failed read fails its source, which stores nothing, so the next
collection reads it again; new runs are stored only once their artifacts were
read. The other sources are still written, and the job then fails.

## What changed

`changes.html` ([#2584](https://github.com/Anko59/AoeWorld/issues/2584)) is for a phone: newest first, by day, each
entry with its title, videos, What and a folded Why that opens on a search hit, a search and switches for videos and for changes in the game or in tools and tests.
The code is `crates/harness/src/site/changes/`.

- The page itself holds the newest 12 entries. The others are files of 100 entries (`changes/<n>.html`, counted from the
  oldest, so a merge changes the newest one only) that the script loads for "Show more" or while a search has too few matches.
- A description without the template's parts shows what it has: a section with a similar name, else its first section, cut
  after about 700 characters. What follows the How, a rule or the part for agents is never read.
- All HTML is made and escaped at build time (`changes/text.rs`). Links in descriptions become words. Media addresses are
  built from an attachment's id, so they can only lead to GitHub's attachment store.
- GitHub's store lets a request fail or hang now and then: a film is asked for again after an error or 5 seconds, twice.
- Before play a video is a still picture of about 10 KB, made by the collector with the ffmpeg of `make ship-tools`. A
  video without one shows an empty frame; the next collection tries again.
- A change is in the game when it touches the sources of a game crate, `web/` or the historical player path `ai/aoe_ai/`; tests, documents and tools are not.
- A push to `dev` starts the site build, so a merge does not wait for CI to end. Of several waiting runs only the newest stays.

## Unseen land

What simplified play costs ([#2578](https://github.com/Anko59/AoeWorld/issues/2578)):
each scenario is played many times watched and many times unwatched. The runner
(`make fidelity`) measures the gap and tests it against chance. The overview
shows unit counts by kind and links to the paired bars. The worst judged
difference beyond chance sets the colour. Up to 10% of the watched value
is amber and larger gaps are red, including departures from zero. Green
means no detectable difference. Grey means too few runs. Arrows mark
a better or worse verdict than the preceding measurement. Its file,
`fidelity.json`:

| Field | Holds |
|---|---|
| `schema`, `revision`, `when`, `tick_hz` | 1, the full commit, the UTC time, ticks per second |
| `scenarios[]` | `id` (kept for good: letter and number of the issue, then the size, `f1-200`; its letter gives the default group), `name`, `what`, optional `kind` (town, raid, march, battle, siege, relief, landing, fishing or whole) and `night` (UTC date of the source game) |
| `.figures[]` | `id`, `label`, `unit` (`won` for 1 or 0), `main` for the one to three it is judged by (all when none is marked), `watched` and `unwatched` with `mean` and `spread` (between runs of the same start), `gap_percent` (`null` when the watched mean is 0), `real` (more than chance; `null` when played once) |
| `.price` | per unit and tick, `watched` and `unwatched`: `instructions`, or `cpu_ns` where nothing was counted |
| `.ends` | where everybody stands after one run: `from`, `size`, and `[x, y, side]` per man, `watched` and `unwatched`. Optional `ground` uses the same coarse grid in row order, one letter per cell (g grass, w water, f forest, r rock, s sand) |
| `.runs[]` | every run: `watched`, `figures`, `ticks`, `unit_ticks` |

Only what the page shows is kept. The men are counted in a grid of at most 24
by 24 cells; their places, the scene's corner and the map's hash are dropped,
since maps stay private. A scenario's newest row holds every run; when a newer
one arrives, the older keeps its gaps and means for the chart over time.
The means shown are the runner's: it compares the pairs of runs where both have a
number, and the page says when some run has none (men who never arrived, an army without siege).

## The AI tournament

`ai.html` ([#2435](https://github.com/Anko59/AoeWorld/issues/2435)) shows the ranking, ratings over
time, the workshop (who works on what, tests, failures, the kinds of games and dollars against each limit), families and their descent, the coding agents compared, games, videos and one view per AI. The
page and its modules (`crates/harness/src/site/tournament/page/`) are static and deployed with the
others. The results are data: the page reads `results.json` from the `ai-results` branch when it opens
and every two minutes, so new results need no deployment and never touch `dev`.

```sh
make ai-dashboard AI_RESULTS=<dir>                          # publish once
make ai-dashboard AI_RESULTS=<dir> AI_DASHBOARD_EVERY=300   # keep publishing
```

It runs on the machine that plays the games and reads the tournament's `results` directory:
`candidates/<id>/candidate.json`, `games.jsonl`, `observations.jsonl`, `ratings.json`, `history.jsonl`, `status.json`,
`videos.jsonl` and `final-round-<n>.json` (the fields are those of `tournament/read.rs`; a missing one shows as a dash). The
branch holds one commit without a parent, replaced each time through the GitHub API with the user's
`gh` login, so no history piles up. With nothing new it is still replaced every 20 minutes: after 45
minutes of silence the page says that results stopped coming. GitHub may serve a file up to five
minutes old.

- [Game trends](https://anko59.github.io/AoeWorld/ai.html#/trends) shows the middle ranked game
  of the newest version with five games, in plain numbers, with the lowest and highest game under each. Once two
  versions have five games each, columns show the change. Every game counts once. The field of AIs
  and the maps change too, so use
  [one saved start on both versions](scale/game-score.md#ranked-starts) to compare cost.
- The other chapters of Game trends (`#/trends/civs`, `units`, `survival`, `places`, `war`, `economy`, `managers`,
  `balance`) read `statistics.json`, published beside `results.json` and fetched only when a chapter is opened. It is
  added up from one summary a game (`ai/league/stats`; `python3 -m league.stats` summarises stored games, `--logs <dir>`
  for event logs kept elsewhere). Days are compared on the first hour of each game. `make browser-check` draws every
  chapter; `AI_STATISTICS=<file>` with `node browser/site/trends_tests.mjs` draws a published file.
- Ratings are the tournament's own; nothing is rated twice. The range shown is 1.96 standard deviations.
- An AI counts for its family and its author from its fifth game: before that its rating is the default.
- A family's coat of arms follows from its place in the list, oldest first (`page/shields.js`): one of 8 colours, a light or dark
  charge and one of 18 shapes. 36 families in a row differ without their colour, 288 in all. Colours repeat, so lines in charts end in
  the arms, families that share a colour differ in dashes, and only the 8 strongest families are in colour.
- A game with `purpose` `trial` is listed but counts in no figure worked out here, such as the results against others;
  the tournament's own rating weighs the duel of a new AI a little. `practice` games count like those of the league.
- `regraded` in `status.json` is the time from which all ratings follow the rule that also counts what a fallen realm did
  before (26 December 2026).
- At startup `dashboard.py` extracts the opening standings from `results-history-before-fitness.jsonl`
  and the next two chapters from `kings/previous/results/history.jsonl`, split at the archived
  regrade. Only time, AI id, games, rating and error for public contestants with games enter
  `chapters.json`. The current Kings chapter uses `history.jsonl`. The publisher marks resets at
  the first observation on each new scale, clears the family leaders and samples each chapter
  separately. Ranking and family charts open on All, one timeline with labelled resets.
  Each reset breaks the lines. The ranking colours each chapter’s first three AIs and names its leader.
  Choose a chapter to see only those games. Individual AI
  charts open on the latest chapter that AI played in.
- Ranking opens with eight AIs. Workshop gives the scoring examples and rules.
- `by_kind` in a row of `ratings.json` (`{"land-20": [starts, mean fitness, times]}`, also `water-…`, `…-save` and `…-wide`) shows
  how an AI does on land and across water. `times` is its fitness over the mean of all realms of the same game, not a
  multiple of strength: fitness rests on the root of the share of strength. A kind that does not parse is counted and left out alone.
- `map.water` and `from_minute` of a game (the minute of the save it started from) stand in its row; without them nothing does.
- `settings` in `status.json` are the kinds of games: `realms`, `minutes`, `games`, `from_save`, `wide` (four times the ground for each realm), `core_seconds` (the computing
  time of one, measured from the fourth game on) and `learned`, true once games show how well a kind foretells the
  one of 50 realms, by which the others are judged. `nightly` marks the game of 99 realms, listed without a computing time and not weighed against the others. `gain`, `shows` and `lasting_error` are not published.
- `status.json` also carries who is at work, games under way, waiting and postponed jobs, spending and `limits`
  (`tournament/live.rs`); an entry of an unexpected shape is left out alone.
- `final-round-<n>.json` (`tournament/finals.rs`) is the settled result of a round's final: the Finals tab shows
  these in reverse order. A finalist stays in the ranking even when the league keeps another AI that plays alike.
- `final` in `status.json` (`round`, `ais`, `games`, `of_games`) announces a final being played; its result replaces it.
- The ranking shows the score it sorts on, the lower end of the rating range, so one lucky game never leads.
- `cost.server_load` and `cost.server_load_per_unit` compare with `reference`, which is 1: the game's old AI, which the league keeps as its yardstick since the game itself plays a league AI; an AI without them shows "not measured yet".
- `best_of_level` in `ratings.json` names the strongest AI of the levels of thinking time `quick`, `light`, `middle` and `heavy`; the page then
  shows every living AI's rating, with its range, against its cost. `cost.thread_of_199` is the part of one processor thread
  that 199 realms of an AI think with. `best_of_load` does the same for the server load of its play, in the levels `light`, `middle`
  and `heavy` ([how they are measured](ai-league.md#how-an-ai-is-judged)). Without levels the page marks the AIs that nothing beats in both strength and cost.
- A figure that no AI has (server load before it is measured, games won outright) is not shown at all.
- Tokens leave out cached ones, which only repeat what the agent had already read.
- Coding agents are ordered by the median rating of their AIs; the gain is the median difference to the
  best rated parent, so being given a strong AI to start from is no merit.
- Only listed fields are published. A word of free text that looks like a path, an address, a token or
  this machine's user is replaced by `[…]`. Candidate sources are never published.
- A video is a link to a GitHub attachment (`gh issue comment <issue> --attach <file>`); others are left out. One with
  a `game` also stands in that game's own row, where it loads when it is opened.
  The two newest stand on top of the ranking. A film with a `picture` (its still, also an attachment) loads nothing until
  it is played; one without loads its first picture. These films are never on GitHub Pages, whose size and traffic are limited;
  only the one [film of the nightly game](scale/nightly-film.md) is, at most 12 MB.
  Under the films stand the makers of the ground they show ([licences](geodata/licences.md)).

`browser/tests/tooling/ai-page.spec.ts` opens every view of the page at 375, 768 and 1440 px with long names and
a deep descent, and fails when two texts overlap or one is cut off. It runs on
every push to `dev` and on a pull request that changes the test: change both when the page gets a new view.

## Deployment

The `pages` job of `site.yml` runs after every `collect` job, even one where a
source failed: `make site-pages` checks out `site-data` as it is on `origin`,
builds the pages into `reports/site` (the guard runs there) and the pinned
`actions/upload-pages-artifact` and `actions/deploy-pages` publish them to
the `github-pages` environment. Its token reads contents and artifacts (the
[film of the nightly game](scale/nightly-film.md)) and may write Pages only. Pages must be turned on for the repository, with GitHub Actions as its
source; that is a repository setting only the owner changes.

## On a phone

The `pictures` job of `site.yml` runs once a day and when the workflow is started by hand. `make site-pictures`
(`browser/site/phone.mjs`) opens the published pages 390 px wide and keeps pictures and `report.md` for a week as the
artifact `site-pictures`: small text, weak contrast, small buttons, sideways scrolling, text cut off or past the edge.
It fails when a page does not open or its script fails; a finding is for a reader to judge.

## What may be published

The build writes only the pages, the files of the tournament page and of what changed, its still pictures, the film of the nightly game and the history files above, then reads every
file it wrote and fails, with nothing to deploy, on any other file, a link, or
content shaped like a stage list (the fields of `StageList`) or a map package
(`package_hash`, `pages/`). Map hashes appear only as their first 8 digits,
which `gates/benchmark/pool.json` already shows. The site is public, as the
repository and its issues are: numbers, titles and the text of merged pull requests go out.

## Limits

- Charts use time on the x axis, not commit order.
- The like-for-like index is shown as a number per chart, not as a second line.

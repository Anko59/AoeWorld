# Regional wildlife

The [animal roster](../../web/interface/menu/roster/animals.js) is the
ordered list of species for the simulation, saves, protocol, SDK and browser.
A row identifies one Gaia object. Its position is its species code. Several
objects share a common name or animation, so neither is a key.
`make assets-unit-table-de` reads the installed VER 8.9 DAT and regenerates
the private numeric fields and animation tables under `local-assets/`. `make assets-import-de` checks the
same rows before packing. Both use the [unit importer](units.md).

## Where to look

At settlement creation, each flock, game herd and predator has its own
habitat. Each uses the tile centre of its first member on the geographic
projection, the potential vegetation biome, elevation and nearby water.
High country means alpine terrain or at least 1,800 metres. A shore requires
sea or shallows within the local eight-direction survey at 1, 4 and 8 tiles.
Fresh water also counts for riverside animals. The regions describe broad
game habitats. Maps without geographic coordinates or
prepared vegetation use sheep, deer, boar and wolf from the same roster.

| Habitat | Prey and grazers | Defensive game | Predators | Livestock |
|---|---|---|---|---|
| Arctic and northern tundra | Deer, arctic hare, seals on shores | Boar, coastal walrus | Arctic wolf | Sheep, goose |
| North America | Deer, hares, steppe horses | Boar, javelina on dry land | Black bear, wolf, lynx, desert snake | Turkey, pig |
| Central and tropical South America | Deer, savanna rhea, forest monkey | Tapir | Jaguar, waterside snake | Turkey, pig, riverside capybara in the south |
| Andes and southern South America | Guanaco, rhea, wild alpaca, seals and penguins at the coast | Boar | Jaguar | Llamas |
| Africa | Zebra and ostrich on open land, gazelle, wild chickens | Boar, elephant, rhinoceros | Lion, forest panther, waterside crocodile | Goat, sheep |
| North African and southwest Asian dry belt | Gazelle, ostrich, ibex, hares, wild camel | Boar | Arabian wolf | Goat, sheep |
| Central Asia and Asian high country | Argali, ibex, hares, pheasant, steppe horses, Bactrian camel | Boar | Wolf, highland snow leopard | Goat, sheep |
| Monsoon Asia | Deer, peacock, wild chickens, forest monkey | Boar, Asian elephant | Tiger, panther, snake, waterside crocodile | Pig, goose, goat, water buffalo |
| Australia | Rhea (for the emu) on open ground, deer in forest, feral horses on steppe, camels in desert | Feral boar | Snake, tropical waterside crocodile | Sheep, goat |
| Southeast Asian islands | Deer, wild chickens, forest monkey | Boar, Asian elephant | Snake; Komodo dragon on the Lesser Sundas | Pig, goose, goat, water buffalo |
| Northern woodland | Deer, hares, pheasant | Boar | Lynx, wolf | Sheep, goose |
| Mediterranean dry land, hills and woods | Ibex, mouflon, hares | Boar | Wolf | Goat, sheep |
| Japan | Deer | Boar | Wolf | Sheep, pig, goose, goat |
| Hawaii, New Zealand, Caribbean, Madagascar, New Guinea | Rhea (for the island birds) | Boar | Snake | Goat, sheep |
| Iceland | Deer, seals on shores | Boar, coastal walrus | Snake | Sheep, goose |
| Temperate land | Deer, highland ibex, hares, pheasant, steppe horses | Boar | Wolf | Sheep, pig, goose, goat |

Cattle and domestic chickens can occur in mixed flocks. Water buffalo
replace cattle in monsoon and island habitats. The seed selects coat or
plumage variants. The art has no kangaroo or emu. Dire wolves, rabid wolves, brown and polar bears, caimans and elk
are in the roster, but no habitat places them yet. Non-food grazers can occupy one spare site. They flee,
provide no meat, never breed and never attract food orders or divert a local predator.

## Opening balance

The same reachability search and start rolls place the three flocks, game
herd, defensive herd and predator. Only occupied slots enter the exchanges.
An ordinary full start has either 2,660 food (8 livestock, 3 defensive animals
and 6 prey at base values) or 2,620 (7, 4 and 4). Food in the closest flock
stays at 300 or 400. Each row below exchanges equal amounts, counting food
before gathering or decay.

| Animals at base values | Regional group | Food on each side |
|---|---|---:|
| 3 livestock | 1 cow or buffalo and 2 hens | 300 |
| 2 boar and 2 deer | 2 Asian elephants, a peacock and a wild chicken | 960 |
| 3 boar, 2 deer and 2 livestock | 3 elephants or rhinos, 2 wild chickens and 2 hens | 1,500 |
| 3 boar, 2 deer and 2 livestock | 3 javelinas, 4 hares and 2 cattle | 1,500 |
| 5 deer and 2 livestock | 8 small game animals and 2 cattle | 900 |

Extra prey use free, reachable game sites and recruit IDs. If a group
cannot fit or the game sites lie in different regions, the corresponding
exchange is skipped.
The same number of animals retaliate when struck (75 HP, 7 damage,
eight-tile chase) and the original patrol site still holds at most one
predator (25 HP, 3 damage, six-tile acquisition). Both attack every two
seconds. Native movement and sight vary. The food and combat totals do not
guarantee identical travel, hunting time or yield after decay.

The scale rows are `wildlife_graze_steps` and `ai_commands.hunt` in
[the benchmark catalogue](../../gates/benchmark/rows.json). Recipe tests
exercise incomplete sites and a prepared map test compares wildlife restoration
and simulation at one and four workers.

## Numbers on the land

The land is divided into squares of 64 tiles. A square keeps, for each wild
species, how many live there and how many lived there at first. The first
number is never passed. Village animals count into it. Livestock is not
counted. Village flocks no longer replace slaughtered livestock, even when
other animals in a mixed flock survive.

A square wakes, and its animals are put on the map, when a person's unit or
camera is in or beside it, when a computer player's villager without work can
see into it, or while one of its animals is hunted. The first time, its wild
numbers are read from its habitat: two to six grazers by biome, and in some
squares small game, two boar-like defenders or two predators. Predators are
not placed within their sight and ten tiles of a building. After five minutes
without any of these the animals are only numbers again.

Each square has its turn every five seconds to wake or fold, and once a game
minute to step its numbers. The turn follows from the square's place, so no
tick handles the whole map and a loaded game continues like the one saved.

- a square with two or more of a species and room grows on a logistic curve,
  from a tenth to nine tenths in about three game hours (large beasts half as
  fast, hares and birds twice as fast);
- a square with none or one of a species receives young from the nearest
  breeding pair with more than half its local capacity alive. Dispersal takes
  about forty minutes per three squares, including across gaps. The source
  keeps its animals and only land that originally held that species refills;
- buildings, with four tiles round them, take land from a square. Animals no
  person watches leave the map and come back on open ground; the others walk
  there. The surplus walks to a neighbour or, unseen, is gone, down to two;
- predators are also limited to one for every eight prey in the square and its
  neighbours.

A map-only game keeps these numbers in its wildlife journal, written at most
once a game minute. A journal written before the squares cannot be read and
has to be deleted.

## Gameplay and artwork

The [gameplay profiles](../../crates/core/src/economy_kinds/wildlife.rs)
share health, food and movement rules across similar species. The import
verifies each profile against the installation. `make assets-import-de` also
writes how each regional pose is drawn into the actor pack's manifest, where
the client reads it with the frames; none of it enters Git or the build.
Without such a pack the client draws a placeholder for these species.
A carcass is the animal's own body where the install draws one: the game data
alone would lay chickens down as sheep and hares as deer.

## Storage and residency

The additional species occupy 365 action slots. The **Native wildlife storage**
section of the private `de-table.md` reports the packed byte count.
A shared clip already needed by another stock actor is excluded.

`make test-assets-pack AOE_ASSET_PACK=<base>` reads the base, world and
actor manifests. It checks the combined logical selection, frame bounds,
chunk bytes, startup atlas placement and separation by species. Both
overlays must be present in the private pack.

The client indexes all action metadata at startup. Animal pixels use the
same visible-cell demand and bounded lookahead as other actors. A chunk
contains only animations used by the same set of species. Shared animations
are stored once. The existing 96 MiB compressed cache and 64 MiB in-flight
limit still apply. A pan away allows eviction. None of the disk projections
are measurements of browser memory or frame rate.

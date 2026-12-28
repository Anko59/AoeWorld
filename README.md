# AoeWorld

Build a kingdom on a map drawn from real terrain. Start with a town, send
villagers out for food and wood, and scout for a second settlement. As your
realm grows, put Governors in charge of provinces and lead your army yourself.

A border town can be worth more at the bargaining table than on the battlefield.
Offer it for a truce and open a trade route. Keep an eye on your capital.
If an enemy takes it with the King inside, your whole kingdom changes hands.

[![Watch two realms negotiate over land and fight for a kingdom](https://anko59.github.io/AoeWorld/stills/6decbd9c-6dee-44a4-a497-aa6a6a33ab76.webp)](https://anko59.github.io/AoeWorld/changes.html#pr-2998)

[Watch the land deal](https://anko59.github.io/AoeWorld/changes.html#pr-2998) ·
[See an army march in formation](https://anko59.github.io/AoeWorld/changes.html#pr-2888) ·
[Follow the AI tournament](https://anko59.github.io/AoeWorld/ai.html)

## Start a game

AoeWorld runs in your browser with a game server on your computer.
Use Linux x86-64 with Git, Make, Docker and Docker Compose.
On a Mac, see [Colima setup](docs/local-development.md#macos-with-colima).

1. Clone the game and build the tools.

   ```sh
   git clone https://github.com/Anko59/AoeWorld.git
   cd AoeWorld
   make bootstrap
   ```

2. Follow the [art import guide](docs/assets.md) to prepare the Age of Kings
   trial files. Run `make assets-import` and export `AOE_ASSET_PACK`
   pointing to the pack it creates. To fill gaps in the trial art, set `DE_DIR`
   to your Definitive Edition installation and run `make assets-import-de DE_DIR="$DE_DIR"`.
   The original game files stay on your machine.
3. Run `make assets-verify`, then `make dev`. Open the game link printed by
   the server. Use `make logs` if startup fails and `make down` to stop it.

## Your first town

1. Choose **Single Player**, pick a map and try one AI opponent. If the
   civilisation picker appears, choose your side. Press **Start Game**.
2. Select a villager and right-click a tree or food source. Select the Town
   Center to train villagers. Build houses before you run out of room.
3. Send your scout ahead. Scroll out to see the strategic map. Toggle **F6**
   for roads and crossings or **F9** for provinces. Press **H** to return home.
4. Open **Diplomacy** to make an offer. Check which side gives up land before
   accepting. A truce buys time to rebuild, trade or move your King.
5. In the game menu, name your save and choose **Save game**. Wait for
   **Saved**. Next time choose **Load Game** and **Resume** on the same server.

[Village controls and Governors](docs/village-interface.md) ·
[Strategic map](docs/strategic-view.md) · [Conquest](docs/hierarchy/conquest.md) ·
[Land deals](docs/hierarchy/deals.md) · [Watch a game](docs/spectator.md) ·
[The Overseer](docs/admin.md#the-admin-panel)

## Enter the AI tournament

You can try an AI without installing the game or importing art. On Linux or
macOS, start Docker and sign in to the GitHub CLI. With Git installed, run

```sh
gh repo clone Anko59/AoeWorld-ais
cd AoeWorld-ais
./tool start
```

Leave that terminal open. In a second one, follow the
[guest guide](ai/league/guest/README.md) to write and test your AI.
Invited authors can submit a public entry. You can also
[lend a machine](docs/ai-league.md#lend-a-machine) to play ranked games.

## Explore the project

[Documentation](docs/index.md) · [AI SDK](docs/ai-sdk.md) ·
[Engineering guide](docs/agent-engineering.md) ·
[Releases](https://github.com/Anko59/AoeWorld/releases) ·
[Report a problem](https://github.com/Anko59/AoeWorld/issues)

The code is [MIT licensed](LICENSE). Original game art and data have their
own terms. See [third-party credits](THIRD_PARTY.md).

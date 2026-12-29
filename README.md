<div align="center">

# 🏰 AoeWorld

### An Age of Empires II–style RTS in your browser, played on the real world

*Server-authoritative Rust simulation, WebGPU client, maps built from real geodata, 62 civilisations, and games of 200 kingdoms that fight, trade and make peace.*

![Rust](https://img.shields.io/badge/Rust-server%20%2B%20client-CE412B?style=for-the-badge&logo=rust&logoColor=white)
![WebGPU](https://img.shields.io/badge/WebGPU-WebGL2%20%2F%20Canvas%20fallback-005A9C?style=for-the-badge&logo=webgl&logoColor=white)
![WASM](https://img.shields.io/badge/WebAssembly-client-654FF0?style=for-the-badge&logo=webassembly&logoColor=white)
![AI tournament](https://img.shields.io/badge/AI-tournament-3776AB?style=for-the-badge&logo=githubactions&logoColor=white)
![License](https://img.shields.io/badge/license-MIT-2EA44F?style=for-the-badge)
![Players](https://img.shields.io/badge/players-200-F5A623?style=for-the-badge)
![Maps](https://img.shields.io/badge/maps-real--world%20geodata-14B8A6?style=for-the-badge&logo=openstreetmap&logoColor=white)
![Status](https://img.shields.io/badge/status-in%20development-E11D48?style=for-the-badge)

[Quick start](#-quick-start) ·
[Features](#-features) ·
[Architecture](#-architecture) ·
[AI tournament](https://anko59.github.io/AoeWorld/ai.html) ·
[Status](#-project-status-and-roadmap) ·
[Documentation](docs/index.md)

</div>

---

https://github.com/user-attachments/assets/139a6580-d765-4a42-b7bd-fa264b727b8a

<div align="center"><sub>🎬 Three tournament games between AIs: from the map of a whole coast down to one town, over a bridge, into battle, and a capital that falls.</sub></div>

---

## 🖼️ Gallery

<table>
  <tr>
    <td colspan="2" align="center"><img src="https://github.com/user-attachments/assets/3298ad9e-f179-4b2b-ab9d-405165414d9b" width="860"><br><sub><b>🔭 One zoom, from a whole coast to one town</b><br>The far view shows realms, armies and towns; come closer and it is the game itself</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/68b345c6-e72a-4292-b85e-4b1716f76e77" width="420"><br><sub><b>🌉 An army crosses a bridge</b><br>Long-range pathfinding on real rivers</sub></td>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/08da88d1-5f3b-4b40-b882-5d9bec0a0330" width="420"><br><sub><b>🌲 Along a forest river</b><br>Some take the bridge, others wade through the ford</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="https://github.com/user-attachments/assets/e42f179c-8858-490e-b2c3-8ae64468e144" width="860"><br><sub><b>⚔️ Hundreds of soldiers under a castle</b></sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/ee66d0ed-12fd-4d7c-bfdd-498e9d10d976" width="420"><br><sub><b>👑 A capital falls</b><br>Take the seat of the King and his whole kingdom is yours</sub></td>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/c3cf4a19-5ad2-4e9d-b725-a5fbfe840ff3" width="420"><br><sub><b>🕊️ Peace has a price</b><br>Pick the towns you give and the towns you want on the map</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="https://github.com/user-attachments/assets/76e2fae3-2b77-4696-8e1d-85f7a4518467" width="860"><br><sub><b>🏛️ 62 civilisations, each with its own towns</b><br>Britons, Koreans, Bohemians, Vikings, Japanese and Dravidians</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/5d847a92-ae27-4f5f-b7c8-e6db236af12f" width="420"><br><sub><b>🗺️ Provinces and their borders</b><br>Who holds what, where the armies stand, where the roads lead</sub></td>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/b73b561d-6fed-47a7-89d4-ed9e35fbb4b9" width="420"><br><sub><b>📜 The small council</b><br>Six advisers, each its own language-model session, report and carry out your orders (reports staged from the numbers of a real game)</sub></td>
  </tr>
</table>

### 👁️ The Overseer

The host of a game sees everything: every realm, war, army and economy, and the whole history on a slider.

<table>
  <tr>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/f079dd9e-24e8-41c7-b18a-d2450645995d" width="420"><br><sub><b>The world through time</b><br>Land, people and wars of twenty realms</sub></td>
    <td align="center" width="50%"><img src="https://github.com/user-attachments/assets/1542070e-252b-49d3-81e1-b2587428b1de" width="420"><br><sub><b>The war room</b><br>Who kills whom, and what is left of the armies</sub></td>
  </tr>
</table>

### 🏆 The AI tournament

Coding agents write the AIs, the AIs fight on real maps, and the best are improved again. The best stories become films.

<table>
  <tr>
    <td colspan="2" align="center"><img src="https://github.com/user-attachments/assets/42f0b1b6-4f27-458b-b6a5-fccc80b06e7f" width="860"><br><sub><b>The rise of Fernford</b><br>From a film of the tournament. <a href="https://anko59.github.io/AoeWorld/ai.html">Ranking, families and more films</a></sub></td>
  </tr>
</table>

---

## ✨ Features

| | Area | What you get |
| :-: | --- | --- |
| 🌍 | **Real-world maps** | Terrain generated from real geodata: elevation, rivers, coasts, vegetation and historical land use. Any place: the Paris basin, the Alps, the Brittany coast, Finnish lakeland, all of France. A real progress bar shows map creation. |
| 🏛️ | **62 civilisations, four ages** | Dark → Feudal → Castle → Imperial, with each civilisation's own buildings, unique units, tech tree and bonuses, read from your own copy of the game. |
| 🌾 | **Economy** | Villagers, gathering, farms, mills, markets, trade carts, food for soldiers and wood for the upkeep of buildings. |
| ⚓ | **Navy and fishing** | Docks, fishing boats, galleys, transports and auto-scout, on rivers, lakes and coasts. |
| 🧱 | **Fortifications and roads** | Walls, gates, towers, castles, bridges and roads. |
| 👑 | **Management units** | **Governor**, **Steward**, **Vassal**, **General**, **Ranger** and **Abbot** run work for you, and the small council sits in the Palace, so one human can govern a huge map. |
| 🏰 | **Kings and conquest** | Your capital is where your King sits. Take a town and its land goes with it; kill the King or take his seat and the whole kingdom is yours. |
| 🕊️ | **Diplomacy and land deals** | Alliances, truces, tribute, and towns or whole provinces traded for peace or gold. |
| ⚔️ | **Armies and formations** | Group formations, attack-move, and long-range pathfinding on real terrain. |
| 🤖 | **AI opponents** | 199 at once in the largest games so far, written in Rust. They see only what their fog of war allows and send the same orders a person can. A Python SDK is there too. |
| 🏆 | **AI tournament** | AIs written by coding agents and by guests play each other on real maps, day and night. [Watch the results](https://anko59.github.io/AoeWorld/ai.html) or [enter your own](ai/league/guest/README.md). |
| 🔭 | **Strategic far view** | Zoom out to realms, provinces, armies, managers, economy, threats, resources, roads and bridges. |
| 👁️ | **The Overseer** | The host's own screen: the whole world without fog, wars, economies and the history of every realm. |
| 💾 | **Pause, save, resume** | Pause with `P`, save a match and resume it later. Fog of war is on. |

---

## 🧭 Architecture

```mermaid
flowchart LR
    G[("🌍 Real geodata<br/>elevation, rivers,<br/>vegetation, land use")] --> P["🗺️ Map package<br/>(aoe-geodata, aoe-map)"]
    P --> S["⚙️ Server simulation<br/>aoe-simulation<br/>deterministic"]
    S <-->|"WebSocket<br/>per-player fog-filtered views"| C["🖥️ WASM client<br/>aoe-client<br/>WebGPU / WebGL2 / Canvas"]
    A["🤖 AI players<br/>aoe-ai (Rust), aoe_ai (Python)"] --> K["🦀 Rust SDK<br/>aoe-sdk, PyO3"]
    K <-->|"same gameplay protocol"| S
    L[("🎮 Your own game files<br/>kept locally")] -.->|"asset import<br/>(never in Git)"| C

    classDef data fill:#14B8A6,stroke:#0F766E,color:#fff
    classDef core fill:#CE412B,stroke:#7F1D1D,color:#fff
    classDef client fill:#654FF0,stroke:#3B2BB0,color:#fff
    classDef ai fill:#3776AB,stroke:#1E3A5F,color:#fff
    class G,P,L data
    class S core
    class C client
    class A,K ai
```

### 📈 Measured: faster map preparation

Measured on a 480 km Paris map, from the commit messages of the geodata optimisations (machine load 10 to 15, wall time in seconds).

```mermaid
xychart-beta
    title "Map preparation, seconds (lower is better)"
    x-axis ["Overview fields", "Hydrology pages", "Whole worker"]
    y-axis "seconds" 0 --> 140
    bar [31, 74, 131]
    bar [8, 18, 31]
```

| Step (Large map) | Before | After |
| --- | ---: | ---: |
| Overview fields | 31 s | **8 s** |
| Hydrology pages | 74 s | **18 s** |
| Whole map worker | 131 s | **31 s** |
| Static navigation build (480 km, 6 workers) | 18 min 28 s | **118 s** |

### ⚔️ Measured: armies that actually fight

Share of units within reach of an enemy that fight, in a two-army battle probe (marching attack-move armies, from the combat commit).

```mermaid
xychart-beta
    title "Units in reach that fight, % (higher is better)"
    x-axis ["Before", "After"]
    y-axis "percent" 0 --> 100
    bar [46, 95]
```

<sub>Numbers come from commit messages on `dev` (#719 and the geodata and navigation commits). They are single measurements on a shared machine, not a benchmark suite.</sub>

---

## 🚀 Quick start

<details>
<summary><b>▶️ Play locally</b> (Linux x86-64, Docker)</summary>

<br>

You need Git, Make, Docker and Docker Compose. You also need your own copy of the original game files (see [Assets and licensing](#-assets-and-licensing)).

```sh
# 1. Build the pinned toolchain image and install Git hooks
make bootstrap

# 2. Prepare your local game files and convert them into a pack
#    (download and extraction steps are in docs/assets.md)
make assets-import

# 3. Start the server and client with your pack
AOE_ASSET_PACK=local-assets/packs/<pack-hash> make dev
```

Then open <http://localhost:8080/>. A pack that lacks the Definitive Edition overlay is refused with a hint to run `make assets-import-de`. For the civilisations, run `make assets-de-civilisations` with your Definitive Edition installation. On a Mac, see [Colima setup](docs/local-development.md#macos-with-colima).

| Command | Purpose |
| --- | --- |
| `make help` | List implemented commands |
| `make status` / `make logs` | Inspect your running server |
| `make down` | Stop this checkout's server |
| `DEV_PORT=8082 make dev` | Use another host port |

Details: [local development](docs/local-development.md), [assets](docs/assets.md), [geographic map workflow](docs/geodata/workflow.md).

</details>

<details>
<summary><b>⌨️ Controls and hotkeys</b></summary>

<br>

| Input | Action |
| --- | --- |
| Left click / drag | Select units and buildings |
| Right click | Move, gather, attack or garrison, depending on the target |
| `Ctrl` + right click | Queue up to 16 waypoints |
| Arrow keys | Pan the camera |
| `P` or `Pause` | Pause and resume |
| `Ctrl` + `0`–`9` | Assign a control group |
| `0`–`9` | Recall a control group (tap twice to centre it) |
| `Shift` + `0`–`9` | Add the selection to a group |
| `Q` | Open the economic buildings menu |
| `G` | Toggle the grid |
| `Delete` | Delete the selected entities |
| `Esc` | Clear the selection |
| `Space` | Jump to the latest attack alert, a star on the minimap |
| `End` | Jump to your army |
| `Ctrl` / `Shift` + `F1`–`F4` | Save / recall a camera bookmark |
| `F1`–`F7`, `F9` (strategic view) | Switch layers: ownership, armies, economy, threats, resources, roads and bridges, buildings, provinces |
| `F10` | Open the messages |

Hotkeys are ignored inside text fields and open dialogs. The client code in `web/navigation/` and `crates/client/` is the source of truth; [village interface](docs/village-interface.md) and [strategic view](docs/strategic-view.md) describe the panels.

</details>

---

## 👑 Management units

<details>
<summary><b>👑 Governor, 🧑‍🌾 Steward, 🛡️ Vassal, ⚔️ General and the others explained</b></summary>

<br>

| Unit | Trained at | Role |
| --- | --- | --- |
| 👑 **Governor** | Town Center or Castle | Seated in a province, he founds towns, staffs them with Stewards and Vassals, and keeps lookouts at the borders. See [holding a kingdom](docs/village-interface.md#hold-a-kingdom). |
| 🧑‍🌾 **Steward** | Town Center | Garrisoned in a Town Center, it runs the villagers in a 100-tile circle around it: resource weights, a cap and training controls. See [Steward economy](docs/economy/steward.md). |
| 🛡️ **Vassal** | Castle | Garrisoned in a Castle, it takes over a Steward-sized domain (100 tiles): walls the sides enemies come from, sets gates, towers near work sites and production behind the castle, links it all with roads and bridges, and defends it. See [economy](docs/economy.md#defensive-vassal). |
| ⚔️ **General** | Castle (Castle Age) | Leads an army of up to 200 soldiers with Captain and Trainer modes, five unit-mix sliders and a Train button that recruits from nearby production buildings. See [the General](docs/gameplay/general.md). |
| 🏹 **Ranger** | Stable | Trains and leads up to eight scouts to explore a region or watch a border. |
| ✝️ **Abbot** | Monastery (Castle Age) | Leads about ten monks: healing an army, or relics and conversion. |
| 🏛️ **Small council** | Palace | Six seats, each its own language model once you give the server a key: the Marshal commands the Generals, the Chancellor the Governors, others the fleet, spies, monks and trade. Talk to them and approve what goes over their budget. See [the Palace audience](docs/council-runner.md). |

AIs get the same units through the [AI SDK](docs/ai-sdk.md), so a bot can delegate work exactly as a human does.

</details>

---

## 🧱 Architecture and crates

<details>
<summary><b>🦀 Crates and what each does</b></summary>

<br>

| Crate / directory | Role |
| --- | --- |
| `crates/core` | Typed identifiers and coordinates |
| `crates/simulation` | Deterministic game state, spatial queries, economy, combat, navy |
| `crates/scenario` | Seeded workload definitions |
| `crates/protocol` | Wire messages and versioned protocols |
| `crates/server` | Configuration, HTTP, WebSocket lifecycle, clocks |
| `crates/client` | Browser client compiled to WASM |
| `crates/rendering` | WebGPU, WebGL2 and Canvas rendering |
| `crates/assets` | Importer for your local game files into asset packs |
| `crates/geodata` | Geodata ingestion and landscape generation |
| `crates/map` | Map packages and chunks |
| `crates/ai` | The AI opponents that come with the game |
| `crates/sdk` | Rust AI SDK: protocol client, fog-filtered world model, bot loop |
| `crates/sdk-python` | PyO3 / maturin Python bindings of the SDK |
| `crates/harness` | Policy and command tooling (checks, gates, shipping) |
| `ai/` | The AI tournament (`league`) and the `aoe_ai` Python host |
| `web/` | Page shell and interface scripts |
| `docs/` | Documentation, ADRs and measurements |

Read [architecture](docs/architecture.md), [AI SDK](docs/ai-sdk.md) and the [ADRs](docs/adr/index.md) for the design.

</details>

<details>
<summary><b>🛠️ Development and checks</b></summary>

<br>

Read [AGENTS.md](AGENTS.md) and the [engineering guide](docs/agent-engineering.md) first. All build and check targets run in Docker.

```sh
make hooks-install     # install Git hooks
make fmt-check         # formatting
make lint              # clippy
make structure-check   # file-size and directory-size limits
make docs-check        # documentation checks
make preflight-light   # the light checks `make ship` runs; CI compiles and tests
make test-e2e          # browser suite (run for web or client changes)
```

Focused tests per crate, for example `make test-native-focused AOE_NATIVE_TEST_PACKAGE=aoe-simulation AOE_NATIVE_TEST_FILTER='test(navy::)'`. Text files stay within 500 lines and a directory holds at most 14 code or config files. See [testing](docs/testing.md), [gates](docs/gates.md) and [shipping](docs/shipping.md).

</details>

<details>
<summary id="-project-status-and-roadmap"><b>🚧 Project status and roadmap</b></summary>

<br>

| | Area | State |
| :-: | --- | --- |
| ✅ | Real-world maps, progress bar, minimap | Working |
| ✅ | Dark to Imperial ages, 62 civilisations, economy, farms, markets | Working |
| ✅ | Navy, fishing, bridges, walls, gates, towers, castles | Working |
| ✅ | Governor, Steward, Vassal, General, Ranger, Abbot, small council | Working, still being refined |
| ✅ | Kings, conquest, provinces, land deals | Working |
| ✅ | AI opponents (199 at once) and the AI tournament | Working |
| ✅ | Pause, save, resume, fog of war, strategic far view | Working |
| 🔧 | Group pathfinding and formations at scale on real terrain (rivers, forests, bridges) | In progress |
| 🔧 | Tick rate in huge late-game matches | In progress |
| 🧭 | Captain, Merchant and Pioneer as units you can train | Planned |

**Scale, honestly.** The goal is real time at 10 ticks per second with up to two million units on one ordinary computer, and later 1,000 players and ten million units. A game of 200 kingdoms on the whole world holds close to full speed for its first hour and falls to about seven ticks per second in the second, so it is still being optimised. The [nightly game](https://anko59.github.io/AoeWorld/) plays 100 kingdoms for six hours and shows whether it gets better. Details: [scale](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/scale/capacity.md), [performance](docs/performance.md).

</details>

<details>
<summary><b>🎨 Assets and licensing</b></summary>

<br>

- **Code** is MIT licensed, see [LICENSE](LICENSE).
- **Original game assets** are never in this repository or in Docker images. You supply your own files; the importer converts them into a pack under the ignored `local-assets/` directory.
- Original game data keeps its own license, separate from AoeWorld's. See [THIRD_PARTY.md](THIRD_PARTY.md) and [assets](docs/assets.md).
- Geodata sources and their handling are described in the [geographic map workflow](docs/geodata/workflow.md).

</details>

---

<div align="center">

📚 **[Documentation index](docs/index.md)** · 🧭 **[Architecture](docs/architecture.md)** · 🤖 **[AI SDK](docs/ai-sdk.md)** · 🧪 **[Testing](docs/testing.md)**

</div>

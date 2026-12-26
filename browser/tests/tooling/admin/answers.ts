// An invented match in the shapes of the server's answers (docs/admin.md).
const HZ = 20;
const MINUTE = 60 * HZ;
const NOW = 120 * MINUTE;
const names = ["Ashford", "Birkhall", "Cresmoor", "Dunwick", "Eastmere"];
const ticks = Array.from({ length: 60 }, (_, i) => (i + 1) * 2 * MINUTE);

const history = (fields: string[]) => ({
  hz: HZ,
  now: NOW,
  ticks,
  realms: Object.fromEntries(
    names.map((_, i) => [
      String(i * 3 + 1),
      Object.fromEntries(
        fields.map((field) => [
          field,
          // The fifth realm falls after an hour.
          ticks.map((_, step) =>
            i === 4 && step > 30 && !["kills", "losses"].includes(field)
              ? 0
              : (step + 1) * (10 - i),
          ),
        ]),
      ),
    ]),
  ),
});

const realm = (name: string, i: number) => ({
  id: i * 3 + 1,
  name,
  kind: i === 0 ? "human" : "ai",
  status: i === 4 ? "defeated" : "alive",
  age: "Castle",
  population: 600 - i * 60,
  units: { Villager: 200, Knight: 40 + i, Archer: 30 },
  buildings: { TownCenter: 2, Castle: 1, House: 30 },
  resources: { food: 900, wood: 800, gold: 700, stone: 100 },
  town_centers: [{ x: 100 + i * 180, y: 500 }],
  idle_villagers: 3,
  colour: 0x204080 + i * 0x2a1c10,
  score: [10, 20, 30, 40],
  waste: {
    per_minute: {
      march_reversals: 1.5,
      army_idle_minutes: 0.5,
      stuck_unit_minutes: 0.25,
      route_searches: 12,
      route_work: 4321 + i,
      armies_spent: 90,
    },
  },
  ...(i === 0 ? {} : { ai: "lowland", ai_name: "Lowland", level: "heavy" }),
});

const now = {
  side: 1024,
  world: "0000000000001234",
  map_hash: "0011223344556677",
  players: names.map(realm),
  armies: [{ general: 9, player: 1, size: 80, x: 300, y: 500 }],
  fights: [{ fighters: 120, x: 290, y: 510, players: { "1": 70, "4": 50 } }],
};

const battle = {
  from: 60 * MINUTE,
  until: 62 * MINUTE,
  dead: 90,
  x: 280,
  y: 505,
  sides: [
    { id: 1, lost: 30, value_lost: 3000, killed: 60, value_killed: 6000 },
    { id: 4, lost: 60, value_lost: 6000, killed: 30, value_killed: 3000 },
  ],
};

const phases = Object.fromEntries(
  ["movement", "planning", "combat", "total"].map((name, i) => [
    name,
    { p50_us: 9000 * (i + 1) },
  ]),
);
const measured = Array.from({ length: 120 }, (_, i) => ({
  kind: "server",
  tick: (i + 1) * MINUTE,
  ticks_per_second: i < 100 ? 10 : 6,
  units: 500 * (i + 1),
  phases_us: phases,
  rust_ai: { cpu_ms: 9000 * (i + 1) },
  memory: { process: 3 * 2 ** 30, process_swap: 0, free: 6 * 2 ** 30 },
  processor: { process: 3.5, machine: 5, cores: 12 },
}));

/** Every answer by its path; the query decides the fields of the history. */
export const answers: Record<string, (query: URLSearchParams) => unknown> = {
  "/spectate": () => now,
  // The same world as above: this route counts in tens.
  "/civilisations/match/4660": () => [
    { player: 1, civilisation: 1, name: "Britons" },
    { player: 4, civilisation: 2, name: "Franks" },
  ],
  "/admin/history": (query) => history(query.get("fields")!.split(",")),
  "/admin/encounters": () => ({
    pairs: [
      [
        1,
        4,
        900,
        0,
        [
          [2, 300],
          [6, 600],
        ],
      ],
      [
        4,
        1,
        400,
        0,
        [
          [2, 100],
          [6, 300],
        ],
      ],
    ],
  }),
  "/admin/events": () => ({
    events: [
      { tick: 20 * MINUTE, kind: "age", id: 1, age: 1 },
      { tick: 50 * MINUTE, kind: "seat", id: 13, by: 1, x: 820, y: 500 },
      { tick: 58 * MINUTE, kind: "king", id: 13, by: 1, x: 820, y: 500 },
      { tick: 60 * MINUTE, kind: "defeat", id: 13, by: 1 },
      {
        tick: 80 * MINUTE,
        kind: "truce",
        id: 7,
        with: 4,
        until: 110 * MINUTE,
      },
    ],
  }),
  "/admin/land": () => ({
    changes: [
      [10 * MINUTE, 1, 1],
      [90 * MINUTE, 1, 4],
    ],
  }),
  "/admin/battles": () => ({ battles: [battle], running: [], fought: 7 }),
  "/admin/minutes": () => ({
    minutes: ticks.map((tick) => ({
      tick,
      realms: [{ id: 1, work: [50, 40, 30, 10, 5, 3, 2] }],
    })),
  }),
  "/admin/machine": () => ({ rows: measured }),
};
/** One province that covers the whole map. */
export const provinces = {
  samples: 8,
  borders: [],
  labels: [{ at: { x: 500, y: 500 }, name: "Midland" }],
  cells: [[1, 64]],
};

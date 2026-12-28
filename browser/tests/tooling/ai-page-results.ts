// Results of an AI tournament at their most awkward: long names, a deep
// descent, every list filled. The shape is that of `results.json`
// (crates/harness/src/site/tournament/summary.rs).
const AIS = 34;
const DEEPEST = 12;
const LONG = "Feudal archers that starve the town, with a real farm economy";
const AGENT = "deepseek/deepseek-v4.1-flash-1214";
const START = Date.parse("2026-12-22T20:00:00Z") / 1000;
const iso = (hour: number) =>
  new Date((START + hour * 3600) * 1000).toISOString();
const id = (i: number) => (i === 0 ? "reference" : `r1_${i}`);
const states = ["active", "dropped", "duplicate", "failed", "building"];

const ai = (i: number) => {
  const rated = i % 7 !== 6;
  const rating = 1650 - i * 9;
  return {
    id: id(i),
    name: i % 2 ? `${LONG} ${i}` : `Second Bell ${i}`,
    family: `${i % 3 ? "Raiders" : "Archers behind their own walls"} ${i % 10}`,
    idea: `${LONG}. `.repeat(6),
    kind: i === 0 ? "reference" : "improve",
    // One line of descent, then many children of one parent.
    parents:
      i === 0 ? [] : i <= DEEPEST ? [id(i - 1)] : [id(DEEPEST), id(i - 1)],
    agent: i === 0 ? null : i % 2 ? AGENT : "claude-opus-5-6",
    effort: "medium",
    tokens: 123_456,
    seconds: 900,
    usd: 0.42,
    created: iso(i),
    state: i < 4 ? "active" : states[i % states.length],
    why: i % 5 === 2 ? `plays like ${LONG} and is not clearly better` : LONG,
    cost_us: 80 + i * 13,
    server_load: null as number | null,
    server_load_per_unit: null as number | null,
    thread_of_199: i % 2 ? 0.2 : null,
    originality: 0.4,
    rating: rated ? rating : null,
    error: rated ? 20 + i : null,
    games: 40,
    wins: 0,
    starts: {
      starts: 480,
      best: { score: 0.97, map: "Kizilirmak hills" },
      typical: 0.5,
      worst: { score: 0, map: "Suffolk and Essex" },
      lead: 0.047,
    },
    kinds: [
      { kind: "land-20", starts: 443, times: 1.33 },
      { kind: "water-50", starts: 4, times: 0.66 },
      { kind: "land-save", starts: 1, times: 20 },
      { kind: "water-wide", starts: 6, times: 0.9 },
      { kind: "islands-of-a-kind-nobody-knows", starts: 60, times: 1 },
    ],
    curve: rated
      ? [0, 3, 6, 8, 12, 15, 20, 40].map((h, n) => [
          START + h * 3600,
          rating - 70 + n * 10,
          60 - n * 10,
        ])
      : [],
    against: [1, 2, 3].map((n) => ({
      id: id((i + n) % AIS),
      games: 40,
      ahead: 22,
      level: 3,
    })),
  };
};

const finalist = (i: number) => ({
  id: id(i),
  name: `${LONG} ${i}`,
  author: AGENT,
  own: 0.556,
  today: 0.443,
  chance_first: i === 1 ? 0.97 : 0.015,
  lead: 0.113,
  range: [0.048, 0.177],
  starts: 300,
  stronger_than_today: i < 3,
});

const kind = (
  realms: number,
  minutes: number | null,
  core_seconds: number,
  games: number,
) => ({
  realms,
  minutes,
  core_seconds,
  games,
  learned: false,
  from_save: false,
  wide: false,
});

const film = (n: number, game: string) => ({
  game,
  url: `https://github.com/user-attachments/assets/film-${n}`,
  title: `${LONG}: Hollyford burns a town of Ashford, then fights Ashhaven.`,
  ais: [id(1), id(2), id(3)],
  added: iso(20),
});

export const awkwardResults = () => {
  const ais = Array.from({ length: AIS }, (_, i) => ai(i));
  const families = [...new Set(ais.map((one) => one.family))];
  const rated = ais.flatMap((one) =>
    one.rating === null ? [] : [[one.id, one.rating] as const],
  );
  return {
    published: new Date().toISOString(),
    updated: iso(40),
    round: 2,
    settled_games: 5,
    resets: [
      [START + 6 * 3600, "Fitness"],
      [START + 12 * 3600, "Regraded"],
      [START + 20 * 3600, "Kings"],
    ],
    games_played: 341,
    ranked_games: 205,
    status: {
      state: "running",
      now: "3 games running, 7 AIs in the league, 0 new ones being tested",
      regraded: iso(20),
      games_per_hour: 3,
      authors_running: 2,
      final: {
        round: 2,
        result_by: "2099-12-25T05:00:00Z",
        ais: [0, 1, 2, 3].map(id),
        games: 12,
        of_games: 75,
      },
      mutators: [1, 2].map((n) => ({
        id: `m${n}`,
        name: "DeepSeek",
        model: AGENT,
        effort: "medium",
        job: "combine",
        brief: LONG,
        from: [id(n), id(n + 1)],
        doing: "plays its practice games",
        minutes: 12,
        of_minutes: 60,
        practice_games: null,
      })),
      running: [1, 2].map((n) => ({
        stage: "ffa20",
        purpose: "league",
        map: "Suffolk and Essex",
        minutes: 18.5,
        ais: [n, 2, 3, 4].map(id),
      })),
      waiting: [{ id: id(5), why: "waits for its first duel" }],
      postponed: [{ id: "m9", name: "Luna 6", brief: LONG, why: LONG }],
      costs: [
        { name: "DeepSeek", on: true, usd: 0.68, cap_usd: 4 },
        { name: "Opus 5.6 medium", on: false, usd: 0, cap_usd: null },
      ],
      limits: [LONG, LONG],
      settings: [
        kind(2, null, 73, 136),
        kind(4, null, 199, 0),
        { ...kind(20, 90, 762, 97), learned: true },
        kind(20, 150, 1260, 139),
        kind(50, 150, 7000, 0),
        { ...kind(50, 60, 4000, 3), from_save: true },
        { ...kind(20, 90, 1500, 0), wide: true },
      ],
    },
    ais,
    best_of_level: [
      ["light", id(1)],
      ["heavy", id(9)],
    ],
    families: families.map((name, n) => ({
      name,
      first_seen: iso(n),
      written: 4,
      alive: 2,
      best: 1650 - n * 4,
      best_ai: id(n),
      typical: 1500,
      curve: [0, 3, 6, 8, 12, 15, 20, 40].map((h) => [
        START + h * 3600,
        1500 + h * 3 - n * 4,
        20,
      ]),
    })),
    agents: [AGENT, "claude-opus-5-6"].map((name) => ({
      name,
      written: 16,
      alive: 4,
      unplayable: 2,
      rated: 14,
      best: 1650,
      best_ai: id(1),
      typical: 1540,
      gain: 12,
      gain_of: 9,
      tokens: 1_234_567,
      tokens_of: 16,
      ratings: rated,
    })),
    games: Array.from({ length: 12 }, (_, n) => ({
      id: `g${n}`,
      round: 2,
      finished: iso(30 - n),
      stage: n % 3 ? "ffa20" : "duel",
      ranked: n % 3 > 0,
      map: "Suffolk and Essex",
      // The older games do not say.
      ...(n < 6 && { water: n % 2 === 0 }),
      ...(n === 2 && { from_minute: 90 }),
      end: "cap",
      minutes: 150,
      places: Array.from({ length: n % 3 ? 20 : 2 }, (_seat, p) => [
        id((n + p) % 6),
        p + 1,
      ]),
      broke: n === 4 ? [id(1), id(3)] : [],
      notable: n % 4 ? null : `Upset: ${LONG} lost to an AI rated far below.`,
    })),
    videos: [
      film(0, ""),
      ...Array.from({ length: 9 }, (_, n) => film(n + 1, `g${n}`)),
    ],
    finals: [
      {
        round: 1,
        ended: iso(18),
        games: 61,
        chosen: LONG,
        rule: LONG,
        measure: "Fitness",
        changes: [LONG],
        limits: LONG,
        all_starts: [1, 2, 3].map(finalist),
        worst_third_of_starts: [1, 2, 3].map(finalist),
      },
    ],
  };
};

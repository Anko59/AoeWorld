"""What a bot remembers between decisions."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Optional

Tile = tuple[int, int]


@dataclass
class Tracked:
    """An order whose verdict has not arrived yet."""

    name: str
    args: tuple
    tick: int


@dataclass
class Plan:
    """A building the bot intends to have (placed but maybe not yet visible)."""

    kind: Any  # aoeworld.BuildingKind
    tile: Tile
    tick: int


@dataclass
class Blackboard:
    """Everything the managers share between decisions: orders in flight,
    refusals learned, plans, scouting progress and the attack state."""

    tracked: dict[int, Tracked] = field(default_factory=dict)
    #: Resource nodes a gather order was refused for (fish, unreachable...).
    bad_resources: set[int] = field(default_factory=set)
    #: (kind name, x, y) sites the server refused.
    bad_sites: set[tuple[str, int, int]] = field(default_factory=set)
    #: Unit kinds the server refused to train (cleared when the age changes).
    blocked_units: set[str] = field(default_factory=set)
    plans: list[Plan] = field(default_factory=list)
    #: farm id -> farmer id
    farmers: dict[int, int] = field(default_factory=dict)
    #: villager id -> (what, tile) job description while a build is under way
    builders: dict[int, tuple[str, Tile]] = field(default_factory=dict)
    #: Rotate the single proactive wood-dropoff inspection across working cutters.
    wood_dropoff_cursor: int = 0
    scout_waypoints: list[Tile] = field(default_factory=list)
    scout_index: int = 0
    scout_radius: int = 0
    scout_stage: int = 0
    #: The army's goal and last observed progress.
    march_goal: Optional[Tile] = None
    march_anchor: Optional[Tile] = None
    march_since: int = 0
    march_individual: bool = False
    #: soldier id -> tick of its last march order
    marched: dict[int, int] = field(default_factory=dict)
    #: soldier id -> (last progress tile, tick); MOVING alone is not progress.
    march_progress: dict[int, tuple[Tile, int]] = field(default_factory=dict)
    #: villager id -> (resource node, tick) of its last gather order
    gather_sent: dict[int, tuple[int, int]] = field(default_factory=dict)
    #: scout id -> the waypoint it was last sent to
    scout_sent: dict[int, int] = field(default_factory=dict)
    scout_targets: dict[int, Tile] = field(default_factory=dict)
    scout_progress: dict[int, tuple[Tile, int]] = field(default_factory=dict)
    home: Optional[Tile] = None
    #: Ticks at which a thing was last tried, to avoid hammering refusals.
    cooldowns: dict[str, int] = field(default_factory=dict)
    threat_until: int = -1
    threat_tile: Optional[Tile] = None
    raid_tile: Optional[Tile] = None
    raid_started: int = -1
    raid_until: int = -1
    raid_reach: dict[int, bool] = field(default_factory=dict)
    counter_owner: Optional[int] = None
    counter_bearing: Optional[Tile] = None
    counter_until: int = -1
    march_after: dict[str, tuple[int, int, int]] = field(default_factory=dict)
    army_view_until: int = 0
    attack_launch_size: int = 0
    attack_target: Optional[int] = None
    attacking: bool = False
    attack_members: set[int] = field(default_factory=set)
    #: Which far point the army marches to when no enemy building is known.
    search_index: int = 0
    #: Destinations a move order was refused for.
    bad_moves: set[tuple[int, int]] = field(default_factory=set)
    #: Failed public land queries are retried after a short bounded cooldown.
    land_failures: dict[tuple[tuple[int, int], tuple[int, int]], int] = field(default_factory=dict)
    #: villager id -> tick of its last job, (villager, animal) -> hunt orders given.
    assigned: dict[int, int] = field(default_factory=dict)
    idle_after: int = -1
    worker_view_until: int = 0
    #: Worker -> (Steward, first idle tick), retained only while idle under that Steward.
    steward_idle: dict[int, tuple[int, int]] = field(default_factory=dict)
    hunt_tries: dict[tuple[int, int], int] = field(default_factory=dict)
    # Per resource kind: the dropoff sites last seen and each node tile's
    # distance to the nearest of them, kept while those sites stay the same.
    dropoffs: dict[Any, tuple[tuple, dict[Tile, float]]] = field(default_factory=dict)
    # The Town Centers and home last seen, and each tile's distance to them.
    settlements: tuple[Any, dict[Tile, float]] = field(default_factory=lambda: (None, {}))
    #: villager id -> animal it was sent after; animal id -> ((hp, meat), tick it last changed).
    hunters: dict[int, int] = field(default_factory=dict)
    hunt_watch: dict[int, tuple[tuple[int, int], int]] = field(default_factory=dict)
    #: Enemy units and buildings seen below full health (our hits landing).
    wounded: set[int] = field(default_factory=set)
    #: Own foundation id -> (progress, tick it last advanced).
    progress: dict[int, tuple[int, int]] = field(default_factory=dict)
    #: Enemy unit or building id -> hit points when last seen.
    enemy_hp: dict[int, int] = field(default_factory=dict)
    #: Counters for reports and tests.
    stats: dict[str, int] = field(default_factory=dict)
    #: Management units: unit -> building it was sent to garrison in; Generals set up.
    seated: dict[int, int] = field(default_factory=dict)
    generals: set[int] = field(default_factory=set)
    #: Self-limiting saving for management units: key -> tick it began; last saving tick.
    save_since: dict[str, int] = field(default_factory=dict)
    saving_tick: int = -10**9
    #: Management units ordered and still training: kind -> [(tick, units existing then)].
    producing: dict[str, list] = field(default_factory=dict)
    vassal_workers: dict[int, set[int]] = field(default_factory=dict)
    manager_settings: dict[int, tuple] = field(default_factory=dict)
    general_training: dict[int, bool] = field(default_factory=dict)
    military_cursor: int = 0
    military_rally_cursor: int = 0
    production_cursor: int = 0
    expansion_cursor: int = 0
    hold_villagers_tick: int = -10**9
    fort_cursor: int = 0
    defence_alerts: dict[Tile, int] = field(default_factory=dict)
    defence_buildings: dict[int, Tile] = field(default_factory=dict)
    fort_lanes: dict[Tile, Tile] = field(default_factory=dict)
    #: Sampled approach points whose gate footprint was refused, per settlement.
    fort_rejected: dict[Tile, set[Tile]] = field(default_factory=dict)

    def bump(self, name: str, amount: int = 1) -> None:
        self.stats[name] = self.stats.get(name, 0) + amount

    def cooling(self, name: str, tick: int) -> bool:
        return self.cooldowns.get(name, -1) > tick

    def cool(self, name: str, tick: int, ticks: int) -> None:
        # Expired cooldowns are dropped, so the table is bounded by what is
        # cooling now, not by the length of the game.
        if len(self.cooldowns) >= 2048:
            self.cooldowns = {k: v for k, v in self.cooldowns.items() if v > tick}
        self.cooldowns[name] = tick + ticks

"""One decision's view: the world, the budget and order helpers."""

from __future__ import annotations

from collections import Counter
from functools import cached_property
from typing import Any, Optional

import aoeworld
from aoeworld import BuildingKind, ResourceKind, UnitKind

from .config import Config
from .geometry import Tile, clamp_tile, dist
from .blackboard import Blackboard, Tracked

from .roster import land_soldier, profile, warship

#: Buildings that accept each resource as a drop-off.
#: Orders whose first argument names the unit(s) given work.
UNIT_ORDERS = frozenset({"gather", "hunt", "farm", "build", "build_bridge", "construct", "move", "formation_move", "attack", "stop"})

# Tile distances one memo keeps before starting over.
DROPOFF_MEMO = 65_536

DROPOFFS = {
    ResourceKind.FOOD: (BuildingKind.TOWN_CENTER, BuildingKind.MILL),
    ResourceKind.WOOD: (BuildingKind.TOWN_CENTER, BuildingKind.LUMBER_CAMP),
    ResourceKind.GOLD: (BuildingKind.TOWN_CENTER, BuildingKind.MINING_CAMP),
    ResourceKind.STONE: (BuildingKind.TOWN_CENTER, BuildingKind.MINING_CAMP),
}


class OrderBudgetExhausted(Exception):
    """End a manager's admitted work before sending an excess order."""


class Context:
    """Everything a manager needs for one decision, computed once."""

    def __init__(self, client: Any, decision: Any, board: Blackboard, config: Config) -> None:
        self.client = client
        self.world = decision.world
        self.events = decision.events
        self.board = board
        self.config = config
        self.tick: int = decision.world.tick
        self.economy = decision.world.economy
        self.units = decision.world.my_units()
        self.villagers = [u for u in self.units if u.kind == UnitKind.VILLAGER]
        self.late_economy = self.castle and len(self.villagers) >= config.late_economy_min_villagers
        self.scouts = [u for u in self.units if u.kind == UnitKind.SCOUT]
        military = [u for u in self.units if land_soldier(u.kind)]
        #: Soldiers a General leads take his orders, not ours.
        self.led = [u for u in military if u.commanded_by is not None]
        self.army = [u for u in military if u.commanded_by is None] if self.led else military
        self.buildings = decision.world.my_buildings()
        self.enemies = decision.world.visible_enemies()
        self.center = decision.world.town_center()
        if self.center is not None:
            board.home = self.center.center
        elif self.villagers:
            board.home = self.villagers[0].tile
        self.home: Optional[Tile] = self.center.center if self.center else board.home
        self.queued = sum(len(b.queued_units) for b in self.buildings)
        self.spent = [0, 0, 0, 0]
        #: Set by a manager that needs the Town Center's queue to drain.
        self.hold_town_center = False
        self.saving_castle = False
        self.hold_military_training = False
        #: Producer IDs held for research this decision.
        self.draining: set[int] = set()
        self.production_drain = False
        #: Units that already got an order this decision.
        self.busy: set[int] = set()
        self._resources: dict[Any, list] = {}
        self._spots: dict[Any, tuple] = {}
        self._land_routes: dict[tuple[Tile, Tile], Any] = {}
        self._land_queries = 0
        self.land_query_limit = config.land_queries_per_decision
        self._site_queries = 0
        self.orders = 0
        self.order_limit = config.orders_per_decision
        self.centers = [b.center for b in self.buildings if b.kind == BuildingKind.TOWN_CENTER and b.complete]
        # Every candidate node is measured against every Town Center: on the
        # owner's 11-19 save that was 11% of bot CPU. Kept while they stay.
        sites = (tuple(self.centers), self.home)
        if board.settlements[0] != sites or len(board.settlements[1]) > DROPOFF_MEMO:
            board.settlements = (sites, {})
        managers = {u.id for u in self.units} | {entry[0] for b in self.buildings for entry in b.garrison}
        board.generals.intersection_update(managers)
        building_ids = {b.id for b in self.buildings}
        board.seated = {i: target for i, target in board.seated.items() if i in managers and target in building_ids}
        board.manager_settings = {i: settings for i, settings in board.manager_settings.items() if i in managers}
        board.general_training = {i: training for i, training in board.general_training.items() if i in managers}
        # Recovery: until a Town Center is complete, Vassal reservations are released so the survivors can rebuild one.
        recovering = not any(b.kind == BuildingKind.TOWN_CENTER and b.complete for b in self.buildings)
        self.reserved_workers = (set() if recovering or not board.vassal_workers
                                 else set().union(*board.vassal_workers.values()))
        army_ids = {unit.id for unit in self.army if unit.alive}
        board.marched = {i: tick for i, tick in board.marched.items() if i in army_ids}
        board.land_failures = {key: until for key, until in board.land_failures.items() if until > self.tick}

    def land_budget_exhausted(self) -> bool:
        return self._land_queries >= self.land_query_limit

    def land_reachable_each(self, origin: Tile, tiles: list[Tile]) -> Optional[list[bool]]:
        """Component membership, or None if this decision cannot ask."""
        if self.land_budget_exhausted():
            return None
        self._land_queries += 1
        return self.world.land_reachable_each(*origin, tiles)

    def land_route(self, origin: Tile, target: Tile) -> Optional[list[Tile]]:
        key = (origin, target)
        if key not in self._land_routes:
            if key in self.board.land_failures:
                return None
            if self.land_budget_exhausted():
                return None
            if self.late_economy and not (self.world.land_known(*origin) and self.world.land_known(*target)):
                self._land_routes[key] = None
                return None
            self._land_queries += 1
            self._land_routes[key] = self.world.land_route(*origin, *target)
            if self._land_routes[key] is None:
                if len(self.board.land_failures) >= self.config.land_cache_entries:
                    self.board.land_failures.clear()
                self.board.land_failures[key] = self.tick + self.config.land_retry_seconds * self.world.tick_hz
        return self._land_routes[key]

    def land_unanswered(self, origin: Tile, target: Tile) -> bool:
        """True when `land_route` returned None only because no query was made."""
        key = (origin, target)
        return key not in self._land_routes and key not in self.board.land_failures

    def land_hop(self, origin: Tile, target: Tile) -> Tile:
        """A short proven land hop, shared by marching and rallying soldiers."""
        path = self.land_route(origin, target)
        if path is None:
            return origin
        length, stop = 0.0, origin
        for before, after in zip(path, path[1:]):
            length += dist(before, after)
            if length > self.config.march_hop_tiles:
                break
            stop = after
        target = self.unrefused(stop)
        return target if target == stop or self.land_route(origin, target) is not None else origin

    def land_frontier(self, origin: Tile, target: Tile) -> Optional[Tile]:
        if self.land_budget_exhausted() or (self.late_economy and not self.world.land_known(*origin)):
            return None
        self._land_queries += 1
        return self.world.land_frontier(*origin, *target)

    def find_build_site(self, kind, x, y, max_radius, gap):
        if self._site_queries >= self.config.site_queries_per_decision:
            return None
        self._site_queries += 1
        # A refused origin must not hide other candidates for the same kind.
        name = str(kind)
        avoid = [(bx, by) for refused, bx, by in self.board.bad_sites if refused == name]
        return self.world.find_build_site(kind, x, y, max_radius, gap, avoid)

    def settlement_distance(self, tile):
        known = self.board.settlements[1]
        distance = known.get(tile)
        if distance is None:
            if self.centers:
                distance = min(dist(tile, center) for center in self.centers)
            else:
                distance = dist(tile, self.home) if self.home else 1e9
            known[tile] = distance
        return distance

    # ----- queries ---------------------------------------------------------
    @property
    def feudal(self) -> bool:
        return self.economy is not None and self.economy.age in (aoeworld.Age.FEUDAL, aoeworld.Age.CASTLE, aoeworld.Age.IMPERIAL)

    @property
    def castle(self) -> bool:
        """Castle Age or later: every Castle capability stays in Imperial Age."""
        return self.economy is not None and self.economy.age in (aoeworld.Age.CASTLE, aoeworld.Age.IMPERIAL)

    @property
    def imperial(self) -> bool:
        return self.economy is not None and self.economy.age == aoeworld.Age.IMPERIAL

    def count(self, kind: BuildingKind, complete: bool = False) -> int:
        return sum(1 for b in self.buildings if b.kind == kind and (b.complete or not complete))

    def resources(self, kind: ResourceKind) -> list:
        if kind not in self._resources:
            bad = self.board.bad_resources
            if len(bad) > 8192:
                bad.clear()  # bounded: refused nodes are learned again if still bad
            self._resources[kind] = [
                n for n in self.world.resources(kind) if n.id not in bad
            ]
        return self._resources[kind]

    def dropoff_distance(self, node: Any) -> float:
        """Tiles from a node to the nearest finished building that takes it."""
        spots = self._spots.get(node.kind)
        if spots is None:
            kinds = DROPOFFS[node.kind]
            spots = self._spots[node.kind] = tuple(
                b.center for b in self.buildings if b.complete and b.kind in kinds
            )
            # Each villager scores the nodes around it: on the owner's 11-19
            # save this scan was 30% of all bot CPU (1.5 ms a call; 0.11
            # kept). Distances are kept while the kind's sites stay the same.
            held = self.board.dropoffs.get(node.kind)
            if held is None or held[0] != spots or len(held[1]) > DROPOFF_MEMO:
                self.board.dropoffs[node.kind] = (spots, {})
        if not spots:
            return 1e9
        known = self.board.dropoffs[node.kind][1]
        distance = known.get(node.tile)
        if distance is None:
            distance = known[node.tile] = min(dist(node.tile, s) for s in spots)
        return distance

    def unrefused(self, tile: Tile) -> Tile:
        """`tile`, or the nearest tile around it the server has not refused as a
        destination (a tree, water or a building: asking again changes nothing)."""
        bad = self.board.bad_moves
        size = self.world.map_size
        if tile not in bad:
            return tile
        for radius in (2, 4, 6, 9, 13):
            for dx, dy in ((1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)):
                candidate = clamp_tile((tile[0] + dx * radius, tile[1] + dy * radius), size)
                if candidate not in bad:
                    return candidate
        return tile

    # ----- budget ----------------------------------------------------------
    @cached_property
    def combat_lines(self) -> Counter:
        kinds = Counter(unit.kind for unit in self.army if unit.alive)
        kinds.update(unit.kind for unit in self.led if unit.alive)
        kinds.update(unit.kind for unit in self.units if unit.alive and warship(unit.kind))
        for building in self.buildings:
            if building.queue_length:
                kinds.update(kind for kind in building.queued_units if land_soldier(kind) or warship(kind))
            kinds.update(kind for _, kind, hp, _ in building.garrison if hp and land_soldier(kind))
        lines = Counter()
        for kind, count in kinds.items():
            lines[profile(kind).line] += count
        return lines

    def can_afford(self, cost: tuple[int, int, int, int]) -> bool:
        if self.economy is None:
            return False
        have = (self.economy.food, self.economy.wood, self.economy.gold, self.economy.stone)
        return all(have[i] - self.spent[i] >= cost[i] for i in range(4))

    def spend(self, cost: tuple[int, int, int, int]) -> None:
        self.require_order_budget()
        for i in range(4):
            self.spent[i] += cost[i]

    def reserve(self, cost: tuple[int, int, int, int]) -> None:
        have = (self.economy.food, self.economy.wood, self.economy.gold, self.economy.stone)
        for i, price in enumerate(cost):
            self.spent[i] += max(0, min(price, have[i] - self.spent[i]))

    def try_spend(self, cost: tuple[int, int, int, int]) -> bool:
        if self.can_afford(cost):
            self.spend(cost)
            return True
        return False

    def free_population(self) -> int:
        if self.economy is None:
            return 0
        return self.economy.population_cap - self.economy.population - self.queued

    # ----- orders ----------------------------------------------------------
    def require_order_budget(self):
        if self.orders >= min(self.order_limit, self.config.orders_per_decision):
            raise OrderBudgetExhausted()

    def order(self, name: str, *args: Any, **options: Any) -> int:
        """Send an order and remember it until its verdict arrives. Keyword
        options (for example ``attack_move=True``) go to the client as given."""
        self.require_order_budget()
        if name in UNIT_ORDERS and args:
            first = args[0]
            self.busy.update(first if isinstance(first, (list, tuple)) else (first,))
        sequence = getattr(self.client, name)(*args, **options)
        tracked = self.board.tracked
        tracked[sequence] = Tracked(name, args, self.tick)
        if len(tracked) > 4096:
            for stale in sorted(tracked)[:1024]:
                del tracked[stale]
        self.orders += 1
        self.board.bump("orders")
        self.board.bump("order:" + name)
        return sequence

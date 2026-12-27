"""Every tunable of the player in one place."""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass
class Config:
    """Tunables. The defaults play a standard boom into a Feudal army."""

    #: Which draft this is (see `aoe_ai/drafts`); shown in tournament reports.
    name: str = "baseline"

    # --- decision pacing ---------------------------------------------------
    decision_hz: float = 2.0
    #: Enable the bounded known-water crossing heuristic for army targets.
    build_bridges: bool = False
    bridge_retry_seconds: int = 30

    #: Bound host-issued work below the server's 100 orders/game-second budget.
    orders_per_decision: int = 40
    site_queries_per_decision: int = 4

    # --- economy -----------------------------------------------------------
    #: Initial workforce target; each completed Town Center adds growth room.
    base_villagers: int = 60
    #: Save 800 food and 200 gold after the Feudal production buildings stand.
    castle_villagers: int = 28
    castle_army_min: int = 12
    #: Miners wanted while the age waits for nothing but its gold.
    castle_gold_miners: int = 2
    castle_knight_weight: float = 1.0
    #: Save 1000 food and 800 gold for Imperial Age with this many villagers,
    #: a standing Castle Age army and two Castle Age buildings.
    imperial_villagers: int = 40
    imperial_army_min: int = 24
    #: Villagers the Town Center queue is kept at.
    town_center_queue: int = 2
    #: Build a house when fewer than this many population slots are free.
    house_margin: int = 4
    #: Minimum tenure of productive jobs before stock-driven reassignment.
    worker_dwell_seconds: int = 20
    #: Houses under construction at once (plus one per extra Town Center).
    house_pending: int = 2
    #: Preferred share of villagers per resource before and after Feudal.
    dark_shares: dict[str, float] = field(
        default_factory=lambda: {"FOOD": 0.60, "WOOD": 0.32, "GOLD": 0.08, "STONE": 0.0}
    )
    feudal_shares: dict[str, float] = field(
        default_factory=lambda: {"FOOD": 0.46, "WOOD": 0.30, "GOLD": 0.24, "STONE": 0.0}
    )
    castle_shares: dict[str, float] = field(
        default_factory=lambda: {"FOOD": 0.43, "WOOD": 0.40, "GOLD": 0.17, "STONE": 0.0}
    )
    castle_gold_boost: float = 0.23
    castle_worker_floors: dict[str, float] = field(
        default_factory=lambda: {"FOOD": 0.24, "WOOD": 0.18}
    )
    #: Gold-heavy shares while the Imperial Age is being saved for.
    imperial_shares: dict[str, float] = field(
        default_factory=lambda: {"FOOD": 0.40, "WOOD": 0.25, "GOLD": 0.35, "STONE": 0.0}
    )
    #: A resource node farther than this from every drop-off needs a camp.
    dropoff_distance: int = 9
    #: A proactive camp uses a tree beside its woodcutter, without routing.
    wood_camp_contact_tiles: int = 2
    #: Ordinary resources stay this close to a settlement; timber has its own reach.
    max_gather_distance: int = 70
    #: Timber can run out on an open start; known reachable forests get camps.
    wood_gather_distance: int = 256
    ore_gather_distance: int = 160
    workers_per_center: int = 60
    expand_workers_per_center: int = 30
    settlement_spacing: int = 28
    market_interval_seconds: int = 8
    market_max_sale_lots: int = 64
    market_gold_reserve: int = 1400
    market_stone_gold_floor: int = 650
    market_emergency_sale_lots: int = 3
    market_emergency_stone_reserve: int = 500
    market_wood_reserve: int = 800
    market_food_reserve: int = 1200
    market_stone_reserve: int = 1400
    #: Hunting is considered while an animal is this close to the Town Center.
    hunt_distance: int = 30
    #: Farms wanted per food-assigned villager once hunting and foraging end.
    farm_target: int = 6
    #: Prepaid farm rebuilds retained at each Mill once farms exist.
    reseed_settle_seconds: int = 2
    #: A refused farm may be occupied by an automatic farmer still off screen.
    farm_refusal_wait_seconds: int = 30

    # --- construction ------------------------------------------------------
    #: Wood kept back for houses when spending on anything else.
    wood_reserve: int = 50
    #: Seconds before an unconfirmed planned building is forgotten.
    plan_timeout_seconds: int = 60
    build_search_radius: int = 18
    #: Leave two-way worker lanes between the core village buildings.
    building_gap: int = 2
    #: Seconds an order kind waits after the server reports a world limit.
    world_limit_wait_seconds: int = 30

    # --- settlement defences -----------------------------------------------
    fortifications: bool = True
    vassal_peacetime_settings: tuple[int, int, int] = (50, 50, 0)
    vassal_threatened_settings: tuple[int, int, int] = (50, 50, 50)
    fort_threat_radius: int = 96
    fort_frontier_radius: int = 192
    fort_threat_seconds: int = 180
    fort_alert_cell: int = 8
    fort_alert_limit: int = 64
    fort_towers_per_frontier: int = 2
    fort_workers_per_tower: int = 30
    fort_wall_workers: int = 60
    fort_interval_seconds: int = 12
    fort_tower_coverage: int = 12
    fort_wood_float: int = 50
    fort_stone_float: int = 100
    fort_site_radius: int = 6
    fort_lane_tower_offset: int = 8
    fort_lane_tower_radius: int = 2
    fort_frontier_distance: int = 12
    fort_lane_distances: tuple = (12, 18, 24)
    fort_wall_wing: int = 5

    # --- age ---------------------------------------------------------------
    #: Research Loom once this many villagers work.
    loom_villagers: int = 10
    #: Save for and click Feudal Age at this many villagers (DE players go up
    #: at 20-22) once two kinds of the required buildings stand.
    feudal_villagers: int = 21

    # --- military ----------------------------------------------------------
    #: The army is trained from Feudal Age on, never before: Dark Age food
    #: belongs to villagers and the age.
    army_min_villagers: int = 18
    emergency_army_villagers: int = 6
    #: Spearmen : archers : skirmishers.
    army_mix: dict[str, float] = field(
        default_factory=lambda: {"SPEARMAN": 4.0, "ARCHER": 3.0, "SKIRMISHER": 3.0}
    )
    #: Default line share and adjustments based on visible counters or siege targets.
    army_line_weight: float = 1.0
    army_counter_weight: float = 3.0
    army_counter_bonus_cap: int = 20
    army_siege_weight: float = 2.0
    army_siege_bonus_cap: int = 150
    army_training_queue: int = 2
    army_train_orders: int = 8
    #: Cash floats for optional improvements while the economy is developing.
    optional_research_food_float: int = 100
    optional_research_wood_float: int = 75
    research_retry_seconds: int = 5
    max_barracks: int = 2
    max_ranges: int = 2

    # --- optional river fleet ----------------------------------------------
    fishing_ships: int = 1
    warships: int = 2
    dock_search_radius: int = 12
    naval_settle_seconds: int = 2

    # --- scouting ----------------------------------------------------------
    scout_ring_step: int = 13
    scout_max_radius: int = 120
    #: A scout idle this far from its waypoint did not get there (no route):
    #: queued waypoints at least as far away are dropped. Each such order
    #: costs the server a long hopeless route search.
    scout_unreachable_tiles: int = 100
    scout_settle_seconds: int = 2
    #: A villager idle again this soon after a gather order never got to the
    #: node (no route: across a river, inside a forest). The node is left
    #: alone for `gather_unreachable_seconds` and another one is chosen.
    #: An army marches to a far target in hops of this many tiles (a short
    #: route each, planned at once); one order across the whole map per
    #: soldier made the server plan thousands of map-wide routes at a time.
    march_hop_tiles: int = 48
    march_group_tiles: int = 16
    march_group_members: int = 256
    army_formation: str = "LINE"
    #: A soldier is sent on at most once per this many seconds, and an army
    #: that got no nearer its goal for `march_stall_seconds` gives it up.
    march_pause_seconds: int = 5
    march_stall_seconds: int = 60
    gather_fail_seconds: int = 20
    gather_unreachable_seconds: int = 180
    #: Seconds a build site refused as unreachable stays refused (a blocked edge may clear).
    site_unreachable_seconds: int = 30

    #: Bound the public land queries across every manager in one decision.
    land_queries_per_decision: int = 16
    #: Leave up to this many checks for idle workers within the overall limit.
    idle_land_query_reserve: int = 8
    #: Exact endpoint screening and surveys start in large Castle economies.
    late_economy_min_villagers: int = 128
    idle_worker_land_queries: int = 4
    worker_view_cell_tiles: int = 64
    worker_view_idle_minimum: int = 32
    worker_view_seconds: int = 2
    worker_view_interval_seconds: int = 6
    worker_view_revisit_seconds: int = 30
    land_retry_seconds: int = 10
    land_cache_entries: int = 1024

    # --- combat ------------------------------------------------------------
    #: Army size that starts an attack.
    attack_army_size: int = 12
    #: Cell width for finding assembled soldiers at a local staging area.
    army_muster_tiles: int = 16
    #: Retreat when the army drops below this fraction of its launch size.
    retreat_fraction: float = 0.4
    #: Defend when a threat is this close to the base.
    defend_radius: int = 24
    combat_engage_tiles: int = 8
    combat_targets_per_cell: int = 12
    combat_engage_route_queries: int = 4
    #: Soldiers of one cell meeting enemies get one attack-move group order
    #: instead of one attack order each from this many members up.
    combat_group_min: int = 16
    #: Armed enemies this close to any of our buildings start a defence, and
    #: the interval at which that is checked (per bot, not per world size).
    site_guard_tiles: int = 12
    site_watch_seconds: int = 2
    threat_seconds: int = 20
    raid_hold_seconds: int = 90
    raid_general_retry_seconds: int = 20
    counter_seconds: int = 300
    counter_min_soldiers: int = 6
    rally_offset: int = 7
    rally_scan_trainers: int = 8
    rally_retry_seconds: int = 8
    #: A wound counts as ours when a soldier of ours stood within this many tiles.
    hit_reach: int = 12
    #: Retry refused attack targets after the battlefield has had time to change.
    attack_refusal_wait_seconds: int = 30
    #: Protect working villagers from nearby wolves and provoked boars.
    predator_worker_radius: int = 6
    predator_defender_radius: int = 12
    predator_soldier_group: int = 2
    predator_worker_group: int = 4

    #: Stop army spending while the Castle Age price is saved for.
    castle_first: bool = False

    # --- management units (docs/economy/steward.md, docs/gameplay/general.md) --
    #: Minimum Castles (650 stone each); more settlements raise the target once in Castle Age; Vassals and
    #: Generals are trained there.
    castles: int = 1
    #: Maximum stone share when the next settlement is unfunded.
    castle_stone_share: float = 0.22
    #: Minimum Town Centers (the first is the start's) and the villagers
    #: from which the next is placed; each trains villagers.
    town_centers: int = 1
    expand_villagers: int = 30
    expand_distance: int = 28
    #: Keep camps and houses fundable while the next Town Center is saved for.
    expansion_wood_float: int = 100
    #: Stewards to field (one per Town Center), from this many villagers.
    stewards: int = 1
    steward_min_villagers: int = 40
    #: Leave working villagers to their Steward and give it first choice of idle workers.
    defer_to_steward: bool = True
    steward_idle_timeout_seconds: int = 8
    #: Vassals to field (one per Castle) and Generals in total.
    vassals: int = 1
    generals: int = 1
    #: Save the next management unit's price ahead of army spending.
    save_for_management: bool = True
    save_seconds: int = 240
    save_pause_seconds: int = 180
    #: General unit-mix sliders: infantry, archers, heavy cavalry, siege, scouts.
    general_mix: tuple = (35, 30, 20, 10, 5)
    general_train: bool = True
    #: Press Train again when a General leads fewer soldiers than this (capacity is 100).
    general_refill_below: int = 95
    #: A General marches once he leads this many soldiers, and falls back
    #: to the Castle when he leads fewer than `general_retreat_army`.
    general_attack_army: int = 30
    general_retreat_army: int = 10


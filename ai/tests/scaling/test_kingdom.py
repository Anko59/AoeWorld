"""Kingdom growth must follow living settlements rather than fixed ceilings."""
from types import SimpleNamespace

from aoeworld import Age, BuildingKind, ResourceKind, Tech, TradeResource, UnitKind

from aoe_ai.blackboard import Blackboard
from aoe_ai.config import Config
from aoe_ai.context import Context
from aoe_ai.play import buildorder
from aoe_ai.play.constructor import Constructor
from aoe_ai.play.economy import EconomyManager
from aoe_ai.play.management import ManagementManager
from fakes import FakeClient, FakeWorld, base, building, decision, economy
from test_imperial import CASTLE, castle_base


def kingdom(villagers=80, centers=3, **changes):
    units, buildings = castle_base(villagers=villagers, soldiers=0)
    buildings += [building(500 + i, BuildingKind.TOWN_CENTER, tile=(50 + 70 * i, 50))
                  for i in range(1, centers)]
    settings = dict(food=10000, wood=10000, gold=10000, stone=10000,
                    population=villagers + 1, cap=2000, age=Age.CASTLE,
                    researched=CASTLE)
    settings.update(changes)
    world = FakeWorld(units, buildings, eco=economy(**settings), size=(1000, 1000))
    client = FakeClient()
    return Context(client, decision(world), Blackboard(), Config())


def test_villager_growth_continues_past_sixty_with_more_town_centers():
    ctx = kingdom(villagers=90, centers=3)
    EconomyManager(Constructor()).train_villagers(ctx)
    assert any(args[1] == UnitKind.VILLAGER for args in ctx.client.named('train'))


def test_the_next_settlement_is_wanted_even_after_twelve_town_centers():
    ctx = kingdom(villagers=600, centers=12)
    ManagementManager().expand(ctx)
    assert any(args[1] == BuildingKind.TOWN_CENTER for args in ctx.client.named('build'))


def test_a_settlement_is_placed_outside_existing_town_center_neighborhoods():
    ctx = kingdom(villagers=180, centers=4)
    ManagementManager().expand(ctx)
    centers = [b.center for b in ctx.buildings if b.kind == BuildingKind.TOWN_CENTER]
    orders = [a for a in ctx.client.named('build') if a[1] == BuildingKind.TOWN_CENTER]
    assert orders
    _, _, x, y = orders[0]
    assert min(max(abs(x - cx), abs(y - cy)) for cx, cy in centers) >= 24


def test_the_last_town_center_is_rebuilt_with_a_small_surviving_workforce():
    ctx = kingdom(villagers=3, centers=1)
    ctx.buildings = [b for b in ctx.buildings if b.kind != BuildingKind.TOWN_CENTER]
    ctx.center = None
    ManagementManager().step(ctx)
    assert any(a[1] == BuildingKind.TOWN_CENTER for a in ctx.client.named('build'))


def test_default_management_uses_a_steward_and_builds_a_castle():
    ctx = kingdom(villagers=40, centers=1)
    ManagementManager().step(ctx)
    assert any(a[1] == UnitKind.STEWARD for a in ctx.client.named('train'))
    assert any(a[1] == BuildingKind.CASTLE for a in ctx.client.named('build'))


def test_production_counts_follow_settlements():
    ctx = kingdom(villagers=240, centers=6)
    wanted = dict(buildorder.wanted_buildings(ctx))
    assert wanted[BuildingKind.BARRACKS] >= 6
    assert wanted[BuildingKind.ARCHERY_RANGE] >= 6


def test_a_large_economy_has_enough_farm_capacity_for_its_food_share():
    ctx = kingdom(villagers=160, centers=4)
    manager = EconomyManager(Constructor())
    ctx.buildings.append(building(900, BuildingKind.MILL, tile=(50, 60)))
    for i in range(35):
        ctx.buildings.append(building(1000 + i, BuildingKind.FARM, tile=(50 + i * 3, 70)))
        ctx.board.farmers[1000 + i] = 2000 + i
    worker = ctx.villagers[-1]
    worker.tile = (52, 65)
    assert manager.send_to_farm(ctx, worker)
    assert any(a[1] == BuildingKind.FARM for a in ctx.client.named('build'))


def test_far_settlement_resources_can_be_used_beyond_first_town_center_radius():
    from fakes import node, unit
    ctx = kingdom(villagers=90, centers=4)
    worker = unit(900, tile=(260, 54))
    tree = node(901, ResourceKind.WOOD, tile=(267, 54))
    ctx.world._nodes = [tree]
    assert EconomyManager(Constructor()).best_node(ctx, worker, ResourceKind.WOOD) is tree


def test_early_managers_leave_land_queries_for_idle_workers_in_large_economies():
    from aoe_ai import Brain
    from fakes import node, unit
    from test_logic import play

    ctx = kingdom(villagers=0, centers=1, wood=0, food=0)
    worker = unit(903, tile=(51, 49))
    tree = node(901, ResourceKind.WOOD, tile=(52, 49))
    ctx.world._units.append(worker)
    ctx.world._nodes = [tree]
    brain = Brain(Config(land_queries_per_decision=4, late_economy_min_villagers=1))
    checked = []
    route = ctx.world.land_route

    def prove(*args):
        checked.append(args)
        return route(*args) if args[-2:] == tree.tile else None

    ctx.world.land_route = prove
    ctx.world.land_frontier = lambda *args: None

    def combat_queries(turn):
        for x in range(60, 64):
            turn.land_route((50, 50), (x, 50))

    brain.combat.step = combat_queries
    _, client = play(ctx.world, brain=brain)
    assert client.named("gather") == [(worker.id, tree.id)]
    assert len(checked) <= 4

    checked.clear()
    early = Brain(Config(land_queries_per_decision=4))
    early.combat.step = combat_queries
    _, client = play(ctx.world, brain=early)
    assert client.named("gather") == []
    assert [args[-2:] for args in checked] == [(x, 50) for x in range(60, 64)]


def test_idle_assignment_checks_workers_beyond_the_first_batch():
    from fakes import node, unit

    ctx = kingdom(villagers=0, centers=1, food=0, wood=0)
    tree = node(901, ResourceKind.WOOD, tile=(52, 49))
    first = [unit(i, tile=(50 + i, 52)) for i in range(1, 33)]
    last = unit(903, tile=(51, 49))
    ctx.world._units.extend([*first, last])
    ctx.world._nodes = [tree]
    ctx.world.land_route = lambda x, y, tx, ty: [(x, y), (tx, ty)] if (x, y) == last.tile else None
    cfg = Config(land_queries_per_decision=1, late_economy_min_villagers=32)
    mgr = EconomyManager(Constructor())
    # Every turn has a fresh route budget and the low IDs are eligible again.
    for _ in range(len(first) + 1):
        turn = Context(FakeClient(), decision(ctx.world), ctx.board, cfg)
        mgr.assign_idle(turn)
        if turn.client.named("gather") == [(last.id, tree.id)]:
            break
        ctx.world.tick += 4 * ctx.world.tick_hz
    else:
        raise AssertionError("an eligible villager could not get a turn")


def test_steward_worker_gets_an_ai_job_only_after_continuous_idle_timeout():
    from dataclasses import replace
    from aoeworld import UnitTask
    from fakes import node, unit

    worker = unit(903, tile=(51, 49))
    worker.managed_by = 950
    tree = node(901, ResourceKind.WOOD, tile=(52, 49))
    ctx = kingdom(villagers=0, centers=1, food=0, wood=0)
    ctx.world._units.append(worker)
    ctx.world._nodes = [tree]
    cfg = replace(ctx.config, steward_idle_timeout_seconds=2)
    mgr = EconomyManager(Constructor())

    def assign(tick, task):
        ctx.world.tick = tick
        worker.task, worker.idle = task, task == UnitTask.IDLE
        turn = Context(FakeClient(), decision(ctx.world), ctx.board, cfg)
        mgr.assign_idle(turn)
        return turn.client.named("gather")

    assert assign(100, UnitTask.IDLE) == []
    assert assign(139, UnitTask.IDLE) == []
    assert assign(140, UnitTask.GATHERING) == []
    assert assign(141, UnitTask.IDLE) == []
    assert assign(180, UnitTask.IDLE) == []
    assert assign(181, UnitTask.IDLE) == [(worker.id, tree.id)]


def test_steward_worker_waiting_on_a_route_keeps_its_order():
    from dataclasses import replace
    from aoeworld import UnitTask
    from fakes import node, unit

    ctx = kingdom(villagers=0, centers=1)
    worker = unit(903, tile=(51, 49), task=UnitTask.MOVING, gathering=ResourceKind.WOOD)
    worker.managed_by = 950
    ctx.world._units.append(worker)
    ctx.world._nodes = [node(901, ResourceKind.WOOD, tile=(52, 49))]
    cfg = replace(ctx.config, steward_idle_timeout_seconds=1)
    mgr = EconomyManager(Constructor())
    for tick in (100, 121, 142):
        ctx.world.tick = tick
        turn = Context(FakeClient(), decision(ctx.world), ctx.board, cfg)
        mgr.assign_idle(turn)
        assert turn.client.calls == []


def test_a_seated_steward_gets_its_training_switch_turned_on_without_order_spam():
    ctx = kingdom(villagers=40, centers=1)
    ctx.buildings[0].garrison = [(900, UnitKind.STEWARD, 50, 50)]
    manager = ManagementManager()
    manager.step(ctx)
    assert ctx.client.named('steward_settings')
    assert ctx.client.named('steward_settings')[0][-1] is True
    ctx.tick += 20
    before = len(ctx.client.named('steward_settings'))
    manager.step(ctx)
    assert len(ctx.client.named('steward_settings')) == before


def test_management_training_pauses_while_the_town_center_drains_for_research():
    ctx = kingdom(villagers=40, centers=1)
    ctx.buildings[0].garrison = [(900, UnitKind.STEWARD, 50, 50)]
    ctx.hold_town_center = True
    ManagementManager().step(ctx)
    assert any(a[-1] is False for a in ctx.client.named('steward_settings'))


def test_surplus_wood_is_sold_for_missing_gold_with_a_settlement_cooldown():
    from aoe_ai.play.market import MarketManager
    ctx = kingdom(villagers=30, centers=1, food=6000, wood=15000, gold=115)
    ctx.buildings.append(building(950, BuildingKind.MARKET))
    ctx.economy.food_price = ctx.economy.wood_price = ctx.economy.stone_price = 100
    manager = MarketManager()
    manager.step(ctx)
    assert ctx.client.named('market_trade') == [(950, TradeResource.WOOD, False, 19)]
    assert ctx.spent[1] == 1900 and ctx.spent[2] == 0, 'sale proceeds wait for the server'
    manager.step(ctx)
    assert len(ctx.client.named('market_trade')) == 1


def test_market_keeps_the_reserve_after_other_spending():
    from aoe_ai.play.market import MarketManager
    ctx = kingdom(food=1450, wood=2000, gold=0, stone=1400)
    ctx.buildings.append(building(950, BuildingKind.MARKET))
    ctx.economy.food_price = ctx.economy.wood_price = ctx.economy.stone_price = 100
    ctx.spent[1] = 1130
    MarketManager().step(ctx)
    assert ctx.client.named('market_trade') == [(950, TradeResource.FOOD, False, 2)]
    assert ctx.spent[:2] == [200, 1130]


def test_market_caps_a_bulk_sale_when_stock_is_high_and_the_quote_is_low():
    from dataclasses import replace
    from aoe_ai.play.market import MarketManager
    ctx = kingdom(food=250000, wood=200000, gold=0, stone=0)
    ctx.buildings.append(building(950, BuildingKind.MARKET))
    ctx.economy.food_price = ctx.economy.wood_price = ctx.economy.stone_price = 20
    ctx.config = replace(ctx.config, market_max_sale_lots=32)
    MarketManager().step(ctx)
    assert ctx.client.named('market_trade') == [(950, TradeResource.FOOD, False, 32)]
    assert ctx.spent[0] == 3200


def test_feudal_market_sells_one_lot_at_a_time():
    from aoe_ai.play.market import MarketManager
    ctx = kingdom(villagers=30, centers=1, age=Age.FEUDAL, food=6000, wood=15000, gold=115)
    ctx.buildings.append(building(950, BuildingKind.MARKET))
    ctx.economy.food_price = ctx.economy.wood_price = ctx.economy.stone_price = 100
    MarketManager().step(ctx)
    assert ctx.client.named('market_sell') == [(950, TradeResource.WOOD)]
    assert ctx.spent[1] == 100


def test_a_gold_rich_kingdom_buys_wood_when_building_is_starved():
    from aoe_ai.play.market import MarketManager
    ctx = kingdom(villagers=60, centers=1, food=1200, wood=7, gold=4000)
    ctx.buildings.append(building(950, BuildingKind.MARKET))
    ctx.economy.food_price = ctx.economy.wood_price = ctx.economy.stone_price = 100
    MarketManager().step(ctx)
    assert ctx.client.named('market_buy') == [(950, TradeResource.WOOD)]


def test_research_eventually_covers_techs_outside_the_old_army_shortlist():
    from aoe_ai.play.research import ResearchManager
    technologies = [getattr(Tech, n) for n in dir(Tech) if n[0].isupper()]
    ctx = kingdom(villagers=60, centers=1, age=Age.IMPERIAL,
                  researched=[t for t in technologies if t != Tech.TOWN_PATROL])
    ResearchManager().step(ctx)
    assert (500, Tech.TOWN_PATROL) in ctx.client.named('research')


def test_large_armies_keep_commands_bounded_and_leave_the_economy_a_turn():
    from aoe_ai.brain import Brain
    from fakes import unit
    ctx = kingdom(villagers=60, centers=2,
                  researched=CASTLE + [Tech.CROSSBOWMAN, Tech.PIKEMAN])
    ctx.world._units += [unit(3000 + i, UnitKind.SPEARMAN, tile=(60, 60)) for i in range(1000)]
    ctx.world._enemies = [unit(9000, UnitKind.MILITIA, tile=(65, 65), mine=False)]
    client = FakeClient()
    Brain().decide(client, decision(ctx.world))
    assert len(client.calls) <= 40, 'two decisions/s must stay below the 100 orders/s server budget'
    assert any(name in ('train', 'gather', 'build') for name, _ in client.calls), 'combat cannot starve development'


def test_a_vassal_is_enabled_and_given_workers_for_ordinary_fortification():
    ctx = kingdom(villagers=60, centers=1)
    ctx.world._enemy_buildings = [building(999, BuildingKind.BARRACKS, tile=(130, 80), mine=False)]
    ctx.buildings.append(building(950, BuildingKind.CASTLE, tile=(65, 65)))
    ctx.buildings[-1].garrison = [(951, UnitKind.VASSAL, 50, 50)]
    ManagementManager().step(ctx)
    assert (951, (50, 50, 50)) in ctx.client.named('vassal_settings')
    assert ctx.board.vassal_workers[950]
    reserved = ctx.board.vassal_workers[950]
    assert all(a[0] not in reserved for a in ctx.client.named('gather'))


def test_order_budget_refuses_before_sending_or_reserving_more_stock():
    from aoe_ai.context import OrderBudgetExhausted
    import pytest
    ctx = kingdom()
    ctx.order_limit = 1
    ctx.order('stop', 1)
    before = list(ctx.spent)
    with pytest.raises(OrderBudgetExhausted):
        ctx.spend((50, 0, 0, 0))
    with pytest.raises(OrderBudgetExhausted):
        ctx.order('stop', 2)
    assert len(ctx.client.calls) == 1
    assert ctx.spent == before


def test_production_is_built_beside_a_settlement_that_needs_it():
    ctx = kingdom(villagers=180, centers=4)
    Constructor().production(ctx)
    placed = [a for a in ctx.client.named('build') if a[1] == BuildingKind.STABLE]
    assert placed and placed[0][2] > 100, 'the original core already has its Stable'


def test_unaffordable_imperial_research_reserves_gold_and_leaves_other_production_open():
    from aoeworld import tech_cost, technologies
    from aoe_ai.play.military import MilitaryManager
    from aoe_ai.play.research import ResearchManager

    tech = Tech.BRACER
    gold = tech_cost(tech)[2] - 1
    ctx = kingdom(villagers=60, centers=1, age=Age.IMPERIAL, food=5000, gold=gold,
                  researched=[row.tech for row in technologies() if row.tech != tech])
    ctx.config.save_for_management = False
    ResearchManager().step(ctx)
    MilitaryManager().train(ctx)
    assert ctx.spent[2] == gold
    assert not ctx.draining and not ctx.client.named('research')
    assert any(kind == UnitKind.HALBERDIER for _, kind in ctx.client.named('train'))


def test_town_center_queue_does_not_drain_for_an_unfunded_optional_upgrade():
    from aoe_ai.play.research import ResearchManager
    ctx = kingdom(villagers=34, centers=1, food=200, wood=60, gold=900,
                  researched=CASTLE + [Tech.TOWN_WATCH, Tech.DOUBLE_BIT_AXE, Tech.HORSE_COLLAR])
    ctx.buildings[0].queue_length = 2
    ctx.buildings[0].idle = False
    ResearchManager().step(ctx)
    assert not ctx.hold_town_center, 'the padded research budget is not available yet'


def test_imperial_prerequisite_is_funded_before_more_farms_and_dropoffs():
    from aoe_ai.brain import Brain
    from fakes import unit
    ctx = kingdom(villagers=40, centers=2, food=2000, wood=250, gold=2000,
                  researched=CASTLE + [Tech.CROSSBOWMAN, Tech.PIKEMAN])
    ctx.world._buildings.append(building(950, BuildingKind.CASTLE, tile=(80, 80)))
    ctx.world._units += [unit(3000 + i, UnitKind.SPEARMAN) for i in range(24)]
    client = FakeClient()
    Brain().decide(client, decision(ctx.world))
    assert any(a[1] == BuildingKind.UNIVERSITY for a in client.named('build'))


def test_optional_science_waits_until_the_first_management_units_are_funded():
    from aoe_ai.play.research import ResearchManager
    ctx = kingdom(villagers=60, centers=2, age=Age.IMPERIAL, food=1000, gold=1000,
                  researched=CASTLE + [Tech.IMPERIAL_AGE, Tech.CROSSBOWMAN, Tech.PIKEMAN])
    ctx.buildings.append(building(950, BuildingKind.CASTLE, tile=(80, 80)))
    ResearchManager().step(ctx)
    assert not ctx.client.named('research'), 'the first Steward, Vassal and General take priority'


def test_the_second_town_center_is_requested_at_thirty_villagers():
    ctx = kingdom(villagers=30, centers=1)
    ManagementManager().expand(ctx)
    assert any(a[1] == BuildingKind.TOWN_CENTER for a in ctx.client.named('build'))


def test_town_center_saving_leaves_wood_for_essential_work():
    ctx = kingdom(villagers=40, centers=1, wood=100)
    ManagementManager().expand(ctx)
    assert ctx.can_afford((0, 100, 0, 0)), 'a remote woodcutter still needs a camp'
    assert not ctx.can_afford((0, 275, 0, 100))


def test_an_established_army_waits_for_the_next_town_center_price():
    ctx = kingdom(villagers=60, centers=2, wood=100)
    from fakes import unit
    ctx.army = [unit(3000 + i, UnitKind.SPEARMAN) for i in range(ctx.config.imperial_army_min)]
    ManagementManager().expand(ctx)
    assert ctx.saving_castle, 'ongoing army spending must not consume the expansion float'


def test_the_market_buys_stone_for_an_unpaid_town_center_below_gold_target():
    from aoe_ai.play.market import MarketManager

    ctx = kingdom(villagers=90, centers=1, gold=950, stone=0, food=2000)
    ctx.buildings.append(building(950, BuildingKind.MARKET))
    ctx.economy.food_price = ctx.economy.wood_price = ctx.economy.stone_price = 100
    MarketManager().step(ctx)

    assert ctx.client.named("market_buy") == [(950, TradeResource.STONE)]
    assert ctx.spent[2] == 130


def test_late_workforce_shares_follow_metal_shortages_even_without_food_or_wood_glut():
    manager = EconomyManager(Constructor())
    poor = kingdom(villagers=90, centers=1, gold=500, stone=0, food=800, wood=600)
    rich = kingdom(villagers=90, centers=1, gold=2500, stone=1500, food=800, wood=600)
    scarce, stocked = manager.shares(poor), manager.shares(rich)

    assert scarce["GOLD"] > stocked["GOLD"]
    assert scarce["STONE"] > stocked["STONE"]
    assert abs(sum(scarce.values()) - 1.0) < 1e-9


def test_remote_explored_ore_can_open_a_mining_camp_after_home_ore_runs_out():
    from fakes import node

    ctx = kingdom(villagers=90, centers=1, gold=500, stone=0)
    worker = ctx.villagers[0]
    ore = node(950, ResourceKind.STONE, tile=(160, 60))
    ctx.world._nodes = [ore]

    assert EconomyManager(Constructor()).send(ctx, worker, "STONE")
    assert any(order[1] == BuildingKind.MINING_CAMP for order in ctx.client.named("build"))


def test_a_management_reserve_allows_military_training_from_surplus():
    from aoe_ai.play.military import MilitaryManager

    ctx = kingdom(villagers=40, centers=1, gold=1000, food=1000)
    ctx.saving_castle = True
    ctx.spent[2] = 1000
    MilitaryManager().train(ctx)

    assert ctx.client.named("train")
    assert ctx.spent[2] == 1000


def test_a_gold_starved_castle_economy_prioritizes_a_market():
    c = kingdom(villagers=50, gold=150, stone=800)
    order = [kind for kind, _ in buildorder.wanted_buildings(c)]

    assert order.index(BuildingKind.MARKET) < order.index(BuildingKind.UNIVERSITY)


def test_emergency_stone_sale_keeps_the_next_construction_budget():
    from aoe_ai.play.market import MarketManager

    ctx = kingdom(villagers=50, centers=1, gold=0, stone=800, food=250, wood=300)
    ctx.buildings += [building(950, BuildingKind.MARKET),
                      building(951, BuildingKind.CASTLE)]
    ctx.economy.food_price = ctx.economy.wood_price = ctx.economy.stone_price = 100
    MarketManager().step(ctx)

    assert ctx.client.named("market_trade") == [(950, TradeResource.STONE, False, 3)]
    assert ctx.economy.stone - ctx.spent[3] >= buildorder.next_stone_cost(ctx) + 100


def test_saving_the_first_steward_can_begin_before_imperial_buildings_stand():
    from aoeworld import unit_cost

    ctx = kingdom(villagers=50, centers=1, food=800, gold=600)
    ctx.board.stats["army_peak"] = ctx.config.imperial_army_min
    assert buildorder.wants_imperial_food(ctx)
    assert buildorder.stage(ctx) == buildorder.CASTLE
    ManagementManager().save(ctx, UnitKind.STEWARD, unit_cost(UnitKind.STEWARD))

    assert ctx.spent[2] == 600
    assert ctx.spent[0] == 800

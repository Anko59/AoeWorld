"""Exploration frontiers must move on from blocked resource tiles."""
from aoeworld import CommandResult, UnitKind
from aoe_ai import Brain
from fakes import FakeWorld, base, economy, order_result, unit
from test_logic import play


def test_one_stuck_soldier_does_not_restart_the_whole_search():
    from aoeworld import UnitTask
    from aoe_ai.blackboard import Blackboard
    from aoe_ai.config import Config
    from aoe_ai.context import Context
    from aoe_ai.play.combat import CombatManager
    from fakes import FakeClient, decision

    units, buildings = base(3)
    army = [unit(300 + i, UnitKind.SPEARMAN, tile=(60, 60)) for i in range(3)]
    army[0].task, army[0].idle, army[0].moving = UnitTask.MOVING, False, True
    board, config = Blackboard(), Config()
    combat = CombatManager()
    world = FakeWorld(units + army, buildings, tick=100)
    combat.search(Context(FakeClient(), decision(world), board, config), army, (60, 60))
    board.march_progress[300] = ((60, 60), 100)
    world.tick += config.march_stall_seconds * world.tick_hz + 1
    client = FakeClient()
    ctx = Context(client, decision(world), board, config)
    combat.recover_marches(ctx)
    combat.search(ctx, army[1:], (60, 60))
    assert client.named("stop") == [(300,)]
    assert board.search_index == 1
    assert board.stats["search_unreachable"] == 1


def frontier_world(tick):
    units, buildings = base(12)
    world = FakeWorld(units + [unit(200, UnitKind.SCOUT, tile=(50, 50))], buildings,
                      tick=tick, eco=economy(population=14, cap=30))
    world.land_route = lambda x, y, tx, ty: None if (tx, ty) == (200, 50) else [(x, y), (tx, ty)]
    world.land_frontier = lambda *args: (70, 50)
    return world


def first_frontier():
    brain = Brain()
    brain.board.scout_waypoints = [(200, 50)]
    brain, client = play(frontier_world(100), brain=brain)
    assert [a for a in client.named("move") if a[0] == 200] == [(200, 70, 50)]
    sequence = next(i+1 for i, (name, args) in enumerate(client.calls) if name == "move" and args[0] == 200)
    return brain, sequence


def test_a_refused_frontier_uses_another_proven_land_tile():
    brain, sequence = first_frontier()
    refusal = order_result(sequence, CommandResult.REJECTED_INVALID_DESTINATION)
    _, client = play(frontier_world(120), brain=brain, events=[refusal])
    moves = [a for a in client.named("move") if a[0] == 200]
    assert moves and all(a[1:] != (70, 50) for a in moves)


def test_an_idle_scout_does_not_repeat_the_same_unreached_frontier_forever():
    brain, _ = first_frontier()
    _, client = play(frontier_world(200), brain=brain)
    moves = [a for a in client.named("move") if a[0] == 200]
    assert moves and all(a[1:] != (70, 50) for a in moves)


def test_engaging_soldiers_are_not_recalled_to_exploration_in_the_same_decision():
    units, buildings = base(12)
    army = [unit(300+i, UnitKind.SPEARMAN, tile=(150, 150)) for i in range(14)]
    foe = unit(900, UnitKind.SPEARMAN, tile=(153, 150), mine=False)
    _, client = play(FakeWorld(units + army, buildings, enemies=[foe],
                               eco=economy(population=27, cap=40)))
    assert [a for a in client.named("attack") if a[0] >= 300]
    assert [a for a in client.named("move") if a[0] >= 300] == []


def test_far_rally_uses_short_land_hops_and_keeps_a_pause():
    units, buildings = base(12)
    army = [unit(300, UnitKind.SPEARMAN, tile=(200, 55))]
    world = lambda tick: FakeWorld(units + army, buildings, tick=tick,
                                   eco=economy(population=14, cap=30))
    brain, client = play(world(100))
    moves = [(u, *a[1:3]) for a in client.named("formation_move") for u in a[0] if u == 300]
    assert len(moves) == 1
    from aoe_ai.geometry import dist
    assert dist((200, 55), moves[0][1:]) <= 48
    _, client = play(world(120), brain=brain)
    assert [a for a in client.named("formation_move") if 300 in a[0]] == []
    blocked = world(300)
    blocked.land_route = lambda *args: None
    _, client = play(blocked, brain=brain)
    assert [a for a in client.named("formation_move") if 300 in a[0]] == []


def test_economy_chooses_resources_on_the_workers_land_component():
    from aoeworld import ResourceKind
    from aoe_ai.context import Context
    from aoe_ai.config import Config
    from aoe_ai.blackboard import Blackboard
    from fakes import FakeClient, decision, node
    units, buildings = base(1)
    worker = units[0]
    across = node(700, ResourceKind.WOOD, (58, 50))
    reachable = node(701, ResourceKind.WOOD, (50, 64))
    world = FakeWorld(units, buildings, nodes=[across, reachable])
    world.land_route = lambda x, y, tx, ty: None if tx > 55 else [(x, y), (tx, ty)]
    ctx = Context(FakeClient(), decision(world), Blackboard(), Config())
    assert Brain().economy.best_node(ctx, worker, ResourceKind.WOOD).id == 701


def test_town_center_rally_does_not_send_new_workers_across_a_river():
    from aoeworld import ResourceKind
    from fakes import node
    units, buildings = base(1)
    world = FakeWorld(units, buildings, nodes=[node(700, ResourceKind.WOOD, (58, 50)),
                                              node(701, ResourceKind.WOOD, (50, 64))])
    world.land_route = lambda x, y, tx, ty: None if tx > 55 else [(x, y), (tx, ty)]
    _, client = play(world)
    assert client.named("set_rally_resource") == [(500, 701)]


def test_worker_exploration_stays_on_known_connected_land():
    from aoe_ai.context import Context
    from aoe_ai.config import Config
    from aoe_ai.blackboard import Blackboard
    from fakes import FakeClient, decision
    units, buildings = base(1)
    world = FakeWorld(units, buildings)
    world.land_route = lambda x, y, tx, ty: None if tx > 55 else [(x, y), (tx, ty)]
    world.land_frontier = lambda *args: (50, 65)
    client = FakeClient()
    ctx = Context(client, decision(world), Blackboard(), Config())
    Brain().economy.explore(ctx, units[0])
    assert client.named("move") and all(args[1] <= 55 for args in client.named("move"))


def test_a_nodes_dropoff_distance_is_kept_while_the_dropoffs_stay(monkeypatch):
    """Every villager scores the nodes around it; a large settlement has
    dozens of camps, so each node's nearest dropoff is computed once while
    the camps stay the same."""
    import aoe_ai.context as context
    from aoe_ai.blackboard import Blackboard
    from aoe_ai.config import Config
    from aoeworld import BuildingKind, ResourceKind
    from fakes import FakeClient, building, decision, node
    camps = [building(10 + i, BuildingKind.LUMBER_CAMP, tile=(20 * i, 40)) for i in range(5)]
    board = Blackboard()
    ctx = context.Context(FakeClient(), decision(FakeWorld([], camps)), board, Config())
    calls = []
    real = context.dist
    monkeypatch.setattr(context, "dist", lambda a, b: calls.append(1) or real(a, b))
    tree = node(500, ResourceKind.WOOD, (41, 44))
    first = ctx.dropoff_distance(tree)
    assert ctx.dropoff_distance(tree) == first == real((41, 44), camps[2].center)
    assert len(calls) == len(camps)
    # The next decision keeps it while the camps stay; a new camp starts over.
    later = context.Context(FakeClient(), decision(FakeWorld([], camps)), board, Config())
    assert later.dropoff_distance(tree) == first and len(calls) == len(camps)
    camps.append(building(20, BuildingKind.LUMBER_CAMP, tile=(40, 44)))
    moved = context.Context(FakeClient(), decision(FakeWorld([], camps)), board, Config())
    assert moved.dropoff_distance(tree) < first and len(calls) == 2 * len(camps) - 1



def test_settlement_distance_is_kept_while_the_town_centers_stay(monkeypatch):
    """Every candidate node is checked against every Town Center; the answer
    is kept per tile until a Town Center is finished or lost."""
    import aoe_ai.context as context
    from aoe_ai.blackboard import Blackboard
    from aoe_ai.config import Config
    from aoeworld import BuildingKind
    from fakes import FakeClient, building, decision
    centers = [building(30 + i, BuildingKind.TOWN_CENTER, tile=(60 * i, 10)) for i in range(4)]
    board = Blackboard()
    make = lambda: context.Context(FakeClient(), decision(FakeWorld([], centers)), board, Config())
    calls = []
    real = context.dist
    monkeypatch.setattr(context, "dist", lambda a, b: calls.append(1) or real(a, b))
    def measured(ctx):
        calls.clear()
        return ctx.settlement_distance((70, 30)), len(calls)
    first, spent = measured(make())
    assert spent == len(centers) and first == real((70, 30), centers[1].center)
    assert measured(make()) == (first, 0)
    centers.append(building(40, BuildingKind.TOWN_CENTER, tile=(68, 26)))
    closer, spent = measured(make())
    assert closer < first and spent == len(centers)


def test_an_off_map_view_does_not_end_a_scout_mission():
    from aoeworld import Visibility

    world = frontier_world(100)
    world._units = [u for u in world._units if u.kind != UnitKind.SCOUT or u.id == 200]
    world.visibility = lambda *_: Visibility.UNEXPLORED
    world.land_route = lambda *_: None
    world.land_frontier = lambda *_: None
    brain = Brain()
    brain.board.scout_stage = 2
    brain.board.scout_waypoints = [(200, 50)]

    _, client = play(world, brain=brain)

    assert (200, 200, 50) in client.named("move")


def test_search_uses_the_first_connected_marker_and_holds_when_none_is_proven():
    from aoe_ai.blackboard import Blackboard
    from aoe_ai.config import Config
    from aoe_ai.context import Context
    from aoe_ai.play.combat import CombatManager
    from fakes import FakeClient, decision

    units, buildings = base(3)
    army = [unit(300 + i, UnitKind.SPEARMAN, tile=at)
            for i, at in enumerate([(60, 60), (60, 60), (61, 60)])]
    world = FakeWorld(units + army, buildings, tick=100)
    board, client = Blackboard(), FakeClient()
    ctx = Context(client, decision(world), board, Config())
    asked = []

    def isolated(x, y, tiles):
        asked.append(tiles)
        return [False] * len(tiles)

    world.land_reachable_each = isolated
    budget = ctx.land_query_limit
    ctx.land_query_limit = 0
    CombatManager().search(ctx, army, (60, 60))
    assert not asked and board.search_index == 0
    ctx.land_query_limit = budget
    CombatManager().search(ctx, army, (60, 60))
    assert not client.named("formation_move")
    assert board.search_index == 0
    points, = asked
    assert points[0] == tuple(size - 1 - home for size, home in zip(world.map_size, ctx.home))
    assert points[1] == (220, 220)
    world.land_reachable_each = lambda x, y, tiles: [
        tile in (points[2], points[3], (60, 60)) for tile in tiles]
    world.tick += 1
    ctx = Context(client, decision(world), board, Config())
    CombatManager().search(ctx, army, (60, 60))
    assert board.march_goal == points[2]
    assert board.search_index == 2
    assert [move[0] for move in client.named("formation_move")] == [[300, 301]]

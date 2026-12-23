"""Bounded formation routing shared by the field army and staging orders."""

from bisect import bisect_right

from aoeworld import Formation

from ...geometry import centroid, dist
from ...worker_view import focus_army
from ..scouting import mission_destination


def march(ctx, army, middle, goal, *, purpose="attack", searching=False):
    board, cfg = ctx.board, ctx.config
    hz = ctx.world.tick_hz
    pause = cfg.march_pause_seconds * hz
    side = cfg.march_group_tiles
    recalling = purpose == "recall"
    cells = {}
    for soldier in army:
        last = board.marched.get(soldier.id, -pause)
        # A soldier that is fighting is never re-ordered: a recall or a hop
        # would walk it out of the fight it is winning.
        if soldier.id in ctx.busy or soldier.attack_target is not None:
            continue
        replace = recalling and last < board.raid_started
        if not (replace or (soldier.idle and ctx.tick - last >= pause)):
            continue
        x, y = soldier.tile
        independent = (purpose == "attack"
                       and board.cooling(f"march-alone:{soldier.id}", ctx.tick))
        cells.setdefault((x // side, y // side, soldier.id if independent else -1), []).append(soldier)

    keys = sorted(cells)
    after = board.march_after.get(purpose)
    start = bisect_right(keys, after) if after is not None else 0
    for cell in keys[start:] + keys[:start]:
        if ctx.orders >= ctx.order_limit or (purpose != "attack" and ctx.land_budget_exhausted()):
            return
        board.march_after[purpose] = cell
        soldiers = cells[cell]
        origin = centroid([u.tile for u in soldiers]) or middle
        if searching:
            tiles = list(dict.fromkeys([u.tile for u in soldiers] + [origin]))
            reachable = ctx.land_reachable_each(middle, tiles)
            if reachable is None:
                return
            on_land = dict(zip(tiles, reachable))
            soldiers = [u for u in soldiers if on_land[u.tile]]
            if not soldiers:
                continue
            if not on_land[origin]:
                origin = soldiers[0].tile
        elif not ctx.world.land_known(*origin):
            origin = next((u.tile for u in soldiers if ctx.world.land_known(*u.tile)), origin)
        target = ctx.land_hop(origin, goal)
        if target == origin and purpose == "attack" and (
                not ctx.world.land_known(*origin) or not ctx.world.land_known(*goal)):
            target = mission_destination(ctx, goal) or origin
        if target == origin and purpose != "rally":
            reachable = ctx.land_frontier(origin, goal)
            if reachable is not None:
                target = ctx.land_hop(origin, reachable)
        if target == origin and recalling:
            # A player can order a short move toward their own raided base
            # when their terrain view is elsewhere. The server checks the hop.
            reach = min(1.0, cfg.march_hop_tiles / max(1.0, dist(origin, goal)))
            target = ctx.unrefused(tuple(round(a + (b - a) * reach) for a, b in zip(origin, goal)))
        if target == origin:
            if purpose != "rally" and not ctx.world.land_known(*origin):
                focus_army(ctx, origin)
            continue
        limit = cfg.march_group_members
        soldiers.sort(key=lambda u: (board.marched.get(u.id, -pause), u.id))
        for offset in range(0, len(soldiers), limit):
            if ctx.orders >= ctx.order_limit:
                return
            members = soldiers[offset:offset + limit]
            ids = [u.id for u in members]
            # Only a march at the enemy is an attack-move. A recall or rally
            # crosses our own ground, where `engage` and `answer_fire` take
            # over at contact; an attack-move on every recall cost the server
            # about +10% of a tick (movement phase, per soldier-tick).
            ctx.order("formation_move", ids, *target, getattr(Formation, cfg.army_formation),
                      attack_move=purpose == "attack")
            for unit in members:
                board.marched[unit.id] = ctx.tick
                board.march_progress[unit.id] = (unit.tile, ctx.tick)
            if recalling:
                board.bump("defenders_recalled", len(members))

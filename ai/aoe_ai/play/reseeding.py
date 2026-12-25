"""Prepay the next sowing of a field through ordinary authoritative Mill orders."""
from aoeworld import BuildingKind, building_cost

from ..context import Context
from . import buildorder

# What a field grows in a minute (0.4 a second) and what may lie on it already.
LAST_MINUTE_FOOD = 39


def queue_reseeds(ctx: Context) -> None:
    """One sowing for each field in its last minute: wood waiting at the Mills builds no camp."""
    ending = sum(1 for b in ctx.buildings
                 if b.kind == BuildingKind.FARM and b.complete and b.food_remaining <= LAST_MINUTE_FOOD)
    mills = [b for b in ctx.buildings if b.kind == BuildingKind.MILL and b.complete]
    if sum(mill.farm_reseeds for mill in mills) >= ending:
        return
    cost = building_cost(BuildingKind.FARM)
    reserve = list(cost)
    reserve[1] += buildorder.farm_wood_reserve(ctx)
    for mill in mills:
        key = f"reseed:{mill.id}"
        if not ctx.board.cooling(key, ctx.tick) and ctx.can_afford(tuple(reserve)):
            ctx.spend(cost)
            ctx.order("farm_reseed", mill.id, True)
            ctx.board.cool(key, ctx.tick, ctx.config.reseed_settle_seconds * ctx.world.tick_hz)
            return

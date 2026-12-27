"""Move single workers so that the Castle Age gets the resource it still lacks."""

from __future__ import annotations

from typing import Any

from aoeworld import BuildingKind, ResourceKind, Tech, UnitTask, tech_cost

from . import buildorder
from ..context import Context
from ..geometry import nearest


def rested(ctx: Context, worker: Any) -> bool:
    """A worker without an order or a site that has kept its job for the dwell time."""
    pause = ctx.config.worker_dwell_seconds * ctx.world.tick_hz
    return (worker.id not in ctx.busy and worker.id not in ctx.board.builders
            and ctx.tick - ctx.board.assigned.get(worker.id, -pause) >= pause)


def free_gatherers(ctx: Context, kind: ResourceKind) -> list[Any]:
    """Empty-handed workers at `kind` that may change their job."""
    return [v for v in ctx.villagers
            if v.gathering == kind and v.carrying is None
            and not v.moving and v.task == UnitTask.GATHERING and rested(ctx, v)]


def castle_food(economy: Any, ctx: Context) -> None:
    """Keep gold for the age and its first army upgrade before moving miners."""
    food, _, gold, _ = tech_cost(Tech.CASTLE_AGE)
    if not buildorder.wants_castle_food(ctx) or ctx.economy.food >= food or ctx.economy.gold < gold + tech_cost(Tech.CROSSBOWMAN)[2]:
        return
    for worker in free_gatherers(ctx, ResourceKind.GOLD):
        if economy.send_to_food(ctx, worker):
            ctx.board.assigned[worker.id] = ctx.tick
            ctx.board.bump("castle_food_workers")
            return


def castle_gold(economy: Any, ctx: Context) -> None:
    """Send the nearest farmer or woodcutter to the gold when only gold is missing for the age.

    A Steward sends its villagers to the scarcest resource. While wood is scarce
    nobody mines, and the age can wait minutes for a few pieces of gold. The food
    is there, and farms lie closer to the mine than most forests. An order of ours
    takes the worker from the Steward until it is idle again.
    """
    food, _, gold, _ = tech_cost(Tech.CASTLE_AGE)
    if (buildorder.stage(ctx) != buildorder.CASTLE_ADVANCE
            or ctx.economy.food < food or ctx.economy.gold >= gold
            or any(Tech.CASTLE_AGE in b.queued_technologies for b in ctx.buildings)):
        return
    camp = str(BuildingKind.MINING_CAMP)
    miners = sum(v.gathering == ResourceKind.GOLD or ctx.board.builders.get(v.id, ("",))[0] == camp
                 for v in ctx.villagers)
    vein = nearest(ctx.resources(ResourceKind.GOLD), ctx.home)
    if miners >= ctx.config.castle_gold_miners or vein is None:
        return
    farmers = [v for v in ctx.villagers if v.task == UnitTask.FARMING and rested(ctx, v)]
    hands = farmers + free_gatherers(ctx, ResourceKind.WOOD)
    worker = nearest([v for v in hands if v.id not in ctx.reserved_workers], vein.tile)
    if worker is None:
        return
    # Also after a failure: the next decision then tries another worker.
    ctx.board.assigned[worker.id] = ctx.tick
    if economy.send(ctx, worker, "GOLD"):
        ctx.board.farmers = {farm: v for farm, v in ctx.board.farmers.items() if v != worker.id}
        ctx.board.bump("castle_gold_workers")

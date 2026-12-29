use aoe_sdk::{
    Age, BuildingKind, DiplomacyMessage, DiplomacyNotice, DiplomaticStance, Order, PlayerId,
    ResourceKind,
};

pub(super) use crate::blackboard::DiplomacyTopic as Topic;
use crate::{
    context::{Context, Ids},
    geometry::dist,
};

pub(super) fn ready(ctx: &Context<'_>, player: PlayerId, topic: Topic) -> bool {
    if !ctx
        .world
        .diplomacy()
        .is_some_and(|view| view.has_met(player))
    {
        return false;
    }
    // A confirmed attack can end neutrality immediately. The resulting notice
    // still spaces out any following approaches to that player.
    (topic == Topic::War
        || ctx
            .board
            .diplomacy_recipient_ready
            .get(&player)
            .is_none_or(|&after| ctx.tick >= after))
        && ctx
            .board
            .diplomacy_outreach
            .get(&(player, topic))
            .is_none_or(|&after| ctx.tick >= after)
}

pub(super) fn send(ctx: &mut Context<'_>, player: PlayerId, topic: Topic, order: Order) -> bool {
    if !ready(ctx, player, topic) || ctx.order("diplomacy_outreach", order).is_none() {
        return false;
    }
    let delay = match topic {
        Topic::Contact => u64::MAX,
        Topic::Tribute => ctx.config.diplomacy_tribute_interval_seconds,
        _ => ctx.config.diplomacy_offer_interval_seconds,
    };
    let next = ctx.tick.saturating_add(delay.saturating_mul(ctx.hz()));
    ctx.board.diplomacy_outreach.insert((player, topic), next);
    let gap = ctx.config.diplomacy_recipient_interval_seconds;
    let next = ctx.tick.saturating_add(gap.saturating_mul(ctx.hz()));
    ctx.board.diplomacy_recipient_ready.insert(player, next);
    true
}

pub(super) fn speak(ctx: &mut Context<'_>) {
    contact(ctx);
    coordinate_attack(ctx);
    request_tribute(ctx);
}

fn contact(ctx: &mut Context<'_>) {
    let Some(home) = ctx.home else { return };
    let view = ctx.world.diplomacy();
    let radius = ctx.config.diplomacy_threat_radius;
    let neutrals = ctx.world.visible_neutrals();
    // Whoever attacks any town of the realm ends the peace, however far from the first one.
    let fighting =
        |unit: &&crate::view::Unit| unit.alive && unit.military && unit.attack_target.is_some();
    let aggressor = neutrals.iter().any(|unit| fighting(&unit)).then(|| {
        let units = ctx.units.iter().map(|unit| unit.id);
        let own = Ids::new(units.chain(ctx.buildings.iter().map(|b| b.id)));
        neutrals.iter().filter(fighting).find(|u| {
            ready(ctx, PlayerId(u.owner), Topic::War)
                && u.attack_target.is_some_and(|id| own.contains(id))
        })
    });
    let aggressor = aggressor.flatten();
    if let Some(aggressor) = aggressor {
        let player = PlayerId(aggressor.owner);
        send(
            ctx,
            player,
            Topic::War,
            Order::Diplomacy {
                player,
                stance: DiplomaticStance::Enemy,
            },
        );
    }
    let foe = ctx
        .enemies
        .iter()
        .chain(&neutrals)
        .filter(|unit| {
            (unit.military || unit.kind == aoe_sdk::UnitKind::Scout)
                && unit.alive
                && dist(unit.tile(), home) <= radius
        })
        .find(|u| {
            let player = PlayerId(u.owner);
            ready(ctx, player, Topic::Contact)
                && view.is_none_or(|view| {
                    view.stance(player) != DiplomaticStance::Ally
                        && !view.log.iter().any(|entry| {
                            entry.from == view.viewer
                                && entry.to == player
                                && entry.message
                                    == DiplomacyMessage::Notice(DiplomacyNotice::Challenge)
                        })
                })
        });
    if let Some(foe) = foe {
        let player = PlayerId(foe.owner);
        send(
            ctx,
            player,
            Topic::Contact,
            Order::DiplomacyMessage {
                player,
                message: DiplomacyMessage::Notice(DiplomacyNotice::Challenge),
            },
        );
    }
}

/// Choose among allies that can act, trying the least recently asked first.
pub(super) fn ally(ctx: &Context<'_>, topic: Topic) -> Option<PlayerId> {
    let view = ctx.world.diplomacy()?;
    view.seats
        .iter()
        .filter(|seat| seat.stance == DiplomaticStance::Ally && ready(ctx, seat.player, topic))
        .filter(|seat| {
            topic != Topic::Tribute
                || view.markets.iter().any(|market| {
                    market.player == seat.player && market.kind == aoe_sdk::BuildingKind::Market
                })
        })
        .min_by_key(|seat| {
            ctx.board
                .diplomacy_outreach
                .get(&(seat.player, topic))
                .copied()
                .unwrap_or(0)
        })
        .map(|seat| seat.player)
}

fn coordinate_attack(ctx: &mut Context<'_>) {
    if !ctx.board.attacking
        || ctx.board.cooling("diplomacy_attack", ctx.tick)
        || ctx.board.cooling("allied_hold_offensive", ctx.tick)
    {
        return;
    }
    let Some(ally) = ally(ctx, Topic::Offensive) else {
        return;
    };
    let Some(target) = ctx.board.attack_target else {
        return;
    };
    let owner = ctx
        .enemies
        .iter()
        .find(|u| u.alive && u.id == target)
        .map(|u| u.owner)
        .or_else(|| {
            ctx.enemy_buildings()
                .iter()
                .find(|b| b.hp > 0 && b.id == target)
                .map(|b| b.owner)
        });
    if let Some(target) = owner.map(PlayerId).filter(|&p| p != ally)
        && send(
            ctx,
            ally,
            Topic::Offensive,
            Order::DiplomacyMessage {
                player: ally,
                message: DiplomacyMessage::AttackPlayer(target),
            },
        )
    {
        ctx.board.cool(
            "diplomacy_attack",
            ctx.tick,
            ctx.config.diplomacy_offer_interval_seconds * ctx.hz(),
        );
    }
}

fn request_tribute(ctx: &mut Context<'_>) {
    let Some(bank) = ctx.economy.as_ref() else {
        return;
    };
    if bank.age == Age::Dark || ctx.board.cooling("diplomacy_tribute", ctx.tick) {
        return;
    }
    let Some(ally) = ally(ctx, Topic::Tribute) else {
        return;
    };
    let amount = ctx.config.diplomacy_tribute_amount;
    let shortage = [
        (ResourceKind::Food, bank.food),
        (ResourceKind::Wood, bank.wood),
        (ResourceKind::Gold, bank.gold),
        (ResourceKind::Stone, bank.stone),
    ]
    .into_iter()
    .min_by_key(|&(_, stock)| stock);
    if let Some((resource, stock)) = shortage
        && stock < amount / 2
        && ctx
            .buildings
            .iter()
            .any(|b| b.complete && b.kind == BuildingKind::Market)
        && send(
            ctx,
            ally,
            Topic::Tribute,
            Order::DiplomacyMessage {
                player: ally,
                message: DiplomacyMessage::RequestTribute { resource, amount },
            },
        )
    {
        ctx.board.cool(
            "diplomacy_tribute",
            ctx.tick,
            ctx.config.diplomacy_tribute_interval_seconds * ctx.hz(),
        );
    }
}

//! The same envoy for the ordinary brain and tournament guests in live games.
//! All evidence comes from the seat's observation, including the attackers.
use super::{Context, outreach};
use crate::{config::PEACE_SECONDS, context::Ids};
use aoe_sdk::{
    BuildingKind, DealAction, DealClauses, DealTerms, DiplomaticStance, EntityId, OpenDeal, Order,
    PlayerId, UnitKind,
};
use std::collections::BTreeMap;

fn sum(resources: [u32; 4]) -> u64 {
    resources.into_iter().map(u64::from).sum()
}

/// Compare visible attackers with our field army, in replacement resources.
/// A large neighbour merely passing through gives no reason to cede land.
fn attacks(ctx: &Context<'_>) -> BTreeMap<PlayerId, u64> {
    let mut attacks = BTreeMap::new();
    let mut attackers = ctx
        .enemies
        .iter()
        .filter(|u| u.alive && u.military && u.attack_target.is_some())
        .peekable();
    if attackers.peek().is_none() {
        return attacks;
    }
    let ours = Ids::new(
        ctx.units
            .iter()
            .map(|u| u.id)
            .chain(ctx.buildings.iter().map(|b| b.id)),
    );
    for attacker in attackers {
        if attacker.attack_target.is_some_and(|id| ours.contains(id)) {
            *attacks.entry(PlayerId(attacker.owner)).or_default() +=
                sum(ctx.unit_price(attacker.kind));
        }
    }
    attacks
}

fn fair(ctx: &Context<'_>, offer: &OpenDeal, attacked: bool, losing: bool, towns: usize) -> bool {
    let terms = &offer.terms;
    let king_seat = |id: &EntityId| {
        ctx.buildings
            .iter()
            .any(|b| b.id == id.0 && b.garrison.iter().any(|g| g.1 == UnitKind::King))
    };
    if terms.stance == Some(DiplomaticStance::Enemy)
        // No alliance in the middle of a fight, and never the King's seat.
        || (attacked && terms.stance == Some(DiplomaticStance::Ally))
        || terms.want.domains.iter().any(king_seat)
        || (offer.domain_counts[1] > 0 && offer.domain_counts[1] as usize >= towns)
        || !ctx
            .economy
            .as_ref()
            .is_some_and(|bank| bank.can_afford(terms.want.resources))
    {
        return false;
    }
    // Count each seat of a province. A full term of relief against a
    // stronger attacker is worth at most one town. A token truce is not.
    let town = sum(ctx.building_price(BuildingKind::TownCenter));
    let term = town * u64::from(terms.truce_seconds.min(PEACE_SECONDS)) / u64::from(PEACE_SECONDS);
    let relief = if losing { term } else { 0 };
    // A realm that is not losing wants paying for its peace.
    let price = if losing {
        0
    } else if terms.truce_seconds > 0 {
        term
    } else if terms.stance.is_some() {
        town
    } else {
        0
    };
    let receive = sum(terms.give.resources) + town * u64::from(offer.domain_counts[0]);
    let pay = sum(terms.want.resources) + town * u64::from(offer.domain_counts[1]);
    receive + relief > 0 && receive + relief >= pay + price
}

pub(super) fn step(ctx: &mut Context<'_>) {
    let view = ctx.world.diplomacy();
    let negotiations = view.is_some_and(|v| !v.offers.is_empty());
    let incoming = view.is_some_and(|v| v.offers.iter().any(|o| o.to == v.viewer));
    if negotiations && !incoming {
        return;
    }
    let seats = ctx.buildings.iter().filter(|b| {
        b.complete && b.hp > 0 && matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Castle)
    });
    if !incoming && (ctx.enemies.is_empty() || seats.clone().nth(1).is_none()) {
        return;
    }
    let attacks = attacks(ctx);
    if attacks.is_empty() && !incoming {
        return;
    }
    let strength = if attacks.is_empty() {
        0
    } else {
        ctx.army
            .iter()
            .chain(&ctx.led)
            .filter(|u| u.alive)
            .map(|u| sum(ctx.unit_price(u.kind)))
            .sum::<u64>()
    };
    if let Some(view) = view.filter(|_| incoming) {
        let count = seats.count();
        for incoming in view.offers.iter().filter(|o| o.to == view.viewer) {
            let player = incoming.from;
            let offer = incoming.id;
            let attacked = attacks.contains_key(&player);
            let losing = attacks.get(&player).is_some_and(|&power| power > strength);
            let action = if fair(ctx, incoming, attacked, losing, count) {
                DealAction::Accept { offer }
            } else {
                DealAction::Refuse { offer }
            };
            if ctx
                .order("answer_deal", Order::Deal { player, action })
                .is_none()
            {
                return;
            }
        }
        // Never start a second negotiation while a decision is still pending.
        return;
    }
    let Some((player, _)) = attacks
        .into_iter()
        .filter(|&(p, power)| {
            power > strength
                && view.is_none_or(|v| v.truce_seconds(p) == 0)
                && outreach::ready(ctx, p, outreach::Topic::Peace)
        })
        .max_by_key(|&(_, power)| power)
    else {
        return;
    };
    let Some(town) = seats
        .filter(|b| !b.garrison.iter().any(|g| g.1 == UnitKind::King))
        .min_by_key(|b| (b.hp, b.id))
    else {
        return;
    };
    let action = DealAction::Offer(DealTerms {
        give: DealClauses {
            domains: vec![EntityId(town.id)],
            ..Default::default()
        },
        truce_seconds: PEACE_SECONDS,
        ..Default::default()
    });
    outreach::send(
        ctx,
        player,
        outreach::Topic::Peace,
        Order::Deal { player, action },
    );
}

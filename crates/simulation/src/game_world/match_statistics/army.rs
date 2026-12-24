use super::{GameWorld, RealmStatistics, UnitKind};

pub(super) fn value(world: &GameWorld, counts: &[u32], row: &mut RealmStatistics) {
    for kind in UnitKind::ALL {
        let n = counts[kind as usize];
        if n == 0 {
            continue;
        }
        if let Some(class) = class(kind) {
            row.composition[class] += n;
            if let Some(price) = world.player_unit_training(row.player, kind) {
                let c = price.cost;
                for (total, cost) in row
                    .army_cost
                    .iter_mut()
                    .zip([c.food, c.wood, c.gold, c.stone])
                {
                    *total += u64::from(n) * u64::from(cost);
                }
            }
        }
    }
}

/// Foot, archers, horse, siege or others; none for those who do not fight.
pub fn class(kind: UnitKind) -> Option<usize> {
    use UnitKind::*;
    Some(match kind {
        Villager | FishingShip | TradeCart | TradeCog | Steward | Vassal | TransportShip => {
            return None;
        }
        Militia | ManAtArms | Spearman | LongSwordsman | Pikeman | TwoHandedSwordsman
        | Champion | Halberdier => 0,
        Archer | Skirmisher | Crossbowman | EliteSkirmisher | Arbalester | CavalryArcher
        | HeavyCavalryArcher | HandCannoneer => 1,
        Scout | Knight | LightCavalry | Cavalier | Paladin | Hussar | CamelRider
        | HeavyCamelRider => 2,
        Mangonel | BatteringRam | CappedRam | SiegeRam | Onager | SiegeOnager | Scorpion
        | HeavyScorpion | BombardCannon | Trebuchet | TrebuchetUnpacked | Petard => 3,
        _ => 4,
    })
}

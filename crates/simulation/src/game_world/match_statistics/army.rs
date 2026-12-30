use super::{GameWorld, RealmStatistics, UnitKind};

pub(super) fn value(world: &GameWorld, counts: &[u32], row: &mut RealmStatistics) {
    for kind in UnitKind::CODES {
        let n = counts[kind as usize];
        if n == 0 {
            continue;
        }
        if let Some(class) = world.army_class(row.player, kind) {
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

/// Foot, archers, horse, siege or support. The economy types never fight in
/// this report. Converted soldiers use their own class.
fn composition(kind: UnitKind, class: aoe_core::UnitClass) -> Option<usize> {
    use UnitKind::*;
    if matches!(
        kind,
        Villager
            | King
            | Engineer
            | FishingShip
            | TradeCart
            | TradeCog
            | Steward
            | Vassal
            | TransportShip
    ) {
        return None;
    }
    Some(class.company().unwrap_or(4))
}

pub fn class(kind: UnitKind) -> Option<usize> {
    composition(kind, kind.class(kind.default_class()))
}

impl GameWorld {
    pub fn army_class(&self, player: aoe_core::PlayerId, kind: UnitKind) -> Option<usize> {
        composition(kind, self.unit_class(player, kind))
    }
}

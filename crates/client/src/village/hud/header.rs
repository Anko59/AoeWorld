//! The header of the HUD wire: stockpiles, population, the clock, idle counts,
//! food and wood upkeep, the selected building's own, how long the food lasts
//! and the owner's income per minute. The HUD adds the worker counts and the
//! actor count while it walks the actors.
use super::super::{Client, owner};
use super::flag;

/// Header slots; actor records start after them.
pub(crate) const LEN: usize = 52;
/// End of the combat details, which start at slot 21.
const COMBAT_END: usize = 33;

/// Single-unit details, once per snapshot. Bonus targets represent the
/// common armour classes in the same order as the HUD labels.
pub(super) fn combat(values: &mut [f64], base: u16, stats: aoe_simulation::UnitCombat) {
    use aoe_simulation::{BuildingKind, UnitKind, class_bonus, unit_building_bonus};
    if let Some(speed) = stats.speed_hundredths {
        values[21] = f64::from(speed) / 100.0;
    }
    values[23] = f64::from(base);
    values[24] = f64::from(stats.attack_period_centiseconds) / 100.0;
    values[25] = f64::from(stats.los);
    values[26..COMBAT_END].copy_from_slice(
        &[
            class_bonus(stats.kind, UnitKind::Knight),
            class_bonus(stats.kind, UnitKind::Archer),
            class_bonus(stats.kind, UnitKind::Militia),
            class_bonus(stats.kind, UnitKind::Spearman),
            class_bonus(stats.kind, UnitKind::BatteringRam),
            unit_building_bonus(stats.kind, BuildingKind::House),
            class_bonus(stats.kind, UnitKind::Monk),
        ]
        .map(f64::from),
    );
}

pub(super) fn values(client: &Client) -> Vec<f64> {
    let owner = owner(client);
    let mut values = vec![0.0; LEN];
    // A single value for the stat seal keeps the per-actor stream compact.
    if let [id] = client.selected.units.as_slice()
        && let Some(unit) = client.units.get(id)
    {
        values[21] = crate::unit_visuals::native_walk_speed(unit.kind);
    }
    values[22] = f64::from(client.config.tick_hz.max(1));
    if let Some(upkeep) = super::super::production::selected(client).and_then(|b| b.upkeep) {
        let minute = 60 * u64::from(client.config.tick_hz.max(1));
        let left = upkeep.from.0.saturating_sub(client.village.tick);
        values[35] = left.div_ceil(minute) as f64;
        values[36] = f64::from(upkeep.price) / f64::from(aoe_simulation::WOOD_UPKEEP_PRICE_MINUTES);
    }
    values[13] = client.village.idle_villagers.len() as f64;
    values[14] = client.village.idle_military.len() as f64;
    values[10] = (client.village.tick / u64::from(client.config.tick_hz.max(1))) as f64;
    values[11] = flag(client.art.compositions.iter().any(|b| !b.parts.is_empty()));
    if let Some(player) = client.village.players.iter().find(|p| p.player == owner) {
        let s = player.stockpile;
        let reserve = player.reserve;
        values[38] = reserve.share.map_or(-1.0, f64::from);
        // Resource bar order is wood first, unlike the treasury.
        for (i, j) in [1, 0, 2, 3].into_iter().enumerate() {
            values[39 + i] = f64::from(reserve.peaks[j]);
            values[43 + i] = f64::from(reserve.kept[j]);
            values[47 + i] = flag(reserve.waiting[j]);
        }
        values[15] = f64::from(player.food_upkeep_per_minute);
        values[16] = flag(player.food_upkeep_shortage);
        values[51] = f64::from(aoe_core::food_spoil_per_minute(
            s.food,
            player.food_upkeep_per_minute,
        ));
        values[33] = f64::from(player.wood_upkeep_per_minute);
        values[34] = flag(player.wood_upkeep_shortage);
        values[..6].copy_from_slice(&[
            f64::from(s.wood),
            f64::from(s.food),
            f64::from(s.gold),
            f64::from(s.stone),
            f64::from(player.population_used),
            f64::from(player.population_cap),
        ]);
        values[17..21].copy_from_slice(&income(player.recent_deliveries));
        let eaten = f64::from(player.food_upkeep_per_minute);
        values[37] = food_lasts(f64::from(s.food), eaten, values[18]).unwrap_or(-1.0);
    }
    values
}

/// Minutes until `stock` is eaten, when the army eats `eaten` a minute and
/// `arrives` came in during the last one. None while the stock does not fall,
/// or so slowly that it lasts for a day.
pub(super) fn food_lasts(stock: f64, eaten: f64, arrives: f64) -> Option<f64> {
    let falls = eaten - arrives;
    (falls > 0.0)
        .then(|| stock / falls)
        .filter(|minutes| *minutes < 24.0 * 60.0)
}

/// Twelve live five-second buckets already sum to one minute. The protocol
/// orders them food, wood, gold, stone; the header shows wood, food, gold, stone.
pub(super) fn income(deliveries: [u64; 4]) -> [f64; 4] {
    [1, 0, 2, 3].map(|index| deliveries[index] as f64)
}

#[cfg(test)]
#[path = "header_tests.rs"]
mod tests;

pub(super) fn carry_capacity(owned: bool, researched: u128, farmer: bool) -> u16 {
    use crate::building_ui::content;
    if owned {
        content::menu_rules().carry_capacity(researched, farmer)
    } else {
        content::rules().carry_capacity(researched, farmer)
    }
}

pub(super) fn fishing_capacity(owned: bool, researched: u128) -> u16 {
    use crate::building_ui::content;
    if owned {
        content::menu_rules().fishing_capacity(researched)
    } else {
        content::rules().fishing_capacity(researched)
    }
}

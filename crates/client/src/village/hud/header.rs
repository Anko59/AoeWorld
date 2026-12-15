//! The header of the HUD wire: stockpiles, population, the clock, idle counts,
//! food upkeep and the owner's income per minute. The HUD adds the worker counts
//! and the actor count while it walks the actors.
use super::super::{Client, owner};
use super::flag;

/// Header slots; actor records start after them.
pub(crate) const LEN: usize = 22;

pub(super) fn values(client: &Client) -> Vec<f64> {
    let owner = owner(client);
    let mut values = vec![0.0; LEN];
    // A single value for the stat seal keeps the per-actor stream compact.
    if let [id] = client.selected.units.as_slice()
        && let Some(unit) = client.units.get(id)
    {
        values[21] = crate::unit_visuals::native_walk_speed(unit.kind);
    }
    values[13] = client.village.idle_villagers.len() as f64;
    values[14] = client.village.idle_military.len() as f64;
    values[10] = (client.village.tick / u64::from(client.config.tick_hz.max(1))) as f64;
    values[11] = flag(client.art.compositions.iter().any(|b| !b.parts.is_empty()));
    if let Some(player) = client.village.players.iter().find(|p| p.player == owner) {
        let s = player.stockpile;
        values[15] = f64::from(player.food_upkeep_per_minute);
        values[16] = flag(player.food_upkeep_shortage);
        values[..6].copy_from_slice(&[
            f64::from(s.wood),
            f64::from(s.food),
            f64::from(s.gold),
            f64::from(s.stone),
            f64::from(player.population_used),
            f64::from(player.population_cap),
        ]);
        values[17..21].copy_from_slice(&income(player.recent_deliveries));
    }
    values
}

/// Twelve live five-second buckets already sum to one minute. The protocol
/// orders them food, wood, gold, stone; the header shows wood, food, gold, stone.
pub(super) fn income(deliveries: [u64; 4]) -> [f64; 4] {
    [1, 0, 2, 3].map(|index| deliveries[index] as f64)
}

#[cfg(test)]
mod tests {
    use super::income;
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    fn income_per_minute_is_listed_wood_food_gold_stone() {
        // Food 10, wood 20, gold 30, stone 40 delivered in the last minute.
        assert_eq!(income([10, 20, 30, 40]), [20.0, 10.0, 30.0, 40.0]);
        assert_eq!(income([0; 4]), [0.0; 4]);
    }
}

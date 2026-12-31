//! Food stores that are large for their realm spoil. Simulation and client
//! share the figures, so the tooltip tells what the game takes.

/// A store of this much or less never spoils. Above the Imperial Age's price,
/// so saving for it costs nothing.
pub const FOOD_SPOIL_FLOOR: u32 = 20_000;
/// Minutes of the army's food bill a store may hold before it spoils.
pub const FOOD_SPOIL_BILL_MINUTES: u32 = 10;
/// Share of the part above the limit that spoils in a game minute.
pub const FOOD_SPOIL_PERCENT_PER_MINUTE: u32 = 5;

/// The part of `food` above what a realm with this bill can store.
pub const fn food_above_store(food: u32, bill_per_minute: u32) -> u32 {
    let minutes = bill_per_minute.saturating_mul(FOOD_SPOIL_BILL_MINUTES);
    let limit = if minutes > FOOD_SPOIL_FLOOR {
        minutes
    } else {
        FOOD_SPOIL_FLOOR
    };
    food.saturating_sub(limit)
}

pub const fn food_spoil_per_minute(food: u32, bill_per_minute: u32) -> u32 {
    (food_above_store(food, bill_per_minute) as u64 * FOOD_SPOIL_PERCENT_PER_MINUTE as u64 / 100)
        as u32
}

/// What spoils in the game second numbered `second`. The fractions are handed
/// out over the seconds, so an unchanged excess loses the exact share.
pub const fn food_spoiled_in_second(food: u32, bill_per_minute: u32, second: u64) -> u32 {
    // 60 seconds a minute and 100 percent.
    const SCALE: u64 = 6_000;
    let each =
        food_above_store(food, bill_per_minute) as u64 * FOOD_SPOIL_PERCENT_PER_MINUTE as u64;
    let phase = second % SCALE;
    (each * (phase + 1) / SCALE - each * phase / SCALE) as u32
}

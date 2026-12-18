//! The realm's economy belongs to its Stewards (#1524 W3). Every Town Center of an AI realm
//! holds an economic office (a Steward: the start kit has the first, the realm pays for the rest), and its
//! domain employs every villager it reaches: jobs, balance, houses, farms, camps, reseeds and
//! villager training. The AI sets the offices' intents (the resource mix and whether to train,
//! `management::units::settings`) and walks a villager no domain reaches to a Town Center.
mod offices;
mod shares;

use aoe_sdk::UnitTask;

use crate::context::{Context, OrderBudgetExhausted};
use crate::view::Unit;

pub use offices::steward_builds;
pub use shares::{counts, shares};

type Done<T = ()> = Result<T, OrderBudgetExhausted>;

/// The resource keys in the order of Python's `KEYS`.
pub const FOOD: usize = 0;
pub const WOOD: usize = 1;
pub const GOLD: usize = 2;
pub const STONE: usize = 3;

/// A villager with nothing to do, or an orphaned load nobody will deliver.
pub fn unemployed(villager: &Unit) -> bool {
    villager.alive
        && (villager.idle
            || (villager.task == UnitTask::Carrying
                && !villager.moving
                && villager.gathering.is_none()))
}

/// Walk villagers no domain reaches to the nearest Town Center.
pub fn work(ctx: &mut Context<'_>) -> Done {
    if ctx.economy.is_none() || ctx.home.is_none() {
        return Ok(());
    }
    offices::place_strays(ctx)
}

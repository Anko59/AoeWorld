//! Strategy slots for locally compiled headless candidates. Implement only the
//! methods being replaced. State belongs to the seat's blackboard, never to the
//! shared implementation. All methods run inside the normal decision budgets.
use crate::context::{Context, OrderBudgetExhausted};
use crate::play::bridges::BridgeManager;
use crate::play::combat::CombatManager;
use crate::play::combat::march::{self, Purpose};
use crate::play::{economy, naval};
use crate::view::{Tile, Unit};

pub type Decision = Result<(), OrderBudgetExhausted>;

pub trait Candidate: std::fmt::Debug + Send + Sync {
    /// Unique registry key in the headless binary.
    fn name(&self) -> &'static str;

    fn commit_army(&self, ctx: &mut Context<'_>, army: &[Unit]) -> Decision {
        CombatManager::default().commit_army(ctx, army)
    }

    fn march(
        &self,
        ctx: &mut Context<'_>,
        army: &[Unit],
        middle: Tile,
        goal: Tile,
        purpose: Purpose,
    ) -> Decision {
        march::plan(ctx, army, middle, goal, purpose)
    }

    fn bridges(&self, ctx: &mut Context<'_>) -> Decision {
        BridgeManager::default().step(ctx)
    }

    fn landing(&self, ctx: &mut Context<'_>) -> Decision {
        naval::landing::step(ctx)
    }

    fn economy(&self, ctx: &mut Context<'_>) -> Decision {
        economy::work(ctx)
    }
}

#[derive(Debug)]
pub struct Reference;

impl Candidate for Reference {
    fn name(&self) -> &'static str {
        "default"
    }
}

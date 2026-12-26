//! The routes of Trade Carts and Cogs in a save.
use super::TradeRun;
use crate::GameWorld;
use crate::game_world::agenda::Phase;
use crate::game_world::snapshot::TradeRecord;

impl GameWorld {
    pub(crate) fn trade_records(&self) -> Vec<TradeRecord> {
        let runs = self.economy.trade.iter();
        runs.map(|(&unit, run)| TradeRecord {
            unit,
            from: run.from,
            visited: run.visited,
            to: run.to,
        })
        .collect()
    }

    /// Every trader goes on with its leg and its load. One without a run was
    /// stopped by its owner and stays where it is. The first look at a trader
    /// replaces a market that no longer stands.
    pub(crate) fn restore_trades(&mut self, runs: &[TradeRecord]) {
        for run in runs {
            let trades = |u: &crate::GameUnit| u.hp > 0 && u.kind.is_trader();
            if !self.unit(run.unit).as_ref().is_some_and(trades) {
                continue;
            }
            self.economy.trade.insert(
                run.unit,
                TradeRun {
                    from: run.from,
                    visited: run.visited,
                    to: run.to,
                    refused: None,
                },
            );
            self.agenda.schedule(Phase::Trade, run.unit, self.tick.0);
        }
    }
}

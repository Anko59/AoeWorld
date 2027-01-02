//! Asks today's Captain and changes nothing.
use crate::captain::*;

#[derive(Debug, Default)]
pub struct Mind;

impl CaptainMind for Mind {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        TodaysCaptain.command(view)
    }

    fn recruit(&self, view: &RecruitView) -> Vec<UnitKind> {
        TodaysCaptain.recruit(view)
    }

    fn watches_march(&self) -> bool {
        TodaysCaptain.watches_march()
    }
}

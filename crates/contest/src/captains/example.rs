//! Asks today's Captain, and lets the archers stand staggered and hold their ground.
use crate::captain::*;

#[derive(Debug, Default)]
pub struct Mind;

impl CaptainMind for Mind {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let mut plan = TodaysCaptain.command(view);
        let archers = (view.companies.iter()).filter(|c| c.kind == CompanyKind::Archers);
        plan.postures.extend(archers.map(|company| CompanyPosture {
            company: company.leader,
            formation: Some(Formation::Staggered),
            stance: Some(CombatStance::StandGround),
        }));
        plan
    }

    fn recruit(&self, view: &RecruitView) -> Vec<UnitKind> {
        TodaysCaptain.recruit(view)
    }

    fn watches_march(&self) -> bool {
        TodaysCaptain.watches_march()
    }
}

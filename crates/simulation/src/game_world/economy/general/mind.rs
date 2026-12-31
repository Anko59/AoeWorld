//! An exchangeable, stateless decision for one General. Reports contain only his
//! own armies and sightings his realm is allowed to use.
use super::*;

pub trait GeneralMind: std::fmt::Debug + Send + Sync {
    fn command(&self, view: &GeneralView) -> GeneralPlan;
}

#[derive(Clone, Debug)]
pub struct ArmyReportView {
    pub army: GeneralArmy,
    pub position: WorldPosition,
    pub report: Option<crate::OfficeReport>,
    pub bridge: Option<EntityId>,
    pub last_order: Option<WorldPosition>,
}

#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GeneralView {
    pub general: EntityId,
    pub position: WorldPosition,
    pub order: GeneralOrder,
    pub captains: Vec<ArmyReportView>,
    /// A remembered stronghold or a unit in sight. No live query through fog.
    pub contact: Option<WorldPosition>,
    pub search: WorldPosition,
    pub barracks_nearby: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ArmyDispatch {
    pub captain: EntityId,
    pub destination: WorldPosition,
}

#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct GeneralPlan {
    pub orders: Vec<ArmyDispatch>,
    pub follow: Option<WorldPosition>,
    /// Pool available Engineers at one Captain's bridge.
    pub assist: Option<EntityId>,
    pub build_barracks: bool,
}

#[derive(Debug, Default)]
pub struct TodaysGeneral;

impl GeneralMind for TodaysGeneral {
    fn command(&self, view: &GeneralView) -> GeneralPlan {
        let march = view
            .order
            .destination()
            .or(view.contact)
            .unwrap_or(view.search);
        let mut plan = GeneralPlan {
            follow: Some(march),
            ..Default::default()
        };
        for a in &view.captains {
            if matches!(a.army.state, ArmyState::Joining | ArmyState::PlayerOrder) {
                continue;
            }
            let near = super::super::captain::NEAR_OBJECTIVE;
            let pursuing = view.contact.is_some()
                && matches!(a.army.state, ArmyState::Marching | ArmyState::Fighting)
                && a.last_order
                    .is_some_and(|at| super::super::captain::distance(at, march) <= near * near);
            if !pursuing && a.last_order != Some(march) {
                plan.orders.push(ArmyDispatch {
                    captain: a.army.captain,
                    destination: march,
                });
            }
            plan.assist = plan.assist.or(a.bridge);
        }
        // On campaign an army that has arrived can replenish close to the front.
        plan.build_barracks = matches!(view.order, GeneralOrder::Defeat(_))
            && view.contact.is_some()
            && !view.barracks_nearby
            && view.captains.iter().any(|a| {
                a.report.as_ref().is_some_and(|r| r.strength > 0)
                    && super::super::captain::distance(a.position, march) < (20 * 1024_i64).pow(2)
            });
        plan
    }
}

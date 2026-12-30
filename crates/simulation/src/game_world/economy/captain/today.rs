//! The mind every realm has unless the match gives it another: march as one army, turn to the
//! nearest enemy between orders, and keep the player's mix.
use super::{distance, mind::*, *};

#[derive(Clone, Copy, Debug, Default)]
pub struct TodaysCaptain;

impl CaptainMind for TodaysCaptain {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let fighting = view.captain.fighting || view.soldiers().any(|s| s.fighting);
        // The player's march: attack-move meets whatever stands on the way.
        if let Some(to) = view.leg {
            return CaptainPlan {
                state: Some(if fighting {
                    CaptainState::Fighting
                } else {
                    CaptainState::Marching
                }),
                march: Some(ArmyMarch { to, engineer: true }),
                ..Default::default()
            };
        }
        let unseen = view.enemies.is_empty() && view.enemy_buildings.is_empty();
        // An empty window of the rotating survey is not evidence that
        // the fighting is over. Never interrupt a company still in combat.
        if view.state == CaptainState::Fighting && unseen && fighting {
            return CaptainPlan::default();
        }
        let here = view.captain.position;
        let near = |p: &WorldPosition| distance(here, *p);
        let contact = view
            .enemies
            .iter()
            .map(|u| u.position)
            .min_by_key(near)
            .or_else(|| {
                view.enemy_buildings
                    .iter()
                    .map(|b| b.position)
                    .min_by_key(near)
            });
        let state = if contact.is_some() {
            CaptainState::Fighting
        } else if view.destination.is_some() {
            CaptainState::Marching
        } else {
            CaptainState::Idle
        };
        let regroup = (view.state == CaptainState::Fighting && contact.is_none()).then_some(here);
        let completed = if view.soldiers().next().is_none() {
            !view.captain.busy
        } else {
            view.soldiers().all(|s| !s.busy)
        };
        let engagement = if completed {
            contact
        } else if view.state == CaptainState::Fighting && contact.is_some() {
            view.last_march
        } else {
            None
        };
        let march = engagement.or(view.destination).or(regroup).or(contact);
        CaptainPlan {
            state: Some(state),
            march: march.map(|to| ArmyMarch {
                to,
                engineer: state != CaptainState::Fighting,
            }),
            ..Default::default()
        }
    }

    /// The role furthest behind its share first; the workshop's ram before its other engines.
    fn recruit(&self, view: &RecruitView) -> Vec<UnitKind> {
        let mut wishes = Vec::new();
        if view.engineer {
            wishes.push(UnitKind::Engineer);
        }
        // Cross multiplication avoids floats.
        let mut roles: Vec<usize> = (0..5).filter(|&r| view.mix[r] > 0).collect();
        roles.sort_by(|&a, &b| {
            ((view.counts[a] + 1) * usize::from(view.mix[b]))
                .cmp(&((view.counts[b] + 1) * usize::from(view.mix[a])))
                .then(a.cmp(&b))
        });
        for role in roles {
            let of_role = || {
                view.units
                    .iter()
                    .filter(move |&&(_, r)| r == role)
                    .map(|&(unit, _)| unit)
            };
            wishes.extend(of_role().filter(|&unit| unit == view.ram));
            wishes.extend(of_role().filter(|&unit| unit != view.ram));
        }
        wishes
    }

    fn watches_march(&self) -> bool {
        false
    }
}

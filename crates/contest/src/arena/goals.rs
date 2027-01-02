//! What a realm was sent for, how near it came, and the points for it.
use super::{
    scene::{Goal, Scene, Side},
    trial::{Army, Grade},
};
use aoe_core::{DiplomaticStance, TileCoord};
use aoe_simulation::GameWorld;

/// How near `goal` the army is, and whether it is reached.
pub(super) fn look(w: &GameWorld, goal: Goal, armies: &[Army], role: usize) -> (f64, bool) {
    let army = &armies[role];
    let men = army.soldiers().count().max(1);
    let reach = ((men as f64).sqrt().ceil() as i32 + 1).max(5);
    let near = |tile: TileCoord| {
        (tile.x - army.goal.x).pow(2) + (tile.y - army.goal.y).pow(2) <= reach * reach
    };
    // The player's order takes the Captain there even when his mind does nothing. Only men count.
    let (mut there, mut foes) = (0, 0);
    for u in w
        .units()
        .filter(|u| u.hp > 0 && near(u.position.tile_floor()))
    {
        if u.player == army.player {
            there += usize::from(Some(u.id) != army.leader);
        } else if w.diplomatic_stance(army.player, u.player) == DiplomaticStance::Enemy {
            foes += 1;
        }
    }
    let share = (there as f64 / army.started.max(1) as f64).min(1.);
    match goal {
        Goal::Hold => (share, foes == 0 && there > 0),
        Goal::Arrive => {
            let peace = armies.iter().all(|other| {
                w.diplomatic_stance(army.player, other.player) != DiplomaticStance::Neutral
                    || other.unharmed(w)
            });
            (share, share >= 0.9 && foes == 0 && peace)
        }
        Goal::Take | Goal::Retake => {
            let foreign = || armies.iter().filter(|a| a.player != army.player);
            let alive = army.fights_on(w);
            // Of several realms, only the one that took a town gains by its fall. A town to be
            // freed must stand, and be his.
            let gained = |id: &_| match goal {
                Goal::Retake => w
                    .building(*id)
                    .is_some_and(|b| b.hp > 0 && b.player == army.player),
                _ => army.taken.contains(id) || army.razed.contains(id),
            };
            let own: Vec<_> = foreign()
                .flat_map(|a| &a.towns)
                .map(|(id, _)| f64::from(u8::from(gained(id))))
                .collect();
            let share = mean(&own);
            if goal == Goal::Retake {
                return (share, share == 1. && alive);
            }
            // A town another realm has taken still stands in the way.
            let stands: Vec<_> = foreign()
                .flat_map(|a| a.stand(w, |owner| owner != army.player))
                .collect();
            let fallen = stands.iter().all(|&health| health == 0.);
            if armies.len() == 2 {
                return (1. - mean(&stands), fallen && alive);
            }
            (share, fallen && alive && share > 0.)
        }
        Goal::Keep => {
            let stands: Vec<_> = army.stand(w, |owner| owner == army.player).collect();
            (mean(&stands), stands.iter().all(|&health| health > 0.))
        }
    }
}

/// Note who took each town, and who stood at one that is gone.
pub(super) fn raze(w: &GameWorld, armies: &mut [Army]) {
    let towns: Vec<_> = (armies.iter())
        .flat_map(|a| a.towns.iter().map(|&(id, _)| (a.player, id)))
        .collect();
    for (first, id) in towns {
        // What is gone stays with the last realm that had it.
        let Some(owner) = w.building(id).filter(|b| b.hp > 0).map(|b| b.player) else {
            continue;
        };
        for army in armies.iter_mut() {
            if owner == army.player && owner != first {
                army.taken.insert(id);
            } else {
                army.taken.remove(&id);
            }
        }
    }
    let gone: Vec<_> = (armies.iter())
        .flat_map(|a| a.towns.iter().map(|&town| (a.player, town)))
        .filter(|(_, (id, _))| w.building(*id).is_none_or(|b| b.hp == 0))
        .filter(|(_, (id, _))| !armies.iter().any(|a| a.razed.contains(id)))
        .collect();
    for (player, (id, f)) in gone {
        for army in armies.iter_mut().filter(|army| army.player != player) {
            let beside = army.soldiers().filter_map(|id| w.unit(id)).any(|u| {
                let at = u.position.tile_floor();
                let (dx, dy) = (at.x - f.min.x, at.y - f.min.y);
                u.hp > 0 && dx * dx + dy * dy < 15 * 15
            });
            if beside {
                army.razed.insert(id);
            }
        }
    }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

pub(super) fn points(goal: Goal, g: &Grade, ticks: u64) -> f64 {
    // To fight well is to lose the smaller share. On a march, to arrive whole.
    let fight = if goal == Goal::Arrive {
        if g.progress >= 0.5 { 1. - g.lost } else { 0. }
    } else if g.destroyed > 0. {
        g.destroyed / (g.destroyed + g.lost)
    } else {
        0.
    };
    let won = match (g.goal, g.held) {
        // Time is no merit in keeping what one has.
        (true, Some(at)) if goal != Goal::Keep => {
            50. + 5. * (1. - at as f64 / ticks as f64) + 5. * (1. - g.spent)
        }
        (true, _) => 50. + 10. * (1. - g.spent),
        _ => 0.,
    };
    won + 20. * g.progress + 20. * fight
}

/// Whether a campaign is decided: a General has all he was sent for, or nobody judged can still
/// get it.
pub(super) fn over(w: &GameWorld, scene: &Scene, armies: &[Army], grades: &[Grade; 2]) -> bool {
    let judged = || {
        let sides = scene.sides.iter().zip(armies).zip(grades);
        sides.filter(|((side, army), _)| side.captains > 0 && army.mind.is_some())
    };
    let won = judged()
        .any(|((side, _), grade)| grade.goal && matches!(side.goal, Goal::Take | Goal::Retake));
    let lost = |side: &Side, army: &Army| match side.goal {
        Goal::Keep => army.stand(w, |owner| owner == army.player).all(|h| h == 0.),
        _ => w.defeated(army.player) || !side.train && !army.fights_on(w),
    };
    won || judged().count() > 0 && judged().all(|((side, army), _)| lost(side, army))
}

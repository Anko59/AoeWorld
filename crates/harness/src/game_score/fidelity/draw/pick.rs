//! Sample without replacement. A random permutation breaks ties between
//! equally diverse choices. Count a location once per snapshot and kind.
use super::super::{
    moments::{Cast, Found, overlap},
    passage, play,
};
use super::*;
use aoe_core::PlayerId;
use std::{borrow::Cow, collections::BTreeSet};

struct Choice {
    source: usize,
    scenario: usize,
    found: Found,
    player: PlayerId,
    civilisation: Option<u16>,
    size: u32,
}

#[derive(Default)]
pub(super) struct Pool(BTreeMap<&'static str, Vec<Choice>>);

impl Pool {
    pub(super) fn add(
        &mut self,
        game: &Game,
        source: usize,
        packages: &Path,
        options: &Options,
    ) -> Result<(), BoxError> {
        let owners: BTreeMap<_, _> = game
            .world
            .units
            .iter()
            .flat_map(|u| u.file_ids().map(move |id| (id, u.unit.player)))
            .collect();
        for (scenario, s) in SCENARIOS.iter().enumerate() {
            if s.glances || s.kind == Kind::Whole || !s.is(&options.scenario) {
                continue;
            }
            let places = game.on_map(s.kind, packages)?;
            let world = if s.kind == Kind::Passage && !places.is_empty() {
                let mut world = play::bare(packages, &game.map, game.cut)?;
                play::lay(&mut world, &game.map, Cow::Borrowed(&game.world))?;
                Some(world)
            } else {
                None
            };
            for found in places {
                if world
                    .as_ref()
                    .is_some_and(|world| !passage::narrow(world, &found))
                {
                    continue;
                }
                let (player, n) = match &found.cast {
                    Cast::Trade(owner, cogs) => (*owner, cogs.len()),
                    Cast::March(men) => (owners[&men[0].0], men.len()),
                    Cast::Battle(sides) => (owners[&sides[0][0].0], sides[1].len()),
                    Cast::Siege(owner, sides) | Cast::Landing(owner, _, _, sides) => {
                        (*owner, sides[0].len())
                    }
                    Cast::Expedition(owner, _, _, _, men) => (*owner, men.len()),
                    Cast::Town(owner, _) | Cast::Fishery(owner) => (
                        *owner,
                        game.world
                            .units
                            .iter()
                            .filter(|u| {
                                u.unit.player == *owner
                                    && found.place.contains(u.unit.position.tile_floor())
                            })
                            .count(),
                    ),
                };
                self.0.entry(s.kind.group()).or_default().push(Choice {
                    source,
                    scenario,
                    found,
                    player,
                    civilisation: game.world.civilisation_id(player),
                    size: n.max(1).ilog2(),
                });
            }
        }
        Ok(())
    }

    pub(super) fn choose(self, count: usize, seed: u64) -> BTreeMap<usize, Vec<(usize, Found)>> {
        let mut out: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut mix = Mix::new(seed);
        for (kind, choices) in self.0 {
            let mut left = shuffled(choices.len(), mix.draw());
            let mut used = BTreeSet::new();
            for _ in 0..count {
                let features = |c: &Choice| {
                    let p = c.found.place.min;
                    [
                        c.source as i64,
                        c.scenario as i64,
                        i64::from(c.player.0),
                        c.civilisation.map_or(-1, i64::from),
                        i64::from(c.size),
                        (i64::from(p.x.div_euclid(192)) << 32)
                            | i64::from(p.y.div_euclid(192) as u32),
                    ]
                };
                let Some(&next) = left.iter().max_by_key(|&&i| {
                    features(&choices[i])
                        .into_iter()
                        .enumerate()
                        .filter(|tag| !used.contains(tag))
                        .count()
                }) else {
                    break;
                };
                let choice = &choices[next];
                used.extend(features(choice).into_iter().enumerate());
                out.entry(choice.source)
                    .or_default()
                    .push((choice.scenario, choice.found.clone()));
                left.retain(|&i| {
                    choices[i].source != choice.source
                        || !overlap(choices[i].found.place, choice.found.place)
                });
            }
            let distinct = |column| {
                used.iter()
                    .filter(|(index, value)| *index == column && *value >= 0)
                    .count()
            };
            println!(
                "{kind}: {} eligible, sampled {} snapshots, {} recipes, {} lead realms, {} known civilisations, {} size bands, {} regions",
                choices.len(),
                distinct(0),
                distinct(1),
                distinct(2),
                distinct(3),
                distinct(4),
                distinct(5)
            );
        }
        out
    }
}

#[cfg(test)]
impl Pool {
    pub(super) fn offer_town(&mut self, found: Found) {
        let Cast::Town(player, _) = &found.cast else {
            unreachable!()
        };
        self.0.entry("town").or_default().push(Choice {
            source: 0,
            scenario: 0,
            player: *player,
            civilisation: None,
            size: 4,
            found,
        });
    }
}

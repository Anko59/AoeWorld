//! Which armed enemies an office fears. A starting scout that rides about
//! alone and attacks nothing of the player's is no danger to a town (#3170):
//! it would keep the villagers hiding for as long as it stays. With other
//! armed enemies near it, or once it attacks, it counts like any soldier.
use super::*;

/// The cells of one player's sight that hold armed enemies.
#[derive(Debug, Default)]
pub(super) struct Seen {
    armed: BTreeSet<Cell>,
    /// Starting scouts that attack nothing of the player's, by cell.
    idle_scouts: BTreeMap<Cell, u32>,
}

impl Seen {
    /// The dangerous cells: a scout joins the armed ones when it has company.
    pub(super) fn armed(self) -> BTreeSet<Cell> {
        let mut armed = self.armed.clone();
        for (&(cx, cy), &count) in &self.idle_scouts {
            let company = count > 1
                || (-REACH_CELLS..=REACH_CELLS).any(|dx| {
                    (-REACH_CELLS..=REACH_CELLS).any(|dy| {
                        let near = (cx + dx, cy + dy);
                        self.armed.contains(&near)
                            || ((dx, dy) != (0, 0) && self.idle_scouts.contains_key(&near))
                    })
                });
            if company {
                armed.insert((cx, cy));
            }
        }
        armed
    }
}

/// Joins the chunks read into what each player sees.
pub(super) fn gather(
    read: Vec<(PlayerId, ChunkCoord)>,
    marked: Vec<Seen>,
) -> BTreeMap<PlayerId, Seen> {
    let mut found = BTreeMap::<PlayerId, Seen>::new();
    for ((player, _), marked) in read.into_iter().zip(marked) {
        let seen = found.entry(player).or_default();
        seen.armed.extend(marked.armed);
        // A cell lies in one chunk, so no scout is counted twice.
        seen.idle_scouts.extend(marked.idle_scouts);
    }
    found
}

impl GameWorld {
    /// The cells of `chunk` where `player` sees an armed enemy.
    pub(super) fn enemy_cells(&self, player: PlayerId, chunk: ChunkCoord) -> Seen {
        let mut seen = Seen::default();
        let ids = self.chunks.get(&chunk).map_or(&[][..], |ids| &ids[..]);
        // Few owners share a chunk: ask once for each run of them.
        let mut last = None;
        for id in ids {
            let owner = self.lookup.bucket_owner(*id);
            let hostile = match last {
                Some((known, hostile)) if known == owner => hostile,
                _ => self.is_enemy(player, owner),
            };
            last = Some((owner, hostile));
            if !hostile {
                continue;
            }
            let Some(&index) = self.lookup.get(id) else {
                continue;
            };
            let u = &self.units[index].state;
            let here = cell(u.position.tile_floor());
            if u.hp > 0
                && !self.is_deserter(*id)
                && self.soldier_role(u.player, u.kind).is_some()
                && !seen.armed.contains(&here)
                && self.unit_visible_to(player, *id)
            {
                if self.rides_idly(player, u.player, u.kind, *id) {
                    let scouts = seen.idle_scouts.entry(here).or_default();
                    *scouts += 1;
                    // Two are company already: the cell needs no more reading.
                    if *scouts > 1 {
                        seen.armed.insert(here);
                    }
                } else {
                    seen.armed.insert(here);
                }
            }
        }
        seen
    }

    /// Whether this is `owner`'s starting scout, attacking nothing of `player`'s.
    fn rides_idly(&self, player: PlayerId, owner: PlayerId, kind: UnitKind, id: EntityId) -> bool {
        let scout = self
            .civilisation_rules(owner)
            .map_or(UnitKind::Scout, |rules| rules.starting_scout());
        kind == scout
            && self.combat.attackers.get(&id).is_none_or(|attack| {
                let struck = self
                    .unit(attack.target)
                    .map(|u| u.player)
                    .or_else(|| self.building(attack.target).map(|b| b.player));
                struck != Some(player)
            })
    }
}

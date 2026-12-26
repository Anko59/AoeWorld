//! Dense ranks on the ground an army is sent to: melee in front, then the
//! ranged, siege and healers last. Bodies of one width share their rows, as
//! close as they allow; a General or a rider has rows of his own behind the foot.
//! The rows are filled from the front, over the points a body can stand on and
//! walk to. So a tree costs its own tile, a narrow place makes the ranks deeper,
//! and one wide body does not set the spacing of a hundred swordsmen.
use super::overflow::{Overflow, Refused};
use super::places::Given;
use super::*;

/// A place in the block, and whether its ground was looked at and is free.
pub(super) type Slot = (WorldPosition, bool);

/// How many files wide the block is for every row it is deep. The rear walks
/// round the front to the fight: of two hundred against two hundred the last
/// came at tick 551 with 4 files a row, at 500 with 8 and at 482 with 16.
const FILES_PER_ROW: i64 = 8;

struct Band {
    men: usize,
    /// Those of them who want a place now.
    want: usize,
    gap: i32,
    kind: UnitKind,
}

impl GameWorld {
    /// The order of the bands in the block: by class, then by width.
    pub(super) fn band_of(&self, member: &Member) -> (u8, i32) {
        let unit = &self.units[self.lookup[&member.id]].state;
        (
            class_of(&self.unit_state_stats(unit)),
            unit.kind.collision_radius(),
        )
    }

    /// Places in ranks for the members `who`, band after band. With places
    /// already `given` they fill the holes of the block from its front, and go
    /// on behind it.
    pub(super) fn dense_ranks(
        &self,
        group: &Group,
        who: &[usize],
        given: &Given,
        ground: &Overflow,
        shared: &mut Grounds,
    ) -> Vec<Slot> {
        let bands = self.rank_bands(group, who);
        let area: i64 = bands
            .iter()
            .map(|band| band.men as i64 * i64::from(band.gap).pow(2))
            .sum();
        let width = (area * FILES_PER_ROW).isqrt();
        let files = |band: &Band| (width / i64::from(band.gap)).max(1) as usize;
        let depth: i32 = bands
            .iter()
            .map(|band| band.men.div_ceil(files(band)) as i32 * band.gap)
            .sum();
        let front = self.front_of_ranks(group, (depth - bands[0].gap) / 2);
        // Far enough to walk round what stands in the block, never round a lake.
        let reach = (width + i64::from(depth)) / 2048 + 4;
        let patch = (2 * reach as usize + 1).pow(2);
        // Ground so broken that three points of four are blocked: the rest of
        // the army stands round the goal instead of in a thread behind it.
        let mut tries = 4 * group.members.len() + 64;
        let mut last: Option<(i32, i32)> = None;
        let first = &self.units[self.lookup[&group.members[0].id]];
        let (player, leader) = (first.state.player, first.formation);
        let mut slots = Vec::with_capacity(who.len());
        for band in &bands {
            let mut want = band.want;
            while want > 0 {
                let y = last.map_or(front, |(y, gap)| y - (gap + band.gap) / 2);
                last = Some((y, band.gap));
                let row = if given.is_empty() {
                    files(band).min(want)
                } else {
                    files(band)
                };
                for file in centre_out(row) {
                    if want == 0 {
                        break;
                    }
                    let x = (2 * file as i32 - (row as i32 - 1)) * band.gap / 2;
                    let offset = WorldPosition::new(x, y);
                    let free = tries > 0 && {
                        tries -= 1;
                        let point = layout::oriented(group.destination, offset, group.heading);
                        !ground.is_full(shared, (player, band.kind, leader), point.tile_floor())
                            && match self.try_place(group, band.kind, point, given) {
                                Ok(()) => true,
                                Err(Refused::Everybody(_)) => {
                                    let look = |at| self.try_place(group, band.kind, at, given);
                                    let who = (player, band.kind);
                                    ground.judge(shared, who, point.tile_floor(), look);
                                    false
                                }
                                Err(_) => false,
                            }
                            && (self.slot_reach(band.kind, group.destination, point) == point
                                || ground.reaches(self, shared, point.tile_floor(), patch))
                    };
                    if free || tries == 0 {
                        slots.push((offset, free));
                        want -= 1;
                    }
                }
            }
        }
        slots
    }

    /// The places of an army that attacks where its line has no room, as many
    /// files wide as the ground at the goal. It comes to such a town as a thin
    /// column that breaks one house and pours through. Dense ranks came five
    /// abreast, broke two houses at once and met the defenders later.
    pub(super) fn thin_files(&self, group: &Group) -> Option<Vec<Slot>> {
        let count = group.members.len();
        let ids = group.members.iter().map(|m| m.id).collect::<Vec<_>>();
        let largest = self.widest_kind(&ids);
        let clearance =
            i32::from(self.static_clearance(UnitKind::Militia, group.destination.tile_floor()));
        let gap = self.formation_gap(&ids);
        let files = (clearance * 1024 / gap).max(1) as usize;
        // Files longer than four fronts of an ordinary block are no shape but
        // a thread across the country.
        if !group.attack_move || clearance >= 15 || count > 64 * files * files {
            return None;
        }
        let clear = |offset| {
            let at = layout::oriented(group.destination, offset, group.heading);
            self.body_position_clear(largest, at)
        };
        // An ordinary line in open order: is there room for it?
        let open = gap + 2 * largest.collision_radius();
        let line = layout::slots(Formation::Line, count)
            .into_iter()
            .map(|p| WorldPosition::new(p.x * open / 1040, p.y * open / 1040))
            .collect::<Vec<_>>();
        let half_width = line.iter().map(|p| p.x.abs()).max().unwrap_or(0) + open / 2;
        if clearance * 512 >= half_width || line.iter().all(|&offset| clear(offset)) {
            return None;
        }
        let rows = count.div_ceil(files) as i32;
        let mut slots = (0..count as i32)
            .map(|rank| {
                WorldPosition::new(
                    (2 * (rank / rows) - (files as i32 - 1)) * gap / 2,
                    ((rows - 1) - 2 * (rank % rows)) * gap / 2,
                )
            })
            .collect::<Vec<_>>();
        // Rows past an obstacle ahead of the goal would all end on the goal:
        // the block moves back until every row ahead of it is on open ground.
        let ahead = slots.iter().map(|p| p.y).max().unwrap_or(0);
        let blocked = |back| {
            let mut rows = slots
                .iter()
                .map(|p| WorldPosition::new(p.x, p.y - back))
                .filter(|p| p.y > 0);
            rows.any(|p| !clear(p))
        };
        let mut back = 0;
        while back < ahead && blocked(back) {
            back += gap;
        }
        for slot in &mut slots {
            slot.y -= back;
        }
        slots.sort_unstable_by_key(|p| (std::cmp::Reverse(p.y), p.x));
        Some(slots.into_iter().map(|slot| (slot, false)).collect())
    }

    /// Where the middle of the ranks of `ids` lies when they stand just ahead
    /// of a commander at `post`, or as far ahead of him as the ground goes.
    pub(crate) fn ranks_ahead_of(
        &self,
        commander: UnitKind,
        post: WorldPosition,
        heading: WorldPosition,
        ids: &[EntityId],
    ) -> WorldPosition {
        let gap = self.formation_gap(ids);
        let area = ids.len() as i64 * i64::from(gap).pow(2);
        let depth = (area / FILES_PER_ROW).isqrt() as i32;
        // The last row of each band may be begun only: two rows to spare.
        let ahead = depth / 2 + 2 * gap + commander.collision_radius();
        let middle = layout::oriented(post, WorldPosition::new(0, ahead), heading);
        self.slot_reach(self.widest_kind(ids), post, middle)
    }

    fn rank_bands(&self, group: &Group, who: &[usize]) -> Vec<Band> {
        let mut bands = BTreeMap::<_, (Vec<EntityId>, usize)>::new();
        for member in &group.members {
            let band = bands.entry(self.band_of(member)).or_default();
            band.0.push(member.id);
        }
        for &at in who {
            let band = bands.entry(self.band_of(&group.members[at])).or_default();
            band.1 += 1;
        }
        bands
            .values()
            .map(|(ids, want)| Band {
                men: ids.len(),
                want: *want,
                gap: self.formation_gap(ids),
                kind: self.widest_kind(ids),
            })
            .collect()
    }

    /// How far ahead of the goal the first rank stands: half the block, or as
    /// far as the ground goes. Before a wood or a wall the whole block then
    /// stands on the near side of it.
    fn front_of_ranks(&self, group: &Group, half: i32) -> i32 {
        if half <= 0 {
            return 0;
        }
        let front = WorldPosition::new(0, half);
        let front = layout::oriented(group.destination, front, group.heading);
        let kind = self.widest_kind(group.members.iter().map(|m| &m.id));
        let reached = self.slot_reach(kind, group.destination, front);
        if reached == front {
            half
        } else {
            (path::distance(group.destination, reached) as i32).min(half)
        }
    }

    pub(super) fn widest_kind<'a>(&self, ids: impl IntoIterator<Item = &'a EntityId>) -> UnitKind {
        ids.into_iter()
            .map(|id| self.units[self.lookup[id]].state.kind)
            .max_by_key(|kind| kind.collision_radius())
            .unwrap_or(UnitKind::Militia)
    }
}

/// The files of a row from its middle to its ends.
fn centre_out(row: usize) -> impl Iterator<Item = usize> {
    let middle = row / 2;
    (0..row).map(move |n| {
        let step = n.div_ceil(2);
        if n % 2 == 0 {
            middle + step
        } else {
            middle - step
        }
    })
}

#[cfg(test)]
mod tests {
    use super::centre_out;

    #[test]
    fn a_row_is_filled_from_its_middle_and_leaves_out_nobody() {
        for row in 1..9 {
            let mut files = centre_out(row).collect::<Vec<_>>();
            assert_eq!(files[0], row / 2);
            files.sort_unstable();
            assert_eq!(files, (0..row).collect::<Vec<_>>());
        }
    }
}

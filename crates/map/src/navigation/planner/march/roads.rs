//! A march goes by the road where that saves time. The road is chosen on
//! the lengths of the real ways: to its first tile, along it, from its last
//! tile to the goal, against the way without it. A choice on straight lines
//! alone would send an army back to a road that ends at a river.
use super::*;

/// Tiles of walking a road has to save before a march turns off its way.
const WORTH: u64 = 2 * crate::ORTHOGONAL_COST as u64;

/// The way along a road network (`RouteTerrain::road_way`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoadWay {
    /// The first tile, every turn, and the last tile. Between two of them
    /// the way is straight and every step of it was checked.
    pub turns: Vec<TileCoord>,
    /// Walking cost from the first tile to the last, at the road's pace.
    pub cost: u64,
}

/// What the road network answered, kept while a way to or from that road is
/// still being worked out: the next poll goes on from it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(in super::super) struct RoadAnswer {
    /// The walk it was asked to beat, and the answer.
    pub(super) kept: Option<Box<(u64, RoadWay)>>,
    /// Work spent on asking, part of the planner's work.
    work: u32,
}

impl RoadAnswer {
    pub(in super::super) fn update_hash(&self, hash: &mut blake3::Hasher) {
        if let Some((walk, road)) = self.kept.as_deref() {
            hash.update(b"road-kept");
            hash.update(&walk.to_le_bytes());
            hash.update(&road.cost.to_le_bytes());
            for tile in &road.turns {
                hash.update(&tile.x.to_le_bytes());
                hash.update(&tile.y.to_le_bytes());
            }
        }
        if self.work != 0 {
            hash.update(&self.work.to_le_bytes());
        }
    }
}

enum Way {
    Known(u64, Vec<TileCoord>),
    Closed,
    /// Still being worked out: ask again next tick.
    Unproved,
}

/// What `take_road` made of the roads near a march.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Choice {
    Taken,
    Left,
    /// A way to or from the road is still being worked out.
    Unproved,
}

impl March<'_> {
    /// The length of the real way between two tiles and the points it goes
    /// by after `from`. A way known only in part is counted on straight to
    /// `to`, and its points end where the known part does.
    fn way(
        &self,
        (answers, tick, generator): Graph<'_>,
        look: Look,
        from: TileCoord,
        to: TileCoord,
    ) -> Result<Way, Terminal> {
        if from == to {
            return Ok(Way::Known(0, Vec::new()));
        }
        if self.ray(from, to, usize::MAX)?.is_some() {
            return Ok(Way::Known(heuristic(from, to), vec![to]));
        }
        let found = answers.corridor(
            generator,
            self.overlay,
            from,
            to,
            (tick, look),
            self.cancelled,
        )?;
        let Some((way, limited)) = found else {
            return Ok(Way::Unproved);
        };
        Ok(match way.last() {
            Some(&end) if limited || end == to => {
                Way::Known(length(from, &way) + heuristic(end, to), way)
            }
            _ => Way::Closed,
        })
    }
}

/// The length of the straight lines from `from` through `points`.
pub(super) fn length(from: TileCoord, points: &[TileCoord]) -> u64 {
    let mut at = from;
    points
        .iter()
        .map(|&next| heuristic(std::mem::replace(&mut at, next), next))
        .sum()
}

impl RoutePlanner {
    /// Work spent on looking for roads, part of `work`. A caller that stops
    /// a planner at a number of steps leaves it out: a long road is no
    /// reason to cut the walk short.
    pub fn road_work(&self) -> u32 {
        self.road.work
    }

    /// Guides the march over a road when that costs less than `walk`, the
    /// way without one.
    pub(super) fn take_road(
        &mut self,
        graph: Graph<'_>,
        ground: &March<'_>,
        walk: u64,
    ) -> Result<Choice, Terminal> {
        let (from, to) = (self.leg_origin, self.effective_destination());
        let limit = walk.saturating_sub(WORTH);
        let kept = self.road.kept.take().filter(|kept| kept.0 == limit);
        let road = if let Some(kept) = kept {
            kept.1
        } else {
            let (road, work) =
                ground
                    .terrain
                    .road_way(ground.overlay, from, to, limit, ground.cancelled);
            self.work = self.work.saturating_add(work);
            self.road.work = self.road.work.saturating_add(work);
            let Some(road) = road else {
                return Ok(Choice::Left);
            };
            road
        };
        let (Some(&entry), Some(&exit)) = (road.turns.first(), road.turns.last()) else {
            return Ok(Choice::Left);
        };
        // Even a perfectly straight exit has to fit. A blocked approach
        // can spend all the saving before we need to prove the exit.
        let rest = road.cost + heuristic(exit, to);
        if heuristic(from, entry) + rest >= limit {
            return Ok(Choice::Left);
        }
        let (there, mut guidance) = match ground.way(graph, self.look, from, entry)? {
            Way::Known(there, way) if there + rest < limit => (there, way),
            Way::Unproved => return Ok(self.keep_road(limit, road)),
            _ => return Ok(Choice::Left),
        };
        match ground.way(graph, self.look, exit, to)? {
            Way::Known(on, _) if there + road.cost + on < limit => {}
            Way::Unproved => return Ok(self.keep_road(limit, road)),
            _ => return Ok(Choice::Left),
        }
        // The next leg goes on from the end of an approach known in part.
        if from == entry || guidance.last() == Some(&entry) {
            guidance.extend(road.turns.iter().skip(1));
        }
        guidance.retain(|&at| at != from);
        if guidance.is_empty() {
            return Ok(Choice::Left);
        }
        self.guidance = guidance.into();
        Ok(Choice::Taken)
    }

    fn keep_road(&mut self, limit: u64, road: RoadWay) -> Choice {
        self.road.kept = Some(Box::new((limit, road)));
        Choice::Unproved
    }

    /// Carries a leg on round the turns of a road: a road of many short
    /// straights is still one march.
    pub(super) fn follow_road(
        &mut self,
        ground: &March<'_>,
        directions: &mut Vec<u8>,
        limit: usize,
    ) -> Result<(), Terminal> {
        let mut at = directions
            .iter()
            .fold(self.leg_origin, |at, &d| step(at, d));
        while directions.len() < limit
            && self.guidance.front() == Some(&at)
            && ground.terrain.road_tile(at)
            && let Some(&next) = self.guidance.get(1)
        {
            let Some(more) = ground.ray(at, next, limit - directions.len())? else {
                break;
            };
            self.guidance.pop_front();
            at = more.iter().fold(at, |at, &d| step(at, d));
            directions.extend(more);
        }
        Ok(())
    }
}

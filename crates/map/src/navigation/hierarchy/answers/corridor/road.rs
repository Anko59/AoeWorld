//! The entrances and collision checks of one resolved road. Tails share
//! both the waypoints and the verdict on later edits.
use super::*;

type Stamp = [u8; 32];

#[derive(Debug)]
struct Witnesses {
    keys: Box<[(Key, Stamp)]>,
    checked: Mutex<Option<(Stamp, bool)>>,
}

#[derive(Clone, Debug)]
pub(super) struct Guide {
    pub(super) stamp: Stamp,
    read: Arc<Witnesses>,
    pub(super) via: Arc<[TileCoord]>,
    first: usize,
    pub(super) end: Option<TileCoord>,
    pub(super) partial: bool,
}

/// Only needed until the tails have been offered for the next tick.
pub(super) struct Road {
    pub(super) guide: Guide,
    entrances: Vec<(Component, usize)>,
}

impl Guide {
    pub(super) fn remaining(&self) -> &[TileCoord] {
        &self.via[self.first..]
    }

    pub(super) fn compare(&self, other: &Self) -> std::cmp::Ordering {
        (self.partial, self.remaining(), self.end, &self.read.keys).cmp(&(
            other.partial,
            other.remaining(),
            other.end,
            &other.read.keys,
        ))
    }

    pub(super) fn valid(&self, overlay: &ResourceOverlay) -> bool {
        let stamp = overlay.navigation_stamp();
        if self.stamp == stamp {
            return true;
        }
        let mut checked = self.read.checked.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((seen, valid)) = *checked
            && seen == stamp
        {
            return valid;
        }
        let valid = self
            .read
            .keys
            .iter()
            .all(|&(key, old)| overlay.navigation_key(key) == old);
        *checked = Some((stamp, valid));
        valid
    }
}

impl Corridors {
    /// A nearest reachable tile stays nearest from every component on its
    /// path. It is still reachable and the set of options can only shrink,
    /// even across a one-way step. Keep the whole negative proof with it.
    pub(super) fn hand_on(&self, goal: TileCoord, look: Look, tick: u64, road: &Road) {
        let guide = &road.guide;
        if guide.partial || road.entrances.is_empty() {
            return;
        }
        if let Ok(mut rest) = self.tails.lock() {
            rest.extend(road.entrances.iter().map(|&(component, first)| {
                let tail = Guide {
                    first,
                    ..guide.clone()
                };
                ((component, goal, look), tick, tail)
            }));
        }
    }
}

impl Work {
    pub(super) fn guide(
        &self,
        generator: &MapChunkGenerator,
        end: Option<TileCoord>,
        partial: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Road> {
        let proof = &self.proof;
        let mut entrances = Vec::new();
        let via = match end {
            Some(tile) => proof.entrances(generator, tile, cancelled, |component, first| {
                if !partial {
                    entrances.push((component, first));
                }
            })?,
            None => Vec::new(),
        };
        // Positive roads and reversible staging legs need just the graphs
        // they use. Check off-path edits as well for a rejected goal:
        // opening a distant gate can change which tile is nearest.
        let keys = if end.is_some() && (partial || end == Some(self.goal)) {
            let crossed: std::collections::BTreeSet<Key> = via
                .iter()
                .chain(&end)
                .chain([&self.origin])
                .map(|&at| chunk_of(at))
                .collect();
            crossed
                .into_iter()
                .map(|key| (key, proof.overlay().navigation_key(key)))
                .collect()
        } else {
            proof.witnesses().collect()
        };
        let guide = Guide {
            stamp: proof.overlay().navigation_stamp(),
            read: Arc::new(Witnesses {
                keys,
                checked: Mutex::default(),
            }),
            via: via.into(),
            first: 0,
            end,
            partial,
        };
        Ok(Road { guide, entrances })
    }
}

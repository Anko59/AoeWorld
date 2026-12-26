//! Only a completed field's costs survive in a guide. Reachable costs
//! range from 0 to 500. Store eight low bits and one high bit per tile.
//! All costs above the cutoff answer None, including the unreachable sentinel.
use super::{Field, REACH, local_index, straight_cost};
use aoe_core::{TileCoord, TileRect};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

const UNREACHABLE: u16 = (1 << 9) - 1;
const _: () = assert!(REACH < UNREACHABLE);

#[derive(Debug)]
struct Costs {
    low: Box<[u8]>,
    high: Box<[u64]>,
}

impl Costs {
    fn pack(raw: &[u16]) -> Self {
        let mut high = vec![0; raw.len().div_ceil(64)].into_boxed_slice();
        let mut low = Vec::with_capacity(raw.len());
        for (word, group) in high.iter_mut().zip(raw.chunks(64)) {
            for (bit, &cost) in group.iter().enumerate() {
                let value = cost.min(UNREACHABLE);
                low.push(value as u8);
                *word |= u64::from(value >> 8) << bit;
            }
        }
        Self {
            low: low.into_boxed_slice(),
            high,
        }
    }

    #[inline]
    fn get(&self, slot: usize) -> u16 {
        let high = (self.high[slot / 64] >> (slot % 64)) & 1;
        u16::from(self.low[slot]) | ((high as u16) << 8)
    }

    fn bytes(&self) -> usize {
        self.low.len() + std::mem::size_of_val(&*self.high)
    }
}

/// A finished guide can never be repaired. Keep neither the step masks nor
/// the barriers needed for future office updates.
#[derive(Debug)]
pub(crate) struct RouteGuide {
    bounds: TileRect,
    center: TileCoord,
    costs: Option<Costs>,
    total: Arc<AtomicUsize>,
}

impl Field {
    pub(in super::super) fn into_guide(self, total: &Arc<AtomicUsize>) -> RouteGuide {
        let costs = self.costs.as_deref().map(Costs::pack);
        if let Some(grid) = &costs {
            total.fetch_add(grid.bytes(), Relaxed);
        }
        RouteGuide {
            bounds: self.terrain.bounds,
            center: self.center,
            costs,
            total: total.clone(),
        }
    }
}

impl RouteGuide {
    #[inline]
    pub(crate) fn cost(&self, tile: TileCoord) -> Option<u16> {
        if !self.bounds.contains(tile) {
            return None;
        }
        let cost = match &self.costs {
            Some(costs) => costs.get(local_index(self.bounds, tile)),
            None => straight_cost(self.center, tile),
        };
        (cost <= REACH).then_some(cost)
    }
}

impl Drop for RouteGuide {
    fn drop(&mut self) {
        if let Some(grid) = &self.costs {
            self.total.fetch_sub(grid.bytes(), Relaxed);
        }
    }
}

#[cfg(test)]
mod tests;

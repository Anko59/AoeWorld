//! The resource nodes a decision reads: every explored one of a kind, or
//! those around one place.
use aoe_sdk::ResourceKind;

use super::Context;
use crate::blackboard::slot;
use crate::view::{Node, Tile};

impl Context<'_> {
    /// Every explored node of `kind` the seat may still be sent to.
    pub fn resources(&mut self, kind: ResourceKind) -> &[Node] {
        let i = slot(kind);
        if self.resources[i].is_none() {
            self.bound_bad_resources();
            let bad = &self.board.bad_resources;
            let nodes = self
                .world
                .resources(kind)
                .into_iter()
                .filter(|n| !bad.contains(&n.id))
                .collect();
            self.resources[i] = Some(nodes);
        }
        self.resources[i].as_deref().unwrap_or_default()
    }

    /// The nodes of `resources(kind)` at most `reach` tiles from `center` on
    /// each axis, in the same order. A manager that looks around one place
    /// asks the view for that place: the whole list is every node the seat
    /// ever explored, and reading it was a tenth of a late decision.
    pub fn resources_near(&mut self, kind: ResourceKind, center: Tile, reach: i32) -> Vec<Node> {
        let (min, max) = (
            (center.0 - reach, center.1 - reach),
            (center.0 + reach, center.1 + reach),
        );
        let inside = |n: &Node| (min.0..=max.0).contains(&n.x) && (min.1..=max.1).contains(&n.y);
        if let Some(all) = &self.resources[slot(kind)] {
            return all.iter().filter(|n| inside(n)).cloned().collect();
        }
        self.bound_bad_resources();
        let bad = &self.board.bad_resources;
        self.world
            .resources_in(kind, min, max)
            .into_iter()
            .filter(|n| !bad.contains(&n.id))
            .collect()
    }

    /// Bounded: refused nodes are learned again if still bad.
    fn bound_bad_resources(&mut self) {
        if self.board.bad_resources.len() > 8192 {
            self.board.bad_resources.clear();
        }
    }
}

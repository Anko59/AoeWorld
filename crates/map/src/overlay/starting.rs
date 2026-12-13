use crate::{ObjectKind, ResourceKind, ResourceNode, ResourceVisualFamily};
use aoe_core::TileCoord;

impl ResourceNode {
    /// The current resource identity reserves bit 37 for starting resources,
    /// bits 38..39 for kind, and retains the map's tile coordinate fields.
    pub fn starting(tile: TileCoord, kind: ResourceKind) -> Option<Self> {
        let family = if kind == ResourceKind::Wood { 1_u64 } else { 0 };
        Self::starting_from_id(Self::starting_id(tile, kind)? | (family << 40))
    }

    /// Species is part of the current identity, including save/wire round trips.
    pub fn starting_tree(tile: TileCoord, family: ResourceVisualFamily) -> Option<Self> {
        if !family.is_tree() {
            return None;
        }
        Self::starting_from_id(
            Self::starting_id(tile, ResourceKind::Wood)? | ((family as u64) << 40),
        )
    }

    pub fn starting_visual_family(self) -> ResourceVisualFamily {
        u8::try_from(self.id >> 40)
            .ok()
            .and_then(ResourceVisualFamily::from_code)
            .filter(|family| family.is_tree())
            .unwrap_or(ResourceVisualFamily::Generic)
    }

    pub(crate) fn starting_id(tile: TileCoord, kind: ResourceKind) -> Option<u64> {
        if tile.x < 0 || tile.y < 0 || tile.x >= 1 << 18 || tile.y >= 1 << 18 {
            return None;
        }
        Some((1 << 37) | ((kind as u64) << 38) | ((tile.y as u64) << 19) | ((tile.x as u64) << 1))
    }

    pub fn starting_from_id(id: u64) -> Option<Self> {
        let family = id >> 40;
        let kind_bits = (id >> 38) & 3;
        if id & (1 << 37) == 0
            || id & 1 != 0
            || if kind_bits == 1 {
                !u8::try_from(family)
                    .ok()
                    .and_then(ResourceVisualFamily::from_code)
                    .is_some_and(ResourceVisualFamily::is_tree)
            } else {
                family != 0
            }
        {
            return None;
        }
        let (kind, object, initial_amount) = match kind_bits {
            0 => (ResourceKind::Food, ObjectKind::ForageBush, 125),
            1 => (ResourceKind::Wood, ObjectKind::Tree, 100),
            2 => (
                ResourceKind::Gold,
                ObjectKind::GoldDeposit,
                crate::terrain::GOLD_PILE_AMOUNT,
            ),
            3 => (ResourceKind::Stone, ObjectKind::StoneDeposit, 350),
            _ => return None,
        };
        Some(Self {
            id,
            tile: TileCoord::new(
                ((id >> 1) & 0x3_ffff) as i32,
                ((id >> 19) & 0x3_ffff) as i32,
            ),
            kind,
            object,
            initial_amount,
            visual_variant: ((id >> 1) ^ (id >> 19).wrapping_mul(37)) as u8,
        })
    }
}

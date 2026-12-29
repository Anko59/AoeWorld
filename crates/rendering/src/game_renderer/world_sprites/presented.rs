use super::*;
use crate::playground::pick_alpha::Sample;

/// Body sprites in scene submission order. A building may emit many parts,
/// and separate scene entries (flags, damage) can share an entity ID.
#[derive(Default)]
pub struct PresentedPicks(Vec<PresentedSprite>);

pub struct PresentedSprite {
    unit_index: usize,
    pub bounds: [f64; 4],
    pub frame_index: usize,
    pub phase: usize,
    pub stream: u32,
    skew: [f32; 2],
    sample: Sample,
}

impl PresentedSprite {
    pub fn atlas(&self) -> crate::AtlasAddress {
        self.sample.atlas
    }

    pub fn contains(&self, p: aoe_core::ScreenPoint) -> bool {
        let [l, t, r, b] = self.bounds;
        p.x >= l && p.x <= r && p.y >= t && p.y <= b
    }

    pub fn building_hit(&self, unit: SceneUnit, p: aoe_core::ScreenPoint) -> bool {
        (!unit.kind.is_imported() || (unit.kind.imported_building() && !unit.visual.is_roof_flag()))
            && self.hit(p)
    }

    pub fn hit(&self, p: aoe_core::ScreenPoint) -> bool {
        let [l, t, r, b] = self.bounds;
        if !self.contains(p) {
            return false;
        }
        let [x, y] = slant::local(self.skew, (p.x - l) / (r - l), (p.y - t) / (b - t));
        (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && self.sample.hit(x, y)
    }
}

impl PresentedPicks {
    pub(super) fn begin(&mut self, units: usize) {
        self.0.clear();
        self.0.reserve(units);
    }

    pub fn parts(&self, index: usize) -> &[PresentedSprite] {
        let start = self.0.partition_point(|part| part.unit_index < index);
        let tail = &self.0[start..];
        &tail[..tail.partition_point(|part| part.unit_index == index)]
    }

    pub fn resident_bytes(&self) -> usize {
        self.0.capacity() * std::mem::size_of::<PresentedSprite>()
    }

    pub fn retired_bytes(&self, masks: &crate::PickMasks) -> usize {
        let mut seen = std::collections::BTreeSet::new();
        self.0
            .iter()
            .filter_map(|p| p.sample.retired(masks))
            .filter(|bits| seen.insert(bits.as_ptr()))
            .map(<[u8]>::len)
            .sum()
    }

    pub(super) fn record(
        &mut self,
        art: &GameArt,
        index: usize,
        sprite: Sprite,
        frame: GameFrame,
        camera: SceneCamera,
        frame_index: usize,
        phase: usize,
    ) {
        let [x, y] = sprite.position.map(f64::from);
        let [w, h] = sprite.radius.map(f64::from);
        let [sx, sy] = camera.viewport.map(|v| v * 0.5);
        let bounds = [
            (1. + x - w) * sx,
            (1. - y - h) * sy,
            (1. + x + w) * sx,
            (1. - y + h) * sy,
        ];
        let atlas = crate::AtlasAddress {
            page: sprite.pages[0],
            uv: sprite.uv,
        };
        self.0.push(PresentedSprite {
            unit_index: index,
            bounds,
            frame_index,
            phase,
            stream: frame.stream,
            skew: slant::skew(&sprite),
            sample: art.pick_masks.sample(atlas),
        });
    }
}

#[cfg(test)]
pub(crate) fn drawn(
    art: &GameArt,
    unit: SceneUnit,
    camera: SceneCamera,
    animation: usize,
) -> PresentedPicks {
    let mut picks = PresentedPicks::default();
    emit_world_sprite_frames(
        art,
        SceneGround::Tiles(&[]),
        &[],
        &[unit],
        camera,
        animation,
        &mut picks,
        |_| {},
    );
    picks
}

#[cfg(test)]
pub(in crate::game_renderer) fn world_sprite_frames(
    art: &GameArt,
    terrain: &[SceneTerrain],
    resources: &[SceneResource],
    units: &[SceneUnit],
    camera: SceneCamera,
    animation: usize,
) -> Vec<(Sprite, GameFrame, f64, u64)> {
    let mut result = Vec::new();
    emit_world_sprite_frames(
        art,
        terrain.into(),
        resources,
        units,
        camera,
        animation,
        &mut PresentedPicks::default(),
        |entry| {
            result.push(entry);
        },
    );
    result
}

//! A terrain plan belongs to one camera and mesh. Keep its GPU packets in
//! painter order, before fog, depth normalization and dynamic cliff addresses.
use super::*;

#[derive(PartialEq)]
struct Inputs {
    viewport: [f64; 2],
    depth_origin: f64,
    ground: BuildingGround,
    farm: Option<crate::AtlasAddress>,
    bare: bool,
}

#[derive(Default)]
pub(crate) struct GroundPackets {
    order: Vec<(usize, f64)>,
    packets: Vec<Sprite>,
    inputs: Option<Inputs>,
}

impl GroundPackets {
    pub(crate) fn resident_bytes(&self) -> usize {
        self.order.capacity() * size_of::<(usize, f64)>()
            + self.packets.capacity() * size_of::<Sprite>()
            + self.inputs.as_ref().map_or(0, |key| {
                (key.ground.centers.capacity() + key.ground.farms.capacity())
                    * size_of::<[f64; 2]>()
            })
    }

    fn prepare(&mut self, plan: &PreparedTerrain, art: &GameArt, inputs: Inputs) {
        if self.inputs.as_ref() == Some(&inputs) {
            return;
        }
        let faces = plan.geometry();
        if self.order.is_empty() {
            self.order.extend(
                faces
                    .iter()
                    .enumerate()
                    .map(|(index, face)| (index, world_layers::triangle_depth(face))),
            );
            // Same depth and original-index tie break as LayerSort.
            self.order
                .sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        }
        self.packets.clear();
        self.packets.extend(self.order.iter().map(|&(index, _)| {
            let mut face = faces[index];
            inputs.ground.apply(&mut face);
            inputs.ground.farm(&mut face, art);
            crate::web::surface_instance(&face, inputs.viewport, inputs.depth_origin)
        }));
        self.inputs = Some(inputs);
    }
}

impl PreparedTerrain {
    pub(in crate::game_renderer) fn append_ground(
        &self,
        instances: &mut Vec<Sprite>,
        art: &GameArt,
        units: &[SceneUnit],
        camera: SceneCamera,
        depth_origin: f64,
        light: &dyn Fn([f64; 2]) -> f32,
    ) {
        let mut ground = BuildingGround::new(units, camera);
        // Native crops are painted into the mesh itself. Only the small
        // compatibility farm sheet and Town Center wear can still change.
        if matches!(art.foundation.1, Some(crate::TerrainTopology::Dds { .. })) {
            ground.farms.clear();
        }
        let inputs = Inputs {
            viewport: camera.viewport,
            depth_origin,
            ground,
            farm: art.buildings[5].first().map(|frame| frame.atlas),
            bare: art.foundation.0.is_empty(),
        };
        let mut cache = self.packets.borrow_mut();
        cache.prepare(self, art, inputs);
        instances.extend(
            cache
                .order
                .iter()
                .zip(&cache.packets)
                .map(|(&(index, _), &packet)| {
                    let face = &self.geometry()[index];
                    // Streamed cliff skirts never carry farm or Town Center wear.
                    let mut packet = if self.streamed(face) {
                        crate::web::surface_instance(
                            &self.resolve(art, *face),
                            camera.viewport,
                            depth_origin,
                        )
                    } else {
                        packet
                    };
                    fog::surface_packet(&mut packet, fog::vertices(face, light));
                    packet
                }),
        );
    }
}

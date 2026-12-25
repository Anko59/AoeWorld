//! A terrain plan belongs to one camera and mesh. Keep its GPU packets in
//! painter order, before fog, depth normalization and dynamic cliff addresses.
//! Between two cliffs, faces of one GPU program stand together: in map order
//! nearly every face would change the program and cost a draw call of its own.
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
    painted: Vec<usize>,
    order: Vec<usize>,
    packets: Vec<Sprite>,
    inputs: Option<Inputs>,
}

impl GroundPackets {
    pub(crate) fn resident_bytes(&self) -> usize {
        (self.painted.capacity() + self.order.capacity()) * size_of::<usize>()
            + self.packets.capacity() * size_of::<Sprite>()
            + self.inputs.as_ref().map_or(0, |key| {
                (key.ground.centers.capacity() + key.ground.farms.capacity())
                    * size_of::<[f64; 2]>()
            })
    }

    fn append(&mut self, run: &mut Vec<(usize, Sprite)>) {
        for (index, packet) in run.drain(..) {
            self.order.push(index);
            self.packets.push(packet);
        }
    }

    fn prepare(&mut self, plan: &PreparedTerrain, art: &GameArt, inputs: Inputs) {
        if self.inputs.as_ref() == Some(&inputs) {
            return;
        }
        let faces = plan.geometry();
        if self.painted.is_empty() {
            let depths: Vec<_> = faces.iter().map(world_layers::triangle_depth).collect();
            self.painted.extend(0..faces.len());
            // Same depth and original-index tie break as LayerSort.
            self.painted
                .sort_unstable_by(|&a, &b| depths[a].total_cmp(&depths[b]).then(a.cmp(&b)));
        }
        self.order.clear();
        self.packets.clear();
        self.order.reserve_exact(faces.len());
        self.packets.reserve_exact(faces.len());
        let mut mixed = Vec::new();
        for position in 0..self.painted.len() {
            let index = self.painted[position];
            let mut face = faces[index];
            inputs.ground.apply(&mut face);
            inputs.ground.farm(&mut face, art);
            let packet = crate::web::surface_instance(&face, inputs.viewport, inputs.depth_origin);
            // Ground is opaque and its faces share only edges, so the depth
            // test alone places it. Cliff art has soft edges and keeps its
            // place among the ground drawn before and after it.
            if face.skirt && face.tint == 13 {
                self.append(&mut mixed);
            } else if packet.mixes_ground() {
                mixed.push((index, packet));
                continue;
            }
            self.order.push(index);
            self.packets.push(packet);
        }
        self.append(&mut mixed);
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
                .map(|(&index, &packet)| {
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

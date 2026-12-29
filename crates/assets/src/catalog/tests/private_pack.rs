//! Explicit native metadata packing proof. Original manifests are never fixtures.
use super::{
    MAX_REVIEWED_FRAMES, OPTIONAL_RESOURCE_SOURCES, OPTIONAL_TERRAIN_SOURCES,
    REQUIRED_RENDER_SOURCES,
    packing::{
        AtlasDomain, FrameExtent, MAX_FRAME_EXTENT, MAX_LOGICAL_FRAMES, PAGE_SIDE,
        pack_resident_frames,
    },
};
use crate::pack::Manifest;
use selection::{actor_frames, actor_frames_of, actor_sources};
use std::io::Read;

const MAX_MANIFEST_BYTES: u64 = 128 * 1024 * 1024;

#[path = "private_castle.rs"]
mod castle;
#[path = "private_occupancy.rs"]
mod occupancy;
#[path = "private_selection.rs"]
mod selection;

fn reviewed_sources(
    actors: &[super::units::ActorSource],
) -> impl Iterator<
    Item = (
        String,
        u32,
        AtlasDomain,
        usize,
        Option<super::units::ActorSource>,
    ),
> + '_ {
    REQUIRED_RENDER_SOURCES
        .iter()
        .chain(&OPTIONAL_RESOURCE_SOURCES)
        .chain(&OPTIONAL_TERRAIN_SOURCES)
        .map(|s| {
            (
                s.manifest_source(),
                s.frames,
                // No reviewed sheet is team-masked: every unit is an actor.
                if s.terrain_topology.is_some() {
                    AtlasDomain::Terrain
                } else {
                    AtlasDomain::Shared
                },
                1,
                None,
            )
        })
        .chain(
            actors
                .iter()
                .enumerate()
                .filter(move |(index, _)| !selection::duplicate_actor(actors, *index))
                .map(|(index, s)| {
                    (
                        s.manifest_source(),
                        s.frames(),
                        if super::runtime::actor_maskable(index) {
                            AtlasDomain::Objects
                        } else {
                            AtlasDomain::Shared
                        },
                        usize::from(s.sample_step()),
                        Some(*s),
                    )
                }),
        )
}

// The DAT layers share sources with one another and the static catalogue.
fn append_buildings(
    manifest: &Manifest,
    selected: &mut std::collections::BTreeSet<(String, u32)>,
    extents: &mut Vec<FrameExtent>,
    counts: &mut [usize; 2],
) -> Result<(), String> {
    for part in manifest
        .buildings
        .iter()
        .filter(|b| super::GAMEPLAY_BUILDING_IDS.contains(&b.unit_id))
        .flat_map(|b| {
            b.parts
                .iter()
                .chain(&b.construction)
                .chain(b.states.iter().flat_map(|s| &s.parts))
                .chain(b.damage.iter().flat_map(|d| &d.parts))
        })
        .filter(|p| p.available)
    {
        let wanted = u32::from(part.frames) * u32::from(part.angles);
        if part.frames == 0 || part.angles == 0 || wanted > 16384 {
            return Err("invalid DAT building frame layout".into());
        }
        let mut frames = manifest
            .frames
            .iter()
            .filter(|f| f.source == part.source && f.frame < wanted)
            .collect::<Vec<_>>();
        frames.sort_by_key(|f| f.frame);
        if frames.len() != wanted as usize
            || frames.iter().enumerate().any(|(i, f)| f.frame != i as u32)
        {
            return Err("incomplete DAT building source".into());
        }
        for frame in frames {
            if selected.insert((frame.source.clone(), frame.frame)) {
                if let Some(location) = frame.native {
                    let chunk = manifest
                        .chunks
                        .get(usize::from(location.chunk))
                        .ok_or("missing native building chunk")?;
                    if frame.width == 0
                        || frame.height == 0
                        || frame.width > MAX_FRAME_EXTENT
                        || frame.height > MAX_FRAME_EXTENT
                        || location.length == 0
                        || u64::from(location.offset) + u64::from(location.length)
                            > u64::from(chunk.bytes)
                    {
                        return Err("invalid native building frame".into());
                    }
                    counts[1] += 1;
                    continue;
                }
                let page = manifest
                    .pages
                    .get(usize::from(frame.page))
                    .ok_or("missing building page")?;
                if page.width != PAGE_SIDE
                    || page.height != PAGE_SIDE
                    || u32::from(frame.x) + u32::from(frame.width) > u32::from(page.width)
                    || u32::from(frame.y) + u32::from(frame.height) > u32::from(page.height)
                {
                    return Err("invalid building source rectangle".into());
                }
                extents.push(FrameExtent {
                    domain: AtlasDomain::Objects,
                    width: frame.width,
                    height: frame.height,
                });
                counts[1] += 1;
            }
        }
    }
    Ok(())
}

fn prove(manifest: &Manifest) -> Result<(usize, usize), String> {
    if manifest.version != 1
        || manifest.frames.len() > 2 * crate::pack::MAX_FRAMES
        || manifest.pages.len() > 512
    {
        return Err("unsupported or oversized manifest".into());
    }
    let mut extents = Vec::new();
    let sources = selection::Sources::new(manifest);
    let mut selected = std::collections::BTreeSet::new();
    let mut streamed = 0;
    let mut counts = [0_usize; 2];
    // Validate complete prefixes, then pack the client's actual selection:
    // the drawn reviewed sheets and the sampled native actor/projectile cells.
    // Neutral/owned palette copies still occupy separate semantic entries.
    let actors = actor_sources(manifest)?;
    for (identity, count, domain, step, actor) in reviewed_sources(&actors) {
        if actor.is_some_and(|s| s.is_native()) && sources.get(&identity).len() != count as usize {
            return Err("unsupported native hero topology".into());
        }
        let frames = sources.prefix(&identity, count);
        if frames.len() != count as usize
            || frames
                .iter()
                .enumerate()
                .any(|(index, frame)| frame.frame != index as u32)
        {
            return Err(format!("missing or duplicate reviewed prefix: {identity}"));
        }
        // Each semantic actor keeps its own complete native direction blocks.
        let drawn = actor.map(|source| {
            let mut copies = vec![0_usize; frames.len()];
            for row in 0..source.rows() {
                for phase in
                    (0..usize::from(source.stride)).step_by(usize::from(source.sample_step()))
                {
                    copies[source.source_frame(row, phase)] += 1;
                }
            }
            copies
        });
        for (number, &frame) in frames.iter().enumerate() {
            // The one-cell stone is copied into five semantic facing rows.
            let copies = drawn
                .as_ref()
                .map_or(usize::from(number % step == 0), |cells| cells[number]);
            if copies > 0 {
                selected.insert((frame.source.clone(), frame.frame));
                counts[usize::from(domain != AtlasDomain::Terrain)] += copies;
            }
            if frame.native.is_some() {
                selection::check_stream(manifest, frame)?;
                streamed += copies;
                continue;
            }
            let page = manifest
                .pages
                .get(usize::from(frame.page))
                .ok_or("missing source page")?;
            if page.width != PAGE_SIDE
                || page.height != PAGE_SIDE
                || u32::from(frame.x) + u32::from(frame.width) > u32::from(page.width)
                || u32::from(frame.y) + u32::from(frame.height) > u32::from(page.height)
            {
                return Err("invalid source rectangle".into());
            }
            for _ in 0..copies {
                extents.push(FrameExtent {
                    domain,
                    width: frame.width,
                    height: frame.height,
                });
            }
        }
    }
    let actor_count = actor_frames_of(&actors);
    // Every reviewed cell is drawn: 115 objects beside the ground sheets.
    if extents.len() + streamed != MAX_REVIEWED_FRAMES as usize + actor_count
        || counts != [1474, 115 + actor_count]
    {
        return Err("incomplete semantic selection".into());
    }
    append_buildings(manifest, &mut selected, &mut extents, &mut counts)?;
    for building in manifest
        .buildings
        .iter()
        .filter(|b| super::GAMEPLAY_BUILDING_IDS.contains(&b.unit_id))
    {
        let Some(slp) = building.foundation_slp else {
            continue;
        };
        if REQUIRED_RENDER_SOURCES
            .iter()
            .chain(&OPTIONAL_TERRAIN_SOURCES)
            .any(|s| s.id as i32 == slp)
        {
            continue;
        }
        let source = format!("terrain.drs:[32, 112, 108, 115]:{slp}");
        let [columns, rows] = building.foundation_size;
        let count = u32::from(columns) * u32::from(rows);
        for number in 0..count {
            let frame = manifest
                .frames
                .iter()
                .find(|f| f.source == source && f.frame == number)
                .ok_or("missing DAT foundation frame")?;
            if selected.insert((frame.source.clone(), frame.frame)) {
                extents.push(FrameExtent {
                    domain: AtlasDomain::Terrain,
                    width: frame.width,
                    height: frame.height,
                });
                counts[0] += 1;
            }
        }
    }
    selection::append(manifest, &sources, &mut extents, &mut counts)?;
    let placements = pack_resident_frames(&extents).map_err(|error| error.to_string())?;
    if placements.len() != extents.len() {
        return Err("truncated placements".into());
    }
    let mut occupied = occupancy::Occupied::default();
    for (frame, placed) in extents.iter().zip(&placements) {
        let correct_domain = match frame.domain {
            AtlasDomain::Terrain => placed.page < 2,
            AtlasDomain::Objects => {
                (2..5).contains(&placed.page) || (placed.page >= 8 && placed.page % 2 == 0)
            }
            AtlasDomain::Shared => placed.page < 5 || (placed.page >= 8 && placed.page % 2 == 0),
        };
        if !correct_domain
            || placed.width != frame.width
            || placed.height != frame.height
            || placed.x < 2
            || placed.y < 2
            || u32::from(placed.x) + u32::from(placed.width) >= u32::from(PAGE_SIDE)
            || u32::from(placed.y) + u32::from(placed.height) >= u32::from(PAGE_SIDE)
        {
            return Err("invalid runtime placement".into());
        }
        occupied.insert(*placed)?;
    }
    if extents.len() > MAX_LOGICAL_FRAMES || placements.iter().any(|p| p.page >= 64) {
        return Err("physical budget changed".into());
    }
    Ok((counts[0], counts[1]))
}

#[test]
#[ignore = "explicit private manifest required; run with --ignored and AOE_REVIEWED_PACK_MANIFEST"]
fn original_manifest_all_reviewed_frames_fit_bounded_atlas()
-> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var_os("AOE_REVIEWED_PACK_MANIFEST")
        .ok_or("AOE_REVIEWED_PACK_MANIFEST is required")?;
    let path = std::path::PathBuf::from(path);
    let file = std::fs::File::open(&path)?;
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("manifest exceeds 64MiB".into());
    }
    let mut manifest: Manifest = serde_json::from_slice(&bytes)?;
    selection::overlay(&path, &mut manifest)?;
    let (terrain, objects) = prove(&manifest)?;
    eprintln!(
        "private metadata proof input={} selected={} terrain={} objects={} max_layers={} max_bytes={}",
        manifest.input_hash,
        terrain + objects,
        terrain,
        objects,
        64,
        64 * 2048 * 2048 * 4_u64
    );
    Ok(())
}

#[test]
fn portable_proof_rejects_missing_duplicate_and_corrupt_source_rectangles() {
    let mut manifest = synthetic_manifest();
    assert_eq!(prove(&manifest).unwrap(), (1474, 115 + actor_frames()));
    let saved = manifest.frames[0].clone();
    manifest.frames[0].frame = 1;
    assert!(prove(&manifest).is_err());
    manifest.frames[0] = saved.clone();
    manifest.frames[0].width = 0;
    assert!(prove(&manifest).is_err());
    manifest.frames[0] = saved.clone();
    manifest.frames[0].width = 2045;
    assert!(prove(&manifest).is_err());
    manifest.frames[0] = saved.clone();
    manifest.frames[0].page = u16::MAX;
    assert!(prove(&manifest).is_err());
    manifest.frames[0] = saved.clone();
    manifest.frames[0].x = PAGE_SIDE;
    assert!(prove(&manifest).is_err());
    manifest.frames[0] = saved;
    manifest.frames.pop();
    assert!(prove(&manifest).is_err());
}

fn synthetic_manifest() -> Manifest {
    let page = crate::pack::AtlasPage {
        color: "fixture.png".into(),
        color_hash: String::new(),
        player: "fixture.png".into(),
        player_hash: String::new(),
        shadow: "fixture.png".into(),
        shadow_hash: String::new(),
        outline: "fixture.png".into(),
        outline_hash: String::new(),
        width: PAGE_SIDE,
        height: PAGE_SIDE,
    };
    let mut manifest = Manifest {
        animals: Vec::new(),
        terrains: Vec::new(),
        chunks: Vec::new(),
        version: 1,
        converter: "synthetic".into(),
        input_hash: "synthetic-not-original-proof".into(),
        pages: vec![page],
        frames: Vec::new(),
        buildings: Vec::new(),
        building_data: "00".into(),
    };
    let mut seen = std::collections::BTreeSet::new();
    for (identity, count, _, _, _) in reviewed_sources(&super::units::SPRITES) {
        // Neutral sheep reuse each owned source with another runtime palette.
        // A source manifest contains those frames once.
        if !seen.insert(identity.clone()) {
            continue;
        }
        for frame in 0..count {
            manifest.frames.push(crate::pack::FrameRecord {
                native: None,
                source: identity.clone(),
                source_hash: String::new(),
                frame,
                page: 0,
                x: 0,
                y: 0,
                width: 2,
                height: 2,
                anchor_x: -7,
                anchor_y: 175,
            });
        }
    }
    manifest
}

#[test]
fn private_proof_covers_house_variants_and_all_construction_angles() {
    let mut manifest = synthetic_manifest();
    let part = |slp, frames, angles| crate::dat::BuildingPart {
        graphic_id: slp,
        slp_id: slp,
        source: format!("fixture:{slp}"),
        available: true,
        frames,
        angles,
        primary: true,
        replay_delay: 0.0,
        frame_rate: 0.0,
        offset: [0; 2],
        misplacement: [0.0; 2],
        layer: 20,
    };
    manifest.buildings.push(crate::dat::BuildingComposition {
        unit_id: 70,
        footprint: [2.0; 2],
        foundation_terrain: 2,
        foundation_slp: None,
        foundation_size: [0; 2],
        parts: vec![part(2223, 3, 1)],
        states: Vec::new(),
        construction: (236..=239).map(|slp| part(slp, 1, 3)).collect(),
        damage: Vec::new(),
    });
    for slp in [2223, 236, 237, 238, 239] {
        for frame in 0..3 {
            let mut record = manifest.frames[0].clone();
            record.source = format!("fixture:{slp}");
            record.frame = frame;
            manifest.frames.push(record);
        }
    }
    assert_eq!(prove(&manifest).unwrap(), (1474, 115 + actor_frames() + 15));
    // Exercise every house cell against the same validation, without
    // cloning and repacking the unrelated actor catalogue for each fault.
    manifest.frames = manifest.frames.split_off(manifest.frames.len() - 15);
    let check =
        |m: &Manifest| append_buildings(m, &mut Default::default(), &mut Vec::new(), &mut [0; 2]);
    check(&manifest).unwrap();
    for index in 0..manifest.frames.len() {
        let saved = manifest.frames.remove(index);
        assert!(check(&manifest).is_err(), "missing record {index}");
        manifest.frames.insert(index, saved.clone());
        manifest.frames.push(saved.clone());
        assert!(check(&manifest).is_err(), "duplicate record {index}");
        manifest.frames.pop();
        manifest.frames[index].x = PAGE_SIDE;
        assert!(check(&manifest).is_err(), "invalid rectangle {index}");
        manifest.frames[index] = saved;
    }
}

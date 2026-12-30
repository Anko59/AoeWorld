//! Match the runtime's supplemental building and ambient selections.
use super::*;
use crate::catalog::units::{ActorSource, wildlife::with_clips};
use crate::pack::{FrameRecord, frame_chunks};
use std::collections::{BTreeMap, BTreeSet};

/// One lookup per animation, even when the proof checks the entire Gaia roster.
pub(super) struct Sources<'a>(BTreeMap<&'a str, Vec<&'a FrameRecord>>);

impl<'a> Sources<'a> {
    pub(super) fn new(manifest: &'a Manifest) -> Self {
        let mut sources = BTreeMap::<_, Vec<_>>::new();
        for f in &manifest.frames {
            sources.entry(f.source.as_str()).or_default().push(f);
        }
        for source in sources.values_mut() {
            source.sort_unstable_by_key(|f| f.frame);
        }
        Self(sources)
    }
    pub(super) fn get(&self, source: &str) -> &[&'a FrameRecord] {
        self.0.get(source).map_or(&[], Vec::as_slice)
    }
    pub(super) fn prefix(&self, source: &str, count: u32) -> &[&'a FrameRecord] {
        let cells = self.get(source);
        &cells[..cells.partition_point(|f| f.frame < count)]
    }
}

pub(super) fn check_stream(manifest: &Manifest, f: &FrameRecord) -> Result<(), String> {
    let at = f.native.ok_or("missing stream location")?;
    let chunk = manifest
        .chunks
        .get(usize::from(at.chunk))
        .ok_or("missing native chunk")?;
    if f.page != 0
        || f.x != 0
        || f.y != 0
        || f.width == 0
        || f.height == 0
        || f.width > MAX_FRAME_EXTENT
        || f.height > MAX_FRAME_EXTENT
        || at.length == 0
        || u64::from(at.offset) + u64::from(at.length) > u64::from(chunk.bytes)
    {
        return Err("invalid native frame".into());
    }
    Ok(())
}

pub(super) fn append(
    manifest: &Manifest,
    sources: &Sources<'_>,
    extents: &mut Vec<FrameExtent>,
    counts: &mut [usize; 2],
) -> Result<(), String> {
    let present = |source: &str| !sources.get(source).is_empty();
    let native = |id| {
        manifest
            .buildings
            .iter()
            .any(|b| b.unit_id == id && b.parts.iter().any(|p| p.available))
    };
    let stages = |side| {
        let buildings: Vec<_> = manifest
            .buildings
            .iter()
            .filter(|b| b.footprint == [side; 2])
            .collect();
        !buildings.is_empty()
            && buildings
                .iter()
                .all(|b| b.construction.iter().any(|p| p.available))
    };
    let mut plan = crate::catalog::buildings::supplemental(present, native, stages, |id| {
        manifest
            .buildings
            .iter()
            .any(|b| b.unit_id == id && b.construction.iter().any(|p| p.available))
    });
    plan.extend(
        crate::catalog::runtime::FISHING
            .into_iter()
            .map(
                |(_, id, frames, step)| crate::catalog::buildings::Selection {
                    slot: 0,
                    source: format!("graphics.drs:[32, 112, 108, 115]:{id}"),
                    frames,
                    step,
                    take: usize::MAX,
                    resident: true,
                    required: false,
                },
            ),
    );
    for item in plan {
        if !present(&item.source) && !item.required {
            continue;
        }
        let frames = sources.prefix(&item.source, item.frames);
        if frames.len() != item.frames as usize
            || frames.iter().enumerate().any(|(i, f)| f.frame != i as u32)
        {
            return Err(format!("incomplete supplemental source: {}", item.source));
        }
        if !item.resident {
            continue;
        }
        for &frame in frames.iter().step_by(item.step).take(item.take) {
            let page = manifest
                .pages
                .get(usize::from(frame.page))
                .ok_or("missing supplemental page")?;
            if page.width != PAGE_SIDE
                || page.height != PAGE_SIDE
                || u32::from(frame.x) + u32::from(frame.width) > u32::from(page.width)
                || u32::from(frame.y) + u32::from(frame.height) > u32::from(page.height)
            {
                return Err("invalid supplemental rectangle".into());
            }
            let terrain = item.slot == 5;
            extents.push(FrameExtent {
                domain: crate::catalog::buildings::domain(item.slot),
                width: frame.width,
                height: frame.height,
            });
            counts[usize::from(!terrain)] += 1;
        }
    }
    Ok(())
}

pub(super) fn overlay(
    path: &std::path::Path,
    manifest: &mut Manifest,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = path
        .parent()
        .ok_or("missing pack directory")?
        .join("buildings");
    for folder in [&root, &root.join("actors")] {
        let file = std::fs::File::open(folder.join("manifest.json"))?;
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
        let mut extra = crate::pack::parse_manifest(&bytes)?;
        let page_offset = u16::try_from(manifest.pages.len())?;
        let chunk_offset = u16::try_from(manifest.chunks.len())?;
        for frame in &mut extra.frames {
            if let Some(at) = &mut frame.native {
                at.chunk = at.chunk.checked_add(chunk_offset).ok_or("chunk overflow")?;
            } else {
                frame.page = frame
                    .page
                    .checked_add(page_offset)
                    .ok_or("overlay page overflow")?;
            }
        }
        manifest.chunks.extend(extra.chunks);
        manifest.pages.extend(extra.pages);
        manifest.frames.extend(extra.frames);
        manifest.buildings.extend(extra.buildings);
        manifest.animals.extend(extra.animals);
    }
    let bytes = manifest
        .chunks
        .iter()
        .map(|c| u64::from(c.bytes))
        .sum::<u64>();
    if manifest.chunks.len() > frame_chunks::MAX_CHUNKS || bytes > frame_chunks::MAX_TOTAL_BYTES {
        return Err("stock chunks exceed loader bounds".into());
    }
    isolated_animals(manifest)?;
    Ok(())
}

/// A camera seeing a species may request only its own or shared animations.
fn isolated_animals(manifest: &Manifest) -> Result<(), String> {
    let mut users = BTreeMap::<String, BTreeSet<i16>>::new();
    let actors = actor_sources(manifest)?;
    let ids: BTreeSet<_> = aoe_core::AnimalKind::ALL
        .iter()
        .map(|k| k.rules().native_id as i16)
        .collect();
    for b in crate::de::unit_catalog::BINDINGS {
        if ids.contains(&b.unit) {
            let source = actors[b.pose as usize].manifest_source();
            users.entry(source).or_default().insert(b.unit);
        }
    }
    let mut chunks = BTreeMap::new();
    for frame in &manifest.frames {
        let species = users.get(&frame.source);
        if let Some(at) = frame.native {
            let group = chunks.entry(at.chunk).or_insert(species);
            if *group != species {
                return Err("native chunk crosses wildlife groups".into());
            }
        } else if species.is_some() {
            return Err("animal pixels loaded at startup".into());
        }
    }
    Ok(())
}

/// The actors as the client draws them with this pack.
pub(super) fn actor_sources(manifest: &Manifest) -> Result<Vec<ActorSource>, String> {
    Ok(with_clips(&manifest.animals)?)
}

pub(super) fn duplicate_actor(actors: &[ActorSource], index: usize) -> bool {
    let source = actors[index];
    actors[..index].iter().enumerate().any(|(i, old)| {
        old.id == source.id
            && old.stride == source.stride
            && old.sample_step() == source.sample_step()
            && super::super::runtime::actor_maskable(i)
                == super::super::runtime::actor_maskable(index)
    })
}

pub(super) fn actor_frames_of(actors: &[ActorSource]) -> usize {
    actors
        .iter()
        .enumerate()
        .filter(|(index, _)| !duplicate_actor(actors, *index))
        .map(|(_, s)| s.selected_frames())
        .sum()
}

/// Without a licensed pack: the test sheets.
pub(super) fn actor_frames() -> usize {
    actor_frames_of(&super::super::units::SPRITES)
}

#[test]
fn unsupported_captain_source_topology_is_rejected() {
    let mut manifest = super::synthetic_manifest();
    let mut extra = manifest
        .frames
        .iter()
        .find(|f| {
            f.source
                == super::super::units::SPRITES[super::super::units::Pose::CaptainStand as usize]
                    .manifest_source()
        })
        .expect("hero source")
        .clone();
    extra.frame = 721;
    manifest.frames.push(extra);
    assert!(
        super::prove(&manifest).is_err(),
        "unsupported hero source must be regenerated"
    );
    manifest.frames.pop();
}

#[test]
fn combined_pack_metadata_bounds_cover_two_individually_bounded_inputs() {
    let mut manifest = super::synthetic_manifest();
    let frame = manifest.frames[0].clone();
    manifest
        .frames
        .resize(2 * crate::pack::MAX_FRAMES + 1, frame);
    assert_eq!(
        super::prove(&manifest).unwrap_err(),
        "unsupported or oversized manifest"
    );
    manifest.frames.truncate(1);
    let page = manifest.pages[0].clone();
    manifest.pages.resize(513, page);
    assert_eq!(
        super::prove(&manifest).unwrap_err(),
        "unsupported or oversized manifest"
    );
}

#[test]
fn the_pack_proof_rejects_mixed_species_and_startup_animal_pixels() {
    use crate::catalog::units::{Pose, SPRITES};
    let frame = |pose: Pose, chunk| FrameRecord {
        source: SPRITES[pose as usize].manifest_source(),
        source_hash: String::new(),
        frame: 0,
        native: Some(frame_chunks::FrameLocation {
            chunk,
            offset: 0,
            length: 1,
        }),
        page: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        anchor_x: 0,
        anchor_y: 0,
    };
    let mut manifest = Manifest {
        animals: Vec::new(),
        terrains: Vec::new(),
        chunks: Vec::new(),
        version: 1,
        converter: "synthetic".into(),
        input_hash: String::new(),
        pages: Vec::new(),
        buildings: Vec::new(),
        building_data: "00".into(),
        frames: vec![
            frame(Pose::GoatStand, 0),
            frame(Pose::GoatWalk, 0),
            frame(Pose::LionStand, 1),
        ],
    };
    isolated_animals(&manifest).unwrap();
    manifest.frames[2] = frame(Pose::LionStand, 0);
    assert!(isolated_animals(&manifest).is_err());
    manifest.frames[2] = frame(Pose::VillagerStand, 0);
    assert!(isolated_animals(&manifest).is_err());
    manifest.frames[2] = frame(Pose::ZebraStand, 1);
    manifest.frames[2].native = None;
    assert!(isolated_animals(&manifest).is_err());
}

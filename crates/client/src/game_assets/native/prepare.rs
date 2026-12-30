//! Keep native semantic geometry while deduplicating resident pixel identities.
use super::*;

pub(in crate::game_assets) fn prepare(
    manifest: &Manifest,
    (selected, civilisation): (&[usize], &[usize]),
    maskable: &[bool],
    ranges: &[Option<std::ops::Range<usize>>],
    team: [u8; 3],
    placements: &[Placement],
    records: &mut [GameFrame],
) -> Result<Option<NativeFrames>, JsValue> {
    // Mark neutral ranges once, before the per-cell loop. A civilisation
    // animation or player-colour actor never has to scan the wildlife roster.
    let mut neutral = vec![false; selected.len()];
    for &pose in aoe_assets::catalog::units::wildlife::NEUTRAL {
        if let Some(Some(range)) = ranges.get(pose) {
            neutral[range.clone()].fill(true);
        }
    }
    let mut cells = Vec::new();
    // Lookup only: IDs and the cell vector keep first semantic encounter order.
    let mut source_ids = HashMap::new();
    let mut sources = demand::Sources::default();
    let mut identities = HashMap::new();
    for (semantic, &index) in selected.iter().chain(civilisation).enumerate() {
        let f = &manifest.frames[index];
        let Some(location) = f.native else {
            continue;
        };
        let cell = Cell {
            location,
            size: [f.width, f.height],
            owned: maskable.get(semantic).copied().unwrap_or(true),
            team: if neutral.get(semantic) == Some(&true) {
                [190, 190, 190]
            } else {
                team
            },
        };
        let id = if let Some(&id) = identities.get(&cell) {
            id
        } else {
            let id = cells.len() as u32 + 1;
            cells.push(cell);
            identities.insert(cell, id);
            id
        };
        let next = source_ids.len() as u32;
        let source = *source_ids.entry(f.source.as_str()).or_insert(next);
        sources.record(id, source, location.chunk);
        records[semantic].stream = id;
    }
    if cells.is_empty() {
        return Ok(None);
    }
    let mut native = NativeFrames::new(
        manifest.chunks.clone(),
        cells,
        placement::pages(placements) as u16,
    )?;
    native.sources = sources;
    Ok(Some(native))
}

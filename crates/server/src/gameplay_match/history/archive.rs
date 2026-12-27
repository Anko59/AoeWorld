use super::{
    MatchStatistics, PlayerId,
    index::{self, Reader},
    window::Window,
};
use aoe_simulation::{EncounterStatistics, RealmStatistics};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

const FANOUT: u64 = 8;
const LEVELS: u32 = 20;

pub(super) struct Writer {
    root: PathBuf,
    previous: Option<u64>,
    pending: BTreeMap<PlayerId, Vec<(u64, Window)>>,
    pub(super) whole: super::whole::Writer,
}

fn realm(root: &Path, player: PlayerId) -> PathBuf {
    root.join(player.0.to_string())
}

fn series(root: &Path, player: PlayerId, level: u32) -> PathBuf {
    realm(root, player).join(format!("level-{level}"))
}

fn pair(root: &Path, player: PlayerId, opponent: PlayerId) -> PathBuf {
    realm(root, player).join(format!("seat-{}", opponent.0))
}

impl Writer {
    pub(super) fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            previous: None,
            pending: BTreeMap::new(),
            whole: super::whole::Writer::new(root),
        }
    }

    pub(super) fn append(&mut self, sample: &MatchStatistics) -> io::Result<()> {
        let MatchStatistics {
            start,
            tick,
            realms,
            pairs,
        } = sample;
        let (start, tick) = (*start, *tick);
        if self.previous.is_some_and(|last| tick <= last) {
            return Ok(());
        }
        let gap = self
            .previous
            .filter(|&last| last < start)
            .map(|last| [last, start]);
        for row in realms {
            self.realm(start, tick, gap, row.clone())?;
        }
        self.pairs(tick, pairs)?;
        self.whole.kills(tick, pairs)?;
        self.previous = Some(tick);
        Ok(())
    }

    fn realm(
        &mut self,
        start: u64,
        tick: u64,
        gap: Option<[u64; 2]>,
        row: RealmStatistics,
    ) -> io::Result<()> {
        let player = row.player;
        let pending = self
            .pending
            .entry(player)
            .or_insert_with(|| Vec::with_capacity(3));
        if pending.is_empty() {
            fs::create_dir_all(realm(&self.root, player))?;
        }
        index::append(
            &series(&self.root, player, 0),
            tick,
            &(start, gap, row.clone()),
        )?;
        let mut window = Window::new(start, tick, gap, row);
        for level in 1..=LEVELS {
            let idx = (level - 1) as usize;
            if idx == pending.len() {
                pending.push((1, window));
                break;
            }
            let (n, current) = &mut pending[idx];
            if *n == 0 {
                *current = window;
            } else {
                current.merge(&window);
            }
            *n += 1;
            if *n < FANOUT {
                break;
            }
            *n = 0;
            index::append(&series(&self.root, player, level), tick, current)?;
            window = current.clone();
        }
        Ok(())
    }

    fn pairs(&self, tick: u64, rows: &[EncounterStatistics]) -> io::Result<()> {
        let mut changes = BTreeMap::<_, [u64; 6]>::new();
        for row in rows {
            let stance = usize::from(row.stance as u8).min(1);
            if row.outgoing_visible {
                let out = changes.entry((row.attacker, row.victim)).or_default();
                out[stance] += row.kills;
                out[4] += row.cargo;
            }
            if row.incoming_visible {
                let incoming = changes.entry((row.victim, row.attacker)).or_default();
                incoming[stance + 2] += row.kills;
                incoming[5] += row.cargo;
            }
        }
        for ((player, opponent), delta) in changes {
            fs::create_dir_all(realm(&self.root, player))?;
            let path = pair(&self.root, player, opponent);
            let previous = Reader::open(&path)?;
            let mut total = match previous {
                Some(mut reader) => reader.at(reader.len - 1)?,
                None => [0; 6],
            };
            for (sum, n) in total.iter_mut().zip(delta) {
                *sum += n;
            }
            index::append(&path, tick, &total)?;
            if total == delta {
                index::append(
                    &realm(&self.root, player).join("opponents"),
                    tick,
                    &opponent,
                )?;
            }
        }
        Ok(())
    }
}

fn partition(mut from: u64, until: u64, width: u64) -> Vec<(u64, u64)> {
    let mut blocks = Vec::new();
    while from < until {
        let mut span = width;
        while !from.is_multiple_of(span) || span > until - from {
            span /= FANOUT;
        }
        blocks.push((from, span));
        from += span;
    }
    blocks
}

pub(super) fn read(
    root: &Path,
    player: PlayerId,
    from: u64,
    until: u64,
    limit: usize,
) -> io::Result<Vec<Window>> {
    let Some(mut native) = Reader::open(&series(root, player, 0))? else {
        return Ok(Vec::new());
    };
    let from = native.lower(from)?;
    let until = native.lower(until.saturating_add(1))?;
    let mut width = 1;
    while (until.saturating_sub(from)).div_ceil(width) > (limit as u64 / 2).max(1)
        && until.saturating_sub(from) > limit as u64
    {
        width *= FANOUT;
    }
    let mut blocks = partition(from, until, width);
    while blocks.len() > limit && width < until.saturating_sub(from) {
        width *= FANOUT;
        blocks = partition(from, until, width);
    }
    let mut readers = BTreeMap::new();
    let mut result = Vec::with_capacity(blocks.len().min(limit));
    let stride = blocks.len().div_ceil(limit).max(1);
    for (at, (ordinal, span)) in blocks.into_iter().enumerate() {
        let window = if span == 1 {
            let (start, gap, row): (u64, Option<[u64; 2]>, RealmStatistics) = native.at(ordinal)?;
            let tick = native.tick(ordinal)?;
            Window::new(start, tick, gap, row)
        } else {
            let level = span.ilog(FANOUT);
            let reader = match readers.entry(level) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                    Reader::open(&series(root, player, level))?
                        .ok_or_else(|| io::Error::other("statistics index is incomplete"))?,
                ),
            };
            reader.at(ordinal / span)?
        };
        super::window::push_bounded(&mut result, window, stride, at);
    }
    Ok(result)
}

pub(super) fn encounter(
    root: &Path,
    player: PlayerId,
    opponent: PlayerId,
    tick: u64,
) -> io::Result<[u64; 6]> {
    Ok(match Reader::open(&pair(root, player, opponent))? {
        Some(mut reader) => reader.latest(tick)?.unwrap_or_default(),
        None => [0; 6],
    })
}

pub(super) fn opponents(
    root: &Path,
    player: PlayerId,
    until: u64,
) -> io::Result<BTreeSet<PlayerId>> {
    let Some(mut reader) = Reader::open(&realm(root, player).join("opponents"))? else {
        return Ok(BTreeSet::new());
    };
    let end = reader.lower(until.saturating_add(1))?;
    (0..end).map(|i| reader.at(i)).collect()
}

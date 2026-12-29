//! Sound banks inside packages, and where every recording lies.
use super::{Error, Graph, Package, fail, number, package::Entry, u32_at};
use std::{
    collections::HashMap,
    io::{Read, Seek},
};

/// Every open package with one index over the recordings of all of them.
pub struct Library<R> {
    packages: Vec<Package<R>>,
    media: HashMap<u32, (usize, Entry)>,
}

impl<R: Read + Seek> Library<R> {
    /// Index the packages and read the events of all their banks.
    /// `voice_switch` names the switch that chooses a civilisation's voice.
    pub fn open(
        inputs: impl IntoIterator<Item = R>,
        voice_switch: &str,
    ) -> Result<(Self, Graph), Error> {
        let mut library = Self {
            packages: Vec::new(),
            media: HashMap::new(),
        };
        let mut graph = Graph {
            voice_switch: number(voice_switch),
            ..Graph::default()
        };
        for input in inputs {
            let mut package = Package::open(input)?;
            let index = library.packages.len();
            let (banks, mut media) = (package.banks.clone(), package.media.clone());
            for bank in banks {
                media.extend(read_bank(&mut package, bank, &mut graph)?);
            }
            for entry in media {
                // A bank may hold only the start of a recording that also lies whole beside it.
                let known = library.media.entry(entry.id).or_insert((index, entry));
                if entry.len > known.1.len {
                    *known = (index, entry);
                }
            }
            library.packages.push(package);
        }
        graph.link();
        Ok((library, graph))
    }

    /// The installed bytes of one recording, or nothing when no package has it.
    pub fn recording(&mut self, id: u32) -> Result<Option<Vec<u8>>, Error> {
        let Some(&(package, entry)) = self.media.get(&id) else {
            return Ok(None);
        };
        self.packages[package]
            .read(entry.offset, entry.len)
            .map(Some)
    }
}

fn read_bank<R: Read + Seek>(
    package: &mut Package<R>,
    bank: Entry,
    graph: &mut Graph,
) -> Result<Vec<Entry>, Error> {
    let (mut index, mut data) = (Vec::new(), None);
    let (mut at, end) = (bank.offset, bank.offset + bank.len as u64);
    while at + 8 <= end {
        let head = package.read(at, 8)?;
        let len = u32_at(&head, 4)? as usize;
        let body = at + 8;
        if body + len as u64 > end {
            return Err(fail(0, format!("a chunk leaves bank {}", bank.id)));
        }
        match &head[..4] {
            b"DIDX" => index = package.read(body, len)?,
            b"DATA" => data = Some((body, len)),
            b"HIRC" => graph.add(&package.read(body, len)?)?,
            _ => {}
        }
        at = body + len as u64;
    }
    let (start, size) = data.unwrap_or_default();
    index
        .as_chunks::<12>()
        .0
        .iter()
        .map(|row| {
            let (offset, len) = (u32_at(row, 4)? as usize, u32_at(row, 8)? as usize);
            if offset.checked_add(len).is_none_or(|end| end > size) {
                return Err(fail(0, format!("a recording leaves bank {}", bank.id)));
            }
            Ok(Entry {
                id: u32_at(row, 0)?,
                offset: start + offset as u64,
                len,
            })
        })
        .collect()
}

//! Append-only entries. Readers ignore a partially written index record.
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

const ENTRY: u64 = 24;
/// No row is this long: a damaged index asks for no memory it cannot fill.
const LONGEST_ROW: u64 = 16 << 20;

pub(super) fn append<T: Serialize>(path: &Path, tick: u64, value: &T) -> io::Result<()> {
    let bytes = postcard::to_allocvec(value).map_err(io::Error::other)?;
    let mut data = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path.with_extension("rows"))?;
    let offset = data.metadata()?.len();
    data.write_all(&bytes)?;
    let mut index = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path.with_extension("index"))?;
    let mut entry = [0; ENTRY as usize];
    for (field, value) in
        entry
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip([tick, offset, bytes.len() as u64])
    {
        field.copy_from_slice(&value.to_le_bytes());
    }
    index.write_all(&entry)
}

pub(super) struct Reader {
    index: File,
    rows: File,
    pub len: u64,
}

impl Reader {
    pub fn open(path: &Path) -> io::Result<Option<Self>> {
        match File::open(path.with_extension("index")) {
            Ok(index) => {
                let len = index.metadata()?.len() / ENTRY;
                let rows = File::open(path.with_extension("rows"))?;
                Ok(Some(Self { index, rows, len }))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn entry(&mut self, ordinal: u64) -> io::Result<[u64; 3]> {
        self.index.seek(SeekFrom::Start(ordinal * ENTRY))?;
        let mut bytes = [0; ENTRY as usize];
        self.index.read_exact(&mut bytes)?;
        let [tick, offset, size] = bytes.as_chunks::<8>().0 else {
            return Err(io::Error::other("invalid statistics index record"));
        };
        Ok([tick, offset, size].map(|value| u64::from_le_bytes(*value)))
    }

    pub fn tick(&mut self, ordinal: u64) -> io::Result<u64> {
        Ok(self.entry(ordinal)?[0])
    }

    pub fn lower(&mut self, tick: u64) -> io::Result<u64> {
        let (mut from, mut until) = (0, self.len);
        while from < until {
            let m = from + (until - from) / 2;
            if self.entry(m)?[0] < tick {
                from = m + 1;
            } else {
                until = m;
            }
        }
        Ok(from)
    }

    pub fn at<T: DeserializeOwned>(&mut self, ordinal: u64) -> io::Result<T> {
        let [_, at, size] = self.entry(ordinal)?;
        if size > LONGEST_ROW {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "statistics row exceeds its size bound",
            ));
        }
        let mut bytes = vec![0; size as usize];
        self.rows.seek(SeekFrom::Start(at))?;
        self.rows.read_exact(&mut bytes)?;
        postcard::from_bytes(&bytes).map_err(io::Error::other)
    }

    pub fn latest<T: DeserializeOwned>(&mut self, tick: u64) -> io::Result<Option<T>> {
        self.lower(tick.saturating_add(1))?
            .checked_sub(1)
            .map(|i| self.at(i))
            .transpose()
    }
}

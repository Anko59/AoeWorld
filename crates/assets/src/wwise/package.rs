//! AKPK packages: a directory of banks and recordings, each read by its range.
use super::{Error, array, fail, u32_at};
use std::io::{Read, Seek, SeekFrom};

const MAX_ENTRIES: usize = 1 << 16;
/// The largest bank data the reader keeps in memory at once.
pub(super) const MAX_READ: usize = 32 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub id: u32,
    pub offset: u64,
    pub len: usize,
}

pub struct Package<R> {
    input: R,
    len: u64,
    pub(super) banks: Vec<Entry>,
    pub(super) media: Vec<Entry>,
}

impl<R: Read + Seek> Package<R> {
    pub fn open(mut input: R) -> Result<Self, Error> {
        let len = input.seek(SeekFrom::End(0))?;
        let mut package = Self {
            input,
            len,
            banks: Vec::new(),
            media: Vec::new(),
        };
        let head = package.read(0, 28)?;
        if array::<4>(&head, 0)? != *b"AKPK" {
            return Err(fail(0, "not a sound package"));
        }
        let [languages, banks, media] = [
            u32_at(&head, 12)? as usize,
            u32_at(&head, 16)? as usize,
            u32_at(&head, 20)? as usize,
        ];
        let directory = package.read(28 + languages as u64, banks.saturating_add(media))?;
        package.banks = package.table(directory.get(..banks))?;
        package.media = package.table(directory.get(banks..))?;
        Ok(package)
    }

    pub(super) fn read(&mut self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        if len > MAX_READ
            || offset
                .checked_add(len as u64)
                .is_none_or(|end| end > self.len)
        {
            return Err(fail(
                0,
                format!("range {offset}+{len} is outside the package"),
            ));
        }
        self.input.seek(SeekFrom::Start(offset))?;
        let mut bytes = vec![0; len];
        self.input.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    fn table(&self, bytes: Option<&[u8]>) -> Result<Vec<Entry>, Error> {
        let bytes = bytes.ok_or_else(|| fail(0, "truncated directory"))?;
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        let count = u32_at(bytes, 0)? as usize;
        if count > MAX_ENTRIES || bytes.len() < 4 + count * 20 {
            return Err(fail(0, format!("{count} directory entries")));
        }
        (0..count)
            .map(|index| {
                let field = |n: usize| u32_at(bytes, 4 + index * 20 + n * 4);
                let entry = Entry {
                    id: field(0)?,
                    offset: u64::from(field(1)?) * u64::from(field(3)?),
                    len: field(2)? as usize,
                };
                if entry.offset + entry.len as u64 > self.len {
                    return Err(fail(0, format!("entry {} leaves the package", entry.id)));
                }
                Ok(entry)
            })
            .collect()
    }
}

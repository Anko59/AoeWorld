//! Vorbis bit order: the lowest bit of each byte first.
use super::{Error, fail};

pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    pub fn left(&self) -> usize {
        self.bytes.len() * 8 - self.at
    }

    pub fn take(&mut self, bits: u32) -> Result<u32, Error> {
        if self.left() < bits as usize {
            return Err(fail(self.at / 8, "a packet ends too early"));
        }
        let mut value = 0;
        for bit in 0..bits {
            value |= u32::from(self.bytes[self.at / 8] >> (self.at % 8) & 1) << bit;
            self.at += 1;
        }
        Ok(value)
    }
}

#[derive(Default)]
pub(super) struct Writer {
    bytes: Vec<u8>,
    bits: usize,
}

impl Writer {
    pub fn put(&mut self, value: u32, bits: u32) {
        for bit in 0..bits {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if value >> bit & 1 == 1 {
                self.bytes[self.bits / 8] |= 1 << (self.bits % 8);
            }
            self.bits += 1;
        }
    }

    /// Read a field and write it on unchanged.
    pub fn copy(&mut self, from: &mut Reader<'_>, bits: u32) -> Result<u32, Error> {
        let value = from.take(bits)?;
        self.put(value, bits);
        Ok(value)
    }

    pub fn rest(&mut self, from: &mut Reader<'_>) -> Result<(), Error> {
        while from.left() > 0 {
            let bits = from.left().min(32) as u32;
            self.copy(from, bits)?;
        }
        Ok(())
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

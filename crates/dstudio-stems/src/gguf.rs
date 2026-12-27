//! Reads the weights of a model from a GGUF file.

use crate::StemsError;
use std::collections::HashMap;
use std::io::Read;

/// The numbers of one layer. `dims` runs from the innermost to the outermost.
#[derive(Debug, Clone, Default)]
pub struct Tensor {
    pub dims: Vec<usize>,
    pub data: Vec<f32>,
}

pub type Weights = HashMap<String, Tensor>;

/// More than any model has; a damaged file must not ask for all of the memory.
const MOST: u64 = 1 << 28;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: u64) -> Result<&'a [u8], StemsError> {
        let n = usize::try_from(n).ok().filter(|&n| n <= self.0.len()).ok_or(StemsError::Damaged)?;
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn u32(&mut self) -> Result<u32, StemsError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| StemsError::Damaged)?))
    }
    fn u64(&mut self) -> Result<u64, StemsError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().map_err(|_| StemsError::Damaged)?))
    }
    fn string(&mut self) -> Result<String, StemsError> {
        let n = self.u64()?;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    /// Steps over a value of the header; nothing there is needed.
    fn skip(&mut self, kind: u32) -> Result<(), StemsError> {
        match kind {
            0 | 1 | 7 => self.take(1).map(drop),
            2 | 3 => self.take(2).map(drop),
            4..=6 => self.take(4).map(drop),
            10..=12 => self.take(8).map(drop),
            8 => self.string().map(drop),
            9 => {
                let (kind, n) = (self.u32()?, self.u64()?);
                if kind == 9 {
                    return Err(StemsError::Damaged);
                }
                (0..n).try_for_each(|_| self.skip(kind))
            }
            _ => Err(StemsError::Damaged),
        }
    }
}

pub fn read(mut from: impl Read) -> Result<Weights, StemsError> {
    let mut bytes = Vec::new();
    from.read_to_end(&mut bytes)?;
    let mut r = Reader(&bytes);
    if r.take(4)? != b"GGUF" || !matches!(r.u32()?, 2 | 3) {
        return Err(StemsError::Damaged);
    }
    let (tensors, values) = (r.u64()?, r.u64()?);
    for _ in 0..values {
        r.string()?;
        let kind = r.u32()?;
        r.skip(kind)?;
    }
    let mut found = Vec::new();
    for _ in 0..tensors {
        let name = r.string()?;
        let n = r.u32()?;
        let dims = (0..n).map(|_| r.u64()).collect::<Result<Vec<_>, _>>()?;
        found.push((name, dims, r.u32()?, r.u64()?));
    }
    // The numbers start at the next multiple of 32 bytes.
    let start = (bytes.len() - r.0.len()).next_multiple_of(32);
    let data = bytes.get(start..).ok_or(StemsError::Damaged)?;
    let mut weights = Weights::new();
    for (name, dims, kind, at) in found {
        let count = dims.iter().try_fold(1u64, |a, &d| a.checked_mul(d)).filter(|&n| n <= MOST).ok_or(StemsError::Damaged)?;
        let mut here = Reader(data);
        here.take(at)?;
        let numbers = match kind {
            0 => here.take(count * 4)?.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
            1 => here.take(count * 2)?.chunks_exact(2).map(|b| half(u16::from_le_bytes([b[0], b[1]]))).collect(),
            _ => return Err(StemsError::Damaged),
        };
        weights.insert(name, Tensor { dims: dims.iter().map(|&d| d as usize).collect(), data: numbers });
    }
    Ok(weights)
}

/// A 16-bit float as a 32-bit one.
fn half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exponent, fraction) = (i32::from(h >> 10 & 0x1f), f32::from(h & 0x3ff));
    sign * match exponent {
        0 => fraction * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + fraction / 1024.0) * 2f32.powi(e - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_and_damaged_files() {
        assert_eq!([0x3c00, 0xc000, 0x3555, 0x0001].map(half), [1.0, -2.0, 0.333_251_95, 5.960_464_5e-8]);
        assert!(read(&b"GGUF\x03\0\0\0\xff\xff\xff\xff\xff\xff\xff\xff"[..]).is_err());
        assert!(read(&b"RIFF"[..]).is_err());
    }
}

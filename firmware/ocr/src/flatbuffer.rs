//! Minimal bounds-checked reader for the FlatBuffers format.

use crate::Error;

type Result<T> = core::result::Result<T, Error>;

fn bytes<const N: usize>(data: &[u8], pos: usize) -> Result<[u8; N]> {
    let end = pos.checked_add(N).ok_or(Error::Malformed)?;
    let slice = data.get(pos..end).ok_or(Error::Malformed)?;
    slice.try_into().map_err(|_| Error::Malformed)
}

fn read_u32(data: &[u8], pos: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(bytes(data, pos)?) as usize)
}

/// Follows the relative offset stored at `pos`.
fn follow(data: &[u8], pos: usize) -> Result<usize> {
    pos.checked_add(read_u32(data, pos)?).ok_or(Error::Malformed)
}

#[derive(Clone, Copy)]
pub struct Table<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Table<'a> {
    pub fn root(data: &'a [u8]) -> Result<Self> {
        Ok(Self { data, pos: follow(data, 0)? })
    }

    /// Position of a field, or `None` when it has its default value.
    fn field(&self, index: usize) -> Result<Option<usize>> {
        let back = i64::from(i32::from_le_bytes(bytes(self.data, self.pos)?));
        let vtable = usize::try_from(self.pos as i64 - back).map_err(|_| Error::Malformed)?;
        let vtable_len = usize::from(u16::from_le_bytes(bytes(self.data, vtable)?));
        let slot = 4 + 2 * index;
        if slot + 2 > vtable_len {
            return Ok(None);
        }
        let offset = usize::from(u16::from_le_bytes(bytes(self.data, vtable + slot)?));
        Ok((offset != 0).then_some(self.pos + offset))
    }

    fn scalar<const N: usize>(&self, index: usize) -> Result<Option<[u8; N]>> {
        self.field(index)?.map(|pos| bytes(self.data, pos)).transpose()
    }

    pub fn i8(&self, index: usize, default: i8) -> Result<i8> {
        Ok(self.scalar(index)?.map_or(default, i8::from_le_bytes))
    }

    pub fn i32(&self, index: usize, default: i32) -> Result<i32> {
        Ok(self.scalar(index)?.map_or(default, i32::from_le_bytes))
    }

    pub fn f32(&self, index: usize, default: f32) -> Result<f32> {
        Ok(self.scalar(index)?.map_or(default, f32::from_le_bytes))
    }

    pub fn table(&self, index: usize) -> Result<Option<Table<'a>>> {
        let Some(pos) = self.field(index)? else { return Ok(None) };
        Ok(Some(Table { data: self.data, pos: follow(self.data, pos)? }))
    }

    pub fn tables(&self, index: usize) -> Result<Vector<'a>> {
        Ok(Vector { data: self.data, offsets: self.words(index)? })
    }

    pub fn bytes(&self, index: usize) -> Result<&'a [u8]> {
        Ok(self.words::<1>(index)?.as_flattened())
    }

    pub fn i32s(&self, index: usize) -> Result<impl Iterator<Item = i32> + use<'a>> {
        Ok(self.words(index)?.iter().map(|b| i32::from_le_bytes(*b)))
    }

    pub fn f32s(&self, index: usize) -> Result<impl Iterator<Item = f32> + use<'a>> {
        Ok(self.words(index)?.iter().map(|b| f32::from_le_bytes(*b)))
    }

    pub fn i64s(&self, index: usize) -> Result<impl Iterator<Item = i64> + use<'a>> {
        Ok(self.words(index)?.iter().map(|b| i64::from_le_bytes(*b)))
    }

    /// A vector of `N`-byte elements. An absent vector is an empty one.
    fn words<const N: usize>(&self, index: usize) -> Result<&'a [[u8; N]]> {
        let Some(field) = self.field(index)? else { return Ok(&[]) };
        let pos = follow(self.data, field)?;
        let len = read_u32(self.data, pos)?.checked_mul(N).ok_or(Error::Malformed)?;
        let content = self.data.get(pos + 4..).and_then(|rest| rest.get(..len));
        Ok(content.ok_or(Error::Malformed)?.as_chunks().0)
    }
}

/// A vector of tables.
#[derive(Clone, Copy)]
pub struct Vector<'a> {
    data: &'a [u8],
    offsets: &'a [[u8; 4]],
}

impl<'a> Vector<'a> {
    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    pub fn get(&self, index: usize) -> Result<Table<'a>> {
        let slot = self.offsets.get(index).ok_or(Error::Malformed)?;
        // Offsets are relative to where they are stored.
        let slot_pos = slot.as_ptr() as usize - self.data.as_ptr() as usize;
        Ok(Table { data: self.data, pos: follow(self.data, slot_pos)? })
    }
}

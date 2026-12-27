//! Reads the compressed data: symbols of variable length, and the numbers that follow them.

use alloc::vec;
use alloc::vec::Vec;

use crate::Error;

/// Symbols of at most this many bits are found at once. Almost all are.
const QUICK: u32 = 9;

pub struct Huffman {
    /// Length and symbol for each start of `QUICK` bits, or a length of 0 for longer ones.
    quick: Vec<(u8, u8)>,
    /// For each length, the first code of the next one, aligned on 16 bits.
    limits: [u32; 17],
    /// For each length, what to add to a code to find its symbol.
    offsets: [i32; 17],
    symbols: Vec<u8>,
}

impl Huffman {
    /// `counts`: how many symbols have codes of 1 to 16 bits.
    pub fn new(counts: &[u8], symbols: &[u8]) -> Option<Self> {
        let mut table = Self {
            quick: vec![(0, 0); 1 << QUICK],
            limits: [0; 17],
            offsets: [0; 17],
            symbols: symbols.into(),
        };
        let (mut code, mut index) = (0_u32, 0_usize);
        for (length, count) in (1_u32..).zip(counts) {
            table.offsets[length as usize] = index as i32 - code as i32;
            for _ in 0..*count {
                if length <= QUICK {
                    let shift = QUICK - length;
                    let start = (code << shift) as usize;
                    table.quick.get_mut(start..start + (1 << shift))?.fill((length as u8, symbols[index]));
                }
                code += 1;
                index += 1;
            }
            if code > 1 << length {
                return None;
            }
            table.limits[length as usize] = code << (16 - length);
            code <<= 1;
        }
        Some(table)
    }
}

pub struct Bits<'a> {
    data: &'a [u8],
    next: usize,
    /// The next bits, from the highest.
    ahead: u32,
    count: u32,
    /// Zeros added after the end of the data.
    added: u32,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, next: 0, ahead: 0, count: 0, added: 0 }
    }

    /// Makes at least 25 bits ready.
    fn fill(&mut self) {
        while self.count <= 24 {
            let byte = match (self.data.get(self.next), self.data.get(self.next + 1)) {
                // 0xFF is written with a zero after it. Otherwise it starts a mark, which ends the data.
                (Some(0xFF), Some(0)) => {
                    self.next += 2;
                    0xFF
                }
                (Some(&byte), _) if byte != 0xFF => {
                    self.next += 1;
                    byte
                }
                _ => {
                    self.added += 1;
                    0
                }
            };
            self.ahead |= u32::from(byte) << (24 - self.count);
            self.count += 8;
        }
    }

    fn skip(&mut self, count: u32) {
        self.ahead <<= count;
        self.count -= count;
    }

    pub fn symbol(&mut self, table: &Huffman) -> Option<u8> {
        if self.count < 16 {
            self.fill();
        }
        let (length, symbol) = table.quick[(self.ahead >> (32 - QUICK)) as usize];
        if length > 0 {
            self.skip(length.into());
            return Some(symbol);
        }
        let start = self.ahead >> 16;
        let length = (QUICK + 1..=16).find(|length| start < table.limits[*length as usize])?;
        let code = (start >> (16 - length)) as i32;
        self.skip(length);
        table.symbols.get(usize::try_from(code + table.offsets[length as usize]).ok()?).copied()
    }

    /// A number of `size` bits. Those that start with 0 are negative.
    pub fn number(&mut self, size: u8) -> i32 {
        let size = u32::from(size);
        if size == 0 {
            return 0;
        }
        if self.count < size {
            self.fill();
        }
        let value = (self.ahead >> (32 - size)) as i32;
        self.skip(size);
        if value < 1 << (size - 1) { value - (1 << size) + 1 } else { value }
    }

    /// Goes after the next restart mark.
    pub fn restart(&mut self) -> Result<(), Error> {
        let marks = self.data[self.next..].windows(2);
        let mark = marks.into_iter().position(|pair| pair[0] == 0xFF && matches!(pair[1], 0xD0..=0xD7));
        self.next += mark.ok_or(Error::Incomplete)? + 2;
        (self.ahead, self.count, self.added) = (0, 0, 0);
        Ok(())
    }

    /// Whether zeros were used in place of missing data. Up to 32 bits are only read in advance.
    pub fn exhausted(&self) -> bool {
        self.added * 8 > self.count
    }
}

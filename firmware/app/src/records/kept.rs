//! The last lines of the log, in memory that a restart does not erase: most troubles of the network end with one, and
//! the lines before it tell why. Only a power cut erases them.

/// The memory has random content after a power cut.
const MARK: u32 = 0x4C4F_4731;
/// The mark, then the length of the text.
const HEAD: usize = 8;

pub struct Kept(&'static mut [u8]);

impl Kept {
    /// Uses this memory, and returns what the start before left in it.
    pub fn open(memory: &'static mut [u8]) -> (Self, Option<String>) {
        let mut this = Self(memory);
        let text = this.text().map(|text| String::from_utf8_lossy(text).into_owned());
        if text.is_none() {
            this.0[..4].copy_from_slice(&MARK.to_le_bytes());
            this.set_length(0);
        }
        (this, text.filter(|text| !text.is_empty()))
    }

    /// Adds a line, in place of the oldest ones when there is no room left.
    pub fn add(&mut self, line: &str) {
        let (line, room) = (line.as_bytes(), self.0.len() - HEAD);
        let length = self.text().map_or(0, <[u8]>::len);
        if line.len() > room {
            return;
        }
        let mut length = length;
        if length + line.len() > room {
            // A quarter at once, so that not every line moves all the others.
            let least = (length + line.len() - room).max(room / 4).min(length);
            let text = &self.0[HEAD..HEAD + length];
            let from =
                text[least - 1..].iter().position(|byte| *byte == b'\n').map_or(length, |end| least + end);
            // A crash in between must not leave half of it.
            self.set_length(0);
            self.0.copy_within(HEAD + from..HEAD + length, HEAD);
            length -= from;
        }
        self.0[HEAD + length..HEAD + length + line.len()].copy_from_slice(line);
        self.set_length(length + line.len());
    }

    fn text(&self) -> Option<&[u8]> {
        let word = |at: usize| self.0.get(at..at + 4)?.try_into().ok().map(u32::from_le_bytes);
        let length = word(4)? as usize;
        self.0.get(HEAD..HEAD.checked_add(length)?).filter(|_| word(0) == Some(MARK))
    }

    fn set_length(&mut self, length: usize) {
        self.0[4..HEAD].copy_from_slice(&(length as u32).to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a restart leaves.
    fn restart(kept: Kept) -> (Kept, Option<String>) {
        Kept::open(kept.0)
    }

    #[test]
    fn the_lines_outlive_a_restart_but_not_a_power_cut() {
        let (mut kept, before) = Kept::open(vec![0x5A; 100].leak());
        assert_eq!(before, None);
        kept.add("one\n");
        kept.add("two\n");
        let (mut kept, before) = restart(kept);
        assert_eq!(before.as_deref(), Some("one\ntwo\n"));
        kept.add("three\n");
        assert_eq!(restart(kept).1.as_deref(), Some("one\ntwo\nthree\n"));
    }

    #[test]
    fn the_oldest_lines_leave_first() {
        let (mut kept, _) = Kept::open(vec![0; HEAD + 64].leak());
        for i in 0..50 {
            kept.add(&format!("line {i}\n"));
            let text = String::from_utf8(kept.text().unwrap().to_vec()).unwrap();
            assert!(text.starts_with("line ") && text.ends_with(&format!("line {i}\n")), "{text}");
            assert!(i < 8 || text.lines().count() >= 5, "{text}");
        }
        // One that is too long is only in the log itself.
        kept.add(&"x".repeat(65));
        assert!(kept.text().unwrap().ends_with(b"line 49\n"));
        kept.add(&"y".repeat(64));
        assert_eq!(kept.text().unwrap(), "y".repeat(64).as_bytes());
        // Without the end of a line, all of it leaves.
        kept.add("z\n");
        assert_eq!(kept.text().unwrap(), b"z\n");
    }
}

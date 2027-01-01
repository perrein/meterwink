//! The last lines of the log, kept in memory for the web interface.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Instant, SystemTime};

use log::{LevelFilter, Log, Metadata, Record, SetLoggerError};
use serde::Serialize;

use crate::Kept;
use crate::board::memory::LARGEST_INSIDE;
use crate::fields::words;
use crate::time::iso;

const LINES: usize = 200;
const LONGEST: usize = 300;
/// Any earlier time means that the clock was never set.
const FIRST_TIME: u64 = 1_750_000_000;

/// How much is logged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    Problems,
    #[default]
    Normal,
    /// Also what each digit was seen as, the messages sent, and what the libraries tell. For someone who looks for the
    /// cause of a problem: the interesting lines leave sooner.
    Everything,
}

words!(Detail { "problems" => Problems, "normal" => Normal, "everything" => Everything });

/// From now on. Our lines are told in more detail than those of the libraries, which tell a lot.
pub(crate) fn set_detail(detail: Detail) {
    log::set_max_level(match detail {
        Detail::Problems => LevelFilter::Warn,
        Detail::Normal => LevelFilter::Info,
        Detail::Everything => LevelFilter::Debug,
    });
}

struct Journal {
    /// Also gets each line.
    next: Box<dyn Log>,
    start: Instant,
    lines: Mutex<Lines>,
}

/// What a line is about, from the part of the firmware that tells it: the pages can show one kind only.
fn area(target: &str) -> &'static str {
    const AREAS: [(&str, &[&str]); 3] = [
        ("wifi", &["network", "wifi", "portal", "mdns", "sntp", "netif"]),
        ("reading", &["reading", "recognition", "camera", "lamp"]),
        ("sending", &["links", "mqtt", "http", "services"]),
    ];
    let is_of = |words: &[&str]| target.split("::").any(|part| words.contains(&part));
    AREAS.into_iter().find(|(_, words)| is_of(words)).map_or("device", |(area, _)| area)
}

#[derive(Default)]
struct Lines {
    /// Where a restart does not erase the last ones.
    kept: Option<Kept>,
    /// One after the other, in a single piece that is beside the chip: many small ones would take the fast
    /// memory.
    text: String,
    /// The length of each.
    lengths: VecDeque<usize>,
    /// How many of the last ones are not on the memory card yet.
    new: usize,
}

impl Lines {
    /// A new line.
    fn tell(&mut self, line: &str) {
        self.add(line);
        if let Some(kept) = &mut self.kept {
            kept.add(line);
        }
        self.new = (self.new + 1).min(LINES);
    }

    fn add(&mut self, line: &str) {
        if self.lengths.len() == LINES {
            let first = self.lengths.pop_front().unwrap_or(0);
            self.text.drain(..first);
        }
        if self.text.capacity() == 0 {
            self.text.reserve_exact(LARGEST_INSIDE + 1);
        }
        self.text.push_str(line);
        self.lengths.push_back(line.len());
    }

    /// Those that are not on the memory card yet.
    fn latest(&self) -> &str {
        let length: usize = self.lengths.iter().rev().take(self.new).sum();
        &self.text[self.text.len() - length..]
    }
}

static JOURNAL: OnceLock<Journal> = OnceLock::new();

/// Keeps what is logged from now on, and still hands it to `next`. With `kept`, it goes on where the start before
/// ended. Those lines are on the memory card already, if there is one.
pub fn start(next: Box<dyn Log>, kept: Option<&'static mut [u8]>) -> Result<(), SetLoggerError> {
    let mut lines = Lines::default();
    if let Some(memory) = kept {
        let (kept, before) = Kept::open(memory);
        before.iter().flat_map(|text| text.split_inclusive('\n')).for_each(|line| lines.add(line));
        lines.kept = Some(kept);
    }
    let journal = JOURNAL.get_or_init(|| Journal { next, start: Instant::now(), lines: Mutex::new(lines) });
    log::set_logger(journal)?;
    log::set_max_level(LevelFilter::Info);
    Ok(())
}

pub(crate) fn text() -> String {
    let Some(journal) = JOURNAL.get() else { return String::new() };
    journal.lines.lock().unwrap_or_else(PoisonError::into_inner).text.clone()
}

/// Gives the lines that came since the last call to `write`. They come again if it fails.
pub(crate) fn save<E>(write: impl FnOnce(&str) -> Result<(), E>) -> Result<(), E> {
    let Some(journal) = JOURNAL.get() else { return Ok(()) };
    let (text, count): (String, _) = {
        let lines = journal.lines.lock().unwrap_or_else(PoisonError::into_inner);
        (lines.latest().to_owned(), lines.new)
    };
    // The lock is free: `write` may log something itself.
    write(&text)?;
    let mut lines = journal.lines.lock().unwrap_or_else(PoisonError::into_inner);
    lines.new = lines.new.saturating_sub(count);
    Ok(())
}

impl Log for Journal {
    fn enabled(&self, metadata: &Metadata) -> bool {
        let most = log::max_level();
        // The libraries tell too much, except when something goes wrong.
        let ours = metadata.target().starts_with("meter");
        let others = if most == LevelFilter::Debug { LevelFilter::Info } else { LevelFilter::Warn };
        metadata.level() <= if ours { most } else { most.min(others) }
    }

    fn log(&self, record: &Record) {
        self.next.log(record);
        if !self.enabled(record.metadata()) {
            return;
        }
        let clock = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
        let time = if clock > FIRST_TIME {
            iso(clock as i64)
        } else {
            format!("+{} s", self.start.elapsed().as_secs())
        };
        let text = record.args().to_string().replace(['\r', '\n'], " ");
        let text: String = text.trim_end().chars().take(LONGEST).collect();
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        lines.tell(&format!("{time} {} {} {text}\n", record.level(), area(record.target())));
    }

    fn flush(&self) {
        self.next.flush();
    }
}

#[cfg(test)]
mod tests {
    use log::Level;

    use super::*;

    #[test]
    fn logs_as_much_as_asked() {
        struct Nothing;
        impl Log for Nothing {
            fn enabled(&self, _: &Metadata) -> bool {
                true
            }
            fn log(&self, _: &Record) {}
            fn flush(&self) {}
        }
        let journal = Journal { next: Box::new(Nothing), start: Instant::now(), lines: Mutex::default() };
        let told = |target: &str| {
            let levels = [Level::Warn, Level::Info, Level::Debug];
            levels.map(|level| journal.enabled(&Metadata::builder().target(target).level(level).build()))
        };
        for (detail, ours, others) in [
            (Detail::Problems, [true, false, false], [true, false, false]),
            (Detail::Normal, [true, true, false], [true, false, false]),
            (Detail::Everything, [true, true, true], [true, true, false]),
        ] {
            set_detail(detail);
            assert_eq!((told("meter_app::mqtt"), told("esp_idf_svc::wifi")), (ours, others), "{detail:?}");
        }
    }

    #[test]
    fn a_line_tells_what_it_is_about() {
        for (target, about) in [
            ("meter_device::network", "wifi"),
            ("meter_app::network::health", "wifi"),
            ("esp_idf_svc::wifi", "wifi"),
            ("meter_app::app::reading", "reading"),
            ("meter_device::camera", "reading"),
            ("meter_app::app::links", "sending"),
            ("meter_device::mqtt", "sending"),
            ("meter_device", "device"),
            ("meter_app::app::updates", "device"),
        ] {
            assert_eq!(area(target), about, "{target}");
        }
    }

    #[test]
    fn keeps_the_last_lines() {
        let mut lines = Lines::default();
        for i in 0..LINES + 5 {
            lines.tell(&format!("line {i}\n"));
        }
        assert!(lines.text.starts_with("line 5\n") && lines.text.ends_with("line 204\n"));
        assert_eq!(lines.text.lines().count(), LINES);
        assert_eq!(lines.latest(), lines.text);
        lines.new = 0;
        assert_eq!(lines.latest(), "");
        // Those of the start before are not new.
        lines.add("before\n");
        assert_eq!(lines.latest(), "");
        lines.tell("é\n");
        lines.tell("last\n");
        assert_eq!(lines.latest(), "é\nlast\n");
    }
}

//! Makes phones open the pages by themselves when they join the network of the device: they look for a
//! page of the Internet, and every name leads to the device.

use std::net::Ipv4Addr;

/// The identifier, the flags, and how many of each kind of record follow.
const HEADER: usize = 12;
const ADDRESS: [u8; 2] = [0, 1];
const ANY: [u8; 2] = [0, 255];

/// Answers a question for the address of a name (DNS) with `address`, whatever the name. `None` if this
/// is no question.
pub fn answer(question: &[u8], address: Ipv4Addr) -> Option<Vec<u8>> {
    let header = question.get(..HEADER)?;
    let is_question = header[2] & 0xf8 == 0;
    if !is_question || header[4..6] == [0, 0] {
        return None;
    }
    // The name is made of parts that each start with their length. An empty one ends it.
    let mut end = HEADER;
    loop {
        match *question.get(end)? {
            0 => break,
            length @ 1..=63 => end += 1 + usize::from(length),
            _ => return None,
        }
    }
    let kind = question.get(end + 1..end + 3)?;
    let asked = question.get(HEADER..end + 5)?;
    // The device has no other kind of address: without this answer, phones would wait for one.
    let known = kind == ADDRESS || kind == ANY;

    let recursion = header[2] & 1;
    let mut answer = vec![header[0], header[1], 0x84 | recursion, 0x80];
    answer.extend([0, 1, 0, u8::from(known), 0, 0, 0, 0]);
    answer.extend(asked);
    if known {
        // The name is the one of the question. It must be forgotten at once: elsewhere, it leads elsewhere.
        answer.extend([0xc0, HEADER as u8, 0, 1, 0, 1, 0, 0, 0, 0, 0, 4]);
        answer.extend(address.octets());
    }
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Ipv4Addr = Ipv4Addr::new(192, 168, 71, 1);

    fn question(kind: u8) -> Vec<u8> {
        let mut question = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        question.extend(b"\x07captive\x05apple\x03com\0");
        question.extend([0, kind, 0, 1]);
        question
    }

    #[test]
    fn every_name_leads_to_the_device() {
        let question = question(1);
        let answer = answer(&question, HERE).unwrap();
        assert_eq!(answer[..12], [0x12, 0x34, 0x85, 0x80, 0, 1, 0, 1, 0, 0, 0, 0]);
        assert_eq!(answer[12..question.len()], question[12..]);
        assert_eq!(answer[question.len()..], [0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 0, 0, 4, 192, 168, 71, 1]);
    }

    #[test]
    fn has_no_other_kind_of_address() {
        let question = question(28);
        let answer = answer(&question, HERE).unwrap();
        assert_eq!((answer.len(), answer[7]), (question.len(), 0));
    }

    #[test]
    fn ignores_what_is_no_question() {
        let whole = question(1);
        for length in 0..whole.len() {
            assert_eq!(answer(&whole[..length], HERE), None);
        }
        let mut other = whole.clone();
        other[2] |= 0x80;
        assert_eq!(answer(&other, HERE), None, "an answer");
        let mut other = whole.clone();
        other[5] = 0;
        assert_eq!(answer(&other, HERE), None, "nothing is asked");
        let mut other = whole;
        other[12] = 0xc0;
        assert_eq!(answer(&other, HERE), None, "a name that is elsewhere");
    }
}

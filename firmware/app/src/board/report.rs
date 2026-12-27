//! The report of a crash is a copy of what the tasks were working with. A password may be in it, and such a report
//! is sent to others to find the cause: every password is replaced by stars first.

/// Shorter ones are found everywhere by chance.
const SHORTEST: usize = 4;

/// The report with a `*` for each character of each secret. Its length and the rest of it stay.
pub(crate) fn without(mut report: Vec<u8>, secrets: &[String]) -> Vec<u8> {
    // The last four bytes check the rest: tools refuse a report that does not match them.
    let end = report.len().saturating_sub(4);
    let sealed = report.len() > 4 && checksum(&report[..end]).to_le_bytes() == report[end..];
    let content = if sealed { &mut report[..end] } else { &mut report[..] };
    // The longest first: a short one may be a part of it.
    let mut secrets: Vec<&[u8]> =
        secrets.iter().map(String::as_bytes).filter(|s| s.len() >= SHORTEST).collect();
    secrets.sort_unstable_by_key(|secret| core::cmp::Reverse(secret.len()));
    for secret in secrets {
        let mut from = 0;
        while let Some(found) = content[from..].windows(secret.len()).position(|part| part == secret) {
            let start = from + found;
            content[start..start + secret.len()].fill(b'*');
            from = start + secret.len();
        }
    }
    if sealed {
        let sum = checksum(&report[..end]);
        report[end..].copy_from_slice(&sum.to_le_bytes());
    }
    report
}

/// CRC-32, as ESP-IDF computes it for its reports.
fn checksum(bytes: &[u8]) -> u32 {
    let mut sum = !0_u32;
    for byte in bytes {
        sum ^= u32::from(*byte);
        for _ in 0..8 {
            sum = (sum >> 1) ^ (0xEDB8_8320 & (sum & 1).wrapping_neg());
        }
    }
    !sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_is_the_usual_one() {
        assert_eq!(checksum(b"123456789"), 0xCBF4_3926);
        assert_eq!(checksum(b""), 0);
    }

    #[test]
    fn stars_instead_of_secrets() {
        let secrets = ["my wifi password".to_owned(), "wifi".into(), "abc".into(), String::new()];
        let mut report = b"\x7fELF abc my wifi password\0 the wifi, my wifi password!".to_vec();
        let sum = checksum(&report);
        report.extend(sum.to_le_bytes());
        let hidden = without(report.clone(), &secrets);
        let (content, sum) = hidden.split_at(hidden.len() - 4);
        assert_eq!(content, b"\x7fELF abc ****************\0 the ****, ****************!");
        assert_eq!(sum, checksum(content).to_le_bytes());
        // Without a checksum that matches, the end is content too.
        assert_eq!(without(b"x wifi".to_vec(), &secrets), b"x ****");
        assert_eq!(without(Vec::new(), &secrets), b"");
        assert_eq!(without(report.clone(), &[]), report);
    }
}

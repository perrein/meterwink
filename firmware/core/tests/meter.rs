//! Complete readings. Most cases are real meters reported by users.

use meter_core::{Meter, Position, Previous, RateLimit, Reading, Settings, Status, Unreadable};

fn tenths(values: &[f64]) -> Vec<Position> {
    values.iter().map(|v| Position::Tenths((v * 10.0 + 0.1) as u8)).collect()
}

fn whole(values: &[u8]) -> Vec<Position> {
    values.iter().map(|v| if *v > 9 { Position::Unreadable } else { Position::Whole(*v) }).collect()
}

fn settings() -> Settings {
    let (extended_resolution, rate_limit) = (false, RateLimit::Off);
    Settings { extended_resolution, rate_limit, unreadable: Unreadable::ReplaceAll, ..Settings::default() }
}

fn read_after(settings: Settings, previous: f64, digits: &[Position], needles: &[Position]) -> Reading {
    let mut meter = Meter::new(settings);
    meter.set_previous(Previous::new(previous, 0));
    meter.read(digits, needles, 60)
}

#[track_caller]
fn check(settings: Settings, digits: &[Position], needles: &[Position], expected: &str) {
    let reading = Meter::new(settings).read(digits, needles, 0);
    assert_eq!(reading.status, Status::Valid);
    assert_eq!(reading.text().as_deref(), Some(expected), "{reading:?}");
}

#[test]
fn real_meters() {
    let cases: &[(&[f64], &[f64], &str)] = &[
        (&[1.2, 6.7], &[9.5, 8.4], "16.98"),
        (&[3.0, 7.0, 6.0, 5.0, 2.5, 9.6], &[6.4], "376529.6"),
        (&[1.1, 6.0, 7.0, 7.0, 3.0, 4.6], &[6.2], "167734.6"),
        (&[5.0, 8.6], &[9.8, 6.7, 8.9, 8.6, 9.8], "58.96889"),
        (&[2.9, 7.0, 6.8, 9.9, 8.0, 3.9], &[9.7], "377083.9"),
        (&[1.1, 9.0, 4.0], &[6.1, 2.6, 6.25, 9.7], "194.6259"),
        (&[1.1, 9.0, 4.0], &[8.1, 2.6, 6.25, 9.7], "194.8259"),
        (&[1.1, 9.0, 4.0], &[9.1, 2.6, 6.25, 9.7], "194.9259"),
        (&[1.0, 9.0, 9.0], &[7.1, 4.8, 8.3], "199.748"),
        (&[0.0, 2.9, 3.0, 2.9, 3.5, 9.5], &[], "33339"),
        (&[9.9, 2.8, 2.9, 2.9, 3.7, 9.7], &[], "33339"),
        (&[9.9, 2.8, 2.9, 2.9, 3.7, 0.1], &[], "33340"),
        (&[0.0, 9.9, 6.8, 9.9, 3.7, 0.8, 6.9, 8.7], &[], "704178"),
        (&[9.9, 6.8, 1.1, 4.7, 2.7, 6.0, 9.0, 2.8], &[], "7153692"),
        (&[1.0, 9.0, 4.3], &[8.9, 0.7, 8.9, 9.4], "194.9089"),
        (&[2.9, 7.0, 7.0, 9.1, 8.1, 8.5], &[4.1], "377988.4"),
        (&[0.0, 0.0, 7.0, 8.9], &[0.1, 0.1, 0.1, 9.6], "78.9999"),
        (&[3.1, 9.1, 5.7], &[8.8, 6.1, 3.0, 2.0], "395.8632"),
    ];
    for (digits, needles, expected) in cases {
        check(settings(), &tenths(digits), &tenths(needles), expected);
    }
}

#[test]
fn real_meters_with_extended_resolution() {
    /// Digits, needles, decimal shift, value, value with extended resolution.
    type Case<'a> = (&'a [f64], &'a [f64], i32, &'a str, &'a str);
    let cases: &[Case] = &[
        (&[3.0, 2.0, 2.0, 8.0, 9.0, 4.0, 1.7, 9.8], &[], -3, "32289.419", "32289.4198"),
        (&[0.0, 0.0, 7.9, 3.8], &[0.0, 9.4, 4.1, 0.1], 0, "83.9940", "83.99401"),
        (&[0.0, 0.0, 1.0, 2.0, 2.8, 1.9, 2.8, 5.6], &[], 0, "123235", "123235.6"),
        (&[3.0, 2.0, 4.1, 9.0, 4.0, 6.3, 9.2], &[], -3, "3249.469", "3249.4692"),
        (&[0.0, 2.0, 6.1, 9.2], &[9.0, 2.5, 2.9, 7.2], 0, "269.9227", "269.92272"),
        (&[1.1, 6.0, 9.1, 3.0, 5.3, 9.4], &[3.5], -3, "169.3593", "169.35935"),
        (&[9.8, 9.8, 1.9, 0.9, 0.9, 9.9, 2.9, 4.8], &[5.5], -3, "211.0355", "211.03555"),
        (&[2.2, 4.5, 5.9], &[9.4, 3.8, 8.6], 0, "245.938", "245.9386"),
        (&[2.0, 4.0, 6.8], &[2.2, 0.1, 4.5], 0, "247.204", "247.2045"),
        (&[1.0, 4.0, 2.0], &[9.2, 2.5, 6.8, 9.0], 0, "142.9269", "142.92690"),
        (&[0.0, 0.0, 9.0, 1.0], &[9.0, 8.0, 1.8, 7.4], 0, "91.8817", "91.88174"),
        (&[0.0, 0.0, 9.0, 1.9], &[3.6, 8.2, 3.2, 2.0], 0, "92.3832", "92.38320"),
        (&[7.0, 4.0, 7.0, 2.0, 7.0, 5.4, 9.4], &[], -3, "7472.759", "7472.7594"),
        (&[4.9, 6.9, 6.8], &[8.6, 6.2, 5.0, 9.0], 0, "577.8649", "577.86490"),
        (&[2.0, 1.0, 1.0, 0.0, 3.0, 4.8], &[8.0], -3, "211.0358", "211.03580"),
        (&[1.0, 1.9, 6.0], &[9.3, 2.3, 3.1], 0, "126.923", "126.9231"),
        (&[3.0, 8.1, 5.9, 0.0, 5.0, 6.7], &[7.2], -3, "386.0567", "386.05672"),
        (&[0.0, 0.0, 6.9, 1.0, 6.6], &[9.9, 1.8, 6.6, 5.8], 0, "717.0165", "717.01658"),
        (&[1.0, 0.0, 9.8], &[9.9, 9.4], 0, "99.99", "99.994"),
        (&[1.0, 9.9, 9.8], &[9.9, 9.4], 0, "99.99", "99.994"),
        (&[0.9, 0.0, 9.8], &[9.9, 9.4], 0, "99.99", "99.994"),
        (&[1.0, 0.0, 9.9], &[9.9, 0.1], 0, "100.00", "100.001"),
    ];
    for (digits, needles, decimal_shift, value, extended) in cases {
        let (digits, needles) = (tenths(digits), tenths(needles));
        let settings = Settings { decimal_shift: *decimal_shift, ..settings() };
        check(settings.clone(), &digits, &needles, value);
        check(Settings { extended_resolution: true, ..settings }, &digits, &needles, extended);
    }
}

#[test]
fn drum_moving_with_the_needle() {
    let cases: &[(&[f64], f64, &str, &str)] = &[
        (&[1.2, 6.8, 0.0, 0.0, 5.0, 2.8], 8.7, "170.0528", "170.05287"),
        (&[1.2, 7.0, 1.2, 2.0, 4.0, 1.8], 7.8, "171.2417", "171.24178"),
    ];
    for (digits, needle, value, extended) in cases {
        let (digits, needles) = (tenths(digits), tenths(&[*needle]));
        let settings = Settings { decimal_shift: -3, drum_change_start: 77, ..settings() };
        check(settings.clone(), &digits, &needles, value);
        check(Settings { extended_resolution: true, ..settings }, &digits, &needles, extended);
    }
}

#[test]
fn models_without_tenths() {
    check(settings(), &whole(&[1, 9, 9]), &tenths(&[7.1, 4.8, 8.3]), "199.748");
    let settings = Settings { decimal_shift: -3, extended_resolution: true, ..settings() };
    check(settings, &whole(&[3, 2, 2, 8, 9, 4, 1, 9]), &[], "32289.419");
}

#[test]
fn needles_only() {
    check(settings(), &[], &tenths(&[3.0, 9.8, 0.2]), "300");
    let settings = Settings { extended_resolution: true, decimal_shift: -2, ..settings() };
    check(settings, &[], &tenths(&[3.2, 1.5, 4.6]), "3.146");
}

#[test]
fn decimal_shift() {
    let digits = whole(&[0, 1, 2]);
    for (decimal_shift, value, raw) in [
        (0, "12", "012"),
        (2, "1200", "01200"),
        (-1, "1.2", "01.2"),
        (-3, "0.012", "0.012"),
        (-5, "0.00012", "0.00012"),
    ] {
        let reading = Meter::new(Settings { decimal_shift, ..settings() }).read(&digits, &[], 0);
        assert_eq!((reading.text().as_deref(), reading.raw.as_str()), (Some(value), raw));
    }
}

#[test]
fn a_blind_photo_does_not_round_the_value() {
    // The tenths of the last digit make one more decimal, which a photo without any digit does not tell.
    let settings = Settings { extended_resolution: true, decimal_shift: -1, ..settings() };
    for (previous, shown) in [(1114.56, "1114.56"), (1114.5, "1114.5"), (1114.0, "1114.0")] {
        let reading = read_after(settings.clone(), previous, &[Position::Unreadable; 5], &[]);
        assert_eq!((reading.status, reading.text().as_deref()), (Status::Unreadable, Some(shown)));
    }
}

#[test]
fn decreasing_value() {
    let (digits, needles) = (tenths(&[1.2, 6.7]), tenths(&[9.5, 8.4]));
    let extended = Settings { extended_resolution: true, ..settings() };

    let reading = read_after(settings(), 16.98, &digits, &needles);
    assert_eq!((reading.status, reading.text().as_deref()), (Status::Valid, Some("16.98")));

    for previous in [16.985, 16.988] {
        let reading = read_after(extended.clone(), previous, &digits, &needles);
        assert_eq!((reading.status, reading.value), (Status::Decreased, Some(previous)));
        assert_eq!((reading.change, reading.rate_per_minute), (0.0, 0.0));
    }

    let reading = read_after(settings(), 16.99, &digits, &needles);
    assert_eq!((reading.status, reading.text().as_deref()), (Status::Decreased, Some("16.99")));

    let reading = read_after(Settings { allow_decrease: true, ..settings() }, 16.99, &digits, &needles);
    assert_eq!((reading.status, reading.text().as_deref()), (Status::Valid, Some("16.98")));

    let digits = tenths(&[2.0, 2.0, 0.0, 1.0, 7.2, 9.0, 8.0]);
    let reading = read_after(Settings { decimal_shift: -2, ..settings() }, 22018.08, &digits, &[]);
    assert_eq!((reading.status, reading.text().as_deref()), (Status::Decreased, Some("22018.08")));
}

#[test]
fn rate_limits() {
    let limited = |rate_limit| Settings { rate_limit, allow_decrease: true, ..settings() };
    let digits = whole(&[1, 0, 5]);
    // One minute after the previous value.
    let reading = read_after(limited(RateLimit::PerMinute(5.0)), 100.0, &digits, &[]);
    assert_eq!((reading.status, reading.rate_per_minute, reading.change), (Status::Valid, 5.0, 5.0));
    let reading = read_after(limited(RateLimit::PerMinute(4.0)), 100.0, &digits, &[]);
    assert_eq!((reading.status, reading.value), (Status::IncreasedTooFast, Some(100.0)));
    let reading = read_after(limited(RateLimit::PerReading(4.0)), 110.0, &digits, &[]);
    assert_eq!((reading.status, reading.value), (Status::DecreasedTooFast, Some(110.0)));
}

#[test]
fn refused_values_do_not_become_the_reference() {
    let mut meter = Meter::new(Settings { rate_limit: RateLimit::PerReading(10.0), ..settings() });
    meter.read(&whole(&[1, 0, 0]), &[], 0);
    assert_eq!(meter.read(&whole(&[9, 0, 0]), &[], 60).status, Status::IncreasedTooFast);
    assert_eq!(meter.previous(), Some(Previous::new(100.0, 0)));
    assert_eq!(meter.read(&whole(&[1, 0, 2]), &[], 120).rate_per_minute, 1.0);
}

#[test]
fn unreadable_digits() {
    let digits = whole(&[1, 10, 5]);
    // Never read: 0.
    let reading = Meter::new(settings()).read(&digits, &[], 0);
    assert_eq!((reading.status, reading.value, reading.raw.as_str()), (Status::Valid, Some(105.0), "105"));
    assert!(reading.guessed);

    // Else the last one known.
    let reading = read_after(settings(), 123.0, &digits, &[]);
    assert_eq!((reading.status, reading.value, reading.raw.as_str()), (Status::Valid, Some(125.0), "125"));
    assert!(!reading.guessed);

    // Nothing readable is not a new reading of the previous value.
    let reading = read_after(settings(), 123.0, &whole(&[10, 10]), &[]);
    assert_eq!(
        (reading.status, reading.value, reading.raw.as_str()),
        (Status::Unreadable, Some(123.0), "23")
    );
    let reading = Meter::new(settings()).read(&whole(&[10, 10]), &[], 0);
    assert_eq!((reading.status, reading.value, reading.raw.as_str()), (Status::Unreadable, None, "00"));

    let settings = Settings { ignore_leading_unreadable: true, ..settings() };
    check(settings.clone(), &whole(&[10, 10, 4, 2]), &[], "42");
    check(settings, &whole(&[10, 10, 10, 4, 2]), &[], "42");

    assert_eq!(Meter::new(Settings::default()).read(&[], &[], 0).status, Status::Empty);
}

#[test]
fn rules_for_unreadable_digits() {
    let read = |unreadable, digits: &[u8], needles: &[Position]| {
        let settings = Settings { unreadable, ..settings() };
        let reading = read_after(settings, 1230.0, &whole(digits), needles);
        (reading.status, reading.value)
    };
    let (start, middle) = ([10, 2, 3, 4], [1, 2, 10, 4]);
    let (new, kept) = ((Status::Valid, Some(1234.0)), (Status::Unreadable, Some(1230.0)));
    assert_eq!(read(Unreadable::Refuse, &start, &[]), kept);
    assert_eq!(read(Unreadable::Refuse, &[1, 2, 3, 4], &[]), new);
    assert_eq!(read(Unreadable::ReplaceStart, &start, &[]), new);
    assert_eq!(read(Unreadable::ReplaceStart, &[10, 10, 3, 4], &[]), new);
    assert_eq!(read(Unreadable::ReplaceStart, &middle, &[]), kept);
    assert_eq!(read(Unreadable::ReplaceStart, &[10, 2, 10, 4], &[]), kept);
    assert_eq!(read(Unreadable::ReplaceStart, &[1, 2, 3, 4], &[Position::Unreadable]), kept);
    assert_eq!(read(Unreadable::ReplaceAll, &middle, &[]), new);
    // Whatever the rule, most of them are needed.
    assert_eq!(read(Unreadable::ReplaceStart, &[10, 10, 10, 4], &[]), kept);
    assert_eq!(read(Unreadable::ReplaceAll, &[10, 10, 10, 4], &[]), kept);

    // Blank positions are not unreadable digits.
    let settings = Settings { ignore_leading_unreadable: true, unreadable: Unreadable::Refuse, ..settings() };
    check(settings.clone(), &whole(&[10, 10, 10, 4, 2]), &[], "42");
    check(settings, &[&[Position::Unreadable; 3], &tenths(&[4.0, 2.0])[..]].concat(), &[], "42");
}

#[test]
fn a_guessed_digit_is_corrected_once_read() {
    let limited = Settings { rate_limit: RateLimit::PerReading(5.0), ..settings() };
    let mut meter = Meter::new(limited);
    assert_eq!(meter.read(&whole(&[10, 4, 2]), &[], 0).value, Some(42.0));
    // Still not read: the others are checked as usual.
    let reading = meter.read(&whole(&[10, 4, 4]), &[], 60);
    assert_eq!((reading.value, reading.change, reading.guessed), (Some(44.0), 2.0, true));
    assert_eq!(meter.read(&whole(&[10, 9, 4]), &[], 120).status, Status::IncreasedTooFast);
    // The 0 was wrong. Without this, 745 would be refused for ever.
    let reading = meter.read(&whole(&[7, 4, 5]), &[], 180);
    assert_eq!((reading.status, reading.value, reading.change), (Status::Valid, Some(745.0), 0.0));
    // From now on it is known, and checked.
    let reading = meter.read(&whole(&[10, 4, 6]), &[], 240);
    assert_eq!((reading.value, reading.guessed), (Some(746.0), false));
    assert_eq!(meter.read(&whole(&[9, 4, 6]), &[], 300).status, Status::IncreasedTooFast);
}

#[test]
fn digits_are_remembered_without_comparing() {
    let alone = Settings { use_previous: false, ..settings() };
    let mut meter = Meter::new(alone);
    meter.read(&whole(&[1, 2, 3]), &[], 0);
    assert_eq!(meter.read(&whole(&[1, 10, 1]), &[], 60).value, Some(121.0));
    assert_eq!(meter.read(&whole(&[10, 10, 10]), &[], 120).value, None);
}

#[test]
fn a_photo_without_digits_keeps_the_decimals() {
    let mut meter = Meter::new(Settings { extended_resolution: true, ..settings() });
    let mut text = |digits: &[Position]| meter.read(digits, &[], 60).text();
    assert_eq!(text(&tenths(&[1.0, 2.0, 5.0])).as_deref(), Some("125.0"));
    assert_eq!(text(&[Position::Unreadable; 3]).as_deref(), Some("125.0"));
}

#[test]
fn unreadable_last_digit_keeps_the_scale() {
    let mut digits = tenths(&[1.0, 2.4]);
    digits.push(Position::Unreadable);
    let extended = Settings { extended_resolution: true, ..settings() };
    let reading = read_after(extended, 123.4, &digits, &[]);
    assert_eq!((reading.raw.as_str(), reading.text().as_deref()), ("123.4", Some("123.4")));
}

#[test]
fn digit_changes() {
    let settings = Settings { check_digit_changes: true, allow_decrease: true, ..settings() };
    // The tens read 8 instead of 3 although the units did not go through zero.
    let reading = read_after(settings.clone(), 1234.0, &whole(&[1, 2, 8, 6]), &[]);
    assert_eq!(reading.value, Some(1236.0));
    // The units went through zero but the tens still read 3.
    let reading = read_after(settings.clone(), 1238.0, &whole(&[1, 2, 3, 1]), &[]);
    assert_eq!(reading.value, Some(1241.0));
    // The needle went through zero.
    let reading = read_after(settings.clone(), 12.9, &whole(&[1, 2]), &tenths(&[0.4]));
    assert_eq!(reading.text().as_deref(), Some("13.0"));
    // A blank display position dropped at the start.
    let settings = Settings { ignore_leading_unreadable: true, ..settings };
    let reading = read_after(settings, 34.0, &whole(&[10, 8, 6]), &[]);
    assert_eq!(reading.value, Some(36.0));
}

#[test]
fn extreme_settings_do_not_crash() {
    let digits = whole(&[9; 40]);
    for decimal_shift in [i32::MIN, -20, 0, 20, i32::MAX] {
        let reading = read_after(Settings { decimal_shift, ..settings() }, 1e300, &digits, &[]);
        assert_eq!(reading.status, Status::TooLong);
    }
}

#[test]
fn drum_before_an_unreadable_one() {
    let drums = [Position::Tenths(39), Position::Unreadable, Position::Tenths(38)];
    // The last one shows its tenths, those before only stand a little off.
    assert_eq!(Meter::new(settings()).read(&drums, &[], 0).raw, "403");
}

#[test]
fn needles_alone_are_not_a_value() {
    let lost = [Position::Unreadable; 8];
    let reading = read_after(settings(), 15.668, &lost, &tenths(&[1.3]));
    assert_eq!((reading.status, reading.value), (Status::Unreadable, Some(15.668)));
    // Half of the digits are enough, with a previous value.
    let half = [&lost[..2], &tenths(&[1.0, 5.0])].concat();
    assert_eq!(read_after(settings(), 9915.0, &half, &[]).status, Status::Valid);
}

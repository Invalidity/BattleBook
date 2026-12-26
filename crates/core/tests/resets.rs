//! The reset times around the moments that go wrong most easily: the second
//! of a reset, the end of the week, the clock changes, and a player whose
//! day is far from the server's.

use battlebook_core::resets::{countdown, local_time};
use battlebook_core::{Checklist, ResetBook, ResetKind, Status, UltraBook};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

const DAILY: ResetKind = ResetKind::Daily;
const WEEKLY: ResetKind = ResetKind::Weekly;

fn book() -> ResetBook {
    ResetBook::bundled().unwrap_or_else(|e| panic!("{e}"))
}

fn at(s: &str) -> Timestamp {
    s.parse().unwrap()
}

#[test]
fn the_daily_reset_is_midnight_in_new_york() {
    let b = book();
    // Winter: UTC-5. One second before, the reset itself, and one after.
    assert_eq!(
        b.next(DAILY, at("2026-12-28T04:59:59Z")),
        at("2026-12-28T05:00:00Z")
    );
    assert_eq!(
        b.last(DAILY, at("2026-12-28T04:59:59Z")),
        at("2026-12-27T05:00:00Z")
    );
    for now in ["2026-12-28T05:00:00Z", "2026-12-28T05:00:01Z"] {
        assert_eq!(b.last(DAILY, at(now)), at("2026-12-28T05:00:00Z"));
        assert_eq!(b.next(DAILY, at(now)), at("2026-12-29T05:00:00Z"));
    }
}

#[test]
fn the_weekly_reset_is_friday_0001_in_new_york() {
    let b = book();
    // Friday Jan 1, 2027. Midnight itself is still the old week.
    for now in [
        "2026-12-25T05:01:00Z",
        "2026-12-27T00:00:00Z",
        "2027-01-01T05:00:59Z",
    ] {
        assert_eq!(b.last(WEEKLY, at(now)), at("2026-12-25T05:01:00Z"), "{now}");
        assert_eq!(b.next(WEEKLY, at(now)), at("2027-01-01T05:01:00Z"), "{now}");
    }
    assert_eq!(
        b.last(WEEKLY, at("2027-01-01T05:01:00Z")),
        at("2027-01-01T05:01:00Z")
    );
    assert_eq!(
        b.next(WEEKLY, at("2027-01-01T05:01:00Z")),
        at("2027-01-08T05:01:00Z")
    );
}

#[test]
fn a_tick_lasts_until_that_ultras_own_reset() {
    let b = book();
    let mut list = Checklist::default();
    // Thursday, 11:59:59 PM in New York: the last second of both.
    let late = at("2027-01-01T04:59:59Z");
    list.set("daily", true, late);
    list.set("weekly", true, late);
    assert!(list.is_done(&b, "daily", DAILY, late));
    assert!(list.is_done(&b, "weekly", WEEKLY, late));

    // Midnight clears the daily; the weekly goes a minute later.
    let midnight = at("2027-01-01T05:00:00Z");
    assert!(!list.is_done(&b, "daily", DAILY, midnight));
    assert!(list.is_done(&b, "weekly", WEEKLY, midnight));
    let friday = at("2027-01-01T05:01:00Z");
    assert!(!list.is_done(&b, "weekly", WEEKLY, friday));

    // A tick at the reset itself is for the new day and week.
    list.set("daily", true, midnight);
    list.set("weekly", true, friday);
    assert!(list.is_done(&b, "daily", DAILY, at("2027-01-02T04:59:59Z")));
    assert!(!list.is_done(&b, "daily", DAILY, at("2027-01-02T05:00:00Z")));
    assert!(list.is_done(&b, "weekly", WEEKLY, at("2027-01-08T05:00:59Z")));
    assert!(!list.is_done(&b, "weekly", WEEKLY, at("2027-01-08T05:01:00Z")));
}

#[test]
fn unticking_and_a_clock_set_wrong() {
    let b = book();
    let now = at("2026-12-27T12:00:00Z");
    let mut list = Checklist::default();
    assert!(!list.is_done(&b, "x", DAILY, now));
    list.set("x", true, now);
    list.set("x", false, now);
    assert!(!list.is_done(&b, "x", DAILY, now));
    // Ticked while the clock was a year ahead: not done once it's right.
    list.set("x", true, at("2027-12-27T12:00:00Z"));
    assert!(!list.is_done(&b, "x", DAILY, now));
    assert!(!list.is_done(&b, "x", WEEKLY, now));
}

#[test]
fn clocks_going_forward_make_a_23_hour_day() {
    let b = book();
    // Sunday, March 14, 2027: 2 AM becomes 3 AM in New York.
    let sunday = b.next(DAILY, at("2027-03-13T12:00:00Z"));
    assert_eq!(sunday, at("2027-03-14T05:00:00Z"));
    let monday = b.next(DAILY, sunday);
    assert_eq!(monday, at("2027-03-15T04:00:00Z"));
    assert_eq!(
        sunday.duration_until(monday),
        SignedDuration::from_hours(23)
    );
    // That week is an hour short too.
    assert_eq!(
        b.next(WEEKLY, at("2027-03-12T05:01:00Z")),
        at("2027-03-19T04:01:00Z")
    );
}

#[test]
fn clocks_going_back_make_a_25_hour_day() {
    let b = book();
    // Sunday, November 7, 2027: 1 AM to 2 AM happens twice in New York.
    let sunday = b.next(DAILY, at("2027-11-06T12:00:00Z"));
    assert_eq!(sunday, at("2027-11-07T04:00:00Z"));
    let monday = b.next(DAILY, sunday);
    assert_eq!(monday, at("2027-11-08T05:00:00Z"));
    assert_eq!(
        sunday.duration_until(monday),
        SignedDuration::from_hours(25)
    );
    // Both 1:30s belong to the same day.
    for now in ["2027-11-07T05:30:00Z", "2027-11-07T06:30:00Z"] {
        assert_eq!(b.last(DAILY, at(now)), sunday);
        assert_eq!(b.next(DAILY, at(now)), monday);
    }
    assert_eq!(
        b.next(WEEKLY, at("2027-11-05T04:01:00Z")),
        at("2027-11-12T05:01:00Z")
    );
}

#[test]
fn far_from_the_server_the_reset_falls_in_the_afternoon() {
    let b = book();
    let tokyo = TimeZone::get("Asia/Tokyo").unwrap();
    // 1:30 PM on Friday, Jan 1 in Tokyo is still Thursday in New York.
    let now = at("2027-01-01T13:30:00+09:00");
    let show = |t| local_time(t, &tokyo);
    assert_eq!(show(b.next(DAILY, now)), "Fri, Jan 1 at 2:00 PM");
    assert_eq!(show(b.next(WEEKLY, now)), "Fri, Jan 1 at 2:01 PM");
    // Tokyo has no daylight saving, so its reset is an hour earlier in summer.
    let summer = at("2027-07-01T20:00:00+09:00");
    assert_eq!(show(b.next(DAILY, summer)), "Fri, Jul 2 at 1:00 PM");
    assert_eq!(show(b.next(WEEKLY, summer)), "Fri, Jul 2 at 1:01 PM");

    // A daily done on Friday morning in Tokyo is open again that afternoon.
    let mut list = Checklist::default();
    list.set("x", true, at("2027-01-01T09:00:00+09:00"));
    let done = |now| list.is_done(&b, "x", DAILY, at(now));
    assert!(done("2027-01-01T13:59:59+09:00"));
    assert!(!done("2027-01-01T14:00:00+09:00"));
}

#[test]
fn every_hour_of_two_years_sits_between_its_resets() {
    let b = book();
    let hour = SignedDuration::from_hours(1);
    let mut now = at("2026-12-27T00:30:00Z");
    while now < at("2028-12-27T00:00:00Z") {
        for (kind, hours) in [(DAILY, 23..=25), (WEEKLY, 167..=169)] {
            let (last, next) = (b.last(kind, now), b.next(kind, now));
            assert!(last <= now && now < next, "{kind:?} at {now}");
            assert!(
                hours.contains(&last.duration_until(next).as_hours()),
                "{now}"
            );
        }
        now = now.checked_add(hour).unwrap();
    }
}

#[test]
fn countdowns_drop_the_parts_that_are_zero() {
    for (secs, text) in [
        (-5, "0m 00s"),
        (9, "0m 09s"),
        (3599, "59m 59s"),
        (3600, "1h 00m 00s"),
        (86_399, "23h 59m 59s"),
        (86_400, "1d 00h 00m 00s"),
        (5 * 86_400 + 2 * 3600 + 7 * 60 + 9, "5d 02h 07m 09s"),
    ] {
        assert_eq!(countdown(SignedDuration::from_secs(secs)), text);
    }
}

#[test]
fn the_checklist_file_round_trips() {
    let mut list = Checklist::default();
    list.set("ultraspeaker", true, at("2026-12-27T12:00:00Z"));
    let json = list.to_json();
    assert!(
        json.contains("\"ultraspeaker\": \"2026-12-27T12:00:00Z\""),
        "{json}"
    );
    assert_eq!(Checklist::from_json(&json).unwrap(), list);
    assert_eq!(Checklist::from_json("{}").unwrap(), Checklist::default());
    assert!(Checklist::from_json("{\"done\": 3}").is_err());
}

#[test]
fn the_rules_are_checked_on_load() {
    let yaml = battlebook_core::resets::BUNDLED_RESETS_YAML;
    for (from, to, problem) in [
        ("schema: 1", "schema: 2", "schema version 2"),
        ("America/New_York", "America/Battleon", "time zone"),
        ("at: \"00:01\"", "at: \"25:01\"", "bad time"),
        ("[artix-midweek, aquastar]", "[artix-midweek]", "needs 2"),
        (
            "[artix-midweek, aquastar]",
            "[artix-midweek, x]",
            "source `x`",
        ),
        ("day: friday", "day: fryday", "does not parse"),
    ] {
        assert!(yaml.contains(from), "{from}");
        let err = ResetBook::from_yaml(&yaml.replace(from, to)).unwrap_err();
        assert!(err.to_string().contains(problem), "{err}");
    }
}

#[test]
fn the_resets_cite_sources_and_every_ultra_has_a_reset() {
    let b = book();
    let daylight = b
        .facts
        .iter()
        .find(|f| f.text.contains("daylight"))
        .unwrap();
    // No Artix post settles this one yet.
    assert_eq!(daylight.status, Status::Unconfirmed);

    let ultras = UltraBook::bundled().unwrap().ultras;
    let count = |kind| ultras.iter().filter(|u| u.reset == kind).count();
    assert_eq!((count(WEEKLY), count(DAILY)), (8, 21));
}

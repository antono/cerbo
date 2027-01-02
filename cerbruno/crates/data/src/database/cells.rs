//! Between what a cell stores and what the grid shows or a person types:
//! durations, dates with a time, numbers with a unit. The stored forms are the
//! ones core checks.

use std::sync::LazyLock;

use cerbo_core::database::Column;
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};
use regex::{Captures, Regex};

static DURATION: LazyLock<Regex> = LazyLock::new(|| {
    let parts = r"^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d+)?)S)?)?$";
    Regex::new(parts).expect("a valid pattern")
});

static DATE_TIME: LazyLock<Regex> = LazyLock::new(|| {
    let parts =
        r"^(\d{4}-\d{2}-\d{2})T(\d{2}):(\d{2})(?::\d{2}(?:\.\d+)?)?(?:(Z)|([+-])(\d{2}):(\d{2}))?$";
    Regex::new(parts).expect("a valid pattern")
});

fn duration(iso: &str) -> Option<Captures<'_>> {
    let whole = iso != "P" && !iso.ends_with('T');
    DURATION.captures(iso).filter(|_| whole)
}

/// `PT2H30M` is "2 h 30 min". What is no duration comes back as it is.
pub fn duration_words(iso: &str) -> String {
    let Some(parts) = duration(iso) else {
        return iso.to_owned();
    };
    let units = ["y", "mo", "w", "d", "h", "min", "s"];
    let numbers = parts.iter().skip(1).zip(units);
    let words = numbers.filter_map(|(n, unit)| Some(format!("{} {unit}", n?.as_str())));
    words.collect::<Vec<_>>().join(" ")
}

/// What the editor of a duration starts with: `2:30` for whole hours and
/// minutes, else the ISO form.
fn duration_input(iso: &str) -> String {
    let Some(parts) = duration(iso) else {
        return iso.to_owned();
    };
    let number = |i: usize| parts.get(i).map(|m| m.as_str());
    let days = (1..=4).any(|i| number(i).is_some());
    let seconds = number(7).is_some_and(|s| s.parse() != Ok(0.0));
    let (hours, minutes) = (number(5), number(6));
    if days || seconds || (hours.is_none() && minutes.is_none()) {
        return iso.to_owned();
    }
    let plain = |digits: Option<&str>| {
        let digits = digits.unwrap_or_default().trim_start_matches('0');
        if digits.is_empty() { "0" } else { digits }.to_owned()
    };
    format!("{}:{:0>2}", plain(hours), plain(minutes))
}

/// `2:30` becomes `PT2H30M`; ISO 8601 stays, in capitals.
fn parse_duration(typed: &str) -> String {
    let typed = typed.trim();
    if let Some((hours, minutes)) = typed.split_once(':') {
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        let minutes_fit = digits(minutes) && minutes.len() == 2 && minutes < "60";
        if let (true, true, Ok(h)) = (digits(hours), minutes_fit, hours.parse::<u64>()) {
            let m = minutes.trim_start_matches('0');
            return match (h, m) {
                (0, "") => "PT0S".to_owned(),
                (0, m) => format!("PT{m}M"),
                (h, "") => format!("PT{h}H"),
                (h, m) => format!("PT{h}H{m}M"),
            };
        }
    }
    if typed.starts_with(['p', 'P']) {
        typed.to_uppercase()
    } else {
        typed.to_owned()
    }
}

/// A stored date and time in the time of this computer, to the minute. One
/// without an offset is taken as it is.
pub fn local_time(stored: &str) -> Option<NaiveDateTime> {
    let parts = DATE_TIME.captures(stored)?;
    let number = |i: usize| parts.get(i)?.as_str().parse::<u32>().ok();
    let date = NaiveDate::parse_from_str(&parts[1], "%Y-%m-%d").ok()?;
    let time = date.and_hms_opt(number(2)?, number(3)?, 0)?;
    if parts.get(4).is_some() {
        return Some(
            Utc.from_utc_datetime(&time)
                .with_timezone(&Local)
                .naive_local(),
        );
    }
    let Some(sign) = parts.get(5) else {
        return Some(time);
    };
    let seconds = i32::try_from(number(6)? * 3600 + number(7)? * 60).ok()?;
    let east = if sign.as_str() == "-" {
        -seconds
    } else {
        seconds
    };
    let there: DateTime<FixedOffset> = FixedOffset::east_opt(east)?
        .from_local_datetime(&time)
        .single()?;
    Some(there.with_timezone(&Local).naive_local())
}

fn has_offset(stored: &str) -> bool {
    let parts = DATE_TIME.captures(stored);
    parts.is_some_and(|p| p.get(4).is_some() || p.get(5).is_some())
}

/// What a picked time is stored as: the old text if it means the same (its
/// seconds and offset stay as written), else the picked time, with the offset
/// of this computer if the old one had an offset.
pub fn stored_time(picked: Option<NaiveDateTime>, original: &str) -> String {
    let Some(picked) = picked.and_then(|t| t.with_second(0)) else {
        return String::new();
    };
    if local_time(original) == Some(picked) {
        return original.to_owned();
    }
    let here = Local.from_local_datetime(&picked).earliest();
    match here.filter(|_| has_offset(original)) {
        Some(here) => here.format("%Y-%m-%dT%H:%M%:z").to_string(),
        None => picked.format("%Y-%m-%dT%H:%M").to_string(),
    }
}

/// What a time typed as `2026-03-01 09:30` is stored as, by the rules of
/// [`stored_time`].
pub fn typed_time(typed: &str, original: &str) -> String {
    let typed = typed.trim();
    let iso = typed.replacen(' ', "T", 1);
    match local_time(&iso) {
        Some(_) if has_offset(&iso) => iso,
        Some(time) => stored_time(Some(time), original),
        None => typed.to_owned(),
    }
}

fn time_words(stored: &str) -> String {
    match local_time(stored) {
        Some(time) => time.format("%Y-%m-%d %H:%M").to_string(),
        None => stored.to_owned(),
    }
}

/// `137 EUR` is `137` in a column of EUR.
fn strip_unit(typed: &str, unit: Option<&str>) -> String {
    let typed = typed.trim();
    let number = unit.filter(|u| !u.is_empty()).and_then(|unit| {
        let start = typed.len().checked_sub(unit.len())?;
        let (number, end) = (typed.get(..start)?, typed.get(start..)?);
        (end.to_lowercase() == unit.to_lowercase()).then(|| number.trim())
    });
    number.filter(|n| !n.is_empty()).unwrap_or(typed).to_owned()
}

/// One value of a `number`, `datetime`, `duration` or text column as the grid
/// shows it.
pub fn words(column: &Column, value: &str) -> String {
    match (column.column_type.as_str(), &column.unit) {
        ("number", Some(unit)) if !unit.is_empty() => format!("{value} {unit}"),
        ("datetime", _) => time_words(value),
        ("duration", _) => duration_words(value),
        _ => value.to_owned(),
    }
}

/// The text a typed editor starts with.
pub fn editor_text(column: &Column, stored: &str) -> String {
    match column.column_type.as_str() {
        "duration" => duration_input(stored),
        "datetime" => time_words(stored),
        _ => stored.to_owned(),
    }
}

/// What the text of a typed editor is stored as.
pub fn stored_text(column: &Column, typed: &str) -> String {
    match column.column_type.as_str() {
        "number" => strip_unit(typed, column.unit.as_deref()),
        "duration" => parse_duration(typed),
        _ => typed.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::tests::column;

    #[test]
    fn durations_in_words() {
        for (iso, words) in [
            ("PT2H30M", "2 h 30 min"),
            ("P1Y2M3W4DT5H6M7.5S", "1 y 2 mo 3 w 4 d 5 h 6 min 7.5 s"),
            ("PT0S", "0 s"),
            ("P", "P"),
            ("PT", "PT"),
            ("soon", "soon"),
        ] {
            assert_eq!(duration_words(iso), words);
        }
    }

    #[test]
    fn durations_to_edit_and_back() {
        for (iso, typed) in [
            ("PT2H30M", "2:30"),
            ("PT45M", "0:45"),
            ("PT137H", "137:00"),
            ("P1DT2H", "P1DT2H"),
            ("PT2H0S", "2:00"),
            ("PT5S", "PT5S"),
        ] {
            assert_eq!(duration_input(iso), typed);
        }
        for (typed, iso) in [
            ("2:30", "PT2H30M"),
            (" 0:05 ", "PT5M"),
            ("0:00", "PT0S"),
            ("137:00", "PT137H"),
            ("pt2h", "PT2H"),
            ("2:75", "2:75"),
            ("soon", "soon"),
        ] {
            assert_eq!(parse_duration(typed), iso);
        }
    }

    #[test]
    fn an_unchanged_time_keeps_its_text() {
        let time = |t: &str| NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M").ok();
        let plain = "2026-03-01T09:30:07";
        assert_eq!(stored_time(time("2026-03-01T09:30"), plain), plain);
        assert_eq!(
            stored_time(time("2026-03-01T10:00"), plain),
            "2026-03-01T10:00"
        );
        assert_eq!(stored_time(None, plain), "");
        assert_eq!(
            stored_time(time("2026-03-01T10:00"), ""),
            "2026-03-01T10:00"
        );

        let zoned = "2026-03-01T09:30:00+05:00";
        assert_eq!(stored_time(local_time(zoned), zoned), zoned);
        let moved = stored_time(time("2026-03-01T10:00"), zoned);
        assert!(
            moved.starts_with("2026-03-01T10:00") && has_offset(&moved),
            "{moved}"
        );
        assert_eq!(local_time(&moved), time("2026-03-01T10:00"));
    }

    #[test]
    fn a_time_is_typed_in_words() {
        for (typed, original, stored) in [
            ("2026-03-01 09:30", "", "2026-03-01T09:30"),
            (" 2026-03-01T09:30 ", "", "2026-03-01T09:30"),
            (
                "2026-03-01 09:30",
                "2026-03-01T09:30:07",
                "2026-03-01T09:30:07",
            ),
            ("2026-03-01 09:30Z", "", "2026-03-01T09:30Z"),
            ("next week", "2026-03-01T09:30", "next week"),
            ("", "2026-03-01T09:30", ""),
        ] {
            assert_eq!(typed_time(typed, original), stored);
        }
    }

    #[test]
    fn numbers_and_their_unit() {
        assert_eq!(strip_unit("137 EUR", Some("EUR")), "137");
        assert_eq!(strip_unit("137eur", Some("EUR")), "137");
        assert_eq!(strip_unit("EUR", Some("EUR")), "EUR");
        assert_eq!(strip_unit(" 137 ", None), "137");
        let mut price = column("price", "number");
        price.unit = Some("EUR".into());
        assert_eq!(words(&price, "137"), "137 EUR");
    }
}

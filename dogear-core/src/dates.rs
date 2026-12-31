//! Dates as feeds write them, and how the app says them.

const DAY_SECS: i64 = 86_400;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Days from 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(days: i64) -> (i64, usize, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month as usize, day)
}

fn clock(text: &str) -> Option<i64> {
    let mut parts = text.split(':').map(|p| p.parse::<i64>().ok());
    let (h, m) = (parts.next()??, parts.next()??);
    let s = parts.next().flatten().unwrap_or(0);
    ((0..24).contains(&h) && (0..60).contains(&m) && (0..=60).contains(&s))
        .then_some(h * 3600 + m * 60 + s)
}

/// The offset of a zone such as `+0200`, `-07:00`, `GMT` or `PDT`, in seconds.
fn zone(text: &str) -> i64 {
    let sign = match text.as_bytes().first() {
        Some(b'+') => 1,
        Some(b'-') => -1,
        _ => {
            let hours = match text {
                "EDT" => -4,
                "EST" | "CDT" => -5,
                "CST" | "MDT" => -6,
                "MST" | "PDT" => -7,
                "PST" => -8,
                _ => 0,
            };
            return hours * 3600;
        }
    };
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let n: i64 = digits.parse().unwrap_or(0);
    sign * ((n / 100) * 3600 + (n % 100) * 60)
}

/// A feed's date (`Thu, 31 Dec 2026 10:00:00 -0800`) in Unix milliseconds.
pub fn parse_rfc2822(text: &str) -> Option<i64> {
    let rest = text.split_once(',').map_or(text, |(_, rest)| rest);
    let mut words = rest.split_whitespace();
    let day: i64 = words.next()?.parse().ok()?;
    let name = words.next()?.get(..3)?;
    let month = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(name))? as i64 + 1;
    let year: i64 = words.next()?.parse().ok()?;
    let secs = clock(words.next()?)?;
    let offset = words.next().map_or(0, zone);
    let valid = (1..=31).contains(&day) && (1900..3000).contains(&year);
    valid.then(|| (days_from_civil(year, month, day) * DAY_SECS + secs - offset) * 1000)
}

/// `2026-12-31T10:00:00Z`, as Apple's directory writes it, in Unix milliseconds.
pub fn parse_iso(text: &str) -> Option<i64> {
    let (date, time) = text.trim_end_matches('Z').split_once('T')?;
    let mut parts = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    let valid = (1..=12).contains(&m) && (1..=31).contains(&d);
    valid.then_some((days_from_civil(y, m, d) * DAY_SECS + clock(time)?) * 1000)
}

/// "Today", "Yesterday", "3 days ago", then the date.
pub fn ago(then_ms: i64, now_ms: i64) -> String {
    let days = (now_ms - then_ms).div_euclid(DAY_SECS * 1000);
    match days {
        i64::MIN..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => format!("{days} days ago"),
        _ => {
            let (y, m, d) = civil_from_days(then_ms.div_euclid(DAY_SECS * 1000));
            let (this_year, ..) = civil_from_days(now_ms.div_euclid(DAY_SECS * 1000));
            let month = MONTHS[m - 1];
            if y == this_year {
                format!("{month} {d}")
            } else {
                format!("{month} {d}, {y}")
            }
        }
    }
}

/// `1:02:03` or `4:05`, for a position.
pub fn position(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// `1 h 5 min` or `48 min`, for a length.
pub fn length(secs: f64) -> String {
    let minutes = (secs / 60.0).ceil().max(1.0) as u64;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// A feed's length: `1:02:03`, `62:03` or plain seconds.
pub fn parse_length(text: &str) -> f64 {
    let mut total = 0.0;
    for part in text.trim().split(':') {
        let Ok(n) = part.trim().parse::<f64>() else {
            return 0.0;
        };
        total = total * 60.0 + n;
    }
    if total.is_finite() && total > 0.0 {
        total
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_dates_feeds_write() {
        let noon = 1_798_718_400_000; // 2026-12-31T12:00:00Z
        assert_eq!(parse_iso("2026-12-31T12:00:00Z"), Some(noon));
        for text in [
            "Thu, 31 Dec 2026 12:00:00 GMT",
            "Thu, 31 Dec 2026 04:00:00 -0800",
            "31 Dec 2026 04:00:00 PST",
            "Thu, 31 December 2026 12:00 +0000",
        ] {
            assert_eq!(parse_rfc2822(text), Some(noon), "{text}");
        }
        assert_eq!(parse_rfc2822("1 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(
            parse_rfc2822("29 Feb 2024 00:00:00 GMT"),
            Some(1_709_164_800_000)
        );
        for junk in ["", "yesterday", "Thu, 99 Foo 2026 12:00:00 GMT", "é, é é é"] {
            assert_eq!(parse_rfc2822(junk), None, "{junk}");
        }
    }

    #[test]
    fn says_when_an_episode_came_out() {
        let now = parse_iso("2026-12-31T12:00:00Z").unwrap();
        let day = DAY_SECS * 1000;
        assert_eq!(ago(now - day / 2, now), "Today");
        assert_eq!(ago(now - day, now), "Yesterday");
        assert_eq!(ago(now - 4 * day, now), "4 days ago");
        assert_eq!(ago(now - 30 * day, now), "Dec 1");
        assert_eq!(
            ago(parse_iso("2024-02-29T00:00:00Z").unwrap(), now),
            "Feb 29, 2024"
        );
    }

    #[test]
    fn reads_and_says_lengths() {
        assert_eq!(parse_length("1:02:03"), 3723.0);
        assert_eq!(parse_length("62:03"), 3723.0);
        assert_eq!(parse_length("3723"), 3723.0);
        assert_eq!(parse_length("about an hour"), 0.0);
        assert_eq!(position(3723.9), "1:02:03");
        assert_eq!(position(65.0), "1:05");
        assert_eq!(length(3723.0), "1 h 3 min");
        assert_eq!(length(7200.0), "2 h");
        assert_eq!(length(10.0), "1 min");
    }
}

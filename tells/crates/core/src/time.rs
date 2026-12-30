//! Calendar maths and timezone tables. No tz database in wasm: the worker builds a
//! `TzTable` from `Intl.DateTimeFormat` (see ADR §Timezones) and core only does lookups.

/// Unix epoch day -> (year, month 1..=12, day 1..=31). Proleptic Gregorian.
pub fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (y, m, d)
}

/// (year, month, day) -> Unix epoch day.
pub fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 0 = Monday .. 6 = Sunday.
pub fn weekday(epoch_day: i64) -> u8 {
    (epoch_day + 3).rem_euclid(7) as u8
}

pub fn date_str(epoch_day: i64) -> String {
    let (y, m, d) = civil_from_days(epoch_day);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn month_str(y: i32, m: u8) -> String {
    format!("{y:04}-{m:02}")
}

/// UTC-offset transitions for one IANA zone: `offsets[i]` applies from `starts[i]`
/// (UTC seconds) until the next start. Always non-empty; `starts[0] == i64::MIN`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TzTable {
    pub name: String,
    starts: Vec<i64>,
    offsets: Vec<i32>,
}

/// Local wall-clock breakdown of one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub epoch_day: i64,
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub weekday: u8,
}

impl TzTable {
    pub fn utc() -> Self {
        TzTable { name: "UTC".into(), starts: vec![i64::MIN], offsets: vec![0] }
    }

    /// From the worker's flat `[utcStart0, offset0, utcStart1, offset1, ...]` (seconds).
    /// Unsorted or malformed input falls back to UTC rather than failing.
    pub fn from_flat(name: &str, flat: &[f64]) -> Self {
        let mut starts = vec![i64::MIN];
        let mut offsets = vec![0];
        for &[s, o] in flat.as_chunks::<2>().0 {
            let (s, o) = (s as i64, o as i32);
            if starts.len() == 1 {
                offsets[0] = o; // offset before the first known transition
            }
            if s <= *starts.last().unwrap_or(&i64::MIN) || o.abs() > 18 * 3600 {
                return TzTable::utc();
            }
            starts.push(s);
            offsets.push(o);
        }
        TzTable { name: name.into(), starts, offsets }
    }

    /// EU-style DST (last Sunday of March/October, 01:00 UTC). For native tests and samplegen
    /// only; the browser always uses Intl. `std_offset_s` is 0 for Europe/Lisbon.
    pub fn eu_rule(name: &str, std_offset_s: i32, from_year: i32, to_year: i32) -> Self {
        let mut flat = Vec::new();
        let last_sunday = |y: i32, m: u8| {
            let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
            let last = next - 1;
            last - i64::from(weekday(last) + 1) % 7
        };
        for y in from_year..=to_year {
            flat.push((last_sunday(y, 3) * 86_400 + 3600) as f64);
            flat.push(f64::from(std_offset_s + 3600));
            flat.push((last_sunday(y, 10) * 86_400 + 3600) as f64);
            flat.push(f64::from(std_offset_s));
        }
        let mut t = TzTable::from_flat(name, &flat);
        t.offsets[0] = std_offset_s;
        t
    }

    pub fn offset_at(&self, utc_s: i64) -> i32 {
        let i = self.starts.partition_point(|&s| s <= utc_s);
        self.offsets[i.saturating_sub(1)]
    }

    /// Wall-clock seconds (as if UTC) -> UTC seconds. In a DST gap or overlap, picks the
    /// earlier offset; deterministic, documented in METRICS.md.
    pub fn local_to_utc(&self, local_s: i64) -> i64 {
        let guess = local_s - i64::from(self.offset_at(local_s));
        local_s - i64::from(self.offset_at(guess))
    }

    pub fn local(&self, utc_ms: i64) -> Local {
        let s = utc_ms.div_euclid(1000) + i64::from(self.offset_at(utc_ms.div_euclid(1000)));
        let epoch_day = s.div_euclid(86_400);
        let (year, month, day) = civil_from_days(epoch_day);
        Local {
            epoch_day,
            year,
            month,
            day,
            hour: (s.rem_euclid(86_400) / 3600) as u8,
            weekday: weekday(epoch_day),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        for d in [-1_000_000, -1, 0, 1, 18_993, 20_454, 2_000_000] {
            let (y, m, dd) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, dd), d);
        }
        assert_eq!(date_str(0), "1970-01-01");
        assert_eq!(weekday(0), 3); // Thursday
    }

    #[test]
    fn lisbon_summer_is_utc_plus_one() {
        let t = TzTable::eu_rule("Europe/Lisbon", 0, 2019, 2026);
        let summer = days_from_civil(2024, 7, 1) * 86_400 + 12 * 3600;
        let winter = days_from_civil(2024, 1, 15) * 86_400 + 12 * 3600;
        assert_eq!(t.offset_at(summer), 3600);
        assert_eq!(t.offset_at(winter), 0);
        assert_eq!(t.local(summer * 1000).hour, 13);
        assert_eq!(t.local_to_utc(summer + 3600), summer);
    }
}

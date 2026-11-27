//! Pure domain rules (no IO, no clock, no async): travel-time model, scoring/ranking,
//! evaluation with conflict codes, and the deterministic Fold solver. See handoff/arch/ADR.md.

pub mod evaluate;
pub mod score;
pub mod solve;
pub mod travel;

/// The fixed tag vocabulary (index = bit in `Place::tags`).
pub const TAGS: [&str; 16] = [
    "art", "history", "food", "coffee", "nature", "beach", "nightlife", "music", "family", "shopping", "design", "views",
    "wellness", "markets", "architecture", "local",
];

pub fn tag_index(tag: &str) -> Option<usize> {
    TAGS.iter().position(|t| *t == tag)
}

/// Tag names -> bitmask; unknown tags are ignored (callers validate first).
pub fn tag_mask<S: AsRef<str>>(tags: &[S]) -> u16 {
    tags.iter().filter_map(|t| tag_index(t.as_ref())).fold(0u16, |m, i| m | (1 << i))
}

pub const KINDS: [&str; 5] = ["stay", "sight", "food", "activity", "night"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Stay,
    Sight,
    Food,
    Activity,
    Night,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "stay" => Kind::Stay,
            "sight" => Kind::Sight,
            "food" => Kind::Food,
            "activity" => Kind::Activity,
            "night" => Kind::Night,
            _ => return None,
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Stay => "stay",
            Kind::Sight => "sight",
            Kind::Food => "food",
            Kind::Activity => "activity",
            Kind::Night => "night",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    Relaxed,
    Balanced,
    Packed,
}

impl Pace {
    pub fn parse(s: &str) -> Option<Pace> {
        Some(match s {
            "relaxed" => Pace::Relaxed,
            "balanced" => Pace::Balanced,
            "packed" => Pace::Packed,
            _ => return None,
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Pace::Relaxed => "relaxed",
            Pace::Balanced => "balanced",
            Pace::Packed => "packed",
        }
    }
    /// Max stops per day.
    pub fn max_stops(self) -> usize {
        match self {
            Pace::Relaxed => 3,
            Pace::Balanced => 4,
            Pace::Packed => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Walk,
    Transit,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s {
            "walk" => Some(Mode::Walk),
            "transit" => Some(Mode::Transit),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Walk => "walk",
            Mode::Transit => "transit",
        }
    }
}

/// A place as the rules see it. `hours[weekday]` (0 = Monday) holds sorted `(open_min, close_min)`.
#[derive(Debug, Clone)]
pub struct Place {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
    pub lat: f64,
    pub lon: f64,
    pub tags: u16,
    pub price_level: i32,
    pub cost_cents: i64,
    pub duration_min: i32,
    pub rating_tenths: i32,
    pub district_id: i64,
    pub hours: [Vec<(i32, i32)>; 7],
}

impl Place {
    pub fn open_on(&self, weekday: usize) -> bool {
        !self.hours[weekday % 7].is_empty()
    }
}

/// A traveler: per-tag interest weight 0..3 (indexed like `TAGS`).
#[derive(Debug, Clone)]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub earliest_start_min: i32,
    pub max_walk_m: i32,
    pub weights: [u8; 16],
}

impl Member {
    pub fn new(id: i64, name: &str, earliest_start_min: i32, max_walk_m: i32) -> Member {
        Member { id, name: name.to_string(), earliest_start_min, max_walk_m, weights: [0; 16] }
    }
    pub fn with(mut self, tag: &str, w: u8) -> Member {
        if let Some(i) = tag_index(tag) {
            self.weights[i] = w.min(3);
        }
        self
    }
}

/// Trip settings the rules need.
#[derive(Debug, Clone)]
pub struct Trip {
    /// Weekday of day 0 (0 = Monday).
    pub start_weekday: usize,
    pub days: usize,
    pub daily_budget_cents: i64,
    pub pace: Pace,
    pub mode: Mode,
    pub stay: Option<Place>,
    pub members: Vec<Member>,
}

impl Trip {
    pub fn weekday(&self, day_index: usize) -> usize {
        (self.start_weekday + day_index) % 7
    }
}

/// "HH:MM" for a minute-of-day value (>= 1440 wraps).
pub fn hhmm(min: i32) -> String {
    let m = min.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// "$18" (rounded up) for cents.
pub fn dollars_ceil(cents: i64) -> String {
    format!("${}", (cents + 99) / 100)
}

/// Shared helpers for unit tests across domain modules.
#[cfg(test)]
pub mod testutil {
    use super::*;

    pub fn hours_all(open: i32, close: i32) -> [Vec<(i32, i32)>; 7] {
        std::array::from_fn(|_| vec![(open, close)])
    }

    /// A place at (x, y) metres around a fixed origin.
    pub fn place(id: i64, kind: Kind, x: f64, y: f64, tags: &[&str], cost: i64, dur: i32) -> Place {
        Place {
            id,
            name: format!("P{id}"),
            kind,
            lat: 40.19 - y / 110_574.0,
            lon: -70.08 + x / 85_020.0,
            tags: tag_mask(tags),
            price_level: 1,
            cost_cents: cost,
            duration_min: dur,
            rating_tenths: 40,
            district_id: 1,
            hours: hours_all(480, 1320),
        }
    }

    pub fn trip(stay: Option<Place>, members: Vec<Member>, days: usize, pace: Pace) -> Trip {
        Trip { start_weekday: 0, days, daily_budget_cents: 20_000, pace, mode: Mode::Walk, stay, members }
    }
}

/// Local map projection (equirectangular, origin = NW corner, x east, y south; see GET /map).
pub mod geo {
    pub const CITY: &str = "Port Calloway";
    pub const ORIGIN_LAT: f64 = 40.19;
    pub const ORIGIN_LON: f64 = -70.08;
    pub const M_PER_DEG_LAT: f64 = 110_574.0;
    pub const M_PER_DEG_LON: f64 = 85_020.0;
    pub const WIDTH_M: i64 = 12_400;
    pub const HEIGHT_M: i64 = 9_800;

    pub fn to_xy(lat: f64, lon: f64) -> (i64, i64) {
        (((lon - ORIGIN_LON) * M_PER_DEG_LON).round() as i64, ((ORIGIN_LAT - lat) * M_PER_DEG_LAT).round() as i64)
    }

    /// Inverse of `to_xy`, rounded to 6 decimals (~0.1 m).
    pub fn to_latlon(x: f64, y: f64) -> (f64, f64) {
        let r = |v: f64| (v * 1e6).round() / 1e6;
        (r(ORIGIN_LAT - y / M_PER_DEG_LAT), r(ORIGIN_LON + x / M_PER_DEG_LON))
    }

    /// Ray-casting point-in-polygon test.
    pub fn inside(poly: &[[i64; 2]], x: f64, y: f64) -> bool {
        let mut c = false;
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + n - 1) % n]);
            let (xi, yi, xj, yj) = (a[0] as f64, a[1] as f64, b[0] as f64, b[1] as f64);
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                c = !c;
            }
        }
        c
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn projection_round_trips() {
            let (lat, lon) = to_latlon(6290.0, 4310.0);
            assert_eq!(to_xy(lat, lon), (6290, 4310));
            let sq = [[0, 0], [10, 0], [10, 10], [0, 10]];
            assert!(inside(&sq, 5.0, 5.0) && !inside(&sq, 15.0, 5.0));
        }
    }
}

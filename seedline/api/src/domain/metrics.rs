//! Overview KPI math over daily series (sim days). Pure.

use super::money::{delta_bps, ratio_bps};

pub const KPI_WINDOW: i32 = 30;
pub const SPARK_POINTS: i32 = 7;

/// Per-sim-day totals; `first_day` is the sim day of index 0.
#[derive(Debug, Clone, Default)]
pub struct DailySeries {
    pub first_day: i32,
    pub gmv: Vec<i64>,
    pub spend: Vec<i64>,
    pub attributed_gmv: Vec<i64>,
    pub attributed_commission: Vec<i64>,
}

impl DailySeries {
    pub fn new(first_day: i32, days: usize) -> Self {
        Self {
            first_day,
            gmv: vec![0; days],
            spend: vec![0; days],
            attributed_gmv: vec![0; days],
            attributed_commission: vec![0; days],
        }
    }
    pub fn index(&self, day: i32) -> Option<usize> {
        usize::try_from(day - self.first_day).ok().filter(|i| *i < self.gmv.len())
    }
    fn sum(v: &[i64], first_day: i32, end_day: i32) -> i64 {
        (end_day - KPI_WINDOW + 1..=end_day).filter_map(|d| usize::try_from(d - first_day).ok()).filter_map(|i| v.get(i)).sum()
    }
}

/// A shipped sample: ship day and first video day (sim days).
#[derive(Debug, Clone, Copy)]
pub struct ShipFact {
    pub ship_day: i32,
    pub first_video_day: Option<i32>,
}

impl ShipFact {
    /// A sample closes when first posted or 30 days after shipping, whichever is first.
    fn close(&self) -> (i32, bool) {
        let timeout = self.ship_day + KPI_WINDOW;
        match self.first_video_day {
            Some(v) if v < timeout => (v, true),
            _ => (timeout, false),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kpi {
    pub value: Option<i64>,
    pub previous: Option<i64>,
    pub delta_bps: Option<i32>,
    pub sparkline: Vec<Option<i64>>,
}

fn kpi(f: impl Fn(i32) -> Option<i64>, today: i32) -> Kpi {
    let value = f(today);
    let previous = f(today - KPI_WINDOW);
    Kpi {
        value,
        previous,
        delta_bps: delta_bps(value, previous),
        sparkline: (today - SPARK_POINTS + 1..=today).map(&f).collect(),
    }
}

pub struct Kpis {
    pub gmv_30d_cents: Kpi,
    pub sample_spend_30d_cents: Kpi,
    pub roi_bps: Kpi,
    pub posted_rate_bps: Kpi,
}

/// KPIs for the 30 sim days ending `today` (inclusive) vs the 30 before; sparkline = the same
/// 30-day value as of each of the last 7 days.
pub fn kpis(s: &DailySeries, ships: &[ShipFact], today: i32) -> Kpis {
    let sum = |v: &[i64], d: i32| DailySeries::sum(v, s.first_day, d);
    let posted = |end: i32| {
        let (mut closed, mut posted) = (0i64, 0i64);
        for f in ships {
            let (day, p) = f.close();
            if day > end - KPI_WINDOW && day <= end {
                closed += 1;
                posted += i64::from(p);
            }
        }
        ratio_bps(posted, closed).map(i64::from)
    };
    Kpis {
        gmv_30d_cents: kpi(|d| Some(sum(&s.gmv, d)), today),
        sample_spend_30d_cents: kpi(|d| Some(sum(&s.spend, d)), today),
        roi_bps: kpi(
            |d| ratio_bps(sum(&s.attributed_gmv, d), sum(&s.spend, d) + sum(&s.attributed_commission, d)).map(i64::from),
            today,
        ),
        posted_rate_bps: kpi(posted, today),
    }
}

/// Funnel conversion: each stage vs the previous one; the first stage has none.
pub fn funnel(counts: &[i64]) -> Vec<Option<i32>> {
    counts.iter().enumerate().map(|(i, c)| if i == 0 { None } else { ratio_bps(*c, counts[i - 1]) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_and_sparkline() {
        let mut s = DailySeries::new(0, 70);
        for d in 0..70usize {
            s.gmv[d] = 100;
            s.spend[d] = if d >= 40 { 20 } else { 10 };
            s.attributed_gmv[d] = 50;
            s.attributed_commission[d] = 5;
        }
        let k = kpis(&s, &[], 69);
        assert_eq!(k.gmv_30d_cents.value, Some(3_000));
        assert_eq!(k.gmv_30d_cents.previous, Some(3_000));
        assert_eq!(k.gmv_30d_cents.delta_bps, Some(0));
        assert_eq!(k.sample_spend_30d_cents.value, Some(600));
        assert_eq!(k.sample_spend_30d_cents.previous, Some(300));
        assert_eq!(k.sample_spend_30d_cents.delta_bps, Some(10_000));
        assert_eq!(k.gmv_30d_cents.sparkline.len(), 7);
        // roi = 1500 / (600 + 150) = 2.0x
        assert_eq!(k.roi_bps.value, Some(20_000));
        assert_eq!(k.posted_rate_bps.value, None);
        // before the series starts: partial sums only
        let early = kpis(&s, &[], 10);
        assert_eq!(early.gmv_30d_cents.value, Some(1_100));
        assert_eq!(early.gmv_30d_cents.previous, Some(0));
        assert_eq!(early.gmv_30d_cents.delta_bps, None);
    }

    #[test]
    fn posted_rate_counts_closings_in_window() {
        let ships = [
            ShipFact { ship_day: 50, first_video_day: Some(55) }, // closes 55 posted
            ShipFact { ship_day: 30, first_video_day: None },     // closes 60 not posted
            ShipFact { ship_day: 65, first_video_day: None },     // still open
            ShipFact { ship_day: 10, first_video_day: Some(12) }, // closes 12 (previous window)
        ];
        let k = kpis(&DailySeries::new(0, 70), &ships, 69);
        assert_eq!(k.posted_rate_bps.value, Some(5_000));
        assert_eq!(k.posted_rate_bps.previous, Some(10_000));
    }

    #[test]
    fn funnel_conversion() {
        assert_eq!(funnel(&[312, 188, 0, 0]), vec![None, Some(6_026), Some(0), None]);
    }
}

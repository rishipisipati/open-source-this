//! Use-cases that orchestrate adapter + domain + store inside transactions.

pub mod advance;
pub mod auth;
pub mod decide;
pub mod seed;

use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};

/// Simulator clock: sim day N spans `[epoch + N d, epoch + N+1 d)`.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub epoch: DateTime<Utc>,
    pub day: i32,
}

impl Clock {
    pub fn day_start(&self, day: i32) -> DateTime<Utc> {
        self.epoch + Duration::days(i64::from(day))
    }
    pub fn today_start(&self) -> DateTime<Utc> {
        self.day_start(self.day)
    }
    /// Exclusive end of the current sim day (`sim_clock.sim_now` in SQL).
    pub fn sim_now(&self) -> DateTime<Utc> {
        self.day_start(self.day + 1)
    }
    /// Time stamped on user actions: the current sim day plus the wall-clock time of day.
    pub fn action_time(&self) -> DateTime<Utc> {
        let secs = i64::from(Utc::now().num_seconds_from_midnight());
        self.today_start() + Duration::seconds(secs)
    }
    pub fn date_of_day(&self, day: i32) -> NaiveDate {
        self.day_start(day).date_naive()
    }
}

//! Shop access boundary. Real platform adapters would implement [`ShopAdapter`]; the only shipped
//! implementation is the deterministic [`SimShop`] (no scraping, no unofficial automation).

use std::collections::BTreeMap;
use std::future::Future;

use chrono::{DateTime, Duration, Utc};

use crate::domain::sim::{self, CreatorFacts, NewOrder, NewRequest, ProductFacts, Traits, VideoFacts};

#[derive(Debug, thiserror::Error)]
#[error("shop adapter error: {0}")]
pub struct AdapterError(pub String);

/// The sim day being processed.
#[derive(Debug, Clone, Copy)]
pub struct DayContext {
    pub day: i32,
    pub epoch: DateTime<Utc>,
}

impl DayContext {
    pub fn start(&self) -> DateTime<Utc> {
        self.epoch + Duration::days(i64::from(self.day))
    }
    pub fn day_of(&self, t: DateTime<Utc>) -> i32 {
        i32::try_from((t - self.epoch).num_seconds().div_euclid(86_400)).unwrap_or(i32::MAX)
    }
}

#[derive(Debug, Clone)]
pub struct ShippedSample {
    pub request_id: i64,
    pub creator_id: i64,
    pub product_id: i64,
    pub shipped_at: DateTime<Utc>,
    pub followers: i64,
    pub avg_views: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVideo {
    pub creator_id: i64,
    pub product_id: i64,
    pub sample_request_id: i64,
    pub posted_at: DateTime<Utc>,
    pub views: i64,
}

#[derive(Debug, Clone)]
pub struct OutboxMsg {
    pub id: i64,
    pub creator_id: i64,
}

#[derive(Debug, Clone)]
pub struct SentInvite {
    pub id: i64,
    pub creator_id: i64,
    pub followers: i64,
    pub sent_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteResponse {
    pub id: i64,
    pub accepted: bool,
    pub at: DateTime<Utc>,
}

pub trait ShopAdapter: Send + Sync {
    fn pull_new_requests(
        &self,
        day: &DayContext,
        creators: &[CreatorFacts],
        products: &[ProductFacts],
    ) -> impl Future<Output = Result<Vec<NewRequest>, AdapterError>> + Send;

    /// Hands approved samples to the carrier; returns the ship time per request id.
    fn ship(
        &self,
        day: &DayContext,
        request_ids: &[i64],
    ) -> impl Future<Output = Result<Vec<(i64, DateTime<Utc>)>, AdapterError>> + Send;

    fn pull_videos(
        &self,
        day: &DayContext,
        shipped: &[ShippedSample],
    ) -> impl Future<Output = Result<Vec<NewVideo>, AdapterError>> + Send;

    fn pull_orders(
        &self,
        day: &DayContext,
        videos: &[VideoFacts],
        creators: &[CreatorFacts],
        products: &[ProductFacts],
    ) -> impl Future<Output = Result<Vec<NewOrder>, AdapterError>> + Send;

    /// Sends invites; returns the send time per delivered message id.
    fn deliver_invites(
        &self,
        day: &DayContext,
        msgs: &[OutboxMsg],
    ) -> impl Future<Output = Result<Vec<(i64, DateTime<Utc>)>, AdapterError>> + Send;

    fn pull_invite_responses(
        &self,
        day: &DayContext,
        sent: &[SentInvite],
    ) -> impl Future<Output = Result<Vec<InviteResponse>, AdapterError>> + Send;
}

/// Deterministic simulator: every answer is a pure function of (seed, day, entity ids).
#[derive(Debug, Clone, Copy)]
pub struct SimShop {
    pub seed: i64,
}

impl SimShop {
    pub fn traits_of(&self, c: &CreatorFacts) -> Traits {
        sim::traits(self.seed, c.id, c.followers, c.avg_views)
    }
}

impl ShopAdapter for SimShop {
    async fn pull_new_requests(
        &self,
        day: &DayContext,
        creators: &[CreatorFacts],
        products: &[ProductFacts],
    ) -> Result<Vec<NewRequest>, AdapterError> {
        Ok(sim::new_requests(self.seed, day.day, day.start(), creators, products))
    }

    async fn ship(&self, day: &DayContext, request_ids: &[i64]) -> Result<Vec<(i64, DateTime<Utc>)>, AdapterError> {
        let at = day.start() + Duration::hours(14);
        Ok(request_ids.iter().map(|id| (*id, at)).collect())
    }

    async fn pull_videos(&self, day: &DayContext, shipped: &[ShippedSample]) -> Result<Vec<NewVideo>, AdapterError> {
        let mut out = Vec::new();
        for s in shipped {
            let t = sim::traits(self.seed, s.creator_id, s.followers, s.avg_views);
            let ship_day = day.day_of(s.shipped_at);
            for (offset, views) in sim::post_plan(self.seed, s.request_id, &t, s.avg_views) {
                if ship_day + offset == day.day {
                    let minutes = 9 * 60 + s.request_id.rem_euclid(12 * 60);
                    out.push(NewVideo {
                        creator_id: s.creator_id,
                        product_id: s.product_id,
                        sample_request_id: s.request_id,
                        posted_at: day.start() + Duration::minutes(minutes),
                        views,
                    });
                }
            }
        }
        Ok(out)
    }

    async fn pull_orders(
        &self,
        day: &DayContext,
        videos: &[VideoFacts],
        creators: &[CreatorFacts],
        products: &[ProductFacts],
    ) -> Result<Vec<NewOrder>, AdapterError> {
        let traits: BTreeMap<i64, Traits> = creators.iter().map(|c| (c.id, self.traits_of(c))).collect();
        let prods: BTreeMap<i64, ProductFacts> = products.iter().map(|p| (p.id, p.clone())).collect();
        Ok(sim::orders_for_day(self.seed, day.day, day.start(), videos, &traits, &prods))
    }

    async fn deliver_invites(&self, day: &DayContext, msgs: &[OutboxMsg]) -> Result<Vec<(i64, DateTime<Utc>)>, AdapterError> {
        let at = day.start() + Duration::hours(9);
        Ok(msgs.iter().map(|m| (m.id, at)).collect())
    }

    async fn pull_invite_responses(&self, day: &DayContext, sent: &[SentInvite]) -> Result<Vec<InviteResponse>, AdapterError> {
        let mut out = Vec::new();
        for m in sent {
            let (accepted, delay) = sim::invite_response(self.seed, m.id, m.followers);
            if day.day_of(m.sent_at) + delay == day.day {
                let minutes = 10 * 60 + m.id.rem_euclid(10 * 60);
                out.push(InviteResponse { id: m.id, accepted, at: day.start() + Duration::minutes(minutes) });
            }
        }
        Ok(out)
    }
}

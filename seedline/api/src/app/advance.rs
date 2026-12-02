//! Use-case: advance the simulated world N days, one transaction per day under the sim_state row lock.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use sqlx::{PgConnection, PgPool};

use crate::adapter::{DayContext, OutboxMsg, SentInvite, ShippedSample, ShopAdapter};
use crate::domain::attribution::posted_rate_bps;
use crate::domain::money::{commission_cents, ratio_bps};
use crate::domain::rules::{evaluate, RuleAction, Snapshot};
use crate::domain::sim::{human_approves, CreatorFacts, ProductFacts, VideoFacts, ORDER_TAIL_DAYS};
use crate::domain::stage::{transition, Stage};
use crate::domain::template::{render, TemplateVars};
use crate::error::{AppError, AppResult};
use crate::store::sim::{self as ss, OrderBatch, RequestBatch, StageBatch};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdvanceTotals {
    pub sim_day: i32,
    pub new_requests: i32,
    pub auto_approved: i32,
    pub auto_rejected: i32,
    pub samples_shipped: i32,
    pub new_videos: i32,
    pub new_orders: i32,
    pub invites_sent: i32,
}

/// The seeded reviewer used while generating demo history.
#[derive(Debug, Clone)]
pub struct Human {
    pub user_id: i64,
    pub label: String,
}

pub async fn advance<A: ShopAdapter>(pool: &PgPool, adapter: &A, days: i32, human: Option<&Human>) -> AppResult<AdvanceTotals> {
    let mut totals = AdvanceTotals::default();
    for _ in 0..days {
        let mut tx = pool.begin().await?;
        tick(&mut tx, adapter, human, &mut totals).await?;
        tx.commit().await?;
    }
    Ok(totals)
}

struct Ev {
    creator_id: i64,
    stage: Stage,
    at: DateTime<Utc>,
    user_id: Option<i64>,
    label: String,
}

fn n(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

async fn tick<A: ShopAdapter>(
    conn: &mut PgConnection,
    adapter: &A,
    human: Option<&Human>,
    totals: &mut AdvanceTotals,
) -> AppResult<()> {
    let st = ss::lock_state(conn).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?;
    let day = st.current_day + 1;
    ss::set_day(conn, day).await?;
    totals.sim_day = day;
    let ctx = DayContext { day, epoch: st.epoch };
    let day_start = ctx.start();
    let sim_label = "Simulator".to_string();

    let creators = ss::creator_facts(conn).await?;
    let products = ss::product_facts(conn).await?;
    let live = crate::store::rules::live(conn).await?;
    let (live_version, live_rules) = live.map_or((None, Vec::new()), |l| (Some(l.version), l.rules));
    let mut stock: BTreeMap<i64, i32> = products.iter().map(|p| (p.id, p.sample_stock)).collect();
    let mut stock_delta: BTreeMap<i64, i32> = BTreeMap::new();
    let mut events: Vec<Ev> = Vec::new();
    let creator_by_id: BTreeMap<i64, &ss::CreatorFactRow> = creators.iter().map(|c| (c.id, c)).collect();

    // 1. invite responses for messages sent on earlier days
    let sent = ss::sent_unresolved(conn).await?;
    let campaign_of: BTreeMap<i64, String> = sent.iter().map(|s| (s.id, s.campaign_name.clone())).collect();
    let creator_of_msg: BTreeMap<i64, i64> = sent.iter().map(|s| (s.id, s.creator_id)).collect();
    let invites: Vec<SentInvite> = sent
        .iter()
        .map(|s| SentInvite { id: s.id, creator_id: s.creator_id, followers: s.followers, sent_at: s.sent_at })
        .collect();
    let responses = adapter.pull_invite_responses(&ctx, &invites).await?;
    if !responses.is_empty() {
        let ids: Vec<i64> = responses.iter().map(|r| r.id).collect();
        let states: Vec<String> =
            responses.iter().map(|r| if r.accepted { "accepted" } else { "declined" }.to_string()).collect();
        let ats: Vec<DateTime<Utc>> = responses.iter().map(|r| r.at).collect();
        ss::resolve_invites(conn, &ids, &states, &ats).await?;
        for r in &responses {
            if let Some(cid) = creator_of_msg.get(&r.id) {
                events.push(Ev {
                    creator_id: *cid,
                    stage: if r.accepted { Stage::Accepted } else { Stage::Declined },
                    at: r.at,
                    user_id: None,
                    label: campaign_of.get(&r.id).cloned().unwrap_or_else(|| sim_label.clone()),
                });
            }
        }
    }

    // 2. deliver today's invites (daily cap per running campaign)
    for camp in ss::running_campaigns(conn).await? {
        let queued = ss::queued_for(conn, camp.id, i64::from(camp.daily_cap)).await?;
        if queued.is_empty() {
            continue;
        }
        let msgs: Vec<OutboxMsg> = queued.iter().map(|q| OutboxMsg { id: q.id, creator_id: q.creator_id }).collect();
        let delivered = adapter.deliver_invites(&ctx, &msgs).await?;
        let by_id: BTreeMap<i64, &ss::QueuedRow> = queued.iter().map(|q| (q.id, q)).collect();
        let (mut ids, mut bodies, mut ats) = (Vec::new(), Vec::new(), Vec::new());
        for (id, at) in delivered {
            let Some(q) = by_id.get(&id) else { continue };
            let vars = TemplateVars {
                handle: &q.handle,
                display_name: &q.display_name,
                product: &camp.product_name,
                commission_bps: camp.commission_bps,
            };
            let mut body = render(&camp.template, &vars);
            body.truncate(4000);
            ids.push(id);
            bodies.push(body);
            ats.push(at);
            events.push(Ev { creator_id: q.creator_id, stage: Stage::Invited, at, user_id: None, label: camp.name.clone() });
        }
        totals.invites_sent += n(ids.len());
        ss::mark_sent(conn, &ids, &bodies, &ats).await?;
    }
    ss::finish_campaigns(conn, day_start + Duration::hours(23)).await?;

    // 3. ship samples approved before today
    let approved = ss::approved_before(conn, day_start).await?;
    if !approved.is_empty() {
        let ids: Vec<i64> = approved.iter().map(|a| a.id).collect();
        let shipped = adapter.ship(&ctx, &ids).await?;
        let creator_of: BTreeMap<i64, i64> = approved.iter().map(|a| (a.id, a.creator_id)).collect();
        let sids: Vec<i64> = shipped.iter().map(|s| s.0).collect();
        let sats: Vec<DateTime<Utc>> = shipped.iter().map(|s| s.1).collect();
        ss::mark_shipped(conn, &sids, &sats).await?;
        totals.samples_shipped += n(sids.len());
        for (id, at) in &shipped {
            if let Some(cid) = creator_of.get(id) {
                events.push(Ev { creator_id: *cid, stage: Stage::Shipped, at: *at, user_id: None, label: sim_label.clone() });
            }
        }
    }

    // 4. videos from samples shipped in the last 31 days; ghosting at day 30
    let shipped_rows = ss::shipped_between(conn, day_start - Duration::days(31), day_start).await?;
    let samples: Vec<ShippedSample> = shipped_rows
        .iter()
        .map(|s| ShippedSample {
            request_id: s.id,
            creator_id: s.creator_id,
            product_id: s.product_id,
            shipped_at: s.shipped_at,
            followers: s.followers,
            avg_views: s.avg_views,
        })
        .collect();
    let new_videos = adapter.pull_videos(&ctx, &samples).await?;
    if !new_videos.is_empty() {
        let c: Vec<i64> = new_videos.iter().map(|v| v.creator_id).collect();
        let p: Vec<i64> = new_videos.iter().map(|v| v.product_id).collect();
        let r: Vec<i64> = new_videos.iter().map(|v| v.sample_request_id).collect();
        let at: Vec<DateTime<Utc>> = new_videos.iter().map(|v| v.posted_at).collect();
        let views: Vec<i64> = new_videos.iter().map(|v| v.views).collect();
        ss::insert_videos(conn, &c, &p, &r, &at, &views).await?;
        totals.new_videos += n(new_videos.len());
        for v in &new_videos {
            events.push(Ev {
                creator_id: v.creator_id,
                stage: Stage::Posted,
                at: v.posted_at,
                user_id: None,
                label: sim_label.clone(),
            });
        }
    }
    for s in shipped_rows.iter().filter(|s| s.videos == 0 && ctx.day_of(s.shipped_at) + 30 == day) {
        if !new_videos.iter().any(|v| v.sample_request_id == s.id) {
            events.push(Ev {
                creator_id: s.creator_id,
                stage: Stage::Ghosted,
                at: day_start + Duration::hours(1),
                user_id: None,
                label: sim_label.clone(),
            });
        }
    }

    // 5. orders from videos posted on earlier days
    let facts: Vec<CreatorFacts> = creators
        .iter()
        .map(|c| CreatorFacts {
            id: c.id,
            followers: c.followers,
            avg_views: c.avg_views,
            categories: c.categories.clone(),
            stage: c.stage,
            can_request: c.ever_accepted && !c.has_pending && c.stage != Stage::Declined,
        })
        .collect();
    let pfacts: Vec<ProductFacts> = products
        .iter()
        .map(|p| ProductFacts {
            id: p.id,
            category: p.category.clone(),
            price_cents: p.price_cents,
            commission_bps: p.commission_bps,
        })
        .collect();
    let video_rows = ss::videos_between(conn, day_start - Duration::days(i64::from(ORDER_TAIL_DAYS) + 1), day_start).await?;
    let vfacts: Vec<VideoFacts> = video_rows
        .iter()
        .map(|v| VideoFacts {
            id: v.id,
            creator_id: v.creator_id,
            product_id: v.product_id,
            sample_request_id: v.sample_request_id,
            sample_shipped_at: v.sample_shipped_at,
            posted_day: ctx.day_of(v.posted_at),
            views: v.views,
        })
        .collect();
    let orders = adapter.pull_orders(&ctx, &vfacts, &facts, &pfacts).await?;
    if !orders.is_empty() {
        let b = OrderBatch {
            video_ids: orders.iter().map(|o| o.video_id).collect(),
            creator_ids: orders.iter().map(|o| o.creator_id).collect(),
            product_ids: orders.iter().map(|o| o.product_id).collect(),
            request_ids: orders.iter().map(|o| o.sample_request_id.unwrap_or(0)).collect(),
            ordered_ats: orders.iter().map(|o| o.ordered_at).collect(),
            qtys: orders.iter().map(|o| o.qty).collect(),
            gmvs: orders.iter().map(|o| o.gmv_cents).collect(),
            commissions: orders.iter().map(|o| o.commission_cents).collect(),
            attributed: orders.iter().map(|o| o.attributed).collect(),
        };
        ss::insert_orders(conn, &b).await?;
        ss::touch_activity(conn, &b.creator_ids, &b.ordered_ats).await?;
        totals.new_orders += n(orders.len());
        let mut first: BTreeMap<i64, DateTime<Utc>> = BTreeMap::new();
        for o in &orders {
            let e = first.entry(o.creator_id).or_insert(o.ordered_at);
            *e = (*e).min(o.ordered_at);
        }
        for (cid, at) in first {
            events.push(Ev { creator_id: cid, stage: Stage::Selling, at, user_id: None, label: sim_label.clone() });
        }
    }

    // 6. seeded human reviews requests that waited at least a full day (demo history only)
    if let Some(h) = human {
        let pending = ss::pending_before(conn, day_start - Duration::days(1)).await?;
        let at = day_start + Duration::hours(10);
        let (mut ids, mut statuses, mut traces) = (Vec::new(), Vec::new(), Vec::new());
        for p in &pending {
            let snap = Snapshot {
                followers: p.snap_followers,
                avg_views: p.snap_avg_views,
                gmv_30d_cents: p.snap_gmv_30d_cents,
                posting_rate_bps: p.snap_posting_rate_bps,
                open_samples: p.snap_open_samples,
                category_match: p.snap_category_match,
                est_roi_bps: p.snap_est_roi_bps,
                product_price_cents: p.snap_product_price_cents,
                product_stock: p.snap_product_stock,
            };
            let left = stock.get(&p.product_id).copied().unwrap_or(0);
            let approve = human_approves(st.seed, p.id, &snap) && left > 0;
            if approve {
                stock.insert(p.product_id, left - 1);
                *stock_delta.entry(p.product_id).or_default() -= 1;
            }
            let verdict = evaluate(&live_rules, &snap, live_version).verdict;
            ids.push(p.id);
            statuses.push(if approve { "approved" } else { "rejected" }.to_string());
            traces.push(serde_json::to_string(&verdict).map_err(AppError::internal)?);
            events.push(Ev {
                creator_id: p.creator_id,
                stage: if approve { Stage::SampleApproved } else { Stage::Rejected },
                at,
                user_id: Some(h.user_id),
                label: h.label.clone(),
            });
        }
        if !ids.is_empty() {
            ss::decide_bulk_by_user(conn, &ids, &statuses, &traces, h.user_id, at).await?;
        }
    }

    // 7. new requests, evaluated by the live rules on arrival
    let reqs = adapter.pull_new_requests(&ctx, &facts, &pfacts).await?;
    if !reqs.is_empty() {
        let ids: Vec<i64> = reqs.iter().map(|r| r.creator_id).collect();
        let metrics: BTreeMap<i64, ss::SnapshotMetrics> = ss::snapshot_metrics(conn, &ids, day_start + Duration::days(1))
            .await?
            .into_iter()
            .map(|m| (m.creator_id, m))
            .collect();
        let prod_by_id: BTreeMap<i64, &ss::ProductFactRow> = products.iter().map(|p| (p.id, p)).collect();
        let rule_label = live_version.map_or_else(|| "Rules".to_string(), |v| format!("Rules v{v}"));
        let mut b = RequestBatch::default();
        for r in &reqs {
            let (Some(c), Some(p), Some(m)) =
                (creator_by_id.get(&r.creator_id), prod_by_id.get(&r.product_id), metrics.get(&r.creator_id))
            else {
                continue;
            };
            let left = stock.get(&p.id).copied().unwrap_or(0);
            let expected_gmv = if m.hist_n > 0 { (2 * m.hist_gmv + m.hist_n) / (2 * m.hist_n) } else { 0 };
            let est_roi = (m.hist_n > 0)
                .then(|| {
                    ratio_bps(expected_gmv, p.cogs_cents + p.shipping_cents + commission_cents(expected_gmv, p.commission_bps))
                })
                .flatten();
            let snap = Snapshot {
                followers: c.followers,
                avg_views: c.avg_views,
                gmv_30d_cents: m.gmv_30d_cents,
                posting_rate_bps: posted_rate_bps(m.closed, m.closed_posted),
                open_samples: i32::try_from(m.open_samples).unwrap_or(i32::MAX),
                category_match: c.categories.contains(&p.category),
                est_roi_bps: est_roi,
                product_price_cents: p.price_cents,
                product_stock: left,
            };
            let verdict = evaluate(&live_rules, &snap, live_version).verdict;
            let status = match verdict.action {
                RuleAction::AutoApprove if left > 0 => {
                    stock.insert(p.id, left - 1);
                    *stock_delta.entry(p.id).or_default() -= 1;
                    totals.auto_approved += 1;
                    "approved"
                }
                RuleAction::AutoReject => {
                    totals.auto_rejected += 1;
                    "rejected"
                }
                _ => "pending",
            };
            events.push(Ev {
                creator_id: c.id,
                stage: Stage::SampleRequested,
                at: r.requested_at,
                user_id: None,
                label: sim_label.clone(),
            });
            if status != "pending" {
                events.push(Ev {
                    creator_id: c.id,
                    stage: if status == "approved" { Stage::SampleApproved } else { Stage::Rejected },
                    at: r.requested_at,
                    user_id: None,
                    label: rule_label.clone(),
                });
            }
            b.creator_ids.push(c.id);
            b.product_ids.push(p.id);
            b.requested_ats.push(r.requested_at);
            b.statuses.push(status.to_string());
            b.followers.push(snap.followers);
            b.avg_views.push(snap.avg_views);
            b.gmv_30d.push(snap.gmv_30d_cents);
            b.posting_rate.push(snap.posting_rate_bps.unwrap_or(-1));
            b.open_samples.push(snap.open_samples);
            b.category_match.push(snap.category_match);
            b.est_roi.push(snap.est_roi_bps.unwrap_or(-1));
            b.price.push(snap.product_price_cents);
            b.stock.push(snap.product_stock);
            b.cogs.push(p.cogs_cents);
            b.shipping.push(p.shipping_cents);
            b.arrival_version.push(live_version.unwrap_or(0));
            b.arrival_action.push(if live_version.is_some() { verdict.action.as_str().to_string() } else { String::new() });
            b.traces.push(if status == "pending" {
                String::new()
            } else {
                serde_json::to_string(&verdict).map_err(AppError::internal)?
            });
            // a rule decision needs a live version (decided_by_rule_version); without one everything stays pending
        }
        totals.new_requests += n(b.creator_ids.len());
        ss::insert_requests(conn, &b).await?;
    }
    if !stock_delta.is_empty() {
        let (pids, deltas): (Vec<i64>, Vec<i32>) = stock_delta.into_iter().unzip();
        ss::adjust_stock(conn, &pids, &deltas).await?;
    }

    // 8. stage transitions in time order (forward-only), one bulk write
    let mut stage_of: BTreeMap<i64, Stage> = creators.iter().map(|c| (c.id, c.stage)).collect();
    events.sort_by_key(|e| e.at);
    let mut batch = StageBatch::default();
    for e in &events {
        let Some(cur) = stage_of.get(&e.creator_id).copied() else { continue };
        if let Some(next) = transition(cur, e.stage) {
            stage_of.insert(e.creator_id, next);
            batch.push(e.creator_id, next, e.at, e.user_id, &e.label);
        }
    }
    ss::apply_stage_events(conn, &batch).await?;
    Ok(())
}

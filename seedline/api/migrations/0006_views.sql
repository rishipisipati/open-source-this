-- Split from handoff/arch/schema.sql (migrate: 0006_views). Do not edit; add a new migration instead.
-- Read-side metrics computed on read. sum(bigint) is numeric in PG: every sum is cast back to bigint (sqlx -> i64).
-- (data only changes on advance/decision; ~100k rows at 10x is a
-- few ms per aggregate). Escape hatch if p95 > 200 ms: refresh a creator_stats table inside the
-- advance transaction. sim_now = end of the current sim day.

CREATE VIEW sim_clock AS
SELECT epoch, current_day,
       epoch + make_interval(days => current_day + 1) AS sim_now   -- exclusive upper bound of "today"
FROM sim_state;

-- The ONE rounding rule, mirrored from Rust domain::money::ratio_bps (i128 there). Used by SQL only for
-- WHERE/ORDER BY on computed ROI in the CRM table; an integration test asserts Rust == SQL on seed data.
-- round half up: floor((2*num*10000 + den) / (2*den)); NULL when den = 0. Inputs are non-negative.
CREATE FUNCTION ratio_bps(num bigint, den bigint) RETURNS integer
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN CASE WHEN den = 0 THEN NULL ELSE ((2 * num * 10000 + den) / (2 * den))::integer END;

CREATE VIEW creator_metrics AS
SELECT c.id AS creator_id,
       COALESCE(o30.gmv, 0)                                             AS gmv_30d_cents,
       COALESCE(s.cogs, 0)                                              AS sample_cogs_cents,
       COALESCE(s.ship, 0)                                              AS shipping_cents,
       COALESCE(oa.comm, 0)                                             AS commission_cents,
       COALESCE(s.cogs, 0) + COALESCE(s.ship, 0) + COALESCE(oa.comm, 0) AS cost_cents,
       COALESCE(oa.gmv, 0)                                              AS attributed_gmv_cents,
       COALESCE(s.open_samples, 0)                                      AS open_samples,
       ratio_bps(COALESCE(s.closed_posted, 0), COALESCE(s.closed, 0))   AS posting_rate_bps,
       ratio_bps(COALESCE(oa.gmv, 0), COALESCE(s.cogs, 0) + COALESCE(s.ship, 0) + COALESCE(oa.comm, 0)) AS roi_bps
FROM creators c
CROSS JOIN sim_clock k
LEFT JOIN LATERAL (
    SELECT sum(o.gmv_cents)::bigint AS gmv FROM orders o
    WHERE o.creator_id = c.id AND o.ordered_at >= k.sim_now - interval '30 days' AND o.ordered_at < k.sim_now
) o30 ON true
LEFT JOIN LATERAL (
    SELECT sum(o.gmv_cents)::bigint AS gmv, sum(o.commission_cents)::bigint AS comm FROM orders o
    WHERE o.creator_id = c.id AND o.attributed
) oa ON true
LEFT JOIN LATERAL (
    SELECT sum(r.cogs_cents) FILTER (WHERE r.status = 'shipped')::bigint     AS cogs,
           sum(r.shipping_cents) FILTER (WHERE r.status = 'shipped')::bigint AS ship,
           count(*) FILTER (WHERE r.status = 'approved'
                            OR (r.status = 'shipped' AND r.shipped_at >= k.sim_now - interval '30 days' AND NOT p.posted)) AS open_samples,
           count(*) FILTER (WHERE r.status = 'shipped' AND (p.posted OR r.shipped_at < k.sim_now - interval '30 days')) AS closed,
           count(*) FILTER (WHERE r.status = 'shipped' AND p.posted)  AS closed_posted
    FROM sample_requests r
    CROSS JOIN LATERAL (SELECT EXISTS (SELECT 1 FROM videos v WHERE v.sample_request_id = r.id) AS posted) p
    WHERE r.creator_id = c.id
) s ON true;
-- Rust (domain::metrics) owns the definitions; this view is their SQL form and is covered by the same fixtures.

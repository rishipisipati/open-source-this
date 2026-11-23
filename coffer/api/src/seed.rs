//! Fernhill Labs demo seed (`COFFER_SEED=fernhill` or `1`). Idempotent: does nothing when the demo admin
//! exists. Writes template-generated text/markdown/csv files into the first local source, indexes them
//! with a real scan, then creates people, groups, grants, labels, links, agents, receipts and audit history.

use std::collections::HashMap;

use bytes::Bytes;
use chrono::{Duration, Utc};
use uuid::Uuid;

use crate::auth::hash_password;
use crate::dto::AgentSearchRequest;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::types::{ReceiptVia, SourceKind};
use crate::util::{new_agent_token, new_link_token, sha256};

pub const DEMO_EMAIL: &str = "admin@fernhill.example";
pub const DEMO_PASSWORD: &str = "fernhill-demo-2026";

/// Small deterministic PRNG so the demo looks the same on every machine.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[self.below(v.len())]
    }
}

const CUSTOMERS: &[&str] = &[
    "Bluefin Logistics", "Cedar Outfitters", "Orbital Dynamics", "Larkspur Health", "Meridian Foods", "Quarry Analytics",
    "Silverline Freight", "Tidewater Energy", "Ironbark Systems", "Juniper Retail", "Kestrel Aviation", "Moss and Ivy Design",
    "Nimbus Labs", "Oakridge Schools", "Pinecrest Clinics", "Redwood Mutual", "Summit Outdoor", "Thistle Bank",
    "Upland Farms", "Vantage Media",
];
const DEPTS: &[&str] = &["engineering", "sales", "marketing", "finance", "people", "legal", "support", "operations"];
const MONTHS: &[&str] = &["01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12"];
const SERVICES: &[&str] = &["billing-api", "search-indexer", "auth-gateway", "ingest-worker", "web-frontend", "scheduler", "export-service"];

fn slug(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-")
}

/// (folder path, weight, generator) — the generator returns (file name stem with extension, content).
type Gen = fn(&mut Rng, usize) -> (String, String);

fn g_close(r: &mut Rng, i: usize) -> (String, String) {
    let m = r.pick(MONTHS);
    if i.is_multiple_of(3) {
        let body = format!(
            "# Month-end close checklist {m}/2026\n\n- Reconcile bank accounts\n- Accrue vendor invoices and payroll liabilities\n- Review deferred revenue for annual renewals\n- Post depreciation\n- Variance review against budget (flag over 5%)\n\nOwner: Controller. Status: {}\n",
            r.pick(&["in progress", "complete", "blocked on AP"])
        );
        (format!("close-checklist-2026-{m}-{i}.md"), body)
    } else {
        let mut csv = String::from("account,description,debit,credit\n");
        for k in 0..12 {
            let acct = 4000 + r.below(900);
            csv.push_str(&format!("{acct},{} {},{},{}\n", r.pick(&["Revenue", "Accrued payroll", "Deferred revenue", "AP", "Prepaid"]), k, r.below(90_000), r.below(90_000)));
        }
        (format!("close-2026-{m}-ledger-{i}.csv"), csv)
    }
}
fn g_budget(r: &mut Rng, i: usize) -> (String, String) {
    let d = r.pick(DEPTS);
    let body = format!(
        "# FY27 {d} budget\n\nHeadcount plan: {} roles. Forecast spend: ${}k.\nAssumptions: pricing uplift of {}% on renewals, payroll growth {}%.\nRisks: hiring delays, vendor price increases.\n",
        3 + r.below(20), 200 + r.below(3000), 2 + r.below(8), 3 + r.below(6)
    );
    (format!("fy27-{d}-budget-{i}.md"), body)
}
fn g_payroll(r: &mut Rng, i: usize) -> (String, String) {
    let m = r.pick(MONTHS);
    let mut csv = String::from("employee_id,department,gross_pay,tax_withheld,net_pay\n");
    for _ in 0..15 {
        let gross = 4000 + r.below(9000);
        csv.push_str(&format!("E{:04},{},{gross},{},{}\n", r.below(9999), r.pick(DEPTS), gross / 4, gross - gross / 4));
    }
    (format!("payroll-run-2026-{m}-{i}.csv"), csv)
}
fn g_vendor(r: &mut Rng, i: usize) -> (String, String) {
    let v = r.pick(&["Granite Cloud Hosting", "Paperclip Office Supply", "Brightline Payroll Services", "Atlas Security Audits", "Harbor Legal LLP", "Swift Couriers"]);
    let body = format!("# Vendor review: {v}\n\nContract renewal date: 2027-0{}-01. Payment terms: net 30.\nAnnual spend: ${}k. SOC 2 report on file: {}.\nPricing change requested: {}%.\n", 1 + r.below(9), 10 + r.below(400), r.pick(&["yes", "pending"]), r.below(12));
    (format!("vendor-{}-{i}.md", slug(v)), body)
}
fn g_tax(r: &mut Rng, i: usize) -> (String, String) {
    let q = 1 + r.below(4);
    (format!("sales-tax-q{q}-2026-{i}.csv"), format!("state,taxable_sales,rate,due\nCA,{},7.25,{}\nNY,{},4.00,{}\n", r.below(900_000), r.below(60_000), r.below(500_000), r.below(20_000)))
}
fn g_audit(r: &mut Rng, i: usize) -> (String, String) {
    let c = r.pick(&["CC6.1 logical access", "CC7.2 monitoring", "CC8.1 change management", "A1.2 backups"]);
    (format!("soc-2-evidence-{}-{i}.md", slug(c)), format!("# SOC 2 Type II evidence: {c}\n\nAuditor request #{}. Evidence: screenshots and exported logs.\nControl owner: {}. Status: {}.\n", 100 + r.below(800), r.pick(DEPTS), r.pick(&["accepted", "follow-up needed"])))
}
fn g_onboarding(r: &mut Rng, i: usize) -> (String, String) {
    let d = r.pick(DEPTS);
    (format!("onboarding-checklist-{d}-{i}.md"), format!("# Onboarding checklist ({d})\n\n- Laptop from IT\n- Payroll and benefits enrollment\n- Security training (SOC 2 requirement)\n- Meet your buddy\n- Read the {d} handbook\n"))
}
fn g_policy(r: &mut Rng, i: usize) -> (String, String) {
    let p = r.pick(&["Paid time off", "Remote work", "Expense reimbursement", "Code of conduct", "Parental leave", "Travel"]);
    (format!("{}-policy-v{}-{i}.md", slug(p), 1 + r.below(4)), format!("# {p} policy\n\nApplies to all Fernhill Labs employees. Questions go to People Ops.\nPayroll adjustments are processed in the next payroll run.\n"))
}
fn g_review(r: &mut Rng, i: usize) -> (String, String) {
    let rating = r.pick(&["exceeds", "meets", "developing"]);
    (format!("performance-review-2026-{i}.md"), format!("# Performance review 2026\n\nRating: {rating}. Compensation change: {}%. Promotion: {}.\nManager notes: strong ownership, improve written updates.\n", r.below(9), r.pick(&["no", "yes"])))
}
fn g_benefits(r: &mut Rng, i: usize) -> (String, String) {
    (format!("benefits-summary-{}-{i}.md", 2025 + r.below(2)), format!("# Benefits summary\n\nMedical, dental and vision. 401(k) match {}%. Payroll deductions start on the first payroll run after enrollment.\n", 3 + r.below(4)))
}
fn g_contract(r: &mut Rng, i: usize) -> (String, String) {
    let c = r.pick(CUSTOMERS);
    (format!("msa-{}-{i}.md", slug(c)), format!("# Master services agreement: {c}\n\nTerm: 24 months with automatic renewal. Pricing exhibit B: ${}k per year.\nTermination for convenience with 90 days notice. Data processing addendum attached (SOC 2 Type II).\n", 40 + r.below(400)))
}
fn g_nda(r: &mut Rng, i: usize) -> (String, String) {
    let c = r.pick(CUSTOMERS);
    (format!("nda-{}-{i}.md", slug(c)), format!("# Mutual NDA: {c}\n\nConfidential information includes pricing, roadmaps and customer lists. Term: {} years.\n", 2 + r.below(3)))
}
fn g_compliance(r: &mut Rng, i: usize) -> (String, String) {
    let t = r.pick(&["SOC 2 readiness", "GDPR records of processing", "Vendor risk register", "Access review"]);
    (format!("{}-{i}.md", slug(t)), format!("# {t}\n\nQuarterly review for SOC 2 and customer security questionnaires. Findings: {}. Next review in 90 days.\n", r.below(6)))
}
fn g_litigation(r: &mut Rng, i: usize) -> (String, String) {
    (format!("matter-{}-{i}.md", 1000 + r.below(9000)), format!("# Matter summary\n\nPrivileged and confidential. Counsel: Harbor Legal LLP. Exposure estimate: ${}k.\n", r.below(900)))
}
fn g_arch(r: &mut Rng, i: usize) -> (String, String) {
    let s = r.pick(SERVICES);
    (format!("{s}-architecture-{i}.md"), format!("# {s} architecture\n\nComponents: API, Postgres, worker queue. SLO 99.9%. Search indexing runs nightly.\nPricing service calls are cached for 60 s.\n"))
}
fn g_runbook(r: &mut Rng, i: usize) -> (String, String) {
    let s = r.pick(SERVICES);
    (format!("runbook-{s}-{i}.md"), format!("# Runbook: {s}\n\n1. Check dashboards.\n2. Restart the worker if the queue depth exceeds {}.\n3. Page on-call if errors persist for 10 minutes.\n", 500 + r.below(5000)))
}
fn g_incident(r: &mut Rng, i: usize) -> (String, String) {
    let s = r.pick(SERVICES);
    let m = r.pick(MONTHS);
    (format!("incident-2026-{m}-{s}-{i}.md"), format!("# Postmortem: {s} degradation\n\nImpact: {} minutes of elevated errors. Root cause: {}. Customer renewals were not affected.\n", 5 + r.below(120), r.pick(&["expired certificate", "bad deploy", "database failover", "rate limit misconfiguration"])))
}
fn g_rfc(r: &mut Rng, i: usize) -> (String, String) {
    let t = r.pick(&["Multi-region failover", "Usage-based pricing meter", "Search ranking v2", "Agent token API", "Audit log retention"]);
    (format!("rfc-{:03}-{}.md", i, slug(t)), format!("# RFC: {t}\n\nStatus: {}. Motivation: customers asked for it during renewal calls.\n", r.pick(&["draft", "accepted", "rejected"])))
}
fn g_security(r: &mut Rng, i: usize) -> (String, String) {
    let t = r.pick(&["Penetration test findings", "SOC 2 access review", "Key rotation log", "Vulnerability triage"]);
    (format!("{}-{i}.md", slug(t)), format!("# {t}\n\nSeverity counts: high {}, medium {}. SOC 2 control CC7.1. Owner: Security.\n", r.below(3), r.below(9)))
}
fn g_account(r: &mut Rng, i: usize) -> (String, String) {
    let c = r.pick(CUSTOMERS);
    (format!("account-plan-{}-{i}.md", slug(c)), format!("# Account plan: {c}\n\nARR ${}k. Renewal in {} months. Champion: VP Operations. Expansion: analytics add-on at list pricing.\n", 20 + r.below(500), 1 + r.below(12)))
}
fn g_renewal(r: &mut Rng, i: usize) -> (String, String) {
    let c = r.pick(CUSTOMERS);
    let q = 1 + r.below(4);
    (format!("renewal-{}-2027-q{q}-{i}.md", slug(c)), format!("# Renewal: {c} (Q{q} 2027)\n\nCurrent pricing ${}k. Proposed uplift {}%. Discount approval needed above 15%.\nRisk: {}.\n", 20 + r.below(400), r.below(12), r.pick(&["low", "medium", "high - evaluating competitors"])))
}
fn g_pricing(r: &mut Rng, i: usize) -> (String, String) {
    let tier = r.pick(&["starter", "team", "business", "enterprise"]);
    (format!("pricing-{tier}-2027-{i}.md"), format!("# {tier} pricing 2027\n\nList price ${} per seat per month. Annual prepay discount 10%. Renewal uplift cap 7%.\n", 8 + r.below(60)))
}
fn g_proposal(r: &mut Rng, i: usize) -> (String, String) {
    let c = r.pick(CUSTOMERS);
    (format!("proposal-{}-{i}.md", slug(c)), format!("# Proposal for {c}\n\nScope: {} seats, onboarding, SOC 2 report under NDA. Pricing valid 30 days.\n", 50 + r.below(2000)))
}
fn g_campaign(r: &mut Rng, i: usize) -> (String, String) {
    let t = r.pick(&["Spring launch", "Webinar series", "Customer stories", "Partner program"]);
    (format!("campaign-{}-{i}.md", slug(t)), format!("# Campaign brief: {t}\n\nGoal: {} MQLs. Channels: email, events. Message: pricing that scales.\n", 100 + r.below(900)))
}
fn g_brand(r: &mut Rng, i: usize) -> (String, String) {
    (format!("brand-guidelines-v{}-{i}.md", 1 + r.below(3)), "# Brand guidelines\n\nVoice: plain, warm, precise. Logo clear space: one leaf height.\n".to_string())
}
fn g_web(r: &mut Rng, i: usize) -> (String, String) {
    (format!("site-copy-{}-{i}.md", r.pick(&["home", "pricing", "security", "about"])), "# Website copy\n\nHeadline: Your files, your bucket, your rules. Pricing page lists starter, team and business plans.\n".to_string())
}
fn g_event(r: &mut Rng, i: usize) -> (String, String) {
    (format!("event-plan-{}-{i}.md", r.pick(&["summit", "meetup", "trade-show"])), format!("# Event plan\n\nBudget ${}k. Booth staff: 4. Leads goal: {}.\n", 5 + r.below(50), 50 + r.below(400)))
}
fn g_minutes(r: &mut Rng, i: usize) -> (String, String) {
    let m = r.pick(MONTHS);
    (format!("board-minutes-2026-{m}-{i}.md"), format!("# Board minutes {m}/2026\n\nPresent: all directors. Approved: FY27 budget, option grants. Discussed: pricing strategy and enterprise renewals. Cash runway {} months.\n", 18 + r.below(20)))
}
fn g_deck(r: &mut Rng, i: usize) -> (String, String) {
    (format!("board-update-q{}-{i}.md", 1 + r.below(4)), format!("# Board update\n\nARR growth {}%. Net revenue retention {}%. Payroll is {}% of opex.\n", 20 + r.below(40), 100 + r.below(30), 40 + r.below(20)))
}
fn g_resolution(r: &mut Rng, i: usize) -> (String, String) {
    (format!("resolution-2026-{:02}-{i}.md", 1 + r.below(30)), "# Written consent of the board\n\nResolved: approve the option pool increase.\n".to_string())
}
fn g_client_deliv(r: &mut Rng, i: usize) -> (String, String) {
    (format!("deliverable-{}-{i}.md", r.pick(&["workshop-summary", "data-migration-plan", "rollout-checklist", "training-guide"])), format!("# Client deliverable\n\nMilestone {} of 6. Next review with the client team in two weeks.\n", 1 + r.below(6)))
}
fn g_client_notes(r: &mut Rng, i: usize) -> (String, String) {
    (format!("meeting-notes-2026-{}-{i}.md", r.pick(MONTHS)), "# Meeting notes\n\nAttendees: client team and Fernhill. Actions: share the pricing addendum, confirm renewal timeline.\n".to_string())
}
fn g_support(r: &mut Rng, i: usize) -> (String, String) {
    let t = r.pick(&["Refund policy", "Resetting your password", "Exporting reports", "Billing and invoices", "Seat management", "Renewal FAQ"]);
    (format!("{}-{i}.md", slug(t)), format!("# {t}\n\nOur refund policy covers annual plans within 30 days. Renewal reminders go out 60 days before the renewal date.\n"))
}
fn g_press(r: &mut Rng, i: usize) -> (String, String) {
    (format!("press-release-2026-{}-{i}.md", r.pick(MONTHS)), "# Press release\n\nFernhill Labs announces new pricing and SOC 2 Type II attestation.\n".to_string())
}
fn g_docs(r: &mut Rng, i: usize) -> (String, String) {
    (format!("{}-{i}.md", r.pick(&["getting-started", "api-overview", "security-overview", "pricing-faq", "integrations"])), "# Documentation\n\nGetting started with Fernhill: invite your team, connect storage, review pricing plans.\n".to_string())
}

const PLAN: &[(&str, usize, Gen)] = &[
    ("Finance/Close", 6, g_close),
    ("Finance/Budgets", 4, g_budget),
    ("Finance/Payroll", 5, g_payroll),
    ("Finance/Vendors", 4, g_vendor),
    ("Finance/Tax", 3, g_tax),
    ("Finance/Audit", 3, g_audit),
    ("HR/Onboarding", 4, g_onboarding),
    ("HR/Policies", 3, g_policy),
    ("HR/Reviews", 5, g_review),
    ("HR/Benefits", 3, g_benefits),
    ("Legal/Contracts", 6, g_contract),
    ("Legal/NDAs", 4, g_nda),
    ("Legal/Compliance", 3, g_compliance),
    ("Legal/Litigation", 2, g_litigation),
    ("Engineering/Architecture", 4, g_arch),
    ("Engineering/Runbooks", 4, g_runbook),
    ("Engineering/Incidents", 4, g_incident),
    ("Engineering/RFCs", 4, g_rfc),
    ("Engineering/Security", 3, g_security),
    ("Sales/Accounts", 5, g_account),
    ("Sales/Renewals", 5, g_renewal),
    ("Sales/Pricing", 2, g_pricing),
    ("Sales/Proposals", 4, g_proposal),
    ("Marketing/Campaigns", 3, g_campaign),
    ("Marketing/Brand", 2, g_brand),
    ("Marketing/Website", 2, g_web),
    ("Marketing/Events", 2, g_event),
    ("Board/Minutes", 2, g_minutes),
    ("Board/Decks", 2, g_deck),
    ("Board/Resolutions", 1, g_resolution),
    ("Clients/Brightwater Consulting/Deliverables", 2, g_client_deliv),
    ("Clients/Brightwater Consulting/Meeting notes", 2, g_client_notes),
    ("Clients/Halden & Rowe/Deliverables", 2, g_client_deliv),
    ("Clients/Halden & Rowe/Meeting notes", 2, g_client_notes),
    ("Public/Support", 3, g_support),
    ("Public/Press", 1, g_press),
    ("Public/Docs", 3, g_docs),
];

const INTERNAL: &[(&str, &[&str])] = &[
    ("Priya Raman", &["Engineering"]),
    ("Daniel Okoye", &["Finance", "Leadership"]),
    ("Sofia Lindqvist", &["Finance"]),
    ("Marcus Bell", &["Finance"]),
    ("Hana Sato", &["People", "Leadership"]),
    ("Oliver Grant", &["People"]),
    ("Amara Nwosu", &["Legal", "Leadership"]),
    ("Theo Marchetti", &["Legal"]),
    ("Grace Liu", &["Engineering", "Leadership"]),
    ("Ravi Menon", &["Engineering"]),
    ("Elena Petrova", &["Engineering"]),
    ("Jonas Weber", &["Engineering"]),
    ("Aisha Khan", &["Engineering"]),
    ("Tom Fischer", &["Engineering", "Contractors"]),
    ("Lucia Romero", &["Sales", "Leadership"]),
    ("Ben Carter", &["Sales"]),
    ("Chloe Martin", &["Sales"]),
    ("Kenji Watanabe", &["Sales"]),
    ("Fatima Haddad", &["Sales"]),
    ("Noah Becker", &["Sales"]),
    ("Isla Murphy", &["Sales"]),
    ("Leo Rossi", &["Engineering", "Contractors"]),
    ("Maya Chen", &["Engineering"]),
    ("Samuel Adeyemi", &["Finance"]),
    ("Ingrid Holm", &["People"]),
    ("Carlos Mendes", &["Sales"]),
    ("Zoe Turner", &["Engineering", "Contractors"]),
    ("Arjun Patel", &["Engineering"]),
    ("Nora Kelly", &["Legal"]),
    ("Victor Dubois", &["Contractors"]),
    ("Emma Novak", &["Sales"]),
    ("Hugo Laurent", &["Contractors"]),
    ("Ruth Abebe", &["People"]),
];
const GUESTS: &[(&str, &str, &str, bool)] = &[
    ("Maya Okafor", "brightwater.example", "Brightwater Consulting", true),
    ("Liam Brennan", "brightwater.example", "Brightwater Consulting", false),
    ("Sara Iqbal", "brightwater.example", "Brightwater Consulting", false),
    ("Peter Halden", "haldenrowe.example", "Halden & Rowe", true),
    ("Julia Rowe", "haldenrowe.example", "Halden & Rowe", false),
    ("Omar Farouk", "haldenrowe.example", "Halden & Rowe", false),
];
const GROUPS: &[(&str, &str)] = &[
    ("Finance", "Finance and accounting"),
    ("People", "People operations"),
    ("Legal", "Legal and compliance"),
    ("Engineering", "Product engineering"),
    ("Sales", "Sales and account management"),
    ("Leadership", "Executive team"),
    ("Contractors", "Contract engineers and two guest consultants"),
    ("Client guests", "External guests from client firms"),
];

fn email_of(name: &str, domain: &str) -> String {
    format!("{}@{domain}", name.to_lowercase().replace(' ', "."))
}

pub async fn run(state: &AppState) -> ApiResult<()> {
    let exists = sqlx::query_scalar!("SELECT EXISTS (SELECT 1 FROM users WHERE lower(email) = $1) AS \"e!\"", DEMO_EMAIL)
        .fetch_one(&state.db)
        .await?;
    if exists {
        if let Ok(mut d) = state.demo_email.write() {
            *d = Some(DEMO_EMAIL.into());
        }
        tracing::info!("seed: Fernhill Labs already present, skipping");
        return Ok(());
    }
    let sc = state
        .cfg
        .sources
        .iter()
        .find(|s| s.kind == SourceKind::Local)
        .cloned()
        .ok_or_else(|| ApiError::Internal("COFFER_SEED needs a local source in COFFER_SOURCES".into()))?;
    let source_id = crate::ensure_source(state, &sc).await?;
    seed_into(state, source_id, state.cfg.seed_files).await
}

/// Seeds a registered source (its storage must be connected). Used by `run` and by tests.
pub async fn seed_into(state: &AppState, source_id: Uuid, n_files: usize) -> ApiResult<()> {
    let st = state.storage(source_id)?;
    let mut rng = Rng(0x5eed_f00d_cafe_2026);
    let total_w: usize = PLAN.iter().map(|p| p.1).sum();
    for (folder, w, gen) in PLAN {
        let n = (n_files * w).div_ceil(total_w);
        for i in 0..n {
            let (name, body) = gen(&mut rng, i + 1);
            st.put(&format!("{folder}/{name}"), Bytes::from(body)).await?;
        }
    }
    for k in ["Public/Docs/getting-started.md", "Public/Support/refund-policy.md"] {
        st.put(k, Bytes::from_static(b"# Refund policy\n\nOur refund policy covers annual plans within 30 days of purchase or renewal.\n")).await?;
    }
    let scan = crate::scan::begin(state, source_id, None).await?;
    crate::scan::run(state, source_id, scan.id, None).await?;

    let folders: HashMap<String, Uuid> = sqlx::query!(
        "SELECT id, key FROM items WHERE source_id = $1 AND kind = 'folder' AND deleted_at IS NULL",
        source_id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|r| (r.key.trim_end_matches('/').to_string(), r.id))
    .collect();
    let f = |k: &str| folders.get(k).copied().ok_or_else(|| ApiError::Internal(format!("seed folder missing: {k}")));

    // People and groups.
    let mut ids: Vec<Uuid> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut emails: Vec<String> = Vec::new();
    let mut hashes: Vec<Option<String>> = Vec::new();
    let mut admin_flags: Vec<bool> = Vec::new();
    let mut ext: Vec<bool> = Vec::new();
    let mut orgs: Vec<Option<String>> = Vec::new();
    let mut by_name: HashMap<String, Uuid> = HashMap::new();
    let mut push_user = |name: &str, email: String, hash: Option<String>, admin: bool, external: bool, org: Option<&str>| {
        let id = Uuid::new_v4();
        ids.push(id);
        names.push(name.to_string());
        emails.push(email);
        hashes.push(hash);
        admin_flags.push(admin);
        ext.push(external);
        orgs.push(org.map(str::to_string));
        by_name.insert(name.to_string(), id);
    };
    push_user("Fernhill Admin", DEMO_EMAIL.into(), Some(hash_password(DEMO_PASSWORD)?), true, false, None);
    for (name, _) in INTERNAL {
        push_user(name, email_of(name, "fernhill.example"), Some(hash_password(DEMO_PASSWORD)?), false, false, None);
    }
    for (name, domain, org, _) in GUESTS {
        push_user(name, email_of(name, domain), None, false, true, Some(org));
    }
    let group_ids: Vec<Uuid> = GROUPS.iter().map(|_| Uuid::new_v4()).collect();
    let group_names: Vec<String> = GROUPS.iter().map(|g| g.0.to_string()).collect();
    let group_desc: Vec<String> = GROUPS.iter().map(|g| g.1.to_string()).collect();
    let gid = |n: &str| group_ids[GROUPS.iter().position(|g| g.0 == n).unwrap_or(0)];
    let mut mg: Vec<Uuid> = Vec::new();
    let mut mu: Vec<Uuid> = Vec::new();
    for (name, groups) in INTERNAL {
        for g in *groups {
            mg.push(gid(g));
            mu.push(by_name[*name]);
        }
    }
    for (name, _, _, contractor) in GUESTS {
        mg.push(gid("Client guests"));
        mu.push(by_name[*name]);
        if *contractor {
            mg.push(gid("Contractors"));
            mu.push(by_name[*name]);
        }
    }

    let admin = by_name["Fernhill Admin"];
    let mut tx = state.db.begin().await?;
    sqlx::query!("INSERT INTO principals (id, kind, name) SELECT u.id, 'user', u.n FROM unnest($1::uuid[], $2::text[]) AS u(id, n)", &ids, &names)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO users (principal_id, email, password_hash, is_admin, is_external, organization)
         SELECT * FROM unnest($1::uuid[], $2::text[], $3::text[], $4::bool[], $5::bool[], $6::text[])",
        &ids,
        &emails,
        &hashes as &[Option<String>],
        &admin_flags,
        &ext,
        &orgs as &[Option<String>]
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("INSERT INTO principals (id, kind, name) SELECT u.id, 'group', u.n FROM unnest($1::uuid[], $2::text[]) AS u(id, n)", &group_ids, &group_names)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("INSERT INTO groups (principal_id, description) SELECT * FROM unnest($1::uuid[], $2::text[])", &group_ids, &group_desc)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("INSERT INTO group_members (group_id, user_id) SELECT * FROM unnest($1::uuid[], $2::uuid[])", &mg, &mu)
        .execute(&mut *tx)
        .await?;

    // Grants (principal, folder, role, kind).
    let root = f("")?;
    let mut grants: Vec<(Uuid, Uuid, &str, &str)> = vec![
        (admin, root, "manager", "user"),
        (gid("Leadership"), root, "viewer", "group"),
        (gid("Finance"), f("Finance")?, "editor", "group"),
        (gid("People"), f("HR")?, "editor", "group"),
        (gid("Legal"), f("Legal")?, "editor", "group"),
        (gid("Engineering"), f("Engineering")?, "editor", "group"),
        (gid("Sales"), f("Sales")?, "editor", "group"),
        (gid("Sales"), f("Marketing")?, "viewer", "group"),
        (gid("Sales"), f("Clients")?, "viewer", "group"),
        (gid("Leadership"), f("Board")?, "manager", "group"),
        (gid("Contractors"), f("Engineering")?, "viewer", "group"),
        (gid("Contractors"), f("Marketing")?, "viewer", "group"),
        (gid("Contractors"), f("Finance/Vendors")?, "previewer", "group"),
        (gid("Client guests"), f("Public")?, "viewer", "group"),
        (by_name["Priya Raman"], f("Public")?, "manager", "user"),
        (by_name["Lucia Romero"], f("Sales")?, "manager", "user"),
        (by_name["Daniel Okoye"], f("Finance")?, "manager", "user"),
        (by_name["Grace Liu"], f("Engineering")?, "manager", "user"),
    ];
    for g in [gid("Finance"), gid("People"), gid("Legal"), gid("Engineering"), gid("Sales")] {
        grants.push((g, f("Public")?, "viewer", "group"));
    }
    for (name, _, org, _) in GUESTS {
        grants.push((by_name[*name], f(&format!("Clients/{org}"))?, "viewer", "user"));
    }
    let (gp, gi, gr, gk): (Vec<Uuid>, Vec<Uuid>, Vec<String>, Vec<String>) = grants.iter().fold(
        (vec![], vec![], vec![], vec![]),
        |mut acc, g| {
            acc.0.push(g.0);
            acc.1.push(g.1);
            acc.2.push(g.2.to_string());
            acc.3.push(g.3.to_string());
            acc
        },
    );
    sqlx::query!(
        "INSERT INTO grants (principal_id, item_id, role, principal_kind, created_by)
         SELECT u.p, u.i, u.r::grant_role, u.k::principal_kind, $5 FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::text[]) AS u(p, i, r, k)",
        &gp,
        &gi,
        &gr,
        &gk,
        admin
    )
    .execute(&mut *tx)
    .await?;

    // Labels on sensitive folders (the rest Internal), plus one Confidential file in Sales/Pricing.
    let labels = [
        ("Finance", "confidential"),
        ("Legal", "confidential"),
        ("HR", "restricted"),
        ("Board", "restricted"),
        ("Public", "public"),
        ("Engineering", "internal"),
        ("Engineering/Security", "confidential"),
        ("Sales", "internal"),
        ("Marketing", "internal"),
        ("Clients", "internal"),
    ];
    for (k, l) in labels {
        sqlx::query!("UPDATE items SET label = $2::text::label_name WHERE id = $1", f(k)?, l).execute(&mut *tx).await?;
    }
    sqlx::query!(
        "UPDATE items SET label = 'confidential' WHERE id = (SELECT id FROM items WHERE parent_id = $1 AND kind = 'file' AND deleted_at IS NULL ORDER BY name LIMIT 1)",
        f("Sales/Pricing")?
    )
    .execute(&mut *tx)
    .await?;

    // Share links (hash only; URLs are never shown for seeded links).
    let mut link_items: Vec<(Uuid, &str)> = Vec::new();
    for (folder, access) in [("Public/Press", "org"), ("Marketing/Brand", "org")] {
        link_items.push((f(folder)?, access));
    }
    // The anyone link under Finance (Confidential) is blocked by the share_links rule.
    for (folder, access) in [("Public/Docs", "anyone"), ("Finance/Budgets", "anyone"), ("Sales/Proposals", "org")] {
        let id = sqlx::query_scalar!(
            "SELECT id FROM items WHERE parent_id = $1 AND kind = 'file' AND deleted_at IS NULL ORDER BY name LIMIT 1",
            f(folder)?
        )
        .fetch_one(&mut *tx)
        .await?;
        link_items.push((id, access));
    }
    for (item, access) in &link_items {
        let (token, prefix) = new_link_token();
        sqlx::query!(
            "INSERT INTO share_links (item_id, token_hash, token_prefix, access, created_by, created_at)
             VALUES ($1, $2, $3, $4::text::link_access, $5, now() - interval '9 days')",
            item,
            sha256(token.as_bytes()),
            prefix,
            *access,
            admin
        )
        .execute(&mut *tx)
        .await?;
    }

    // Agents.
    let agents = [
        ("Support assistant", "Priya Raman", vec!["Public", "Engineering/Runbooks"]),
        ("Sales research", "Lucia Romero", vec!["Sales", "Marketing", "Public"]),
        ("Finance close", "Daniel Okoye", vec!["Finance"]),
    ];
    let mut agent_ids = Vec::new();
    for (name, owner, scope) in &agents {
        let (token, prefix) = new_agent_token();
        let id = sqlx::query_scalar!("INSERT INTO principals (kind, name) VALUES ('agent', $1) RETURNING id", *name).fetch_one(&mut *tx).await?;
        sqlx::query!(
            "INSERT INTO agents (principal_id, owner_id, token_hash, token_prefix, created_by, created_at) VALUES ($1, $2, $3, $4, $5, now() - interval '28 days')",
            id,
            by_name[*owner],
            sha256(token.as_bytes()),
            prefix,
            admin
        )
        .execute(&mut *tx)
        .await?;
        let scope_ids: Vec<Uuid> = scope.iter().map(|k| f(k)).collect::<ApiResult<_>>()?;
        sqlx::query!("INSERT INTO agent_scopes (agent_id, folder_id) SELECT $1, unnest($2::uuid[])", id, &scope_ids).execute(&mut *tx).await?;
        agent_ids.push((id, *name, by_name[*owner], *owner));
    }

    // ~300 historical audit events over the last 30 days.
    let now = Utc::now();
    let mut ev_time = Vec::new();
    let mut ev_actor: Vec<Option<Uuid>> = Vec::new();
    let mut ev_actor_name: Vec<Option<String>> = Vec::new();
    let mut ev_action = Vec::new();
    let mut ev_tkind = Vec::new();
    let mut ev_tid: Vec<Option<Uuid>> = Vec::new();
    let mut ev_tdisp = Vec::new();
    let mut ev_summary = Vec::new();
    let mut ev_detail = Vec::new();
    let paths: Vec<(&String, &Uuid)> = folders.iter().filter(|(k, _)| !k.is_empty()).collect();
    let internal: Vec<&str> = INTERNAL.iter().map(|i| i.0).collect();
    for k in 0..300usize {
        let at = now - Duration::minutes((rng.below(30 * 24 * 60) + 30) as i64);
        let who = if k % 7 == 0 { "Fernhill Admin" } else { rng.pick(&internal) };
        let (fp, fid) = paths[rng.below(paths.len())];
        let path = format!("/{fp}");
        let (action, tkind, tid, tdisp, summary, detail): (&str, &str, Option<Uuid>, String, String, serde_json::Value) = match k % 10 {
            0 | 1 => ("auth.login", "session", None, email_of(who, "fernhill.example"), format!("{who} signed in"), serde_json::json!({})),
            2..=4 => ("item.download", "item", Some(*fid), path.clone(), format!("{who} downloaded a file in {path}"), serde_json::json!({})),
            5 => ("item.upload", "item", Some(*fid), path.clone(), format!("{who} uploaded a file to {path}"), serde_json::json!({})),
            6 => {
                let g = rng.pick(&["Contractors", "Sales", "Engineering"]);
                ("grant.create", "item", Some(*fid), path.clone(), format!("Granted Viewer on {path} to {g}"), serde_json::json!({"principal": g, "role": "viewer"}))
            }
            7 => ("label.set", "item", Some(*fid), path.clone(), format!("{who} labeled {path} Internal"), serde_json::json!({"to": "internal"})),
            8 => {
                let g = GUESTS[rng.below(GUESTS.len())].0;
                ("access.blocked", "item", Some(f("Finance")?), "/Finance".to_string(), format!("Blocked download of /Finance for {g}: Confidential blocks external guests"), serde_json::json!({"reason": "label_blocks_external", "label": "confidential", "principal": g}))
            }
            _ => ("link.create", "link", None, path.clone(), format!("{who} created an org link to {path}"), serde_json::json!({"access": "org"})),
        };
        let actor = if action == "access.blocked" { None } else { Some(by_name[who]) };
        ev_time.push(at);
        ev_actor.push(actor);
        ev_actor_name.push(actor.map(|_| who.to_string()));
        ev_action.push(action.to_string());
        ev_tkind.push(tkind.to_string());
        ev_tid.push(tid);
        ev_tdisp.push(tdisp);
        ev_summary.push(summary);
        ev_detail.push(detail);
    }
    for (id, name, _, owner) in &agent_ids {
        ev_time.push(now - Duration::days(28));
        ev_actor.push(Some(admin));
        ev_actor_name.push(Some("Fernhill Admin".into()));
        ev_action.push("agent.create".into());
        ev_tkind.push("agent".into());
        ev_tid.push(Some(*id));
        ev_tdisp.push(name.to_string());
        ev_summary.push(format!("Fernhill Admin created agent {name} for {owner}"));
        ev_detail.push(serde_json::json!({}));
    }
    sqlx::query!(
        "INSERT INTO audit_events (occurred_at, actor_id, actor_display, action, target_kind, target_id, target_display, summary, detail)
         SELECT * FROM unnest($1::timestamptz[], $2::uuid[], $3::text[], $4::text[], $5::text[], $6::uuid[], $7::text[], $8::text[], $9::jsonb[])",
        &ev_time,
        &ev_actor as &[Option<Uuid>],
        &ev_actor_name as &[Option<String>],
        &ev_action,
        &ev_tkind,
        &ev_tid as &[Option<Uuid>],
        &ev_tdisp,
        &ev_summary,
        &ev_detail
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    // ~20 receipts through the real agent pipeline, then spread over the last 30 days.
    let queries = [
        "refund policy", "renewal pricing", "SOC 2", "payroll", "runbook billing-api", "pricing enterprise", "board minutes",
        "renewal discount", "onboarding checklist", "vendor contract", "incident postmortem", "SOC 2 evidence", "close checklist",
        "account plan", "budget forecast", "password reset", "performance review", "proposal", "press release", "pricing faq",
    ];
    for (k, q) in queries.iter().enumerate() {
        let (agent, _, owner, owner_name) = agent_ids[k % agent_ids.len()];
        let via = if k % 2 == 0 { ReceiptVia::Api } else { ReceiptVia::Console };
        let invoker = (via == ReceiptVia::Console).then(|| (owner, owner_name.to_string()));
        let req = AgentSearchRequest { query: q.to_string(), limit: Some(10) };
        let res = crate::routes::agents::run_agent_query(state, agent, &req, via, invoker).await?;
        let back = Duration::minutes((k as i64 * 36 * 60) + rng.below(600) as i64 + 20);
        sqlx::query!("UPDATE receipts SET created_at = now() - $2::interval WHERE id = $1", res.receipt_id, back_interval(back))
            .execute(&state.db)
            .await?;
        sqlx::query!(
            "UPDATE audit_events SET occurred_at = now() - $2::interval WHERE action = 'agent.query' AND detail->>'receipt_id' = $1",
            res.receipt_id.to_string(),
            back_interval(back)
        )
        .execute(&state.db)
        .await?;
    }
    if let Ok(mut d) = state.demo_email.write() {
        *d = Some(DEMO_EMAIL.into());
    }
    tracing::info!(files = n_files, "seed: Fernhill Labs created");
    Ok(())
}

fn back_interval(d: Duration) -> sqlx::postgres::types::PgInterval {
    sqlx::postgres::types::PgInterval { months: 0, days: 0, microseconds: d.num_microseconds().unwrap_or(0) }
}

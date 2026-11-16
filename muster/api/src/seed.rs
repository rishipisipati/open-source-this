//! Realistic demo data (MUSTER_SEED=true): 6 clients, ~240 devices, 8 monitors, 8 scripts,
//! 12 invented patches, one completed and one halted rollout, ~30 historical alerts, recent runs
//! and up to 24 h of backfilled samples. Every batch write is a single UNNEST insert.
//! Idempotent: data is only seeded into an empty database; the admin is ensured every time.

use std::collections::HashMap;
use std::time::Instant;

use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::{hash_password, hash_token, new_token};
use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::models::{Comparator, Language, Metric, Os, Ring, Role, Scope, Severity};
use crate::monitors::breached;
use crate::patches::{assign_rings, ring_verdict, RingVerdict};
use crate::simulator::{profile, reading, script_outcome, Rng, AGENT_VERSION, DISK_FILL_HOST};

struct Tpl {
    prefix: &'static str,
    count: u32,
    os: Os,
    role: Role,
    tags: &'static [&'static str],
}

const fn t(prefix: &'static str, count: u32, os: Os, role: Role, tags: &'static [&'static str]) -> Tpl {
    Tpl { prefix, count, os, role, tags }
}

use Os::{Linux, Macos, Windows};
use Role::{Server, Workstation};

const FLEET: &[(&str, &str, &[Tpl])] = &[
    (
        "Harbor Dental",
        "harbor-dental",
        &[
            t("HD-FRONTDESK", 4, Windows, Workstation, &["front-desk"]),
            t("HD-OP", 16, Windows, Workstation, &["clinical"]),
            t("HD-XRAY", 2, Windows, Workstation, &["clinical", "imaging"]),
            t("HD-OFFICE", 6, Windows, Workstation, &["office"]),
            t("HD-LT", 6, Windows, Workstation, &["laptop"]),
            t("HD-DC", 1, Windows, Server, &["domain-controller"]),
            t("HD-FS", 1, Windows, Server, &["file-server", "imaging"]),
            t("hd-pacs", 1, Linux, Server, &["imaging"]),
        ],
    ),
    (
        "Northwind Logistics",
        "northwind-logistics",
        &[
            t("nw-db", 2, Linux, Server, &["sql"]),
            t("nw-app", 3, Linux, Server, &["web"]),
            t("nw-web", 2, Linux, Server, &["web"]),
            t("nw-backup", 1, Linux, Server, &["backup"]),
            t("NW-DC", 1, Windows, Server, &["domain-controller"]),
            t("NW-DISPATCH", 10, Windows, Workstation, &["dispatch"]),
            t("NW-OFFICE", 14, Windows, Workstation, &["office"]),
            t("NW-WH2-SCAN", 8, Windows, Workstation, &["warehouse-2", "kiosk"]),
            t("NW-WH2-PC", 6, Windows, Workstation, &["warehouse-2"]),
            t("NW-LT", 15, Windows, Workstation, &["laptop"]),
        ],
    ),
    (
        "Pinecrest Veterinary",
        "pinecrest-veterinary",
        &[
            t("PV-RECEPTION", 3, Windows, Workstation, &["front-desk"]),
            t("PV-EXAM", 8, Windows, Workstation, &["clinical"]),
            t("PV-LAB", 2, Windows, Workstation, &["clinical", "lab"]),
            t("PV-SURG", 1, Windows, Workstation, &["clinical"]),
            t("pv-mgr-mbp", 1, Macos, Workstation, &["laptop", "executive"]),
            t("PV-OFFICE", 4, Windows, Workstation, &["office"]),
            t("PV-SRV", 1, Windows, Server, &["file-server", "sql"]),
            t("pv-nas", 1, Linux, Server, &["backup"]),
            t("PV-KIOSK", 2, Windows, Workstation, &["kiosk"]),
        ],
    ),
    (
        "Bluefin Architects",
        "bluefin-architects",
        &[
            t("bfa-mbp", 18, Macos, Workstation, &["laptop", "design"]),
            t("bfa-imac", 8, Macos, Workstation, &["design"]),
            t("bfa-render", 4, Linux, Server, &["render"]),
            t("bfa-files", 1, Linux, Server, &["file-server"]),
            t("BFA-PLOT", 1, Windows, Workstation, &["office"]),
            t("BFA-ADMIN", 2, Windows, Workstation, &["office"]),
        ],
    ),
    (
        "Copperline Credit Union",
        "copperline-credit-union",
        &[
            t("CCU-TELLER", 14, Windows, Workstation, &["teller", "front-desk"]),
            t("CCU-LOAN", 8, Windows, Workstation, &["finance"]),
            t("CCU-BR2-TELLER", 6, Windows, Workstation, &["teller", "branch-2"]),
            t("CCU-OPS", 10, Windows, Workstation, &["office", "finance"]),
            t("CCU-SQL", 2, Windows, Server, &["sql"]),
            t("CCU-DC", 2, Windows, Server, &["domain-controller"]),
            t("ccu-web", 1, Linux, Server, &["web"]),
            t("ccu-exec-mbp", 4, Macos, Workstation, &["laptop", "executive"]),
        ],
    ),
    (
        "Meridian Legal",
        "meridian-legal",
        &[
            t("ml-partner-mbp", 8, Macos, Workstation, &["laptop", "executive"]),
            t("ML-ASSOC-LT", 14, Windows, Workstation, &["laptop"]),
            t("ML-PARA", 10, Windows, Workstation, &["office"]),
            t("ML-RECEPT", 2, Windows, Workstation, &["front-desk"]),
            t("ML-DMS", 1, Windows, Server, &["sql", "file-server"]),
            t("ML-DC", 1, Windows, Server, &["domain-controller"]),
            t("ml-backup", 1, Linux, Server, &["backup"]),
        ],
    ),
];

struct MonitorSeed {
    name: &'static str,
    metric: Metric,
    comparator: Comparator,
    threshold: f32,
    n: i32,
    m: i32,
    severity: Severity,
    scope: Scope,
    client: Option<&'static str>,
    tag: Option<&'static str>,
    enabled: bool,
}

const MONITORS: &[MonitorSeed] = &[
    MonitorSeed {
        name: "CPU high",
        metric: Metric::Cpu,
        comparator: Comparator::Gt,
        threshold: 90.0,
        n: 3,
        m: 5,
        severity: Severity::Critical,
        scope: Scope::All,
        client: None,
        tag: None,
        enabled: true,
    },
    MonitorSeed {
        name: "SQL server CPU sustained",
        metric: Metric::Cpu,
        comparator: Comparator::Gt,
        threshold: 75.0,
        n: 8,
        m: 8,
        severity: Severity::Warning,
        scope: Scope::Tag,
        client: None,
        tag: Some("sql"),
        enabled: true,
    },
    MonitorSeed {
        name: "Memory pressure",
        metric: Metric::Mem,
        comparator: Comparator::Gt,
        threshold: 90.0,
        n: 4,
        m: 6,
        severity: Severity::Warning,
        scope: Scope::All,
        client: None,
        tag: None,
        enabled: true,
    },
    MonitorSeed {
        name: "Memory exhausted",
        metric: Metric::Mem,
        comparator: Comparator::Gt,
        threshold: 97.0,
        n: 3,
        m: 5,
        severity: Severity::Critical,
        scope: Scope::All,
        client: None,
        tag: None,
        enabled: true,
    },
    MonitorSeed {
        name: "Disk low",
        metric: Metric::DiskFree,
        comparator: Comparator::Lt,
        threshold: 15.0,
        n: 2,
        m: 4,
        severity: Severity::Warning,
        scope: Scope::All,
        client: None,
        tag: None,
        enabled: true,
    },
    MonitorSeed {
        name: "Disk nearly full",
        metric: Metric::DiskFree,
        comparator: Comparator::Lt,
        threshold: 8.0,
        n: 2,
        m: 4,
        severity: Severity::Critical,
        scope: Scope::All,
        client: None,
        tag: None,
        enabled: true,
    },
    MonitorSeed {
        name: "Imaging archive disk",
        metric: Metric::DiskFree,
        comparator: Comparator::Lt,
        threshold: 25.0,
        n: 3,
        m: 3,
        severity: Severity::Info,
        scope: Scope::Client,
        client: Some("Harbor Dental"),
        tag: None,
        enabled: true,
    },
    MonitorSeed {
        name: "Front desk responsiveness",
        metric: Metric::Cpu,
        comparator: Comparator::Gt,
        threshold: 70.0,
        n: 5,
        m: 5,
        severity: Severity::Info,
        scope: Scope::Tag,
        client: None,
        tag: Some("front-desk"),
        enabled: false,
    },
];

const SCRIPTS: &[(&str, Language, &str, &str)] = &[
    ("Clear temp files", Language::Powershell, "Removes files older than 7 days from user and system temp folders.",
     "$cutoff = (Get-Date).AddDays(-7)\nforeach ($dir in @($env:TEMP, \"$env:WINDIR\\Temp\")) {\n  Get-ChildItem $dir -Recurse -File -ErrorAction SilentlyContinue |\n    Where-Object LastWriteTime -lt $cutoff |\n    Remove-Item -Force\n}"),
    ("Restart print spooler", Language::Powershell, "Restarts the Spooler service and prints its status.",
     "Restart-Service -Name Spooler -Force\nGet-Service Spooler | Format-Table Status, Name, DisplayName"),
    ("Flush DNS cache", Language::Powershell, "Clears the DNS client cache after a record change.",
     "Clear-DnsClientCache\nWrite-Output 'Successfully flushed the DNS Resolver Cache.'"),
    ("Check pending reboot", Language::Powershell, "Reports whether Windows Update or servicing is waiting for a reboot.",
     "$keys = 'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending',\n        'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired'\nif ($keys | Where-Object { Test-Path $_ }) { \"$env:COMPUTERNAME: reboot pending\" } else { \"$env:COMPUTERNAME: no reboot pending\" }"),
    ("Collect recent errors", Language::Powershell, "Lists System log errors from the last 24 hours.",
     "Get-WinEvent -FilterHashtable @{LogName='System'; Level=2; StartTime=(Get-Date).AddDays(-1)} |\n  Select-Object TimeCreated, ProviderName, Id, Message -First 20"),
    ("Disk usage report", Language::Bash, "Shows filesystem usage and the largest top-level directories.",
     "#!/usr/bin/env bash\nset -euo pipefail\ndf -h -x tmpfs -x devtmpfs\necho\ndu -xh / --max-depth=1 2>/dev/null | sort -h | tail -n 10"),
    ("Rotate and compress logs", Language::Bash, "Forces a logrotate pass to reclaim space on busy servers.",
     "#!/usr/bin/env bash\nset -euo pipefail\nlogrotate -f /etc/logrotate.conf\necho done"),
    ("Restart web service", Language::Bash, "Restarts nginx and prints the unit status.",
     "#!/usr/bin/env bash\nset -euo pipefail\nsystemctl restart nginx\nsystemctl --no-pager status nginx | head -n 4"),
];

struct PatchSeed {
    kb: &'static str,
    title: &'static str,
    severity: &'static str,
    os: Os,
    days_ago: i64,
    /// Share of matching devices that still need it.
    need: f32,
    servers: Option<bool>,
}

const PATCHES: &[PatchSeed] = &[
    PatchSeed {
        kb: "KB5041-3",
        title: "Cumulative security update for Windows 11 24H2",
        severity: "critical",
        os: Windows,
        days_ago: 5,
        need: 0.97,
        servers: Some(false),
    },
    PatchSeed {
        kb: "KB5040-7",
        title: "Cumulative update for Windows Server 2022",
        severity: "important",
        os: Windows,
        days_ago: 5,
        need: 0.9,
        servers: Some(true),
    },
    PatchSeed {
        kb: "KB5039-1",
        title: ".NET Framework 4.8.1 security rollup",
        severity: "important",
        os: Windows,
        days_ago: 32,
        need: 1.0,
        servers: None,
    },
    PatchSeed {
        kb: "KB5042-2",
        title: "Servicing stack update for Windows 11 24H2",
        severity: "moderate",
        os: Windows,
        days_ago: 12,
        need: 0.6,
        servers: Some(false),
    },
    PatchSeed {
        kb: "KB5038-5",
        title: "Chromium-based browser stable channel security update",
        severity: "moderate",
        os: Windows,
        days_ago: 3,
        need: 0.8,
        servers: None,
    },
    PatchSeed {
        kb: "KB5037-4",
        title: "Antimalware platform update",
        severity: "low",
        os: Windows,
        days_ago: 14,
        need: 0.35,
        servers: None,
    },
    PatchSeed {
        kb: "MAC-15.7.2",
        title: "macOS Sequoia 15.7.2 security response",
        severity: "critical",
        os: Macos,
        days_ago: 9,
        need: 0.9,
        servers: None,
    },
    PatchSeed {
        kb: "MAC-SAF-26.1",
        title: "Safari 26.1 security update",
        severity: "important",
        os: Macos,
        days_ago: 18,
        need: 0.55,
        servers: None,
    },
    PatchSeed {
        kb: "LSA-2026-0412",
        title: "OpenSSL 3.0.15 security update",
        severity: "critical",
        os: Linux,
        days_ago: 7,
        need: 0.95,
        servers: None,
    },
    PatchSeed {
        kb: "LSA-2026-0398",
        title: "Linux kernel 6.8.0-49 security update",
        severity: "important",
        os: Linux,
        days_ago: 16,
        need: 0.85,
        servers: None,
    },
    PatchSeed {
        kb: "LSA-2026-0405",
        title: "sudo 1.9.15p5 privilege escalation fix",
        severity: "important",
        os: Linux,
        days_ago: 11,
        need: 0.7,
        servers: None,
    },
    PatchSeed {
        kb: "LSA-2026-0371",
        title: "tzdata 2026c time zone update",
        severity: "low",
        os: Linux,
        days_ago: 26,
        need: 0.4,
        servers: None,
    },
];

const HALTED_KB: &str = "KB5041-3";
const COMPLETED_KB: &str = "KB5039-1";

#[derive(Clone)]
struct Dev {
    id: Uuid,
    client: &'static str,
    client_id: Uuid,
    hostname: String,
    os: Os,
    role: Role,
    tags: Vec<String>,
}

fn mins(n: i64) -> time::Duration {
    time::Duration::minutes(n)
}

fn secs(n: i64) -> time::Duration {
    time::Duration::seconds(n)
}

/// Ensure the demo admin exists (password from MUSTER_ADMIN_PASSWORD, min length enforced).
async fn ensure_admin(db: &PgPool, config: &Config) -> AppResult<Uuid> {
    if let Some(id) = sqlx::query_scalar!("SELECT id FROM users WHERE lower(email) = lower($1)", config.admin_email)
        .fetch_optional(db)
        .await?
    {
        return Ok(id);
    }
    let password = config.admin_password.as_deref().ok_or_else(|| {
        AppError::Internal("MUSTER_ADMIN_PASSWORD is required to create the demo admin (MUSTER_SEED=true)".into())
    })?;
    let hash = hash_password(password).map_err(|_| {
        AppError::Internal(format!(
            "MUSTER_ADMIN_PASSWORD must be at least {} characters",
            crate::config::MIN_PASSWORD_LEN
        ))
    })?;
    let id = sqlx::query_scalar!(
        "INSERT INTO users (email, display_name, password_hash) VALUES ($1, 'Demo Admin', $2) RETURNING id",
        config.admin_email,
        hash
    )
    .fetch_one(db)
    .await?;
    tracing::info!(email = %config.admin_email, "created demo admin");
    Ok(id)
}

pub async fn run(db: &PgPool, config: &Config) -> AppResult<()> {
    let admin = ensure_admin(db, config).await?;
    let present = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM clients) AS "e!""#).fetch_one(db).await?;
    if present {
        tracing::info!("seed: data already present, skipping");
        return Ok(());
    }
    let started = Instant::now();
    let now = OffsetDateTime::now_utc();
    let mut rng = Rng::new(20261115);
    let mut tx = db.begin().await?;

    // ---- clients
    let names: Vec<&str> = FLEET.iter().map(|c| c.0).collect();
    let slugs: Vec<&str> = FLEET.iter().map(|c| c.1).collect();
    let clients: HashMap<String, Uuid> = sqlx::query!(
        "INSERT INTO clients (name, slug) SELECT * FROM UNNEST($1::text[], $2::text[]) RETURNING id, name",
        &names as &[&str],
        &slugs as &[&str]
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|r| (r.name, r.id))
    .collect();

    // ---- devices
    let mut devices = Vec::new();
    for (client, _, tpls) in FLEET {
        let client_id = clients.get(*client).copied().ok_or_else(|| AppError::Internal("client id".into()))?;
        for tpl in *tpls {
            for i in 1..=tpl.count {
                devices.push(Dev {
                    id: Uuid::new_v4(),
                    client,
                    client_id,
                    hostname: format!("{}-{i:02}", tpl.prefix),
                    os: tpl.os,
                    role: tpl.role,
                    tags: tpl.tags.iter().map(|s| s.to_string()).collect(),
                });
            }
        }
    }
    insert_devices(&mut tx, &devices, config, &mut rng).await?;
    let by_host: HashMap<&str, &Dev> = devices.iter().map(|d| (d.hostname.as_str(), d)).collect();

    // ---- samples backfill (also yields the latest metrics per device)
    let latest = backfill_samples(&mut tx, &devices, now, config.seed_backfill_hours.max(1)).await?;

    // ---- monitors
    let monitor_ids = insert_monitors(&mut tx, &clients).await?;

    // ---- scripts
    let s_names: Vec<&str> = SCRIPTS.iter().map(|s| s.0).collect();
    let s_langs: Vec<&str> = SCRIPTS.iter().map(|s| s.1.as_str()).collect();
    let s_desc: Vec<&str> = SCRIPTS.iter().map(|s| s.2).collect();
    let s_body: Vec<&str> = SCRIPTS.iter().map(|s| s.3).collect();
    let scripts: HashMap<String, (Uuid, String, String)> = sqlx::query!(
        r#"INSERT INTO scripts (name, language, description, body, created_at, updated_at)
           SELECT n, l, d, b, $5, $5 FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[]) AS t(n, l, d, b)
           RETURNING id, name, language, body"#,
        &s_names as &[&str],
        &s_langs as &[&str],
        &s_desc as &[&str],
        &s_body as &[&str],
        now - time::Duration::days(14)
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|r| (r.name, (r.id, r.language, r.body)))
    .collect();

    // ---- patches + device needs
    let p_kb: Vec<&str> = PATCHES.iter().map(|p| p.kb).collect();
    let p_title: Vec<&str> = PATCHES.iter().map(|p| p.title).collect();
    let p_sev: Vec<&str> = PATCHES.iter().map(|p| p.severity).collect();
    let p_os: Vec<&str> = PATCHES.iter().map(|p| p.os.as_str()).collect();
    let p_rel: Vec<OffsetDateTime> = PATCHES
        .iter()
        .map(|p| (now - time::Duration::days(p.days_ago)).replace_time(time::macros::time!(17:00)))
        .collect();
    let patches: HashMap<String, Uuid> = sqlx::query!(
        r#"INSERT INTO patches (kb, title, severity, os, released_at)
           SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[], $5::timestamptz[]) RETURNING id, kb"#,
        &p_kb as &[&str],
        &p_title as &[&str],
        &p_sev as &[&str],
        &p_os as &[&str],
        &p_rel
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|r| (r.kb, r.id))
    .collect();
    let mut needs: HashMap<&str, Vec<Uuid>> = HashMap::new();
    for p in PATCHES {
        let list = needs.entry(p.kb).or_default();
        for d in &devices {
            let role_ok = p.servers.is_none_or(|s| s == (d.role == Role::Server));
            if d.os == p.os && role_ok && rng.chance(p.need) {
                list.push(d.id);
            }
        }
    }

    // ---- rollouts (completed + halted); installed devices no longer need the patch
    let completed_left = seed_completed_rollout(&mut tx, &patches, &needs, &devices, admin, now, &mut rng).await?;
    needs.insert(COMPLETED_KB, completed_left);
    let halted_left = seed_halted_rollout(&mut tx, &patches, &needs, admin, now, &mut rng).await?;
    needs.insert(HALTED_KB, halted_left);
    let (dp_dev, dp_patch): (Vec<Uuid>, Vec<Uuid>) = needs
        .iter()
        .filter_map(|(kb, ids)| patches.get(*kb).map(|pid| (pid, ids)))
        .flat_map(|(pid, ids)| ids.iter().map(move |d| (*d, *pid)))
        .unzip();
    sqlx::query!(
        "INSERT INTO device_patches (device_id, patch_id) SELECT * FROM UNNEST($1::uuid[], $2::uuid[])",
        &dp_dev,
        &dp_patch
    )
    .execute(&mut *tx)
    .await?;

    // ---- alerts: history + a few live ones that match the latest metrics
    seed_alerts(&mut tx, &devices, &by_host, &monitor_ids, &clients, &latest, admin, now, &mut rng).await?;

    // ---- recent runs
    seed_runs(&mut tx, &by_host, &scripts, admin, now).await?;

    // Status from the seeded alerts (everything checked in moments ago).
    sqlx::query!(
        r#"UPDATE devices d SET status = CASE WHEN EXISTS (
               SELECT 1 FROM alerts a WHERE a.device_id = d.id AND a.state <> 'resolved'
               AND a.severity IN ('critical', 'warning')) THEN 'degraded' ELSE 'online' END"#
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(devices = devices.len(), elapsed_ms = started.elapsed().as_millis() as u64, "seeded demo data");
    Ok(())
}

async fn insert_devices(tx: &mut PgConnection, devices: &[Dev], config: &Config, rng: &mut Rng) -> AppResult<()> {
    let ids: Vec<Uuid> = devices.iter().map(|d| d.id).collect();
    let client_ids: Vec<Uuid> = devices.iter().map(|d| d.client_id).collect();
    let hosts: Vec<&str> = devices.iter().map(|d| d.hostname.as_str()).collect();
    let os: Vec<&str> = devices.iter().map(|d| d.os.as_str()).collect();
    let roles: Vec<&str> = devices.iter().map(|d| d.role.as_str()).collect();
    let tags: Vec<String> = devices.iter().map(|d| d.tags.join(",")).collect();
    let tokens: Vec<Vec<u8>> = devices
        .iter()
        .enumerate()
        .map(|(i, _)| match (&config.demo_agent_token, i) {
            (Some(t), 0) => hash_token(t),
            _ => new_token().1,
        })
        .collect();
    let uptimes: Vec<i64> = devices
        .iter()
        .map(|d| match d.role {
            Role::Server => 86_400 * (3 + rng.below(60) as i64) + rng.below(86_400) as i64,
            Role::Workstation => 3_600 * (2 + rng.below(200) as i64),
        })
        .collect();
    sqlx::query!(
        r#"INSERT INTO devices (id, client_id, hostname, os, role, tags, agent_token_hash, agent_version, uptime_seconds, status)
           SELECT id, cid, h, o, r, CASE WHEN t = '' THEN '{}'::text[] ELSE string_to_array(t, ',') END, tok, $8, up, 'online'
           FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::text[], $6::text[], $7::bytea[], $9::int8[])
                AS u(id, cid, h, o, r, t, tok, up)"#,
        &ids,
        &client_ids,
        &hosts as &[&str],
        &os as &[&str],
        &roles as &[&str],
        &tags,
        &tokens,
        AGENT_VERSION,
        &uptimes
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Samples every 30 s for `hours` up to now, with a 40-minute overnight outage at the
/// warehouse-2 site. Returns each device's latest (cpu, mem, disk_free) and writes it to devices.
async fn backfill_samples(
    tx: &mut PgConnection,
    devices: &[Dev],
    now: OffsetDateTime,
    hours: u32,
) -> AppResult<HashMap<Uuid, (f32, f32, f32)>> {
    const STEP: i64 = 30;
    const FLUSH: usize = 40_000;
    let points = i64::from(hours) * 3600 / STEP;
    let outage = (now - time::Duration::hours(14), now - time::Duration::hours(14) + mins(40));
    let mut latest = HashMap::new();
    let (mut d_ids, mut d_ts, mut d_cpu, mut d_mem, mut d_disk) = (vec![], vec![], vec![], vec![], vec![]);
    for d in devices {
        let p = profile(&d.hostname, d.role);
        let mut r = Rng::new(crate::simulator::hash64(&[d.hostname.as_bytes(), b"backfill"]));
        let mut disk = p.disk_base + r.range(-2.0, 2.0);
        let mut last = (0.0, 0.0, disk);
        for k in (1..=points).rev() {
            let ts = now - secs(k * STEP);
            if d.hostname.starts_with(crate::simulator::OFFLINE_SITE_PREFIX) && ts > outage.0 && ts < outage.1 {
                continue;
            }
            let (mut cpu, mut mem) = reading(&p, &mut r, ts);
            disk = if d.hostname == DISK_FILL_HOST {
                // Transaction logs have been eating the volume all day.
                let frac = 1.0 - k as f32 / points as f32;
                32.0 - 20.2 * frac + r.range(-0.15, 0.15)
            } else {
                (disk + r.range(-0.03, 0.028)).clamp(2.0, 98.0)
            };
            if k == 1 {
                match d.hostname.as_str() {
                    "CCU-SQL-01" => mem = 91.2,
                    DISK_FILL_HOST => disk = 11.8,
                    "nw-app-02" => cpu = cpu.min(60.0),
                    _ => {}
                }
            }
            let (cpu, mem, disk) =
                ((cpu * 10.0).round() / 10.0, (mem * 10.0).round() / 10.0, (disk * 10.0).round() / 10.0);
            last = (cpu, mem, disk);
            d_ids.push(d.id);
            d_ts.push(ts);
            d_cpu.push(cpu);
            d_mem.push(mem);
            d_disk.push(disk);
            if d_ids.len() >= FLUSH {
                flush_samples(tx, &mut d_ids, &mut d_ts, &mut d_cpu, &mut d_mem, &mut d_disk).await?;
            }
        }
        latest.insert(d.id, last);
    }
    flush_samples(tx, &mut d_ids, &mut d_ts, &mut d_cpu, &mut d_mem, &mut d_disk).await?;

    let ids: Vec<Uuid> = latest.keys().copied().collect();
    let cpu: Vec<f32> = ids.iter().map(|i| latest.get(i).map_or(0.0, |v| v.0)).collect();
    let mem: Vec<f32> = ids.iter().map(|i| latest.get(i).map_or(0.0, |v| v.1)).collect();
    let disk: Vec<f32> = ids.iter().map(|i| latest.get(i).map_or(0.0, |v| v.2)).collect();
    let seen: Vec<OffsetDateTime> = ids.iter().map(|_| now - secs(STEP)).collect();
    sqlx::query!(
        r#"UPDATE devices d SET cpu = u.c, mem = u.m, disk_free = u.f, last_seen = u.s
           FROM UNNEST($1::uuid[], $2::real[], $3::real[], $4::real[], $5::timestamptz[]) AS u(id, c, m, f, s)
           WHERE d.id = u.id"#,
        &ids,
        &cpu,
        &mem,
        &disk,
        &seen
    )
    .execute(&mut *tx)
    .await?;
    Ok(latest)
}

async fn flush_samples(
    tx: &mut PgConnection,
    ids: &mut Vec<Uuid>,
    ts: &mut Vec<OffsetDateTime>,
    cpu: &mut Vec<f32>,
    mem: &mut Vec<f32>,
    disk: &mut Vec<f32>,
) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"INSERT INTO samples (device_id, ts, cpu, mem, disk_free)
           SELECT * FROM UNNEST($1::uuid[], $2::timestamptz[], $3::real[], $4::real[], $5::real[])"#,
        &ids[..],
        &ts[..],
        &cpu[..],
        &mem[..],
        &disk[..]
    )
    .execute(&mut *tx)
    .await?;
    ids.clear();
    ts.clear();
    cpu.clear();
    mem.clear();
    disk.clear();
    Ok(())
}

async fn insert_monitors(tx: &mut PgConnection, clients: &HashMap<String, Uuid>) -> AppResult<HashMap<String, Uuid>> {
    let names: Vec<&str> = MONITORS.iter().map(|m| m.name).collect();
    let metrics: Vec<&str> = MONITORS.iter().map(|m| m.metric.as_str()).collect();
    let cmps: Vec<&str> = MONITORS.iter().map(|m| m.comparator.as_str()).collect();
    let thr: Vec<f32> = MONITORS.iter().map(|m| m.threshold).collect();
    let n: Vec<i32> = MONITORS.iter().map(|m| m.n).collect();
    let m_: Vec<i32> = MONITORS.iter().map(|m| m.m).collect();
    let sev: Vec<&str> = MONITORS.iter().map(|m| m.severity.as_str()).collect();
    let scope: Vec<&str> = MONITORS.iter().map(|m| m.scope.as_str()).collect();
    let scope_client: Vec<Option<Uuid>> =
        MONITORS.iter().map(|m| m.client.and_then(|c| clients.get(c).copied())).collect();
    let scope_tag: Vec<Option<String>> = MONITORS.iter().map(|m| m.tag.map(str::to_string)).collect();
    let enabled: Vec<bool> = MONITORS.iter().map(|m| m.enabled).collect();
    let rows = sqlx::query!(
        r#"INSERT INTO monitors (name, metric, comparator, threshold, breach_count, clear_count, severity, scope,
                                 scope_client_id, scope_tag, enabled, created_at, updated_at)
           SELECT a, b, c, d, e, f, g, h, i, j, k, now() - interval '30 days', now() - interval '14 days'
           FROM UNNEST($1::text[], $2::text[], $3::text[], $4::real[], $5::int4[], $6::int4[], $7::text[], $8::text[],
                       $9::uuid[], $10::text[], $11::bool[]) AS u(a, b, c, d, e, f, g, h, i, j, k)
           RETURNING id, name"#,
        &names as &[&str],
        &metrics as &[&str],
        &cmps as &[&str],
        &thr,
        &n,
        &m_,
        &sev as &[&str],
        &scope as &[&str],
        &scope_client as &[Option<Uuid>],
        &scope_tag as &[Option<String>],
        &enabled
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(rows.into_iter().map(|r| (r.name, r.id)).collect())
}

struct TargetRows {
    device: Vec<Uuid>,
    ring: Vec<&'static str>,
    status: Vec<&'static str>,
    error: Vec<Option<String>>,
    finished: Vec<Option<OffsetDateTime>>,
}

impl TargetRows {
    fn new() -> Self {
        Self { device: vec![], ring: vec![], status: vec![], error: vec![], finished: vec![] }
    }
    fn push(&mut self, d: Uuid, r: Ring, s: &'static str, e: Option<String>, f: Option<OffsetDateTime>) {
        self.device.push(d);
        self.ring.push(r.as_str());
        self.status.push(s);
        self.error.push(e);
        self.finished.push(f);
    }
}

#[allow(clippy::too_many_arguments)]
async fn insert_rollout(
    tx: &mut PgConnection,
    patch_id: Uuid,
    state: &str,
    current_ring: Option<Ring>,
    halt_reason: Option<String>,
    admin: Uuid,
    created: OffsetDateTime,
    completed: Option<OffsetDateTime>,
    ring_states: [(&str, Option<OffsetDateTime>, Option<OffsetDateTime>); 3],
    targets: &TargetRows,
) -> AppResult<Uuid> {
    let id = sqlx::query_scalar!(
        r#"INSERT INTO rollouts (patch_id, state, current_ring, halt_reason, halt_count, created_by, created_at, started_at, completed_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id"#,
        patch_id,
        state,
        current_ring.map(Ring::as_str),
        halt_reason.as_deref(),
        i32::from(halt_reason.is_some()),
        admin,
        created,
        created + mins(2),
        completed
    )
    .fetch_one(&mut *tx)
    .await?;
    let rings: Vec<&str> = Ring::ALL.iter().map(|r| r.as_str()).collect();
    let shares: Vec<i32> = Ring::ALL.iter().map(|r| r.share_pct()).collect();
    let states: Vec<&str> = ring_states.iter().map(|r| r.0).collect();
    let starts: Vec<Option<OffsetDateTime>> = ring_states.iter().map(|r| r.1).collect();
    let ends: Vec<Option<OffsetDateTime>> = ring_states.iter().map(|r| r.2).collect();
    sqlx::query!(
        r#"INSERT INTO rollout_rings (rollout_id, ring, share_pct, state, started_at, completed_at)
           SELECT $1, * FROM UNNEST($2::text[], $3::int4[], $4::text[], $5::timestamptz[], $6::timestamptz[])"#,
        id,
        &rings as &[&str],
        &shares,
        &states as &[&str],
        &starts as &[Option<OffsetDateTime>],
        &ends as &[Option<OffsetDateTime>]
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO rollout_targets (rollout_id, device_id, ring, status, error, dispatched_at, finished_at)
           SELECT $1, d, r, s, e, f - interval '40 seconds', f
           FROM UNNEST($2::uuid[], $3::text[], $4::text[], $5::text[], $6::timestamptz[]) AS u(d, r, s, e, f)"#,
        id,
        &targets.device,
        &targets.ring as &[&str],
        &targets.status as &[&str],
        &targets.error as &[Option<String>],
        &targets.finished as &[Option<OffsetDateTime>]
    )
    .execute(&mut *tx)
    .await?;
    Ok(id)
}

fn os_of(devices: &[Dev], id: Uuid) -> Os {
    devices.iter().find(|d| d.id == id).map_or(Os::Windows, |d| d.os)
}

/// Completed .NET rollup: everything installed except one Broad device. Returns devices still needing it.
async fn seed_completed_rollout(
    tx: &mut PgConnection,
    patches: &HashMap<String, Uuid>,
    needs: &HashMap<&str, Vec<Uuid>>,
    devices: &[Dev],
    admin: Uuid,
    now: OffsetDateTime,
    rng: &mut Rng,
) -> AppResult<Vec<Uuid>> {
    let (Some(pid), Some(targets)) = (patches.get(COMPLETED_KB), needs.get(COMPLETED_KB)) else { return Ok(vec![]) };
    let created = now - time::Duration::days(9);
    let ring_start = [created + mins(2), created + mins(95), created + mins(260)];
    let ring_end = [created + mins(90), created + mins(250), created + time::Duration::hours(22)];
    let mut rows = TargetRows::new();
    let mut left = Vec::new();
    let mut failed_one = false;
    for (d, ring) in assign_rings(targets) {
        let idx = Ring::ALL.iter().position(|r| *r == ring).unwrap_or(0);
        let span = (ring_end[idx] - ring_start[idx]).whole_seconds().max(60);
        let at = ring_start[idx] + secs(rng.below(span as u64) as i64);
        if ring == Ring::Broad && !failed_one {
            failed_one = true;
            let err = match os_of(devices, d) {
                Os::Windows => "Install failed: 0x80070002 (file not found during staging)",
                _ => "Download failed: checksum mismatch for package payload",
            };
            rows.push(d, ring, "failed", Some(err.into()), Some(at));
            left.push(d);
        } else {
            rows.push(d, ring, "installed", None, Some(at));
        }
    }
    insert_rollout(
        tx,
        *pid,
        "completed",
        Some(Ring::Broad),
        None,
        admin,
        created,
        Some(ring_end[2]),
        [
            ("completed", Some(ring_start[0]), Some(ring_end[0])),
            ("completed", Some(ring_start[1]), Some(ring_end[1])),
            ("completed", Some(ring_start[2]), Some(ring_end[2])),
        ],
        &rows,
    )
    .await?;
    Ok(left)
}

/// Halted Windows 11 cumulative update: Canary fine, Early tripped the 10% breaker.
async fn seed_halted_rollout(
    tx: &mut PgConnection,
    patches: &HashMap<String, Uuid>,
    needs: &HashMap<&str, Vec<Uuid>>,
    admin: Uuid,
    now: OffsetDateTime,
    rng: &mut Rng,
) -> AppResult<Vec<Uuid>> {
    let (Some(pid), Some(targets)) = (patches.get(HALTED_KB), needs.get(HALTED_KB)) else { return Ok(vec![]) };
    let created = now - time::Duration::hours(26);
    let canary_start = created + mins(2);
    let canary_end = created + mins(70);
    let early_start = canary_end + mins(1);
    let assigned = assign_rings(targets);
    let early_count = assigned.iter().filter(|(_, r)| *r == Ring::Early).count();
    let fail_n = early_count / 10 + 1;
    let pending_n = 6.min(early_count.saturating_sub(fail_n + 1));
    let mut rows = TargetRows::new();
    let mut left = Vec::new();
    let mut early_seen = 0;
    const ERRORS: &[&str] = &[
        "Install failed: 0x800f0922 (not enough space in system reserved partition)",
        "Install failed: 0x80070002 (file not found during staging)",
        "Install failed: 0x8024200D (update needs to be downloaded again)",
    ];
    for (d, ring) in &assigned {
        match ring {
            Ring::Canary => {
                let at = canary_start + secs(rng.below(3600) as i64);
                rows.push(*d, *ring, "installed", None, Some(at));
            }
            Ring::Early => {
                let at = early_start + secs(rng.below(1500) as i64);
                if early_seen < fail_n {
                    rows.push(*d, *ring, "failed", Some(ERRORS[early_seen % ERRORS.len()].into()), Some(at));
                    left.push(*d);
                } else if early_seen < fail_n + pending_n {
                    rows.push(*d, *ring, "pending", None, None);
                    left.push(*d);
                } else {
                    rows.push(*d, *ring, "installed", None, Some(at));
                }
                early_seen += 1;
            }
            Ring::Broad => {
                rows.push(*d, *ring, "pending", None, None);
                left.push(*d);
            }
        }
    }
    let reason = match ring_verdict(Ring::Early, early_count as i64, fail_n as i64, 0, pending_n as i64, 10.0) {
        RingVerdict::Halt(r) => r,
        _ => format!("Rollout halted at Early: {fail_n} of {early_count} devices failed, over the 10% limit."),
    };
    insert_rollout(
        tx,
        *pid,
        "halted",
        Some(Ring::Early),
        Some(reason),
        admin,
        created,
        None,
        [
            ("completed", Some(canary_start), Some(canary_end)),
            ("halted", Some(early_start), None),
            ("waiting", None, None),
        ],
        &rows,
    )
    .await?;
    Ok(left)
}

struct AlertRows {
    id: Vec<Uuid>,
    device: Vec<Uuid>,
    monitor: Vec<Uuid>,
    name: Vec<&'static str>,
    metric: Vec<&'static str>,
    cmp: Vec<&'static str>,
    thr: Vec<f32>,
    n: Vec<i32>,
    m: Vec<i32>,
    sev: Vec<&'static str>,
    state: Vec<&'static str>,
    last: Vec<f32>,
    opened: Vec<OffsetDateTime>,
    acked: Vec<Option<OffsetDateTime>>,
    acked_by: Vec<Option<Uuid>>,
    resolved: Vec<Option<OffsetDateTime>>,
    resolved_by: Vec<Option<&'static str>>,
    resolved_user: Vec<Option<Uuid>>,
}

#[allow(clippy::too_many_arguments)]
async fn seed_alerts(
    tx: &mut PgConnection,
    devices: &[Dev],
    by_host: &HashMap<&str, &Dev>,
    monitor_ids: &HashMap<String, Uuid>,
    clients: &HashMap<String, Uuid>,
    latest: &HashMap<Uuid, (f32, f32, f32)>,
    admin: Uuid,
    now: OffsetDateTime,
    rng: &mut Rng,
) -> AppResult<()> {
    let mut a = AlertRows {
        id: vec![],
        device: vec![],
        monitor: vec![],
        name: vec![],
        metric: vec![],
        cmp: vec![],
        thr: vec![],
        n: vec![],
        m: vec![],
        sev: vec![],
        state: vec![],
        last: vec![],
        opened: vec![],
        acked: vec![],
        acked_by: vec![],
        resolved: vec![],
        resolved_by: vec![],
        resolved_user: vec![],
    };
    let (mut ev_alert, mut ev_ts, mut ev_val, mut ev_b) = (vec![], vec![], vec![], vec![]);
    let (mut e_alert, mut e_at, mut e_kind, mut e_actor) = (vec![], vec![], vec![], vec![]);
    let (mut ms_dev, mut ms_mon, mut ms_b, mut ms_h) = (vec![], vec![], vec![], vec![]);
    let harbor = clients.get("Harbor Dental").copied();

    let value_for = |rng: &mut Rng, ms: &MonitorSeed, breach: bool| -> f32 {
        let v = match (ms.comparator, breach) {
            (Comparator::Gt, true) => ms.threshold + rng.range(0.4, (99.5 - ms.threshold).max(0.5)),
            (Comparator::Gt, false) => ms.threshold - rng.range(2.0, 18.0),
            (Comparator::Lt, true) => ms.threshold - rng.range(0.3, (ms.threshold - 1.0).clamp(0.4, 4.0)),
            (Comparator::Lt, false) => ms.threshold + rng.range(1.0, 9.0),
        };
        (v.clamp(0.1, 99.9) * 10.0).round() / 10.0
    };

    // (device, monitor, opened, ack, resolved, by_user, last_value_override)
    type Plan<'a> =
        (&'a Dev, &'static MonitorSeed, OffsetDateTime, Option<OffsetDateTime>, Option<OffsetDateTime>, bool);
    let mut plans: Vec<Plan> = Vec::new();
    let enabled: Vec<&MonitorSeed> = MONITORS.iter().filter(|m| m.enabled).collect();
    let mut guard = 0;
    while plans.len() < 27 && guard < 1000 {
        guard += 1;
        let d = &devices[rng.below(devices.len() as u64) as usize];
        let ms = enabled[rng.below(enabled.len() as u64) as usize];
        let applies = match ms.scope {
            Scope::All => true,
            Scope::Client => Some(d.client_id) == harbor && d.client == "Harbor Dental",
            Scope::Tag => ms.tag.is_some_and(|t| d.tags.iter().any(|x| x == t)),
        };
        if !applies {
            continue;
        }
        let opened = now - mins(60 + rng.below(22 * 60) as i64);
        let dur = mins(4 + rng.below(80) as i64);
        let ack = rng.chance(0.4).then(|| opened + mins(2 + rng.below(8) as i64));
        let by_user = rng.chance(0.2);
        plans.push((d, ms, opened, ack, Some(opened + dur), by_user));
    }
    // Live alerts consistent with the latest metrics.
    let find = |name: &str| MONITORS.iter().find(|m| m.name == name);
    for (host, mon, opened_ago, ack_ago) in [
        (DISK_FILL_HOST, "Disk low", 25, None),
        ("HD-FS-01", "Imaging archive disk", 300, None),
        ("CCU-SQL-01", "Memory pressure", 40, Some(30)),
    ] {
        if let (Some(d), Some(ms)) = (by_host.get(host), find(mon)) {
            plans.push((d, ms, now - mins(opened_ago), ack_ago.map(|x| now - mins(x)), None, false));
        }
    }

    for (d, ms, opened, ack, resolved, by_user) in plans {
        let Some(mid) = monitor_ids.get(ms.name).copied() else { continue };
        let id = Uuid::new_v4();
        let step = secs(30);
        // Evidence at open: 10 healthy, then N breaches ending at opened.
        let first_breach = opened - step * (ms.n - 1);
        for k in 0..10 {
            ev_alert.push(id);
            ev_ts.push(first_breach - step * (10 - k));
            ev_val.push(value_for(rng, ms, false));
            ev_b.push(false);
        }
        let mut last = 0.0;
        for k in 0..ms.n {
            last = value_for(rng, ms, true);
            ev_alert.push(id);
            ev_ts.push(first_breach + step * k);
            ev_val.push(last);
            ev_b.push(true);
        }
        e_alert.push(id);
        e_at.push(opened);
        e_kind.push("opened");
        e_actor.push(None);
        if let Some(at) = ack {
            e_alert.push(id);
            e_at.push(at);
            e_kind.push("acknowledged");
            e_actor.push(Some(admin));
        }
        let state = match (resolved, ack) {
            (Some(_), _) => "resolved",
            (None, Some(_)) => "acknowledged",
            (None, None) => "open",
        };
        if let Some(r) = resolved {
            if !by_user {
                for k in 0..ms.m {
                    last = value_for(rng, ms, false);
                    ev_alert.push(id);
                    ev_ts.push(r - step * (ms.m - 1 - k));
                    ev_val.push(last);
                    ev_b.push(false);
                }
            }
            e_alert.push(id);
            e_at.push(r);
            e_kind.push("resolved");
            e_actor.push(by_user.then_some(admin));
        } else {
            // Live alert: last value is the device's current reading; counters say "in breach".
            if let Some(&(cpu, mem, disk)) = latest.get(&d.id) {
                last = match ms.metric {
                    Metric::Cpu => cpu,
                    Metric::Mem => mem,
                    Metric::DiskFree => disk,
                };
                if breached(ms.comparator, ms.threshold, last) {
                    if let Some(v) = ev_val.last_mut() {
                        *v = last;
                    }
                }
            }
            ms_dev.push(d.id);
            ms_mon.push(mid);
            ms_b.push(ms.n);
            ms_h.push(0);
        }
        a.id.push(id);
        a.device.push(d.id);
        a.monitor.push(mid);
        a.name.push(ms.name);
        a.metric.push(ms.metric.as_str());
        a.cmp.push(ms.comparator.as_str());
        a.thr.push(ms.threshold);
        a.n.push(ms.n);
        a.m.push(ms.m);
        a.sev.push(ms.severity.as_str());
        a.state.push(state);
        a.last.push(last);
        a.opened.push(opened);
        a.acked.push(ack);
        a.acked_by.push(ack.map(|_| admin));
        a.resolved.push(resolved);
        a.resolved_by.push(resolved.map(|_| if by_user { "user" } else { "auto" }));
        a.resolved_user.push(resolved.and(by_user.then_some(admin)));
    }

    sqlx::query!(
        r#"INSERT INTO alerts (id, device_id, monitor_id, monitor_name, metric, comparator, threshold, breach_count,
                               clear_count, severity, state, last_value, opened_at, acknowledged_at, acknowledged_by,
                               resolved_at, resolved_by, resolved_by_user)
           SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::uuid[], $4::text[], $5::text[], $6::text[], $7::real[],
                                $8::int4[], $9::int4[], $10::text[], $11::text[], $12::real[], $13::timestamptz[],
                                $14::timestamptz[], $15::uuid[], $16::timestamptz[], $17::text[], $18::uuid[])"#,
        &a.id,
        &a.device,
        &a.monitor,
        &a.name as &[&str],
        &a.metric as &[&str],
        &a.cmp as &[&str],
        &a.thr,
        &a.n,
        &a.m,
        &a.sev as &[&str],
        &a.state as &[&str],
        &a.last,
        &a.opened,
        &a.acked as &[Option<OffsetDateTime>],
        &a.acked_by as &[Option<Uuid>],
        &a.resolved as &[Option<OffsetDateTime>],
        &a.resolved_by as &[Option<&str>],
        &a.resolved_user as &[Option<Uuid>]
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO alert_evidence (alert_id, ts, value, breached)
           SELECT * FROM UNNEST($1::uuid[], $2::timestamptz[], $3::real[], $4::bool[]) ON CONFLICT DO NOTHING"#,
        &ev_alert,
        &ev_ts,
        &ev_val,
        &ev_b
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO alert_events (alert_id, at, kind, actor_user)
           SELECT * FROM UNNEST($1::uuid[], $2::timestamptz[], $3::text[], $4::uuid[])"#,
        &e_alert,
        &e_at,
        &e_kind as &[&str],
        &e_actor as &[Option<Uuid>]
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO monitor_state (device_id, monitor_id, consecutive_breaches, consecutive_healthy)
           SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::int4[], $4::int4[])"#,
        &ms_dev,
        &ms_mon,
        &ms_b,
        &ms_h
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn seed_runs(
    tx: &mut PgConnection,
    by_host: &HashMap<&str, &Dev>,
    scripts: &HashMap<String, (Uuid, String, String)>,
    admin: Uuid,
    now: OffsetDateTime,
) -> AppResult<()> {
    let plans: [(&str, &[&str], i64); 2] = [
        ("Clear temp files", &["HD-FRONTDESK-01", "HD-FRONTDESK-02", "HD-FRONTDESK-03", "HD-FRONTDESK-04"], 180),
        ("Disk usage report", &["nw-db-01", "nw-app-01", "nw-app-02", "nw-app-03"], 50),
    ];
    for (script_name, hosts, ago) in plans {
        let Some((script_id, language, body)) = scripts.get(script_name) else { continue };
        let created = now - mins(ago);
        let run_id = sqlx::query_scalar!(
            r#"INSERT INTO runs (script_id, script_name, language, body, created_by, created_at)
               VALUES ($1, $2, $3, $4, $5, $6) RETURNING id"#,
            script_id,
            script_name,
            language,
            body,
            admin,
            created
        )
        .fetch_one(&mut *tx)
        .await?;
        let lang = Language::parse(language).unwrap_or(Language::Bash);
        let (mut dev, mut status, mut code, mut out, mut err, mut start, mut end) =
            (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
        for (i, h) in hosts.iter().enumerate() {
            let Some(d) = by_host.get(h) else { continue };
            let o = script_outcome(d.id, &d.hostname, d.os, lang, body);
            let s = created + secs(4 + i as i64 * 3);
            dev.push(d.id);
            status.push(if o.exit_code == 0 { "succeeded" } else { "failed" });
            code.push(o.exit_code);
            out.push(o.stdout);
            err.push(o.stderr);
            start.push(s);
            end.push(s + time::Duration::milliseconds(o.duration_ms as i64));
        }
        sqlx::query!(
            r#"INSERT INTO run_results (run_id, device_id, status, exit_code, stdout, stderr, queued_at, dispatched_at, started_at, finished_at)
               SELECT $1, d, s, c, o, e, $8, st, st, f
               FROM UNNEST($2::uuid[], $3::text[], $4::int4[], $5::text[], $6::text[], $7::timestamptz[], $9::timestamptz[])
                    AS u(d, s, c, o, e, st, f)"#,
            run_id,
            &dev,
            &status as &[&str],
            &code,
            &out,
            &err,
            &start,
            created,
            &end
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

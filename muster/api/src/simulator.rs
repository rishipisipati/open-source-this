//! Built-in fleet simulator. Drives every seeded device through the same ingest service a real
//! agent uses, staggered so each device samples once per check-in interval. Injects incidents
//! (a disk filling, a CPU-pegged server, a site going offline, a leaking workstation) and executes
//! script / patch jobs deterministically with realistic output.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use time::OffsetDateTime;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::{
    CheckinMetrics, CheckinRequest, CheckinResponse, CheckinResult, JobKind, JobStatus, Language, Os, Role,
};
use crate::state::AppState;

pub const AGENT_VERSION: &str = "sim-1.0.0";
const CONCURRENCY: usize = 8;
/// Incident cycle: CPU peg during [60 s, 480 s), site offline during [600 s, 840 s) of every 20 min.
const CYCLE_SECS: u64 = 1200;

pub const CPU_PEG_HOST: &str = "nw-app-02";
pub const DISK_FILL_HOST: &str = "nw-db-01";
pub const MEM_LEAK_HOST: &str = "CCU-TELLER-04";
pub const OFFLINE_SITE_PREFIX: &str = "NW-WH2-";

// ------------------------------------------------------------------ deterministic randomness

/// SplitMix64: tiny, fast, deterministic. Not for security.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next_u64() % n
        }
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
}

/// FNV-1a over the parts, for stable per-entity seeds.
pub fn hash64(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in *p {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

// ------------------------------------------------------------------ metric profiles

#[derive(Debug, Clone)]
pub struct Profile {
    pub role: Role,
    pub cpu_base: f32,
    pub mem_base: f32,
    pub disk_base: f32,
}

pub fn profile(hostname: &str, role: Role) -> Profile {
    let mut r = Rng::new(hash64(&[hostname.as_bytes()]));
    let (cpu_base, mem_base, disk_base) = match role {
        Role::Workstation => (r.range(6.0, 30.0), r.range(38.0, 68.0), r.range(28.0, 78.0)),
        Role::Server => (r.range(18.0, 52.0), r.range(48.0, 78.0), r.range(24.0, 66.0)),
    };
    let mut p = Profile { role, cpu_base, mem_base, disk_base };
    match hostname {
        "CCU-SQL-01" => p.mem_base = 88.5,
        "HD-FS-01" => p.disk_base = 21.5,
        DISK_FILL_HOST => p.disk_base = 32.0,
        _ => {}
    }
    p
}

/// Activity factor by UTC hour: busy business hours for workstations, gentle wave for servers.
fn activity(role: Role, ts: OffsetDateTime) -> f32 {
    let h = f32::from(ts.hour()) + f32::from(ts.minute()) / 60.0;
    match role {
        Role::Workstation => {
            if (8.0..18.0).contains(&h) {
                1.0
            } else if (7.0..8.0).contains(&h) || (18.0..19.0).contains(&h) {
                0.6
            } else {
                0.2
            }
        }
        Role::Server => 0.8 + 0.25 * ((h - 14.0) / 24.0 * std::f32::consts::TAU).cos(),
    }
}

/// One (cpu, mem) reading for a profile at `ts`.
pub fn reading(p: &Profile, rng: &mut Rng, ts: OffsetDateTime) -> (f32, f32) {
    let a = activity(p.role, ts);
    let mut cpu = p.cpu_base * a + rng.range(0.0, 9.0);
    if rng.chance(0.015) {
        cpu += rng.range(20.0, 45.0);
    }
    let mem = p.mem_base + (a - 0.5) * 8.0 + rng.range(-2.5, 2.5);
    (cpu.clamp(0.3, 99.9), mem.clamp(5.0, 99.5))
}

// ------------------------------------------------------------------ job outcomes

pub struct ScriptOutcome {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}

/// Deterministic, realistic script execution keyed on (device, body).
pub fn script_outcome(device_id: Uuid, hostname: &str, os: Os, language: Language, body: &str) -> ScriptOutcome {
    let seed = hash64(&[device_id.as_bytes(), body.as_bytes()]);
    let mut r = Rng::new(seed);
    let duration_ms = 1500 + r.below(5500);
    match (language, os) {
        (Language::Powershell, Os::Linux | Os::Macos) => {
            return ScriptOutcome {
                exit_code: 127,
                stdout: String::new(),
                stderr: "bash: line 1: pwsh: command not found".into(),
                duration_ms: 120,
            }
        }
        (Language::Bash, Os::Windows) => {
            return ScriptOutcome {
                exit_code: 9009,
                stdout: String::new(),
                stderr:
                    "'bash' is not recognized as an internal or external command,\r\noperable program or batch file."
                        .into(),
                duration_ms: 90,
            }
        }
        _ => {}
    }
    let fails = r.chance(0.08);
    let user = hostname.split('-').nth(1).unwrap_or("user").to_ascii_lowercase();
    let b = body.to_ascii_lowercase();
    let ok = |stdout: String| ScriptOutcome { exit_code: 0, stdout, stderr: String::new(), duration_ms };
    let fail =
        |code: i32, stdout: String, stderr: String| ScriptOutcome { exit_code: code, stdout, stderr, duration_ms };
    if b.contains("temp") && b.contains("remove-item") {
        let files = 40 + r.below(900);
        let mb = r.range(30.0, 2400.0);
        let out = format!(
            "Scanning C:\\Users\\{user}\\AppData\\Local\\Temp ...\r\nScanning C:\\Windows\\Temp ...\r\nRemoved {files} files ({:.1} MB) older than 7 days.",
            mb
        );
        if fails {
            return fail(1, out, "Remove-Item : Access to the path 'C:\\Windows\\Temp\\setup.log' is denied.\r\n    + CategoryInfo          : PermissionDenied".into());
        }
        return ok(out);
    }
    if b.contains("spooler") {
        if fails {
            return fail(1, String::new(), "Restart-Service : Service 'Print Spooler (Spooler)' cannot be stopped due to the following error: Cannot open Spooler service on computer '.'.".into());
        }
        return ok("WARNING: Waiting for service 'Print Spooler (Spooler)' to stop...\r\n\r\nStatus   Name               DisplayName\r\n------   ----               -----------\r\nRunning  Spooler            Print Spooler".into());
    }
    if b.contains("clear-dnsclientcache") || b.contains("flushdns") {
        let entries = 20 + r.below(400);
        return ok(format!("Flushed {entries} cached DNS entries.\r\nSuccessfully flushed the DNS Resolver Cache."));
    }
    if b.contains("rebootpending") || b.contains("reboot") {
        let pending = r.chance(0.3);
        let out = if pending {
            format!(
                "{hostname}: reboot pending (Windows Update, Component Based Servicing)\r\nLast boot: {} days ago",
                3 + r.below(40)
            )
        } else {
            format!("{hostname}: no reboot pending")
        };
        return ok(out);
    }
    if b.contains("get-winevent") {
        let n = r.below(14);
        let mut out = format!("Errors in the last 24 hours on {hostname}: {n}\r\n");
        let samples = [
            "Service Control Manager 7031: The Windows Update service terminated unexpectedly.",
            "Disk 153: The IO operation at logical block address 0x2a1f was retried.",
            "DistributedCOM 10016: application-specific permission settings do not grant Local Activation.",
            "Microsoft-Windows-Kernel-Power 41: The system has rebooted without cleanly shutting down first.",
            "Schannel 36887: A fatal alert was received from the remote endpoint (alert 46).",
        ];
        for i in 0..n.min(5) {
            out.push_str(&format!(
                "  {:>2}:{:02}  {}\r\n",
                7 + i * 2,
                r.below(60),
                samples[(i as usize + 1) % samples.len()]
            ));
        }
        return ok(out);
    }
    if b.contains("df -h") || b.contains("du -") {
        let size = [50u64, 100, 250, 500, 1000][r.below(5) as usize];
        let used_pct = 30 + r.below(65);
        let used = size * used_pct / 100;
        let out = format!(
            "Filesystem      Size  Used Avail Use% Mounted on\n/dev/sda1       {size}G  {used}G  {}G  {used_pct}% /\ntmpfs           3.9G     0  3.9G   0% /dev/shm\n\n{}G\t/var\n{}G\t/home\n{}M\t/etc\n{}G\t/usr",
            size - used,
            used / 2,
            used / 4,
            8 + r.below(30),
            4 + r.below(6)
        );
        return ok(out);
    }
    if b.contains("logrotate") {
        if fails {
            return fail(
                1,
                String::new(),
                "error: skipping \"/var/log/app/worker.log\" because parent directory has insecure permissions".into(),
            );
        }
        return ok(format!("rotating {} log files\ncompressed {:.1} MB\ndone", 4 + r.below(20), r.range(10.0, 900.0)));
    }
    if b.contains("systemctl restart") {
        if fails {
            return fail(1, String::new(), "Job for nginx.service failed because the control process exited with error code.\nSee \"systemctl status nginx.service\" and \"journalctl -xeu nginx.service\" for details.".into());
        }
        return ok(format!(
            "● nginx.service - A high performance web server and a reverse proxy server\n     Loaded: loaded (/lib/systemd/system/nginx.service; enabled)\n     Active: active (running) since {} UTC; 1s ago\n   Main PID: {} (nginx)",
            OffsetDateTime::now_utc().date(),
            1000 + r.below(60000)
        ));
    }
    let first = body.lines().next().unwrap_or("").chars().take(120).collect::<String>();
    if fails {
        return fail(1, String::new(), format!("Script failed on {hostname}: exit status 1 at line 1: {first}"));
    }
    ok(format!("[{hostname}] executed: {first}\nCompleted successfully."))
}

const PATCH_ERRORS_WINDOWS: &[&str] = &[
    "Install failed: 0x800f0922 (not enough space in system reserved partition)",
    "Install failed: 0x80070002 (file not found during staging)",
    "Install failed: 0x8024200D (update needs to be downloaded again)",
];
const PATCH_ERRORS_OTHER: &[&str] = &[
    "dpkg: error processing package (--configure): installed post-installation script returned error exit status 1",
    "Download failed: checksum mismatch for package payload",
    "Install failed: another package manager process holds the lock",
];

/// Failure rate per mille by patch: the kernel update is the troublemaker that trips breakers.
fn patch_fail_permille(kb: &str) -> u64 {
    match kb {
        "LSA-2026-0398" => 160,
        "KB5041-3" => 60,
        _ => 20,
    }
}

/// Deterministic install result for (device, kb).
pub fn patch_outcome(device_id: Uuid, kb: &str, os: Os) -> Result<(), String> {
    let h = hash64(&[device_id.as_bytes(), kb.as_bytes()]);
    if h % 1000 < patch_fail_permille(kb) {
        let list = if os == Os::Windows { PATCH_ERRORS_WINDOWS } else { PATCH_ERRORS_OTHER };
        Err(list[(h / 1000) as usize % list.len()].to_string())
    } else {
        Ok(())
    }
}

// ------------------------------------------------------------------ simulated devices

#[derive(Debug, Clone, Copy, PartialEq)]
enum Incident {
    None,
    CpuPeg,
    DiskFill,
    MemLeak,
    SiteOffline,
}

struct SimJob {
    job_id: Uuid,
    kind: JobKind,
    patch_kb: Option<String>,
    language: Option<Language>,
    body: Option<String>,
    done_at: Instant,
}

struct SimDevice {
    id: Uuid,
    hostname: String,
    os: Os,
    profile: Profile,
    rng: Rng,
    incident: Incident,
    disk_free: f32,
    mem_leak: f32,
    uptime: i64,
    last_checkin: Instant,
    pending: Vec<String>,
    jobs: Vec<SimJob>,
    next_due: Instant,
}

struct Built {
    req: CheckinRequest,
    reported: Vec<Uuid>,
}

impl SimDevice {
    fn build(&mut self, now: Instant, cpu_peg: bool) -> Built {
        let secs = now.saturating_duration_since(self.last_checkin).as_secs() as i64;
        self.uptime += secs.max(1);
        let ts = OffsetDateTime::now_utc();
        let (mut cpu, mut mem) = reading(&self.profile, &mut self.rng, ts);
        match self.incident {
            Incident::CpuPeg if cpu_peg => cpu = self.rng.range(96.0, 99.6),
            Incident::DiskFill => {
                self.disk_free -= self.rng.range(0.25, 0.45);
                if self.disk_free < 3.5 {
                    // Someone finally cleaned up the transaction logs.
                    self.disk_free = self.rng.range(30.0, 34.0);
                }
            }
            Incident::MemLeak => {
                self.mem_leak += self.rng.range(0.4, 0.8);
                mem = (mem + self.mem_leak).min(99.4);
                if mem > 98.5 {
                    // The user finally rebooted.
                    self.mem_leak = 0.0;
                    self.uptime = 0;
                }
            }
            _ => {}
        }
        if self.incident != Incident::DiskFill {
            self.disk_free = (self.disk_free + self.rng.range(-0.03, 0.025)).clamp(1.0, 99.0);
        }
        cpu = cpu.clamp(0.0, 100.0);

        let mut results = Vec::new();
        let mut reported = Vec::new();
        for job in self.jobs.iter().filter(|j| j.done_at <= now) {
            reported.push(job.job_id);
            match job.kind {
                JobKind::Script => {
                    let o = script_outcome(
                        self.id,
                        &self.hostname,
                        self.os,
                        job.language.unwrap_or(Language::Bash),
                        job.body.as_deref().unwrap_or(""),
                    );
                    results.push(CheckinResult {
                        job_id: job.job_id,
                        status: if o.exit_code == 0 { JobStatus::Succeeded } else { JobStatus::Failed },
                        exit_code: Some(o.exit_code),
                        stdout: o.stdout,
                        stderr: o.stderr,
                    });
                }
                JobKind::Patch => {
                    let kb = job.patch_kb.clone().unwrap_or_default();
                    match patch_outcome(self.id, &kb, self.os) {
                        Ok(()) => {
                            self.pending.retain(|k| *k != kb);
                            results.push(CheckinResult {
                                job_id: job.job_id,
                                status: JobStatus::Succeeded,
                                exit_code: Some(0),
                                stdout: format!("{kb} installed successfully."),
                                stderr: String::new(),
                            });
                        }
                        Err(e) => results.push(CheckinResult {
                            job_id: job.job_id,
                            status: JobStatus::Failed,
                            exit_code: Some(1),
                            stdout: String::new(),
                            stderr: e,
                        }),
                    }
                }
            }
        }
        Built {
            req: CheckinRequest {
                agent_version: AGENT_VERSION.into(),
                uptime_seconds: self.uptime,
                metrics: CheckinMetrics { cpu, mem, disk_free: self.disk_free },
                pending_patches: self.pending.clone(),
                results,
            },
            reported,
        }
    }

    fn apply(&mut self, resp: CheckinResponse, reported: &[Uuid], now: Instant) {
        self.last_checkin = now;
        self.jobs.retain(|j| !reported.contains(&j.job_id));
        self.next_due = now + Duration::from_secs(resp.next_checkin_seconds.max(1));
        for job in resp.jobs {
            let ms = 2000 + hash64(&[job.job_id.as_bytes()]) % 6000;
            self.jobs.push(SimJob {
                job_id: job.job_id,
                kind: job.kind,
                patch_kb: job.patch_kb,
                language: job.language,
                body: job.body,
                done_at: now + Duration::from_millis(ms),
            });
        }
        if let Some(first) = self.jobs.iter().map(|j| j.done_at).min() {
            self.next_due = self.next_due.min(first.max(now + Duration::from_secs(1)));
        }
    }
}

pub struct Simulator {
    devices: Vec<SimDevice>,
    started: Instant,
    checkin: Duration,
}

impl Simulator {
    pub async fn load(state: &AppState) -> AppResult<Self> {
        let rows = sqlx::query!(
            r#"SELECT id, hostname, os AS "os: Os", role AS "role: Role", disk_free, uptime_seconds
               FROM devices ORDER BY hostname"#
        )
        .fetch_all(&state.db)
        .await?;
        let pending =
            sqlx::query!("SELECT dp.device_id, p.kb FROM device_patches dp JOIN patches p ON p.id = dp.patch_id")
                .fetch_all(&state.db)
                .await?;
        let mut by_device: HashMap<Uuid, Vec<String>> = HashMap::new();
        for p in pending {
            by_device.entry(p.device_id).or_default().push(p.kb);
        }
        let now = Instant::now();
        let tick = Duration::from_secs(state.config.tick_seconds);
        let slots = (state.config.checkin_seconds / state.config.tick_seconds).max(1) as usize;
        let devices = rows
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                let profile = profile(&r.hostname, r.role);
                let incident = match r.hostname.as_str() {
                    CPU_PEG_HOST => Incident::CpuPeg,
                    DISK_FILL_HOST => Incident::DiskFill,
                    MEM_LEAK_HOST => Incident::MemLeak,
                    h if h.starts_with(OFFLINE_SITE_PREFIX) => Incident::SiteOffline,
                    _ => Incident::None,
                };
                SimDevice {
                    id: r.id,
                    rng: Rng::new(hash64(&[r.hostname.as_bytes(), b"live"])),
                    disk_free: r.disk_free.unwrap_or(profile.disk_base),
                    hostname: r.hostname,
                    os: r.os,
                    profile,
                    incident,
                    mem_leak: 0.0,
                    uptime: r.uptime_seconds,
                    last_checkin: now,
                    pending: by_device.remove(&r.id).unwrap_or_default(),
                    jobs: Vec::new(),
                    next_due: now + tick * (i % slots) as u32,
                }
            })
            .collect();
        Ok(Self { devices, started: now, checkin: Duration::from_secs(state.config.checkin_seconds) })
    }

    /// One simulator tick: every due device checks in through the ingest service.
    pub async fn tick(&mut self, state: &AppState) {
        let now = Instant::now();
        let phase = self.started.elapsed().as_secs() % CYCLE_SECS;
        let cpu_peg = (60..480).contains(&phase);
        let site_down = (600..840).contains(&phase);
        let nudges = state.take_nudges();
        let mut batch = Vec::new();
        for (i, d) in self.devices.iter_mut().enumerate() {
            if nudges.contains(&d.id) {
                d.next_due = d.next_due.min(now);
            }
            if d.next_due > now {
                continue;
            }
            if d.incident == Incident::SiteOffline && site_down {
                d.next_due = now + self.checkin;
                continue;
            }
            batch.push((i, d.id, d.build(now, cpu_peg)));
        }
        let sem = Arc::new(Semaphore::new(CONCURRENCY));
        let mut set = JoinSet::new();
        for (i, id, built) in batch {
            let Ok(permit) = sem.clone().acquire_owned().await else { break };
            let st = state.clone();
            set.spawn(async move {
                let _permit = permit;
                let res = crate::ingest::checkin(&st, id, built.req).await;
                (i, built.reported, res)
            });
        }
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok((i, reported, Ok(resp))) => {
                    if let Some(d) = self.devices.get_mut(i) {
                        d.apply(resp, &reported, now);
                    }
                }
                Ok((i, _, Err(e))) => {
                    tracing::warn!(error = ?e, "simulated check-in failed");
                    if let Some(d) = self.devices.get_mut(i) {
                        d.next_due = now + self.checkin;
                    }
                }
                Err(e) => tracing::warn!(error = %e, "simulator task panicked"),
            }
        }
    }
}

pub async fn run(state: AppState) {
    let mut sim = loop {
        match Simulator::load(&state).await {
            Ok(s) => break s,
            Err(e) => {
                tracing::warn!(error = ?e, "simulator could not load devices; retrying");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    };
    tracing::info!(devices = sim.devices.len(), "simulator started");
    let mut interval = tokio::time::interval(Duration::from_secs(state.config.tick_seconds));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        interval.tick().await;
        sim.tick(&state).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_are_deterministic() {
        let id = Uuid::from_u128(42);
        let a =
            script_outcome(id, "HD-OP-01", Os::Windows, Language::Powershell, "Get-ChildItem $env:TEMP | Remove-Item");
        let b =
            script_outcome(id, "HD-OP-01", Os::Windows, Language::Powershell, "Get-ChildItem $env:TEMP | Remove-Item");
        assert_eq!((a.exit_code, a.stdout.clone()), (b.exit_code, b.stdout));
        assert!(a.stdout.contains("Removed"));
        let wrong = script_outcome(id, "nw-db-01", Os::Linux, Language::Powershell, "Get-Service");
        assert_eq!(wrong.exit_code, 127);
        assert_eq!(patch_outcome(id, "KB1", Os::Windows), patch_outcome(id, "KB1", Os::Windows));
    }

    #[test]
    fn rng_is_stable_and_bounded() {
        let mut r = Rng::new(7);
        let mut r2 = Rng::new(7);
        for _ in 0..1000 {
            let v = r.unit();
            assert!((0.0..1.0).contains(&v));
            assert_eq!(v, r2.unit());
        }
    }
}

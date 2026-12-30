//! The fictional world: Ines Duarte, her contacts, and everything they did, as abstract events.
//! Renderers (`render_*`) turn this into Facebook / Instagram / WhatsApp files.
//!
//! All randomness is integer-only (no ln/exp), so native and wasm produce identical bytes.
//! Planted patterns (handoff/arch/model.md) are marked `PLANT:`.

use tells_core::time::{TzTable, days_from_civil};

use crate::phrases;

pub type R = rand_chacha::ChaCha8Rng;

pub fn below(r: &mut R, n: u64) -> u64 {
    use rand_core::Rng;
    if n == 0 { 0 } else { r.next_u64() % n }
}

pub fn range(r: &mut R, lo: u64, hi: u64) -> u64 {
    lo + below(r, hi - lo + 1)
}

pub fn chance(r: &mut R, permille: u64) -> bool {
    below(r, 1000) < permille
}

pub fn pick<'a, T>(r: &mut R, xs: &'a [T]) -> &'a T {
    &xs[below(r, xs.len() as u64) as usize]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ch {
    Messenger,
    E2ee,
    Instagram,
    Whatsapp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Photo,
    Sticker,
    Unsent,
    Call,
    Link,
    Edited,
}

#[derive(Debug, Clone)]
pub struct Ev {
    /// Lisbon wall-clock seconds since the epoch (WhatsApp writes these).
    pub local_s: i64,
    /// UTC milliseconds.
    pub ts: i64,
    pub thread: usize,
    /// index into `World::people`; 0 = Ines
    pub sender: usize,
    pub text: String,
    pub kind: Kind,
    pub reaction: bool,
}

#[derive(Debug, Clone)]
pub struct Person {
    pub name: &'static str,
    pub ig: &'static str,
}

#[derive(Debug, Clone)]
pub struct Thread {
    pub ch: Ch,
    pub title: &'static str,
    pub members: Vec<usize>,
    pub group: bool,
    /// Facebook folder: inbox, archived_threads, e2ee_cutover, message_requests, filtered_threads
    pub folder: &'static str,
    /// "<slug>_<digits>" thread folder (FB/IG), "<name>_<n>" (e2ee)
    pub dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActKind {
    FbPost,
    FbComment,
    FbLike,
    FbReaction,
    IgLike,
    IgComment,
    IgPost,
    IgStoryLike,
    IgFollow,
    IgFollower,
    IgPostView,
    IgVideoView,
    IgAdView,
    Friend,
}

#[derive(Debug, Clone)]
pub struct Act {
    pub ts: i64,
    pub kind: ActKind,
    /// page / account / person the action is about
    pub target: String,
}

pub struct World {
    pub people: Vec<Person>,
    pub threads: Vec<Thread>,
    pub msgs: Vec<Ev>,
    pub acts: Vec<Act>,
    tz: TzTable,
}

pub const OWNER: &str = "Ines Duarte";
pub const OWNER_IG: &str = "ines.duarte";
/// Export date of the current exports (2026-12-01 00:00 UTC).
pub const EXPORT_DAY: (i32, u8, u8) = (2026, 12, 1);
/// Jo's WhatsApp export ends here (PLANT: trap).
pub const JO_END: (i32, u8, u8) = (2022, 9, 14);

/// Cast. Index 0 is Ines. Names are invented; Δήμητρα gives a non-Latin script.
pub const CAST: &[(&str, &str)] = &[
    (OWNER, OWNER_IG),
    ("Maya Okafor", "maya.okafor"),
    ("Theo Lindqvist", "theo.lindqvist"),
    ("Alex Rivera", "alex.rivera"),
    ("Priya Raman", "priya.raman"),
    ("Sam Kowalski", "sam.kowalski"),
    ("Jo Nakamura", "jo.nakamura"),
    ("Rafa Moreno", "rafa.moreno"),
    ("Zoë Laurent", "zoe.laurent"),
    ("Søren Dahl", "soren.dahl"),
    ("Joaquín Herrera", "joaquin.herrera"),
    ("Δήμητρα Παπαδοπούλου", "dimitra.p"),
    ("Ana Ribeiro", "ana.ribeiro"),
    ("Lena Fischer", "lena.fischer"),
    ("Tomás Ferreira", "tomas.ferreira"),
    ("Nadia Haddad", "nadia.haddad"),
    ("Kofi Mensah", "kofi.mensah"),
    ("Mei Tanaka", "mei.tanaka"),
    ("Lucas Silva", "lucas.silva"),
    ("Beatriz Lopes", "beatriz.lopes"),
    ("Omar Farouk", "omar.farouk"),
    ("Hana Novak", "hana.novak"),
    ("Mateus Rocha", "mateus.rocha"),
    ("Clara Nunes", "clara.nunes"),
    ("Felix Wagner", "felix.wagner"),
    ("Yuki Sato", "yuki.sato"),
    ("Ruth Adeyemi", "ruth.adeyemi"),
];
pub const MAYA: usize = 1;
pub const THEO: usize = 2;
pub const ALEX: usize = 3;
pub const PRIYA: usize = 4;
pub const SAM: usize = 5;
pub const JO: usize = 6;
pub const RAFA: usize = 7;
pub const ZOE: usize = 8;
pub const SOREN: usize = 9;
pub const JOAQUIN: usize = 10;
pub const DIMITRA: usize = 11;
pub const ANA: usize = 12;
pub const LENA: usize = 13;
pub const TOMAS: usize = 14;
/// Unsaved number in the WhatsApp group (fictional, reserved-looking range).
pub const UNSAVED_NUMBER: &str = "+351 900 000 017";

pub const RUNNING_PAGES: &[&str] = &["Lisbon Trail Runners", "Marathon Training Circle", "Tejo 5K Crew"];
pub const CERAMICS_PAGES: &[&str] = &["Clay and Kiln Studio", "Pottery Wheel Collective", "Glaze Lab Ceramics"];
pub const MISC_PAGES: &[&str] = &["Lisbon Book Circle", "Coastal Photo Walks", "Sunday Market Example", "Home Cooking Notes"];
pub const RUNNING_IG: &[&str] = &["trail.running.lisbon", "marathon.runner.diary", "tejo.5k.crew"];
pub const CERAMICS_IG: &[&str] = &["clay.kiln.studio", "pottery.wheel.collective", "glaze.lab.ceramics"];
pub const MISC_IG: &[&str] = &["book.circle.lx", "coastal.photo.walks", "home.cooking.notes", "jazz.nights.example"];
/// Meta's guesses: Running is listed, Ceramics is not (PLANT: stale + unlisted).
pub const FB_INTERESTS: &[&str] = &["Running", "Marathons", "Trail running", "Coffee", "Travel", "Photography", "Books"];
pub const IG_INTERESTS: &[&str] = &["Running", "Travel", "Cooking", "Photography", "Jazz"];
pub const ADVERTISERS: &[&str] = &[
    "Example Outdoor Co.",
    "Northwind Running Gear",
    "Fictional Travel Agency",
    "Sample Coffee Roasters",
    "Placeholder Books Ltd",
    "Demo Fitness Studio",
];

fn days_in_month(y: i32, m: u8) -> i64 {
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    next - days_from_civil(y, m, 1)
}

/// Months 2019-01 .. 2026-11 inclusive.
pub fn months() -> impl Iterator<Item = (i32, u8)> {
    (2019..=2026).flat_map(|y| (1..=12u8).map(move |m| (y, m))).filter(|&(y, m)| (y, m) <= (2026, 11))
}

/// PLANT: late night. Share of owner activity starting in [23:00, 05:00): ~12%, Jan–Mar 2022 ~30%.
pub fn late_permille(y: i32, m: u8) -> u64 {
    if y == 2022 && m <= 3 { 320 } else { 110 }
}

/// Local hour for an owner-driven event in month (y, m).
pub fn hour(r: &mut R, y: i32, m: u8) -> i64 {
    if chance(r, late_permille(y, m)) {
        *pick(r, &[23, 23, 23, 0, 0, 0, 1, 1, 2, 3])
    } else {
        // 07..22 with an evening bump
        *pick(r, &[7, 8, 9, 10, 11, 12, 13, 13, 14, 15, 16, 17, 18, 18, 19, 19, 20, 20, 21, 21, 22])
    }
}

impl World {
    pub fn local_to_ms(&self, local_s: i64) -> i64 {
        self.tz.local_to_utc(local_s) * 1000
    }

    fn thread(&mut self, r: &mut R, ch: Ch, title: &'static str, members: Vec<usize>, group: bool, folder: &'static str) -> usize {
        let slug: String = title.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
        let slug = if slug.is_empty() { "facebookuser".to_owned() } else { slug };
        let dir = match ch {
            Ch::E2ee => format!("{title}_{}", range(r, 2, 9)),
            _ => format!("{slug}_{}", range(r, 1_000_000_000, 9_999_999_999)),
        };
        self.threads.push(Thread { ch, title, members, group, folder, dir });
        self.threads.len() - 1
    }

    /// One conversation: runs alternate between speakers; `reply_s[i]` is the median delay
    /// for member i to answer. Returns the local end time.
    #[allow(clippy::too_many_arguments)]
    fn conversation(
        &mut self,
        r: &mut R,
        thread: usize,
        start: i64,
        initiator: usize,
        others: &[usize],
        reply_med: &dyn Fn(usize) -> i64,
        runs: (u64, u64),
    ) -> i64 {
        let mut t = start;
        let mut who = initiator;
        let n_runs = range(r, runs.0, runs.1);
        for run in 0..n_runs {
            if run > 0 {
                let next = if others.len() == 1 {
                    if who == 0 { others[0] } else { 0 }
                } else {
                    let mut n = *pick(r, others);
                    if n == who {
                        n = 0;
                    }
                    n
                };
                // integer-only spread: uniform in [0.5, 1.5] x median, capped below 5 h
                let med = reply_med(next);
                t += (med * (50 + below(r, 101) as i64) / 100).clamp(20, 5 * 3600);
                who = next;
            }
            let k = 1 + below(r, 3);
            for i in 0..k {
                if i > 0 {
                    t += range(r, 5, 50) as i64;
                }
                let ev = self.event(r, thread, who, t);
                self.msgs.push(ev);
            }
        }
        t
    }

    fn event(&self, r: &mut R, thread: usize, sender: usize, local_s: i64) -> Ev {
        let ch = self.threads[thread].ch;
        let y = tells_core::time::civil_from_days(local_s.div_euclid(86_400)).0;
        let roll = below(r, 1000);
        let kind = match roll {
            0..=39 => Kind::Photo,
            40..=49 => Kind::Sticker,
            50..=54 => Kind::Unsent,
            55..=59 if ch != Ch::Whatsapp => Kind::Call,
            60..=74 => Kind::Link,
            75..=84 if ch == Ch::Whatsapp => Kind::Edited,
            _ => Kind::Text,
        };
        let text = match kind {
            Kind::Text | Kind::Edited => phrases::line(r, sender == 0, y),
            Kind::Link => format!("https://example.com/{}", phrases::slug(r)),
            _ => String::new(),
        };
        Ev { local_s, ts: self.local_to_ms(local_s), thread, sender, text, kind, reaction: chance(r, 60) }
    }

    /// Conversation starts for a thread: `per_month(y, m)` conversations per month, at
    /// owner-driven hours, spaced at least 7 h apart (so each one is a new conversation).
    #[allow(clippy::too_many_arguments)]
    fn relationship(
        &mut self,
        r: &mut R,
        thread: usize,
        others: &[usize],
        per_month: &dyn Fn(i32, u8) -> u64,
        init_permille: u64,
        reply_med: &dyn Fn(usize) -> i64,
        runs: (u64, u64),
        until: Option<i64>,
    ) {
        let mut starts = Vec::new();
        for (y, m) in months() {
            let n = per_month(y, m);
            let dim = days_in_month(y, m);
            for _ in 0..n {
                let day = days_from_civil(y, m, 1) + below(r, dim as u64) as i64;
                let s = day * 86_400 + hour(r, y, m) * 3600 + below(r, 60) as i64 * 60 + below(r, 60) as i64;
                starts.push(s);
            }
        }
        starts.sort_unstable();
        let mut prev_end = i64::MIN / 2;
        for s in starts {
            let s = s.max(prev_end + 7 * 3600 + below(r, 3600) as i64);
            if until.is_some_and(|u| s >= u) {
                break;
            }
            let initiator = if chance(r, init_permille) { 0 } else { *pick(r, others) };
            prev_end = self.conversation(r, thread, s, initiator, others, reply_med, runs);
        }
        if let Some(u) = until {
            let cut = u;
            self.msgs.retain(|e| e.thread != thread || e.local_s < cut);
        }
    }

    fn act(&mut self, r: &mut R, y: i32, m: u8, kind: ActKind, target: &str) {
        let day = days_from_civil(y, m, 1) + below(r, days_in_month(y, m) as u64) as i64;
        let s = day * 86_400 + hour(r, y, m) * 3600 + below(r, 3600) as i64;
        let ts = self.local_to_ms(s);
        self.acts.push(Act { ts, kind, target: target.to_owned() });
    }
}

fn local(y: i32, m: u8, d: u8) -> i64 {
    days_from_civil(y, m, d) * 86_400
}

/// Build the whole world from the fixed seed.
pub fn build() -> World {
    let mut r = crate::rng();
    let r = &mut r;
    let people = CAST.iter().map(|&(name, ig)| Person { name, ig }).collect();
    let mut w = World { people, threads: Vec::new(), msgs: Vec::new(), acts: Vec::new(), tz: crate::ines_tz() };
    let ym = |y: i32, m: u8| y * 12 + i32::from(m);

    // PLANT: Maya — Ines starts ~70% of conversations (Messenger), balanced replies.
    let t = w.thread(r, Ch::Messenger, "Maya Okafor", vec![0, MAYA], false, "inbox");
    w.relationship(r, t, &[MAYA], &|_, _| 4, 700, &|_| 8 * 60, (3, 6), None);
    // Maya on Instagram too (separate identity; a match suggestion only).
    let t = w.thread(r, Ch::Instagram, "Maya Okafor", vec![0, MAYA], false, "inbox");
    w.relationship(r, t, &[MAYA], &|_, m| u64::from(m % 4 == 0), 500, &|_| 10 * 60, (2, 4), None);

    // PLANT: Theo — Ines replies in ~4 min, Theo in ~45 min (Instagram DMs).
    let t = w.thread(r, Ch::Instagram, "Theo Lindqvist", vec![0, THEO], false, "inbox");
    w.relationship(r, t, &[THEO], &|_, _| 2, 500, &|who| if who == 0 { 240 } else { 45 * 60 }, (5, 7), None);

    // PLANT: Alex — Messenger to 2022-12, encrypted Messenger 2023-01..06, WhatsApp from 2023-07.
    let tm = w.thread(r, Ch::Messenger, "Alex Rivera", vec![0, ALEX], false, "inbox");
    let te = w.thread(r, Ch::E2ee, "Alex Rivera", vec![0, ALEX], false, "inbox");
    let tw = w.thread(r, Ch::Whatsapp, "Alex Rivera", vec![0, ALEX], false, "inbox");
    w.relationship(r, tm, &[ALEX], &|y, _| if y <= 2022 { 5 } else { 0 }, 500, &|_| 6 * 60, (3, 6), None);
    w.relationship(r, te, &[ALEX], &|y, m| if y == 2023 && m <= 6 { 5 } else { 0 }, 500, &|_| 6 * 60, (3, 6), None);
    w.relationship(r, tw, &[ALEX], &|y, m| if ym(y, m) >= ym(2023, 7) { 5 } else { 0 }, 500, &|_| 6 * 60, (3, 6), None);

    // PLANT: Priya — fades from 2023-06 to nothing by 2024-03; Facebook still covers to 2026-11.
    let t = w.thread(r, Ch::Messenger, "Priya Raman", vec![0, PRIYA], false, "inbox");
    let priya = |y: i32, m: u8| -> u64 {
        match (y, m) {
            (..=2022, _) | (2023, 1..=5) => 4,
            (2023, 6 | 7) => 3,
            (2023, 8) => 2,
            (2023, 9 | 10) => 1,
            (2023, 12) | (2024, 2) => 1,
            _ => 0,
        }
    };
    w.relationship(r, t, &[PRIYA], &priya, 500, &|_| 9 * 60, (3, 6), None);

    // PLANT: Sam — CONTROL: balanced, steady ~30/month, ~13–14 min replies both ways.
    let t = w.thread(r, Ch::Messenger, "Sam Kowalski", vec![0, SAM], false, "inbox");
    w.relationship(r, t, &[SAM], &|_, _| 3, 500, &|_| 810, (4, 6), None);

    // PLANT: Jo — TRAP: steady on WhatsApp (iPhone) until the export ends 2022-09-14.
    let t = w.thread(r, Ch::Whatsapp, "Jo Nakamura", vec![0, JO], false, "inbox");
    let jo_end = local(JO_END.0, JO_END.1, JO_END.2) + 20 * 3600;
    w.relationship(r, t, &[JO], &|y, _| if y <= 2022 { 3 } else { 0 }, 500, &|_| 7 * 60, (3, 6), Some(jo_end));
    // the export's last day still has a chat: the export ends, the friendship doesn't
    let last = local(JO_END.0, JO_END.1, JO_END.2) + 9 * 3600;
    w.conversation(r, t, last, JO, &[JO], &|_| 7 * 60, (3, 4));

    // Rafa — quiet 2022..2025-03, back from 2025-04 (optional return pattern).
    let t = w.thread(r, Ch::Messenger, "Rafa Moreno", vec![0, RAFA], false, "inbox");
    w.relationship(
        r,
        t,
        &[RAFA],
        &|y, m| if y <= 2021 || ym(y, m) >= ym(2025, 4) { 2 } else { 0 },
        500,
        &|_| 10 * 60,
        (3, 5),
        None,
    );

    // Background: low volume (< 30 conversations each, < 10 messages/month), steady.
    let bg: &[(usize, Ch, &str)] = &[
        (ZOE, Ch::Messenger, "e2ee_cutover"),
        (ZOE, Ch::E2ee, "inbox"),
        (SOREN, Ch::Messenger, "inbox"),
        (JOAQUIN, Ch::Whatsapp, "inbox"),
        (DIMITRA, Ch::Messenger, "inbox"),
        (13, Ch::Messenger, "archived_threads"),
        (14, Ch::Instagram, "inbox"),
        (15, Ch::Messenger, "inbox"),
        (16, Ch::Instagram, "inbox"),
        (17, Ch::Messenger, "inbox"),
        (18, Ch::Instagram, "inbox"),
        (19, Ch::Messenger, "inbox"),
        (20, Ch::Messenger, "inbox"),
        (21, Ch::Instagram, "inbox"),
        (22, Ch::Messenger, "inbox"),
        (23, Ch::Instagram, "inbox"),
        (24, Ch::Messenger, "inbox"),
        (25, Ch::Messenger, "inbox"),
        (26, Ch::Instagram, "inbox"),
    ];
    for (i, &(p, ch, folder)) in bg.iter().enumerate() {
        let title = CAST[p].0;
        let t = w.thread(r, ch, title, vec![0, p], false, folder);
        let phase = i as i32 % 4;
        let span = |y: i32, m: u8| match (ch, y, m) {
            (Ch::E2ee, y, _) if y < 2024 => 0,
            _ => u64::from((ym(y, m) + phase) % 4 == 0),
        };
        w.relationship(r, t, &[p], &span, 500, &|_| 15 * 60, (2, 4), None);
    }
    // Ana — WhatsApp, dates chosen so day/month order can't be inferred (both orders ascend).
    let t = w.thread(r, Ch::Whatsapp, "Ana Ribeiro", vec![0, ANA], false, "inbox");
    for (y, m, d) in [(2021, 1, 2), (2021, 2, 3), (2021, 3, 4), (2021, 4, 5), (2021, 5, 6), (2021, 6, 7), (2021, 7, 8), (2021, 8, 9),
        (2021, 9, 10), (2021, 10, 11), (2021, 11, 12), (2022, 1, 1), (2022, 2, 2), (2022, 3, 3), (2022, 4, 5), (2022, 6, 7), (2022, 11, 12)]
    {
        // mid-morning, so no conversation crosses midnight into a day > 12
        let s = local(y, m, d) + 10 * 3600 + below(r, 1800) as i64;
        let initiator = if chance(r, 500) { 0 } else { ANA };
        w.conversation(r, t, s, initiator, &[ANA], &|_| 3 * 60, (2, 4));
    }
    // Message requests and filtered threads: skipped and counted, never read.
    for (folder, p) in [("message_requests", 25), ("message_requests", 26), ("filtered_threads", 24)] {
        let t = w.thread(r, Ch::Messenger, CAST[p].0, vec![0, p], false, folder);
        let s = local(2024, 5, 3) + 12 * 3600;
        w.conversation(r, t, s, p, &[p], &|_| 600, (1, 2));
    }

    // Groups (never feed per-person metrics).
    let t = w.thread(r, Ch::Messenger, "Flat 3B", vec![0, SOREN, LENA, TOMAS], true, "inbox");
    w.relationship(r, t, &[SOREN, LENA, TOMAS], &|_, _| 2, 400, &|_| 20 * 60, (3, 7), None);
    let t = w.thread(r, Ch::Whatsapp, "Saturday Long Run", vec![0, SOREN, ZOE, DIMITRA, usize::MAX], true, "inbox");
    w.relationship(r, t, &[SOREN, ZOE, DIMITRA, usize::MAX], &|y, _| if y >= 2023 { 3 } else { 0 }, 300, &|_| 30 * 60, (3, 6), None);

    // ---------- non-message activity ----------
    let friends = [MAYA, ALEX, PRIYA, SAM, RAFA, ZOE, SOREN, DIMITRA, LENA, TOMAS];
    for (y, m) in months() {
        let running_era = ym(y, m) < ym(2025, 2); // PLANT: running → ceramics in Feb 2025
        for _ in 0..3 {
            w.act(r, y, m, ActKind::FbPost, "");
        }
        for _ in 0..5 {
            let f = CAST[*pick(r, &friends)].0;
            w.act(r, y, m, ActKind::FbComment, f);
        }
        for i in 0..16 {
            let page = if i % 2 == 0 {
                *pick(r, if running_era { RUNNING_PAGES } else { CERAMICS_PAGES })
            } else {
                *pick(r, MISC_PAGES)
            };
            let kind = if i % 5 == 4 { ActKind::FbReaction } else { ActKind::FbLike };
            w.act(r, y, m, kind, page);
        }
        for i in 0..10 {
            let acct = if i % 2 == 0 {
                *pick(r, if running_era { RUNNING_IG } else { CERAMICS_IG })
            } else {
                *pick(r, MISC_IG)
            };
            w.act(r, y, m, ActKind::IgLike, acct);
        }
        for _ in 0..2 {
            let acct = CAST[*pick(r, &friends)].1;
            w.act(r, y, m, ActKind::IgComment, acct);
        }
        w.act(r, y, m, ActKind::IgPost, "");
        for _ in 0..3 {
            let acct = CAST[*pick(r, &friends)].1;
            w.act(r, y, m, ActKind::IgStoryLike, acct);
        }
    }
    // Follows: running accounts early, ceramics in 2025; friends throughout.
    for (i, a) in RUNNING_IG.iter().enumerate() {
        w.act(r, 2019, 2 + i as u8, ActKind::IgFollow, a);
    }
    for (i, a) in CERAMICS_IG.iter().enumerate() {
        w.act(r, 2025, 2 + i as u8, ActKind::IgFollow, a);
    }
    for (i, a) in MISC_IG.iter().enumerate() {
        w.act(r, 2020, 1 + i as u8, ActKind::IgFollow, a);
    }
    for (i, &(_, ig)) in CAST.iter().enumerate().skip(1) {
        let y = 2019 + (i as i32 % 6);
        w.act(r, y, 1 + (i % 12) as u8, ActKind::IgFollow, ig);
        w.act(r, y, 1 + ((i + 3) % 12) as u8, ActKind::IgFollower, ig);
        w.act(r, y, 1 + ((i + 5) % 12) as u8, ActKind::Friend, CAST[i].0);
    }
    // Views: Instagram keeps only the last ~90 days (2026-09-02 .. 2026-11-30).
    let start = days_from_civil(2026, 9, 2);
    for d in 0..90 {
        let day = start + d;
        for (kind, n) in [(ActKind::IgPostView, 8), (ActKind::IgVideoView, 5), (ActKind::IgAdView, 3)] {
            for _ in 0..n {
                let s = day * 86_400 + range(r, 7, 23) as i64 * 3600 + below(r, 3600) as i64;
                let target = *pick(r, if kind == ActKind::IgAdView { ADVERTISERS } else { MISC_IG });
                let ts = w.local_to_ms(s);
                w.acts.push(Act { ts, kind, target: target.to_owned() });
            }
        }
    }
    w.msgs.sort_by_key(|e| (e.ts, e.thread, e.sender));
    w.acts.sort_by(|a, b| a.ts.cmp(&b.ts).then((a.kind as u8).cmp(&(b.kind as u8))));
    w
}

/// Display name of a sender (handles the unsaved number in the group).
pub fn sender_name(w: &World, i: usize) -> &str {
    if i == usize::MAX { UNSAVED_NUMBER } else { w.people[i].name }
}

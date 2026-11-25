//! Deterministic match simulator. From a u32 seed: periods, a 1 Hz match script (ball, carrier,
//! dead balls) with the true event list, and 10 Hz positions for any window. Positions are derived
//! from the script knots plus counter-based noise `hash(seed, entity, k)`, so a window never
//! replays the match from kick-off. Integer math only (bit-exact on every platform).

pub const PITCH_W: i32 = 10_500;
pub const PITCH_H: i32 = 6_800;
pub const HZ: i64 = 10;
pub const ENTITIES: usize = 23;
pub const BALL: usize = 22;
/// Longest frames window per request.
pub const MAX_SPAN_MS: i64 = 60_000;

/// SplitMix64 (Steele, Lea, Flood 2014): tiny, fast, good enough for a sim.
#[derive(Debug, Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        SplitMix64(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }
    /// Uniform-ish in [0, n) (n > 0; modulo bias is irrelevant here).
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }
    /// Inclusive range.
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1).max(1) as u64) as i64
    }
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Counter-based hash: the same (seed, a, b) always gives the same value, in any order.
pub fn hash3(seed: u32, a: u64, b: u64) -> u64 {
    mix(mix(mix(u64::from(seed) ^ 0xA076_1D64_78BD_642F) ^ a.wrapping_mul(0xE703_7ED1_A0B4_28DB)) ^ b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Match,
    Drill,
}

impl Variant {
    pub fn parse(s: &str) -> Option<Variant> {
        match s {
            "match" => Some(Variant::Match),
            "drill" => Some(Variant::Drill),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub period: i32,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// Periods from the seed: match = 2 x (45 min + 1-5 min stoppage) with a 1 min break in the
/// footage; drill = one 10 min period.
pub fn periods(seed: u32, variant: Variant) -> Vec<Period> {
    match variant {
        Variant::Drill => vec![Period { period: 1, start_ms: 0, end_ms: 600_000 }],
        Variant::Match => {
            let mut r = SplitMix64::new(u64::from(seed) ^ 0x005E_ED0F_FE11);
            let s1 = r.range(1, 4) * 60_000;
            let s2 = r.range(1, 5) * 60_000;
            let p1 = 2_700_000 + s1;
            let p2s = p1 + 60_000;
            vec![Period { period: 1, start_ms: 0, end_ms: p1 }, Period { period: 2, start_ms: p2s, end_ms: p2s + 2_700_000 + s2 }]
        }
    }
}

pub fn duration_ms(seed: u32, variant: Variant) -> i64 {
    periods(seed, variant).last().map_or(0, |p| p.end_ms)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EventKind {
    Shot,
    Goal,
    Corner,
    FreeKick,
    ThrowIn,
    Foul,
    Offside,
    Cross,
    Tackle,
    Save,
}

impl EventKind {
    pub const ALL: [EventKind; 10] = [
        EventKind::Shot,
        EventKind::Goal,
        EventKind::Corner,
        EventKind::FreeKick,
        EventKind::ThrowIn,
        EventKind::Foul,
        EventKind::Offside,
        EventKind::Cross,
        EventKind::Tackle,
        EventKind::Save,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Shot => "shot",
            EventKind::Goal => "goal",
            EventKind::Corner => "corner",
            EventKind::FreeKick => "free_kick",
            EventKind::ThrowIn => "throw_in",
            EventKind::Foul => "foul",
            EventKind::Offside => "offside",
            EventKind::Cross => "cross",
            EventKind::Tackle => "tackle",
            EventKind::Save => "save",
        }
    }
    pub fn parse(s: &str) -> Option<EventKind> {
        EventKind::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotOutcome {
    Goal,
    Saved,
    Blocked,
    OffTarget,
}

/// A true event. `side`: 0 home, 1 away. `y_cm`/`entity`/`outcome` feed demo labels only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrueEvent {
    pub id: i64,
    pub kind: EventKind,
    pub t_ms: i64,
    pub side: u8,
    pub y_cm: i32,
    pub entity: i8,
    pub outcome: Option<ShotOutcome>,
}

impl TrueEvent {
    pub fn side_str(&self) -> &'static str {
        if self.side == 0 {
            "home"
        } else {
            "away"
        }
    }
}

/// One script knot per second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    pub bx: i32,
    pub by: i32,
    /// Ball carrier entity (0-21) or -1 when loose / dead ball.
    pub carrier: i8,
    /// Team shape reference when nobody carries (0 home, 1 away, -1 none).
    pub shape: i8,
    /// +1 when home attacks right.
    pub home_dir: i8,
}

#[derive(Debug, Clone)]
pub struct Script {
    pub seed: u32,
    pub periods: Vec<Period>,
    pub duration_ms: i64,
    pub ticks: Vec<Tick>,
    pub events: Vec<TrueEvent>,
}

// 4-4-2 in "attacking right" coordinates (index = shirt - 1).
const BASE: [(i32, i32); 11] = [
    (500, 3400),
    (2200, 900),
    (2000, 2600),
    (2000, 4200),
    (2200, 5900),
    (4200, 900),
    (3900, 2600),
    (3900, 4200),
    (4200, 5900),
    (5300, 2700),
    (5300, 4100),
];

fn team_of(e: usize) -> i8 {
    if e < 11 {
        0
    } else {
        1
    }
}

fn team_dir(team: i8, home_dir: i8) -> i8 {
    if team == 0 {
        home_dir
    } else {
        -home_dir
    }
}

/// x in team-relative coordinates (0 = own goal line).
fn rel_x(x: i32, dir: i8) -> i32 {
    if dir > 0 {
        x
    } else {
        PITCH_W - x
    }
}

/// Formation position of a player for a ball position and the team in possession (no noise).
pub fn formation_pos(e: usize, bx: i32, by: i32, poss: i8, home_dir: i8) -> (i32, i32) {
    let team = team_of(e);
    let idx = e % 11;
    let dir = team_dir(team, home_dir);
    let (fx, fy) = BASE[idx];
    let ball_ax = rel_x(bx, dir);
    let (k, push) = if idx == 0 {
        (12, 0)
    } else if poss == team {
        (55, 800)
    } else if poss == -1 {
        (50, 0)
    } else {
        (50, -600)
    };
    let mut ax = fx + (ball_ax - PITCH_W / 2) * k / 100 + push;
    ax = if idx == 0 { ax.clamp(150, 1900) } else { ax.clamp(400, PITCH_W - 400) };
    let ay = (fy + (by - fy) * 25 / 100).clamp(200, PITCH_H - 200);
    (rel_x(ax, dir), ay)
}

struct Gen {
    rng: SplitMix64,
    events: Vec<TrueEvent>,
    bx: i32,
    by: i32,
    carrier: i8,
    home_dir: i8,
    dead_until: i64,
    restart: Option<(Option<EventKind>, i8)>,
}

impl Gen {
    fn ms(&mut self, s: i64) -> i64 {
        s * 1000 + self.rng.below(1000) as i64
    }

    fn emit(&mut self, kind: EventKind, t_ms: i64, side: i8, entity: i8, outcome: Option<ShotOutcome>) {
        let id = self.events.len() as i64 + 1;
        self.events.push(TrueEvent { id, kind, t_ms, side: side.max(0) as u8, y_cm: self.by, entity, outcome });
    }

    fn team(&self) -> i8 {
        if self.carrier < 0 {
            -1
        } else {
            team_of(self.carrier as usize)
        }
    }

    /// Nearest outfield player of `team` to the ball (formation positions).
    fn nearest(&self, team: i8, poss: i8) -> i8 {
        let off = if team == 0 { 0 } else { 11 };
        let mut best = (i64::MAX, off + 1);
        for idx in 1..11 {
            let e = off + idx;
            let (x, y) = formation_pos(e, self.bx, self.by, poss, self.home_dir);
            let d = i64::from(x - self.bx).pow(2) + i64::from(y - self.by).pow(2);
            if d < best.0 {
                best = (d, e);
            }
        }
        best.1 as i8
    }

    fn dead(&mut self, s: i64, lo: i64, hi: i64, restart: Option<EventKind>, team: i8) {
        self.dead_until = s + self.rng.range(lo, hi);
        self.restart = Some((restart, team));
        self.carrier = -1;
    }

    fn kickoff(&mut self, team: i8) {
        self.bx = PITCH_W / 2;
        self.by = PITCH_H / 2;
        self.carrier = if team == 0 { 9 } else { 20 };
    }

    fn step(&mut self, s: i64) {
        let team = self.team();
        if team < 0 {
            return;
        }
        let other = 1 - team;
        let dir = team_dir(team, self.home_dir);
        let ax = rel_x(self.bx, dir);
        let wide = self.by < 1300 || self.by > PITCH_H - 1300;
        let r = self.rng.below(1000) as i64;
        let shot_p = if ax > 8800 { 150 } else if ax > 7800 { 70 } else { 0 };
        let cross_p = if wide && ax > 6200 { 200 } else { 0 };
        let offside_p = if ax > 6500 { 5 } else { 0 };
        let throw_p = if self.by < 700 || self.by > PITCH_H - 700 { 110 } else { 7 };
        let mut acc = 0;
        let mut hit = |p: i64| {
            acc += p;
            r < acc
        };
        if hit(shot_p) {
            let t = self.ms(s);
            let shooter = self.carrier;
            let o = self.rng.below(100);
            let outcome = match o {
                0..=10 => ShotOutcome::Goal,
                11..=37 => ShotOutcome::Saved,
                38..=56 => ShotOutcome::Blocked,
                _ => ShotOutcome::OffTarget,
            };
            self.emit(EventKind::Shot, t, team, shooter, Some(outcome));
            let gk = if other == 0 { 0 } else { 11 };
            match outcome {
                ShotOutcome::Goal => {
                    let tg = t + self.rng.range(400, 1200);
                    self.emit(EventKind::Goal, tg, team, shooter, None);
                    self.dead(s, 35, 60, None, other);
                    self.bx = PITCH_W / 2;
                    self.by = PITCH_H / 2;
                }
                ShotOutcome::Saved => {
                    let ts = t + self.rng.range(200, 700);
                    self.emit(EventKind::Save, ts, other, gk, None);
                    if self.rng.below(100) < 35 {
                        self.dead(s, 6, 12, Some(EventKind::Corner), team);
                    } else {
                        self.carrier = gk;
                    }
                }
                ShotOutcome::Blocked => {
                    if self.rng.below(100) < 50 {
                        self.dead(s, 6, 12, Some(EventKind::Corner), team);
                    } else {
                        self.carrier = self.nearest(other, other);
                    }
                }
                ShotOutcome::OffTarget => {
                    self.dead(s, 8, 14, None, other);
                    self.bx = rel_x(550, team_dir(other, self.home_dir));
                    self.by = PITCH_H / 2;
                }
            }
            return;
        }
        if hit(cross_p) {
            let t = self.ms(s);
            let c = self.carrier;
            self.emit(EventKind::Cross, t, team, c, None);
            self.bx = rel_x(9300 + self.rng.range(-500, 400) as i32, dir);
            self.by = PITCH_H / 2 + self.rng.range(-900, 900) as i32;
            match self.rng.below(100) {
                0..=39 => self.carrier = if team == 0 { 9 } else { 20 },
                40..=74 => self.carrier = self.nearest(other, other),
                _ => self.dead(s, 6, 11, Some(EventKind::Corner), team),
            }
            return;
        }
        if hit(12) {
            let t = self.ms(s);
            let tackler = self.nearest(other, team);
            self.emit(EventKind::Tackle, t, other, tackler, None);
            self.carrier = tackler;
            return;
        }
        if hit(14) {
            self.carrier = self.nearest(other, team);
            return;
        }
        if hit(5) {
            let t = self.ms(s);
            let fouler = self.nearest(other, team);
            self.emit(EventKind::Foul, t, other, fouler, None);
            self.dead(s, 6, 14, Some(EventKind::FreeKick), team);
            return;
        }
        if hit(offside_p) {
            let t = self.ms(s);
            let c = self.carrier;
            self.emit(EventKind::Offside, t, team, c, None);
            self.dead(s, 6, 10, None, other);
            return;
        }
        if hit(throw_p) {
            self.by = if self.by < PITCH_H / 2 { 0 } else { PITCH_H };
            self.dead(s, 4, 9, Some(EventKind::ThrowIn), other);
            return;
        }
        if hit(320) {
            // Pass: pick the more forward of two random teammates most of the time.
            let off = if team == 0 { 0 } else { 11 };
            let cur = self.carrier as usize;
            let mut pick = || loop {
                let e = off + 1 + self.rng.below(10) as usize;
                if e != cur {
                    break e;
                }
            };
            let (a, b) = (pick(), pick());
            let fa = rel_x(formation_pos(a, self.bx, self.by, team, self.home_dir).0, dir);
            let fb = rel_x(formation_pos(b, self.bx, self.by, team, self.home_dir).0, dir);
            let fwd = if fa >= fb { a } else { b };
            let back = if fa >= fb { b } else { a };
            let to = if self.rng.below(100) < 70 { fwd } else { back };
            let (x, y) = formation_pos(to, self.bx, self.by, team, self.home_dir);
            self.bx = x;
            self.by = y;
            self.carrier = to as i8;
            return;
        }
        // Dribble.
        let nx = (ax + self.rng.range(200, 600) as i32).min(PITCH_W - 300);
        self.bx = rel_x(nx, dir);
        self.by = (self.by + self.rng.range(-300, 300) as i32).clamp(150, PITCH_H - 150);
    }

    fn restart_now(&mut self, s: i64) {
        let Some((kind, team)) = self.restart.take() else { return };
        let dir = team_dir(team, self.home_dir);
        match kind {
            Some(EventKind::Corner) => {
                self.bx = rel_x(PITCH_W - 50, dir);
                self.by = if self.by < PITCH_H / 2 { 50 } else { PITCH_H - 50 };
                self.carrier = if team == 0 { 6 } else { 17 };
            }
            Some(EventKind::ThrowIn) => {
                self.by = if self.by < PITCH_H / 2 { 50 } else { PITCH_H - 50 };
                self.carrier = self.nearest(team, team);
            }
            None if self.bx == PITCH_W / 2 && self.by == PITCH_H / 2 => self.carrier = if team == 0 { 9 } else { 20 },
            None if rel_x(self.bx, dir) < 1200 => self.carrier = if team == 0 { 0 } else { 11 },
            _ => self.carrier = self.nearest(team, team),
        }
        if let Some(k) = kind {
            let t = self.ms(s);
            let c = self.carrier;
            self.emit(k, t, team, c, None);
        }
    }
}

/// Generate the full script (~5.6k knots for a match; a few ms).
pub fn generate(seed: u32, variant: Variant) -> Script {
    let periods = periods(seed, variant);
    let duration = periods.last().map_or(0, |p| p.end_ms);
    let n = (duration / 1000) as usize;
    let mut g = Gen {
        rng: SplitMix64::new(u64::from(seed).wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x51_4D),
        events: Vec::new(),
        bx: PITCH_W / 2,
        by: PITCH_H / 2,
        carrier: -1,
        home_dir: 1,
        dead_until: 0,
        restart: None,
    };
    let mut ticks = Vec::with_capacity(n + 1);
    let mut cur: Option<usize> = None;
    for s in 0..=n as i64 {
        let t = s * 1000;
        let pi = periods.iter().position(|p| t >= p.start_ms && t < p.end_ms);
        if pi != cur {
            cur = pi;
            g.restart = None;
            g.dead_until = 0;
            match pi {
                Some(i) => {
                    let p = periods[i];
                    g.home_dir = if p.period % 2 == 1 { 1 } else { -1 };
                    g.kickoff(if p.period % 2 == 1 { 0 } else { 1 });
                }
                None => {
                    g.bx = PITCH_W / 2;
                    g.by = PITCH_H / 2;
                    g.carrier = -1;
                }
            }
        } else if pi.is_some() {
            if s >= g.dead_until && g.restart.is_some() {
                g.restart_now(s);
            } else if g.restart.is_none() {
                g.step(s);
            }
        }
        let shape = match g.restart {
            Some((_, team)) => team,
            None => g.team(),
        };
        ticks.push(Tick { bx: g.bx, by: g.by.clamp(0, PITCH_H), carrier: g.carrier, shape, home_dir: g.home_dir });
    }
    // Events past the end of their period (late sub-second offsets) are pulled back inside.
    let mut events = g.events;
    for e in &mut events {
        if let Some(p) = periods.iter().find(|p| e.t_ms >= p.start_ms && e.t_ms < p.end_ms + 2000) {
            e.t_ms = e.t_ms.min(p.end_ms - 1);
        }
    }
    events.sort_by_key(|e| (e.t_ms, e.id));
    for (i, e) in events.iter_mut().enumerate() {
        e.id = i as i64 + 1;
    }
    Script { seed, periods, duration_ms: duration, ticks, events }
}

impl Script {
    fn knot(&self, s: usize, e: usize) -> (i32, i32) {
        let k = self.ticks[s.min(self.ticks.len().saturating_sub(1))];
        if e == BALL {
            return (k.bx, k.by);
        }
        if k.carrier >= 0 && k.carrier as usize == e {
            let dir = team_dir(team_of(e), k.home_dir);
            return ((k.bx - i32::from(dir) * 70).clamp(0, PITCH_W), k.by);
        }
        formation_pos(e, k.bx, k.by, k.shape, k.home_dir)
    }

    /// Smooth per-player wander (+-300 cm), knots every 4 s, linear in between.
    fn noise(&self, e: usize, t_ms: i64) -> (i32, i32) {
        let k = (t_ms / 4000) as u64;
        let f = t_ms % 4000;
        let at = |k: u64, axis: u64| -> i64 { (hash3(self.seed, e as u64 * 2 + axis, k) % 601) as i64 - 300 };
        let lerp = |a: i64, b: i64| a + (b - a) * f / 4000;
        (lerp(at(k, 0), at(k + 1, 0)) as i32, lerp(at(k, 1), at(k + 1, 1)) as i32)
    }

    /// Position of one entity at any millisecond (centimetres).
    pub fn position(&self, e: usize, t_ms: i64) -> (i32, i32) {
        let t = t_ms.clamp(0, self.duration_ms);
        let s = (t / 1000) as usize;
        let f = i64::from((t % 1000) as i32);
        let (x0, y0) = self.knot(s, e);
        let (x1, y1) = self.knot(s + 1, e);
        let x = i64::from(x0) + i64::from(x1 - x0) * f / 1000;
        let y = i64::from(y0) + i64::from(y1 - y0) * f / 1000;
        let (nx, ny) = if e == BALL { (0, 0) } else { self.noise(e, t) };
        ((x as i32 + nx).clamp(0, PITCH_W), (y as i32 + ny).clamp(0, PITCH_H))
    }

    /// Carrier at a millisecond (-1 loose / dead).
    pub fn carrier(&self, t_ms: i64) -> i8 {
        let s = (t_ms.clamp(0, self.duration_ms) / 1000) as usize;
        self.ticks.get(s).map_or(-1, |k| k.carrier)
    }
}

/// 10 Hz frames for [from_ms, from_ms + span) clipped to the footage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frames {
    pub t0_ms: i64,
    pub frame_count: usize,
    pub positions_cm: Vec<i32>,
    pub possession: Vec<i8>,
}

pub fn frames(script: &Script, from_ms: i64, span_ms: i64) -> Frames {
    let step = 1000 / HZ;
    let end = (from_ms + span_ms.clamp(0, MAX_SPAN_MS)).min(script.duration_ms);
    let count = if end > from_ms { ((end - from_ms + step - 1) / step) as usize } else { 0 };
    let mut positions_cm = Vec::with_capacity(count * ENTITIES * 2);
    let mut possession = Vec::with_capacity(count);
    for f in 0..count {
        let t = from_ms + f as i64 * step;
        for e in 0..ENTITIES {
            let (x, y) = script.position(e, t);
            positions_cm.push(x);
            positions_cm.push(y);
        }
        possession.push(script.carrier(t));
    }
    Frames { t0_ms: from_ms, frame_count: count, positions_cm, possession }
}

/// Possession spells (team, start_ms, end_ms) of at least `min_ms`, from the carrier knots.
pub fn possession_spells(script: &Script, min_ms: i64) -> Vec<(u8, i64, i64)> {
    let mut out = Vec::new();
    let mut cur: Option<(i8, usize)> = None;
    for (s, k) in script.ticks.iter().enumerate() {
        let team = if k.carrier < 0 { -1 } else { team_of(k.carrier as usize) };
        match cur {
            Some((t, _)) if t == team => {}
            _ => {
                if let Some((t, st)) = cur {
                    let (a, b) = (st as i64 * 1000, s as i64 * 1000);
                    if t >= 0 && b - a >= min_ms {
                        out.push((t as u8, a, b));
                    }
                }
                cur = Some((team, s));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN_SEED: u32 = 20_260_412;

    fn frames_hash(f: &Frames) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        for v in &f.positions_cm {
            h = (h ^ (*v as u32 as u64)).wrapping_mul(0x100_0000_01b3);
        }
        for v in &f.possession {
            h = (h ^ (*v as u8 as u64)).wrapping_mul(0x100_0000_01b3);
        }
        h
    }

    #[test]
    fn periods_and_duration() {
        let p = periods(GOLDEN_SEED, Variant::Match);
        assert_eq!(p.len(), 2);
        assert!(p[0].end_ms >= 2_760_000 && p[0].end_ms <= 2_940_000);
        assert_eq!(p[1].start_ms, p[0].end_ms + 60_000);
        assert_eq!(duration_ms(1, Variant::Drill), 600_000);
    }

    #[test]
    fn deterministic_and_window_independent() {
        let a = generate(GOLDEN_SEED, Variant::Match);
        let b = generate(GOLDEN_SEED, Variant::Match);
        assert_eq!(a.events, b.events);
        // A window computed on its own equals the same slice of a longer window.
        let long = frames(&a, 600_000, 20_000);
        let short = frames(&b, 610_000, 5_000);
        let off = 100 * ENTITIES * 2;
        assert_eq!(&long.positions_cm[off..off + short.positions_cm.len()], &short.positions_cm[..]);
        assert_eq!(&long.possession[100..150], &short.possession[..]);
        let other = generate(7, Variant::Match);
        assert_ne!(a.events, other.events);
    }

    #[test]
    fn realistic_event_mix() {
        for seed in [GOLDEN_SEED, 20_260_419, 1, 99] {
            let s = generate(seed, Variant::Match);
            let n = s.events.len();
            assert!((150..=330).contains(&n), "seed {seed}: {n} events");
            let count = |k| s.events.iter().filter(|e| e.kind == k).count();
            assert!(count(EventKind::Shot) >= 8, "seed {seed}: shots {}", count(EventKind::Shot));
            assert!(count(EventKind::ThrowIn) >= 10);
            assert!(count(EventKind::Tackle) >= 20);
            assert!(s.events.windows(2).all(|w| w[0].t_ms <= w[1].t_ms));
            assert!(s.events.iter().all(|e| s.periods.iter().any(|p| e.t_ms >= p.start_ms && e.t_ms < p.end_ms)));
        }
    }

    #[test]
    fn frames_shape_and_bounds() {
        let s = generate(3, Variant::Drill);
        let f = frames(&s, 599_950, 30_000);
        assert_eq!(f.frame_count, 1);
        let f = frames(&s, 0, 1_000);
        assert_eq!(f.frame_count, 10);
        assert_eq!(f.positions_cm.len(), 10 * ENTITIES * 2);
        assert!(f.positions_cm.chunks(2).all(|p| (0..=PITCH_W).contains(&p[0]) && (0..=PITCH_H).contains(&p[1])));
        assert!(f.possession.iter().all(|p| (-1..=21).contains(p)));
        assert_eq!(frames(&s, 700_000, 1_000).frame_count, 0);
    }

    /// Golden pin: any change to the simulator must be deliberate (update these numbers).
    #[test]
    fn golden_seed() {
        let s = generate(GOLDEN_SEED, Variant::Match);
        let first: Vec<(&str, i64, u8)> = s.events.iter().take(3).map(|e| (e.kind.as_str(), e.t_ms, e.side)).collect();
        let h = frames_hash(&frames(&s, 0, 60_000));
        println!("GOLDEN events={} first={first:?} hash={h:#x}", s.events.len());
        assert_eq!(s.events.len(), GOLDEN_EVENTS);
        assert_eq!(first, GOLDEN_FIRST.to_vec());
        assert_eq!(h, GOLDEN_HASH);
    }

    const GOLDEN_EVENTS: usize = 233;
    const GOLDEN_FIRST: [(&str, i64, u8); 3] = [("tackle", 25_899, 1), ("tackle", 158_159, 1), ("tackle", 177_517, 0)];
    const GOLDEN_HASH: u64 = 0x73fa_5d95_303d_bceb;
}

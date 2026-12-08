//! Seeded match simulator (ChaCha20). Produces GSI-shaped JSON payloads, two per game
//! second, from hero select through POST_GAME, for a 28-55 minute game with a plausible
//! arc: laning, item buys (via stash and courier), TP use, neutral items, deaths with
//! gold loss, late buybacks, a farm stall or two, and a win or loss.
//!
//! The server feeds these payloads into the same ingest function `POST /api/gsi` uses.
//! The same seed, hero and profile always give byte-identical payloads.

use crate::constants::table;
use crate::gsi::Team;
use rand_chacha::rand_core::{RngCore, SeedableRng};
use rand_chacha::ChaCha20Rng;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;

/// Heroes the simulator knows how to play (Axe, Crystal Maiden, Juggernaut, Shadow Fiend, Lion, Phantom Assassin).
pub const SIM_HEROES: [i32; 6] = [2, 5, 8, 11, 26, 44];
pub const MIN_DURATION_S: i32 = 1680;
pub const MAX_DURATION_S: i32 = 3300;
pub const PRE_GAME_S: i32 = 90;
/// Packets per game second (Dota's default GSI throttle is 0.5 s).
pub const PACKETS_PER_S: usize = 2;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SimError {
    #[error("hero {0} is not one of the simulator's heroes (2, 5, 8, 11, 26, 44)")]
    UnknownHero(i32),
}

/// How a simulated player behaves. `Profile::normal` is an ordinary game.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Multiplier on last-hit rate for the whole game.
    pub farm: f64,
    /// Extra multiplier on last-hit rate before 10:00.
    pub lane_farm: f64,
    /// Multiplier on death hazard.
    pub death_rate: f64,
    /// Sits on gold before buying (unspent-gold moments).
    pub hoard: bool,
    /// Slow to rebuy a TP after using it.
    pub careless_tp: bool,
    /// Chance to buy back when it is possible after 25:00.
    pub buyback_use: f64,
    /// Added to the 50 % win chance.
    pub win_bias: f64,
    /// Farm-stall windows in the mid game.
    pub stalls: u32,
    /// Deaths make the next deaths more likely for 5 minutes.
    pub tilt: bool,
    /// Chance that this player keeps buyback gold in reserve after 28:00.
    pub buyback_reserve: f64,
    /// Shortest game this profile plays (the bad game runs long).
    pub min_duration_s: i32,
}

impl Profile {
    pub fn normal() -> Profile {
        Profile {
            farm: 1.0,
            lane_farm: 1.0,
            death_rate: 1.0,
            hoard: false,
            careless_tp: false,
            buyback_use: 0.6,
            win_bias: 0.0,
            stalls: 1,
            tilt: false,
            buyback_reserve: 0.6,
            min_duration_s: MIN_DURATION_S,
        }
    }

    /// The one clearly bad game in the seed data.
    pub fn bad_game() -> Profile {
        Profile {
            farm: 0.7,
            lane_farm: 0.7,
            death_rate: 1.7,
            hoard: true,
            careless_tp: true,
            buyback_use: 0.0,
            win_bias: -0.5,
            stalls: 3,
            tilt: true,
            buyback_reserve: 0.0,
            min_duration_s: 2700,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SimConfig {
    pub seed: u64,
    /// `None` picks one of `SIM_HEROES` from the seed.
    pub hero_id: Option<i32>,
    pub profile: Profile,
    /// Written to `map.matchid` (e.g. `sim-<seed>-<start ms>`).
    pub match_key: String,
    /// Written to `auth.token`.
    pub token: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimPacket {
    pub clock_time: i32,
    pub payload: Value,
}

struct HeroPlan {
    id: i32,
    npc: &'static str,
    /// Last hits per minute in laning, mid and late game.
    lh: [f64; 3],
    deny: f64,
    kills: [f64; 3],
    assists: [f64; 3],
    deaths: [f64; 3],
    xpm: f64,
    start: &'static [&'static str],
    build: &'static [&'static str],
}

const PLANS: [HeroPlan; 6] = [
    HeroPlan {
        id: 2,
        npc: "npc_dota_hero_axe",
        lh: [3.6, 5.0, 6.2],
        deny: 0.6,
        kills: [0.10, 0.22, 0.20],
        assists: [0.12, 0.30, 0.35],
        deaths: [0.08, 0.16, 0.18],
        xpm: 520.0,
        start: &["item_tango", "item_branches", "item_quelling_blade"],
        build: &[
            "item_magic_wand",
            "item_phase_boots",
            "item_blink",
            "item_blade_mail",
            "item_black_king_bar",
            "item_heart",
            "item_shivas_guard",
        ],
    },
    HeroPlan {
        id: 5,
        npc: "npc_dota_hero_crystal_maiden",
        lh: [0.9, 1.3, 1.8],
        deny: 0.3,
        kills: [0.04, 0.08, 0.08],
        assists: [0.20, 0.45, 0.45],
        deaths: [0.10, 0.20, 0.22],
        xpm: 360.0,
        start: &["item_tango", "item_branches", "item_ward_observer"],
        build: &[
            "item_magic_wand",
            "item_tranquil_boots",
            "item_glimmer_cape",
            "item_force_staff",
            "item_blink",
            "item_aether_lens",
            "item_ghost",
        ],
    },
    HeroPlan {
        id: 8,
        npc: "npc_dota_hero_juggernaut",
        lh: [5.4, 8.6, 10.6],
        deny: 0.5,
        kills: [0.08, 0.22, 0.26],
        assists: [0.06, 0.18, 0.22],
        deaths: [0.07, 0.13, 0.15],
        xpm: 600.0,
        start: &["item_tango", "item_branches", "item_quelling_blade"],
        build: &[
            "item_wraith_band",
            "item_phase_boots",
            "item_bfury",
            "item_manta",
            "item_black_king_bar",
            "item_butterfly",
            "item_abyssal_blade",
        ],
    },
    HeroPlan {
        id: 11,
        npc: "npc_dota_hero_nevermore",
        lh: [5.6, 8.4, 10.2],
        deny: 1.2,
        kills: [0.12, 0.26, 0.26],
        assists: [0.06, 0.18, 0.22],
        deaths: [0.08, 0.15, 0.17],
        xpm: 640.0,
        start: &["item_tango", "item_branches", "item_circlet"],
        build: &[
            "item_bottle",
            "item_power_treads",
            "item_dragon_lance",
            "item_black_king_bar",
            "item_desolator",
            "item_satanic",
            "item_greater_crit",
        ],
    },
    HeroPlan {
        id: 26,
        npc: "npc_dota_hero_lion",
        lh: [0.8, 1.2, 1.7],
        deny: 0.4,
        kills: [0.06, 0.10, 0.10],
        assists: [0.22, 0.45, 0.45],
        deaths: [0.10, 0.20, 0.22],
        xpm: 370.0,
        start: &["item_tango", "item_branches", "item_ward_observer"],
        build: &[
            "item_magic_wand",
            "item_tranquil_boots",
            "item_blink",
            "item_glimmer_cape",
            "item_aether_lens",
            "item_ghost",
            "item_force_staff",
        ],
    },
    HeroPlan {
        id: 44,
        npc: "npc_dota_hero_phantom_assassin",
        lh: [5.2, 8.6, 10.8],
        deny: 0.5,
        kills: [0.10, 0.26, 0.28],
        assists: [0.05, 0.15, 0.18],
        deaths: [0.08, 0.14, 0.16],
        xpm: 600.0,
        start: &["item_tango", "item_branches", "item_quelling_blade"],
        build: &[
            "item_wraith_band",
            "item_power_treads",
            "item_bfury",
            "item_desolator",
            "item_black_king_bar",
            "item_basher",
            "item_satanic",
        ],
    },
];

/// Components bought on the way to an expensive item (real item names, costs from the table).
/// The rest of the cost is paid when the item completes; components then disappear.
fn components(item: &str) -> &'static [&'static str] {
    // Each part costs under 1,000 gold, so parts never count as timing items, and the
    // completing payment stays under about 2,500 gold.
    match item {
        "item_black_king_bar" => &[
            "item_belt_of_strength",
            "item_blades_of_attack",
            "item_quarterstaff",
            "item_helm_of_iron_will",
        ],
        "item_bfury" => &[
            "item_ring_of_health",
            "item_void_stone",
            "item_blades_of_attack",
            "item_quarterstaff",
        ],
        "item_manta" => &[
            "item_boots_of_elves",
            "item_quarterstaff",
            "item_robe",
            "item_cloak",
        ],
        "item_butterfly" => &[
            "item_quarterstaff",
            "item_boots_of_elves",
            "item_cloak",
            "item_javelin",
        ],
        "item_abyssal_blade" => &[
            "item_helm_of_iron_will",
            "item_javelin",
            "item_quarterstaff",
            "item_cloak",
        ],
        "item_heart" => &[
            "item_helm_of_iron_will",
            "item_ring_of_health",
            "item_cloak",
            "item_belt_of_strength",
        ],
        "item_shivas_guard" => &[
            "item_chainmail",
            "item_robe",
            "item_energy_booster",
            "item_cloak",
        ],
        "item_desolator" => &[
            "item_blight_stone",
            "item_blades_of_attack",
            "item_javelin",
            "item_quarterstaff",
        ],
        "item_satanic" => &[
            "item_lifesteal",
            "item_helm_of_iron_will",
            "item_belt_of_strength",
            "item_quarterstaff",
        ],
        "item_greater_crit" => &[
            "item_javelin",
            "item_quarterstaff",
            "item_cloak",
            "item_blades_of_attack",
        ],
        "item_basher" => &["item_javelin", "item_belt_of_strength"],
        "item_glimmer_cape" => &["item_shadow_amulet", "item_cloak"],
        "item_force_staff" => &["item_ring_of_regen", "item_robe", "item_sobi_mask"],
        "item_aether_lens" => &["item_energy_booster", "item_void_stone"],
        "item_blade_mail" => &["item_chainmail", "item_robe", "item_blades_of_attack"],
        "item_dragon_lance" => &["item_boots_of_elves", "item_belt_of_strength"],
        _ => &[],
    }
}

/// One purchase step: a component (pays its cost) or completing an item (pays the rest).
#[derive(Clone, Copy)]
struct BuyStep {
    item: &'static str,
    complete: bool,
}

fn buy_steps(build: &'static [&'static str]) -> Vec<BuyStep> {
    let mut v = Vec::new();
    for item in build {
        let comps = components(item);
        for c in comps {
            v.push(BuyStep {
                item: c,
                complete: false,
            });
        }
        v.push(BuyStep {
            item,
            complete: !comps.is_empty(),
        });
    }
    v
}

fn step_cost(step: BuyStep) -> i32 {
    let t = table();
    if step.complete {
        let paid: i32 = components(step.item).iter().map(|c| t.item_cost(c)).sum();
        (t.item_cost(step.item) - paid).max(0)
    } else {
        t.item_cost(step.item)
    }
}

const NEUTRALS: [&[&str]; 4] = [
    &["item_trusty_shovel", "item_faded_broach", "item_keen_optic"],
    &["item_grove_bow", "item_vampire_fangs", "item_pupils_gift"],
    &[
        "item_quickening_charm",
        "item_mind_breaker",
        "item_spell_prism",
        "item_craggy_coat",
    ],
    &[
        "item_timeless_relic",
        "item_mirror_shield",
        "item_ironwood_tree",
    ],
];
const NEUTRAL_AT: [i32; 4] = [420, 1020, 1620, 2220];

/// Cumulative XP needed for levels 2..30.
const XP_TABLE: [f64; 29] = [
    240.0, 640.0, 1160.0, 1760.0, 2440.0, 3200.0, 4000.0, 4900.0, 5900.0, 7000.0, 8200.0, 9500.0,
    10900.0, 12400.0, 14000.0, 15700.0, 17500.0, 19400.0, 21400.0, 23600.0, 26000.0, 28600.0,
    31400.0, 34400.0, 38400.0, 43400.0, 49400.0, 56400.0, 63900.0,
];

struct Rng(ChaCha20Rng);

impl Rng {
    fn f(&mut self) -> f64 {
        (self.0.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn chance(&mut self, p: f64) -> bool {
        self.f() < p
    }
    /// Uniform integer in [lo, hi].
    fn int(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        lo + (self.f() * f64::from(hi - lo + 1)).floor() as i32
    }
    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + self.f() * (hi - lo)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    HeroSelect(i32),
    Strategy(i32),
    Clock(i32),
    Post(i32),
    Done,
}

struct State {
    gold_rel: f64,
    gold_unrel: f64,
    earned: f64,
    from_hero: f64,
    from_creep: f64,
    from_income: f64,
    from_shared: f64,
    xp: f64,
    lh: i32,
    dn: i32,
    kills: i32,
    deaths: i32,
    assists: i32,
    streak: i32,
    level: i32,
    alive: bool,
    respawn_left: i32,
    will_buyback: bool,
    bb_cd: i32,
    slots: [Option<String>; 9],
    stash: [Option<String>; 6],
    tp: Option<String>,
    neutral: Option<String>,
    deliveries: Vec<(String, i32)>,
    build_idx: usize,
    afford_since: Option<i32>,
    afford_wait: i32,
    tp_rebuy_at: i32,
    heat: f64,
    radiant_score: i32,
    dire_score: i32,
    health_frac: f64,
    prev_gold: i32,
}

pub struct Simulator {
    rng: Rng,
    cfg: SimConfig,
    plan: &'static HeroPlan,
    duration: i32,
    team: Team,
    win: bool,
    stalls: Vec<(i32, i32)>,
    reserve: bool,
    stage: Stage,
    steps: Vec<BuyStep>,
    st: State,
    queue: VecDeque<SimPacket>,
    steam_id: String,
}

impl Simulator {
    pub fn new(cfg: SimConfig) -> Result<Simulator, SimError> {
        let mut rng = Rng(ChaCha20Rng::seed_from_u64(cfg.seed));
        let hero_id = match cfg.hero_id {
            Some(h) => h,
            None => SIM_HEROES[rng.int(0, SIM_HEROES.len() as i32 - 1) as usize],
        };
        let plan = PLANS
            .iter()
            .find(|p| p.id == hero_id)
            .ok_or(SimError::UnknownHero(hero_id))?;
        let duration = rng.int(
            cfg.profile
                .min_duration_s
                .clamp(MIN_DURATION_S, MAX_DURATION_S),
            MAX_DURATION_S,
        );
        let team = if rng.chance(0.5) {
            Team::Radiant
        } else {
            Team::Dire
        };
        let win = rng.chance((0.5 + cfg.profile.win_bias).clamp(0.0, 1.0));
        let mut stalls = Vec::new();
        for _ in 0..cfg.profile.stalls {
            let start = rng.int(780, (duration - 600).max(900));
            stalls.push((start, start + rng.int(170, 300)));
        }
        let reserve = rng.chance(cfg.profile.buyback_reserve);
        let steam_id = format!("7656119{:010}", cfg.seed % 10_000_000_000);
        Ok(Simulator {
            rng,
            plan,
            duration,
            team,
            win,
            stalls,
            reserve,
            stage: Stage::HeroSelect(0),
            steps: buy_steps(plan.build),
            st: State {
                gold_rel: 0.0,
                gold_unrel: 600.0,
                earned: 0.0,
                from_hero: 0.0,
                from_creep: 0.0,
                from_income: 0.0,
                from_shared: 0.0,
                xp: 0.0,
                lh: 0,
                dn: 0,
                kills: 0,
                deaths: 0,
                assists: 0,
                streak: 0,
                level: 1,
                alive: true,
                respawn_left: 0,
                will_buyback: false,
                bb_cd: 0,
                slots: Default::default(),
                stash: Default::default(),
                tp: None,
                neutral: None,
                deliveries: Vec::new(),
                build_idx: 0,
                afford_since: None,
                afford_wait: 0,
                tp_rebuy_at: 0,
                heat: 0.0,
                radiant_score: 0,
                dire_score: 0,
                health_frac: 1.0,
                prev_gold: 600,
            },
            queue: VecDeque::new(),
            cfg,
            steam_id,
        })
    }

    pub fn hero_id(&self) -> i32 {
        self.plan.id
    }

    /// Planned clock time of the last in-game second.
    pub fn planned_duration(&self) -> i32 {
        self.duration
    }

    pub fn will_win(&self) -> bool {
        self.win
    }

    fn gold(&self) -> i32 {
        (self.st.gold_rel + self.st.gold_unrel).floor() as i32
    }

    fn items_value(&self) -> i32 {
        let t = table();
        self.st
            .slots
            .iter()
            .chain(self.st.stash.iter())
            .chain(std::iter::once(&self.st.tp))
            .filter_map(|s| s.as_deref())
            .map(|n| t.item_cost(n))
            .sum()
    }

    fn net_worth(&self) -> i32 {
        self.gold() + self.items_value()
    }

    fn buyback_cost(&self) -> i32 {
        200 + self.net_worth() / 13
    }

    fn spend(&mut self, amount: f64) {
        let from_unrel = amount.min(self.st.gold_unrel);
        self.st.gold_unrel -= from_unrel;
        self.st.gold_rel = (self.st.gold_rel - (amount - from_unrel)).max(0.0);
    }

    fn earn(&mut self, amount: f64, reliable: bool) {
        if reliable {
            self.st.gold_rel += amount;
        } else {
            self.st.gold_unrel += amount;
        }
        self.st.earned += amount;
    }

    fn phase(t: i32) -> usize {
        if t < 600 {
            0
        } else if t < 1500 {
            1
        } else {
            2
        }
    }

    /// Puts an item into the main slots: free slot, else move the cheapest to the
    /// backpack, else sell the cheapest for half its cost.
    fn place(&mut self, item: String) {
        if let Some(slot) = self.st.slots[..6].iter_mut().find(|s| s.is_none()) {
            *slot = Some(item);
            return;
        }
        let t = table();
        let cheapest = (0..6)
            .min_by_key(|&i| {
                self.st.slots[i]
                    .as_deref()
                    .map(|n| t.item_cost(n))
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        let old = self.st.slots[cheapest].take();
        if let Some(old) = old {
            if let Some(bp) = self.st.slots[6..9].iter_mut().find(|s| s.is_none()) {
                *bp = Some(old);
            } else {
                let refund = f64::from(t.item_cost(&old)) / 2.0;
                self.st.gold_unrel += refund;
            }
        }
        self.st.slots[cheapest] = Some(item);
    }

    fn buy(&mut self, step: BuyStep, t: i32) {
        self.spend(f64::from(step_cost(step)));
        if step.complete {
            for c in components(step.item) {
                self.remove_one(c);
            }
        }
        let item = step.item;
        if let Some(slot) = self.st.stash.iter_mut().find(|s| s.is_none()) {
            *slot = Some(item.to_string());
            let delay = self.rng.int(8, 45);
            self.st.deliveries.push((item.to_string(), t + delay));
        } else {
            self.place(item.to_string());
        }
    }

    fn deliver(&mut self, t: i32) {
        let due: Vec<String> = self
            .st
            .deliveries
            .iter()
            .filter(|d| d.1 <= t)
            .map(|d| d.0.clone())
            .collect();
        self.st.deliveries.retain(|d| d.1 > t);
        for item in due {
            if let Some(s) = self
                .st
                .stash
                .iter_mut()
                .find(|s| s.as_deref() == Some(item.as_str()))
            {
                *s = None;
            }
            self.place(item);
        }
    }

    /// Removes one held copy (main, backpack or stash, including a pending delivery).
    fn remove_one(&mut self, name: &str) {
        if let Some(pos) = self.st.deliveries.iter().position(|d| d.0 == name) {
            self.st.deliveries.remove(pos);
        }
        if let Some(s) = self
            .st
            .slots
            .iter_mut()
            .chain(self.st.stash.iter_mut())
            .find(|s| s.as_deref() == Some(name))
        {
            *s = None;
        }
    }

    fn remove_item(&mut self, name: &str) {
        for s in self.st.slots.iter_mut().chain(self.st.stash.iter_mut()) {
            if s.as_deref() == Some(name) {
                *s = None;
            }
        }
    }

    fn respawn_time(level: i32) -> i32 {
        (4 + level * 3).min(100)
    }

    /// Advances the in-game state by one second at clock `t`.
    fn step(&mut self, t: i32) {
        let p = self.cfg.profile;
        if t == -PRE_GAME_S {
            let start = self.plan.start;
            for item in start {
                let cost = f64::from(table().item_cost(item));
                self.spend(cost);
                self.place((*item).to_string());
            }
            self.st.tp = Some("item_tpscroll".into());
            self.spend(100.0);
        }
        if t == -30 {
            self.remove_item("item_ward_observer");
        }
        if t == 240 {
            self.remove_item("item_tango");
        }
        if t < 0 {
            return;
        }
        let ph = Self::phase(t);
        // Passive income, reliable.
        self.earn(1.6, true);
        self.st.from_income += 1.6;
        self.st.heat *= 0.995;
        if self.st.alive {
            let mut rate = self.plan.lh[ph] * p.farm;
            if ph == 0 {
                rate *= p.lane_farm;
            }
            if t < 90 {
                rate *= 0.5;
            }
            if self.stalls.iter().any(|(a, b)| t >= *a && t < *b) {
                rate *= 0.15;
            }
            if self.rng.chance(rate / 60.0) {
                self.st.lh += 1;
                let g = (36.0 + f64::from(t) / 60.0) * self.rng.between(0.85, 1.15);
                self.earn(g, false);
                self.st.from_creep += g;
                self.st.xp += 40.0;
            }
            if ph == 0 && self.rng.chance(self.plan.deny / 60.0) {
                self.st.dn += 1;
            }
            self.st.xp += self.plan.xpm / 60.0 * [0.8, 1.0, 1.2][ph];
            if self.rng.chance(self.plan.kills[ph] / 60.0) {
                self.st.kills += 1;
                self.st.streak += 1;
                let g = 180.0 + f64::from(self.st.level) * 9.0;
                self.earn(g, true);
                self.st.from_hero += g;
                self.st.xp += 120.0 + f64::from(self.st.level) * 10.0;
                self.add_score(true);
            }
            if self.rng.chance(self.plan.assists[ph] / 60.0) {
                self.st.assists += 1;
                let g = 70.0 + f64::from(self.st.level) * 4.0;
                self.earn(g, true);
                self.st.from_shared += g;
                self.add_score(true);
            }
            let hazard = self.plan.deaths[ph] / 60.0 * p.death_rate * (1.0 + self.st.heat);
            if self.rng.chance(hazard) {
                self.die(t);
            }
            self.st.health_frac =
                (self.st.health_frac + self.rng.between(-0.12, 0.1)).clamp(0.25, 1.0);
        } else {
            self.st.respawn_left -= 1;
            let cost = f64::from(self.buyback_cost());
            if self.st.will_buyback
                && self.st.bb_cd == 0
                && f64::from(self.gold()) >= cost
                && self.st.respawn_left > 10
            {
                self.spend(cost);
                self.st.bb_cd = 480;
                self.st.alive = true;
                self.st.respawn_left = 0;
                self.st.health_frac = 1.0;
            } else if self.st.respawn_left <= 0 {
                self.st.alive = true;
                self.st.respawn_left = 0;
                self.st.health_frac = 1.0;
            }
        }
        // Background kills by teammates and enemies.
        let fight = [0.25, 0.55, 0.6][ph] / 60.0;
        if self.rng.chance(fight) {
            self.add_score(true);
        }
        if self.rng.chance(fight) {
            self.add_score(false);
        }
        if self.st.bb_cd > 0 {
            self.st.bb_cd -= 1;
        }
        while (self.st.level as usize) <= XP_TABLE.len()
            && self.st.xp >= XP_TABLE[self.st.level as usize - 1]
        {
            self.st.level += 1;
        }
        self.shop(t);
    }

    fn add_score(&mut self, ours: bool) {
        let radiant = (self.team == Team::Radiant) == ours;
        if radiant {
            self.st.radiant_score += 1;
        } else {
            self.st.dire_score += 1;
        }
    }

    fn die(&mut self, t: i32) {
        let p = self.cfg.profile;
        self.st.deaths += 1;
        self.st.streak = 0;
        let loss = (50.0 + f64::from(self.net_worth()) / 40.0).min(self.st.gold_unrel);
        self.st.gold_unrel -= loss;
        self.st.alive = false;
        self.st.respawn_left = Self::respawn_time(self.st.level);
        self.st.will_buyback = t >= 1500 && self.rng.chance(p.buyback_use);
        self.st.health_frac = 0.0;
        if p.tilt {
            self.st.heat += 1.5;
        }
        self.add_score(false);
    }

    fn shop(&mut self, t: i32) {
        let p = self.cfg.profile;
        self.deliver(t);
        // Neutral items drop at fixed times.
        if let Some(tier) = NEUTRAL_AT.iter().position(|a| *a == t) {
            let opts = NEUTRALS[tier];
            let pick = opts[self.rng.int(0, opts.len() as i32 - 1) as usize];
            self.st.neutral = Some(pick.to_string());
        }
        // TP: used now and then after 10:00, rebought after a delay.
        let tp_use = if p.careless_tp {
            1.0 / 170.0
        } else {
            1.0 / 260.0
        };
        if t >= 600 && self.st.alive && self.st.tp.is_some() && self.rng.chance(tp_use) {
            self.st.tp = None;
            self.st.tp_rebuy_at = t + if p.careless_tp {
                self.rng.int(150, 420)
            } else {
                self.rng.int(3, 40)
            };
        }
        if self.st.tp.is_none() && t >= self.st.tp_rebuy_at && self.gold() >= 100 {
            self.spend(100.0);
            self.st.tp = Some("item_tpscroll".into());
        }
        // Next item in the build when affordable, after a hesitation.
        let Some(next) = self.steps.get(self.st.build_idx).copied() else {
            return;
        };
        let cost = step_cost(next);
        // A hoarding player keeps a big cushion before buying anything.
        let reserve = if self.reserve && t >= 1680 {
            self.buyback_cost()
        } else {
            0
        };
        let need = cost + reserve + if p.hoard { 2600 } else { 0 };
        if self.gold() >= need {
            if self.st.afford_since.is_none() {
                self.st.afford_since = Some(t);
                self.st.afford_wait = if p.hoard {
                    self.rng.int(120, 260)
                } else if self.rng.chance(0.12) {
                    self.rng.int(60, 110)
                } else {
                    self.rng.int(0, 25)
                };
            }
            if self
                .st
                .afford_since
                .is_some_and(|s| t - s >= self.st.afford_wait)
            {
                self.buy(next, t);
                self.st.build_idx += 1;
                self.st.afford_since = None;
            }
        } else {
            self.st.afford_since = None;
        }
    }

    fn game_state(&self) -> &'static str {
        match self.stage {
            Stage::HeroSelect(_) => "DOTA_GAMERULES_STATE_HERO_SELECTION",
            Stage::Strategy(_) => "DOTA_GAMERULES_STATE_STRATEGY_TIME",
            Stage::Clock(t) if t < 0 => "DOTA_GAMERULES_STATE_PRE_GAME",
            Stage::Clock(_) => "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
            Stage::Post(_) | Stage::Done => "DOTA_GAMERULES_STATE_POST_GAME",
        }
    }

    fn payload(&mut self, clock: i32, half: usize) -> Value {
        let gold = self.gold();
        let level = self.st.level;
        let max_health = 560 + level * 72;
        let max_mana = 290 + level * 38;
        let jitter = if half == 0 {
            self.rng.between(-0.03, 0.0)
        } else {
            0.0
        };
        let health = if self.st.alive {
            (f64::from(max_health) * (self.st.health_frac + jitter).clamp(0.05, 1.0)) as i32
        } else {
            0
        };
        let mana = if self.st.alive {
            (f64::from(max_mana) * self.rng.between(0.35, 0.95)) as i32
        } else {
            0
        };
        let elapsed = f64::from(clock.max(60));
        let in_game = clock >= 0;
        let win_team = match self.stage {
            Stage::Post(_) => {
                if self.win {
                    self.team.as_str()
                } else if self.team == Team::Radiant {
                    "dire"
                } else {
                    "radiant"
                }
            }
            _ => "none",
        };
        let hero = match self.stage {
            Stage::HeroSelect(_) => json!({ "id": 0 }),
            _ => json!({
                "xpos": self.rng.int(-7000, 7000),
                "ypos": self.rng.int(-7000, 7000),
                "id": self.plan.id,
                "name": self.plan.npc,
                "level": level,
                "xp": self.st.xp as i64,
                "alive": self.st.alive,
                "respawn_seconds": self.st.respawn_left.max(0),
                "buyback_cost": self.buyback_cost(),
                "buyback_cooldown": self.st.bb_cd,
                "health": health,
                "max_health": max_health,
                "health_percent": if max_health > 0 { health * 100 / max_health } else { 0 },
                "mana": mana,
                "max_mana": max_mana,
                "silenced": false, "stunned": false, "disarmed": false, "magicimmune": false,
                "hexed": false, "muted": false, "break": false, "smoked": false, "has_debuff": false,
                "aghanims_scepter": false, "aghanims_shard": false
            }),
        };
        let mut items = Map::new();
        if !matches!(self.stage, Stage::HeroSelect(_)) {
            let slot = |name: &Option<String>| match name {
                Some(n) => {
                    json!({ "name": n, "purchaser": 2, "item_level": 1, "can_cast": true, "cooldown": 0, "passive": false })
                }
                None => json!({ "name": "empty" }),
            };
            for (i, s) in self.st.slots.iter().enumerate() {
                items.insert(format!("slot{i}"), slot(s));
            }
            for (i, s) in self.st.stash.iter().enumerate() {
                items.insert(format!("stash{i}"), slot(s));
            }
            items.insert("teleport0".into(), slot(&self.st.tp));
            items.insert("neutral0".into(), slot(&self.st.neutral));
        }
        let mut v = json!({
            "provider": { "name": "Dota 2", "appid": 570, "version": 47, "timestamp": 1_764_000_000i64 + i64::from(clock + 300) },
            "map": {
                "name": "start",
                "matchid": self.cfg.match_key,
                "game_time": clock + 150,
                "clock_time": clock,
                "daytime": (clock.max(0) / 300) % 2 == 0,
                "nightstalker_night": false,
                "radiant_score": self.st.radiant_score,
                "dire_score": self.st.dire_score,
                "game_state": self.game_state(),
                "paused": false,
                "win_team": win_team,
                "customgamename": ""
            },
            "player": {
                "steamid": self.steam_id,
                "name": "simulated-player",
                "activity": "playing",
                "team_name": self.team.as_str(),
                "kills": self.st.kills,
                "deaths": self.st.deaths,
                "assists": self.st.assists,
                "last_hits": self.st.lh,
                "denies": self.st.dn,
                "kill_streak": self.st.streak,
                "gold": gold,
                "gold_reliable": self.st.gold_rel.floor() as i32,
                "gold_unreliable": gold - self.st.gold_rel.floor() as i32,
                "gold_from_hero_kills": self.st.from_hero as i32,
                "gold_from_creep_kills": self.st.from_creep as i32,
                "gold_from_income": self.st.from_income as i32,
                "gold_from_shared": self.st.from_shared as i32,
                "gpm": if in_game { (self.st.earned * 60.0 / elapsed) as i32 } else { 0 },
                "xpm": if in_game { (self.st.xp * 60.0 / elapsed) as i32 } else { 0 }
            },
            "hero": hero,
            "abilities": {
                "ability0": { "name": "ability_q", "level": ((level + 1) / 2).min(4), "can_cast": true, "passive": false, "cooldown": 0, "ultimate": false },
                "ability5": { "name": "ability_r", "level": (level / 6).min(3), "can_cast": level >= 6, "passive": false, "cooldown": 0, "ultimate": true }
            },
            "items": Value::Object(items),
            "auth": { "token": self.cfg.token }
        });
        if gold != self.st.prev_gold {
            if let Some(o) = v.as_object_mut() {
                o.insert(
                    "previously".into(),
                    json!({ "player": { "gold": self.st.prev_gold } }),
                );
            }
        }
        if half == 1 {
            self.st.prev_gold = gold;
        }
        v
    }

    fn emit(&mut self, clock: i32) {
        for half in 0..PACKETS_PER_S {
            let payload = self.payload(clock, half);
            self.queue.push_back(SimPacket {
                clock_time: clock,
                payload,
            });
        }
    }

    fn advance(&mut self) -> bool {
        let start_clock = -PRE_GAME_S - 60;
        match self.stage {
            Stage::HeroSelect(i) => {
                self.emit(start_clock + i);
                self.stage = if i >= 5 {
                    Stage::Strategy(0)
                } else {
                    Stage::HeroSelect(i + 1)
                };
            }
            Stage::Strategy(i) => {
                self.emit(start_clock + 30 + i);
                self.stage = if i >= 3 {
                    Stage::Clock(-PRE_GAME_S)
                } else {
                    Stage::Strategy(i + 1)
                };
            }
            Stage::Clock(t) => {
                self.step(t);
                self.emit(t);
                self.stage = if t >= self.duration {
                    Stage::Post(0)
                } else {
                    Stage::Clock(t + 1)
                };
            }
            Stage::Post(i) => {
                self.emit(self.duration);
                self.stage = if i >= 3 {
                    Stage::Done
                } else {
                    Stage::Post(i + 1)
                };
            }
            Stage::Done => return false,
        }
        true
    }
}

impl Iterator for Simulator {
    type Item = SimPacket;

    fn next(&mut self) -> Option<SimPacket> {
        loop {
            if let Some(p) = self.queue.pop_front() {
                return Some(p);
            }
            if !self.advance() {
                return None;
            }
        }
    }
}

/// One past match of the seed data set.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedMatch {
    pub index: usize,
    pub seed: u64,
    pub hero_id: i32,
    pub profile: Profile,
    /// How long ago the match started, in minutes (dates are relative to "now").
    pub minutes_ago: i64,
}

/// Hero of each of the 30 seed matches, oldest first: Shadow Fiend 9, Juggernaut 6,
/// Phantom Assassin 5, Axe 4, Crystal Maiden 3, Lion 3.
const SEED_HEROES: [i32; 30] = [
    11, 8, 44, 2, 11, 5, 8, 26, 11, 44, 2, 11, 8, 5, 44, 11, 26, 8, 2, 11, 44, 8, 11, 5, 26, 2, 44,
    11, 8, 11,
];
/// Index of the clearly bad game (a Juggernaut game in week 5).
pub const SEED_BAD_GAME: usize = 21;

/// The fixed demo data set: 30 matches over the last 6 weeks, oldest first. Shadow
/// Fiend's laning farm improves steadily (the LH@10 arc); one game is clearly bad.
pub fn seed_plan() -> Vec<SeedMatch> {
    let mut sf_seen = 0usize;
    let sf_total = SEED_HEROES.iter().filter(|h| **h == 11).count();
    let span_min: i64 = 42 * 24 * 60;
    SEED_HEROES
        .iter()
        .enumerate()
        .map(|(i, &hero_id)| {
            let mut profile = Profile::normal();
            if hero_id == 11 {
                let progress = sf_seen as f64 / (sf_total.max(2) - 1) as f64;
                profile.lane_farm = 0.62 + 0.52 * progress;
                sf_seen += 1;
            }
            if i == SEED_BAD_GAME {
                profile = Profile::bad_game();
            }
            // Evenly spread, evenings, oldest first, the newest about a day ago.
            let slot =
                span_min - (i as i64) * (span_min - 24 * 60) / (SEED_HEROES.len() as i64 - 1);
            let jitter = ((i as i64 * 7919) % 180) - 90;
            SeedMatch {
                index: i,
                seed: 20_261_000 + i as u64 * 7_919,
                hero_id,
                profile,
                minutes_ago: slot + jitter,
            }
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::gsi::{Packet, Phase};

    fn cfg(seed: u64, hero: Option<i32>) -> SimConfig {
        SimConfig {
            seed,
            hero_id: hero,
            profile: Profile::normal(),
            match_key: format!("sim-{seed}"),
            token: "tok".into(),
        }
    }

    fn all(seed: u64, hero: Option<i32>) -> Vec<SimPacket> {
        Simulator::new(cfg(seed, hero))
            .map(|s| s.collect())
            .unwrap_or_default()
    }

    #[test]
    fn deterministic_per_seed() {
        let a = all(424_242, Some(11));
        let b = all(424_242, Some(11));
        assert!(!a.is_empty());
        assert_eq!(a, b);
        let c = all(424_243, Some(11));
        assert_ne!(a, c);
    }

    #[test]
    fn plausible_arc() {
        let sim = Simulator::new(cfg(7, Some(8))).ok();
        let Some(sim) = sim else { panic!("sim") };
        let dur = sim.planned_duration();
        assert!((MIN_DURATION_S..=MAX_DURATION_S).contains(&dur));
        let packets: Vec<SimPacket> = sim.collect();
        let parsed: Vec<Packet> = packets
            .iter()
            .map(|p| Packet::from_value(p.payload.clone()))
            .collect();
        assert_eq!(parsed.first().map(Packet::phase), Some(Phase::Other));
        assert!(parsed.first().is_some_and(|p| p.hero_id().is_none()));
        assert_eq!(parsed.last().map(Packet::phase), Some(Phase::PostGame));
        assert!(parsed.last().and_then(Packet::win_team).is_some());
        // Two packets per in-game second.
        let in_game = parsed
            .iter()
            .filter(|p| p.phase() == Phase::InProgress)
            .count();
        assert_eq!(in_game, (dur as usize + 1) * PACKETS_PER_S);
        let last = parsed
            .last()
            .and_then(|p| p.player.0.clone())
            .unwrap_or_default();
        let lh = last.last_hits.0.unwrap_or(0);
        assert!(lh > 150, "carry last hits {lh}");
        assert!(last.deaths.0.unwrap_or(0) >= 1);
        assert!(last.gpm.0.unwrap_or(0) > 300);
        // Clock never goes backwards.
        let clocks: Vec<i32> = parsed.iter().filter_map(Packet::clock_time).collect();
        assert!(clocks.windows(2).all(|w| w[1] >= w[0]));
        // Token and key are where GSI puts them.
        assert_eq!(parsed[0].token(), Some("tok"));
        assert_eq!(parsed[200].match_key(), Some("sim-7"));
    }

    #[test]
    fn build_items_exist_in_table() {
        let t = table();
        for p in PLANS.iter() {
            for item in p.start.iter().chain(p.build.iter()) {
                assert!(t.item(item).is_some(), "{item} missing from items.json");
            }
            assert!(t.hero(p.id).is_some());
        }
        for tier in NEUTRALS {
            for item in tier {
                assert!(t.item(item).is_some(), "{item} missing from items.json");
            }
        }
        for p in PLANS.iter() {
            for step in buy_steps(p.build) {
                assert!(
                    t.item(step.item).is_some(),
                    "{} missing from items.json",
                    step.item
                );
                assert!(step_cost(step) >= 0);
            }
        }
    }

    #[test]
    fn unknown_hero_rejected() {
        assert_eq!(
            Simulator::new(cfg(1, Some(99))).err(),
            Some(SimError::UnknownHero(99))
        );
    }

    #[test]
    fn seed_plan_shape() {
        let plan = seed_plan();
        assert_eq!(plan.len(), 30);
        let heroes: std::collections::BTreeSet<i32> = plan.iter().map(|m| m.hero_id).collect();
        assert_eq!(heroes.len(), 6);
        assert!(plan.windows(2).all(|w| w[0].minutes_ago > w[1].minutes_ago));
        assert!(plan[0].minutes_ago <= 42 * 24 * 60 + 90);
        assert_eq!(plan[SEED_BAD_GAME].profile, Profile::bad_game());
        let sf: Vec<f64> = plan
            .iter()
            .filter(|m| m.hero_id == 11)
            .map(|m| m.profile.lane_farm)
            .collect();
        assert!(sf.windows(2).all(|w| w[1] > w[0]));
    }
}

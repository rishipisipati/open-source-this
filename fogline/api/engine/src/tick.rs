//! Normalization of the GSI packet stream into one `Tick` per game second.
//!
//! Missing fields are forward-filled from the previous tick. Within one game second the
//! last packet wins (the caller keeps a `pending` frame and replaces it until the clock
//! advances). Inventory is kept separately as a change log.

use crate::gsi::Packet;
use crate::networth;
use serde::{Deserialize, Serialize};

/// One normalized game second. Mirrors the `ticks` table columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Tick {
    pub t: i32,
    pub game_time: i32,
    pub gold: i32,
    pub gold_reliable: i32,
    pub gold_unreliable: i32,
    pub gold_from_hero_kills: i32,
    pub gold_from_creep_kills: i32,
    pub gold_from_income: i32,
    pub gold_from_shared: i32,
    pub net_worth: i32,
    pub buyback_cost: i32,
    pub health: i32,
    pub max_health: i32,
    pub mana: i32,
    pub max_mana: i32,
    pub kills: i32,
    pub deaths: i32,
    pub assists: i32,
    pub last_hits: i32,
    pub denies: i32,
    pub kill_streak: i32,
    pub gpm: i32,
    pub xpm: i32,
    pub level: i32,
    pub respawn_seconds: i32,
    pub buyback_cooldown: i32,
    pub radiant_score: i32,
    pub dire_score: i32,
    pub alive: bool,
    pub daytime: bool,
}

/// Inventory at one moment. `None` is an empty slot.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Inventory {
    /// slot0..5 main, slot6..8 backpack.
    pub slots: [Option<String>; 9],
    pub stash: [Option<String>; 6],
    pub teleport: Option<String>,
    pub neutral: Option<String>,
}

impl Inventory {
    pub fn from_items(items: &serde_json::Map<String, serde_json::Value>) -> Inventory {
        let name = |key: &str| -> Option<String> {
            items
                .get(key)
                .and_then(|v| v.get("name"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty() && *s != "empty")
                .map(str::to_string)
        };
        let mut inv = Inventory::default();
        for (i, slot) in inv.slots.iter_mut().enumerate() {
            *slot = name(&format!("slot{i}"));
        }
        for (i, slot) in inv.stash.iter_mut().enumerate() {
            *slot = name(&format!("stash{i}"));
        }
        inv.teleport = name("teleport0");
        inv.neutral = name("neutral0");
        inv
    }

    /// Every item name held anywhere (slots, backpack, stash, TP, neutral).
    pub fn all_items(&self) -> impl Iterator<Item = &str> {
        self.slots
            .iter()
            .chain(self.stash.iter())
            .chain(std::iter::once(&self.teleport))
            .chain(std::iter::once(&self.neutral))
            .filter_map(|s| s.as_deref())
    }

    /// TP scroll in teleport0, the main slots or the backpack (not the stash).
    pub fn has_tp(&self) -> bool {
        let tp = crate::constants::TP_SCROLL;
        self.teleport.as_deref() == Some(tp) || self.slots.iter().any(|s| s.as_deref() == Some(tp))
    }
}

/// A normalized second: the tick plus the inventory in force at that second.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub tick: Tick,
    pub inventory: Inventory,
}

/// Forward-filling normalizer. Feed packets in arrival order with `frame`.
#[derive(Debug, Clone, Default)]
pub struct Normalizer {
    prev: Option<Tick>,
    inventory: Inventory,
}

impl Normalizer {
    /// Resume from stored state (server restart or a reopened match).
    pub fn resume(last: Option<Tick>, inventory: Inventory) -> Normalizer {
        Normalizer {
            prev: last,
            inventory,
        }
    }

    /// Builds the frame for this packet's second. Returns `None` when the packet has no
    /// clock time (it can't be placed on the timeline). The normalizer remembers the
    /// result so later packets forward-fill from it.
    pub fn frame(&mut self, p: &Packet) -> Option<Frame> {
        let map = p.map.0.as_ref()?;
        let t = map.clock_time.i32()?;
        let prev = self.prev.unwrap_or(Tick {
            alive: true,
            level: 1,
            daytime: true,
            ..Tick::default()
        });
        let player = p.player.0.clone().unwrap_or_default();
        let hero = p.hero.0.clone().unwrap_or_default();
        if let Some(items) = p.items.0.as_ref() {
            self.inventory = Inventory::from_items(items);
        }
        let f = |v: crate::gsi::Int, old: i32| v.i32().unwrap_or(old);
        let mut tick = Tick {
            t,
            game_time: f(map.game_time, prev.game_time),
            gold: f(player.gold, prev.gold),
            gold_reliable: f(player.gold_reliable, prev.gold_reliable),
            gold_unreliable: f(player.gold_unreliable, prev.gold_unreliable),
            gold_from_hero_kills: f(player.gold_from_hero_kills, prev.gold_from_hero_kills),
            gold_from_creep_kills: f(player.gold_from_creep_kills, prev.gold_from_creep_kills),
            gold_from_income: f(player.gold_from_income, prev.gold_from_income),
            gold_from_shared: f(player.gold_from_shared, prev.gold_from_shared),
            net_worth: 0,
            buyback_cost: f(hero.buyback_cost, prev.buyback_cost),
            health: f(hero.health, prev.health),
            max_health: f(hero.max_health, prev.max_health),
            mana: f(hero.mana, prev.mana),
            max_mana: f(hero.max_mana, prev.max_mana),
            kills: f(player.kills, prev.kills),
            deaths: f(player.deaths, prev.deaths),
            assists: f(player.assists, prev.assists),
            last_hits: f(player.last_hits, prev.last_hits),
            denies: f(player.denies, prev.denies),
            kill_streak: f(player.kill_streak, prev.kill_streak),
            gpm: f(player.gpm, prev.gpm),
            xpm: f(player.xpm, prev.xpm),
            level: f(hero.level, prev.level),
            respawn_seconds: f(hero.respawn_seconds, prev.respawn_seconds),
            buyback_cooldown: f(hero.buyback_cooldown, prev.buyback_cooldown),
            radiant_score: f(map.radiant_score, prev.radiant_score),
            dire_score: f(map.dire_score, prev.dire_score),
            alive: hero.alive.0.unwrap_or(prev.alive),
            daytime: map.daytime.0.unwrap_or(prev.daytime),
        };
        // Older clients send only `gold`; split it so the death formula still has an input.
        if player.gold_reliable.0.is_none()
            && player.gold_unreliable.0.is_none()
            && player.gold.0.is_some()
        {
            tick.gold_reliable = 0;
            tick.gold_unreliable = tick.gold;
        }
        if player.gold.0.is_none()
            && (player.gold_reliable.0.is_some() || player.gold_unreliable.0.is_some())
        {
            tick.gold = tick.gold_reliable + tick.gold_unreliable;
        }
        tick.net_worth = networth::net_worth(tick.gold, &self.inventory);
        self.prev = Some(tick);
        Some(Frame {
            tick,
            inventory: self.inventory.clone(),
        })
    }
}

/// Keeps the newest frame of the current second. `push` returns the finished frame of
/// the previous second when the clock moves forward. Older seconds (late or replayed
/// packets) are returned as `Late` so the caller can upsert them without touching live state.
#[derive(Debug, Default)]
pub struct SecondBuffer {
    pending: Option<Frame>,
}

#[derive(Debug, PartialEq)]
pub enum Pushed {
    /// Same second as pending: replaced (last packet in the second wins).
    Replaced,
    /// Clock advanced: here is the finished previous second.
    Finished(Box<Frame>),
    /// First frame buffered.
    Started,
    /// Packet for an earlier second than pending.
    Late(Box<Frame>),
}

impl SecondBuffer {
    pub fn push(&mut self, frame: Frame) -> Pushed {
        match self.pending.take() {
            None => {
                self.pending = Some(frame);
                Pushed::Started
            }
            Some(p) if frame.tick.t == p.tick.t => {
                self.pending = Some(frame);
                Pushed::Replaced
            }
            Some(p) if frame.tick.t > p.tick.t => {
                self.pending = Some(frame);
                Pushed::Finished(Box::new(p))
            }
            Some(p) => {
                self.pending = Some(p);
                Pushed::Late(Box::new(frame))
            }
        }
    }

    pub fn take(&mut self) -> Option<Frame> {
        self.pending.take()
    }

    pub fn pending_t(&self) -> Option<i32> {
        self.pending.as_ref().map(|f| f.tick.t)
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    fn pkt(json: &str) -> Packet {
        Packet::from_slice(json.as_bytes()).unwrap_or_default()
    }

    #[test]
    fn fixture_normalizes_with_net_worth() {
        let p = pkt(include_str!("../tests/fixtures/gsi_in_progress.json"));
        let mut n = Normalizer::default();
        let f = n.frame(&p);
        assert!(f.is_some());
        let Some(f) = f else { return };
        assert_eq!(f.tick.t, 1090);
        assert_eq!(f.tick.last_hits, 171);
        assert_eq!(f.tick.level, 17);
        // gold 2310 + treads 1400 + blink 2250 + wand 460 + branch 55 + tp 100 (+ neutral 0)
        assert_eq!(f.tick.net_worth, 2310 + 1400 + 2250 + 460 + 55 + 100);
        assert_eq!(f.inventory.slots[1].as_deref(), Some("item_blink"));
        assert_eq!(f.inventory.slots[3], None);
        assert_eq!(f.inventory.slots[6].as_deref(), Some("item_branches"));
        assert!(f.inventory.has_tp());
    }

    #[test]
    fn forward_fills_missing_fields() {
        let mut n = Normalizer::default();
        let _ = n.frame(&pkt(
            r#"{"map":{"clock_time":10,"game_time":100},"player":{"last_hits":3,"gold":700,"gold_reliable":200,"gold_unreliable":500},"hero":{"id":11,"level":2}}"#,
        ));
        let f = n.frame(&pkt(r#"{"map":{"clock_time":11},"player":{"gold":720}}"#));
        let Some(f) = f else { panic!("frame") };
        assert_eq!(f.tick.last_hits, 3);
        assert_eq!(f.tick.level, 2);
        assert_eq!(f.tick.game_time, 100);
        assert_eq!(f.tick.gold, 720);
        assert!(f.tick.alive);
    }

    #[test]
    fn no_clock_no_frame() {
        let mut n = Normalizer::default();
        assert!(n.frame(&pkt(r#"{"player":{"gold":1}}"#)).is_none());
    }

    #[test]
    fn second_buffer_last_packet_wins() {
        let mk = |t: i32, lh: i32| Frame {
            tick: Tick {
                t,
                last_hits: lh,
                ..Tick::default()
            },
            inventory: Inventory::default(),
        };
        let mut b = SecondBuffer::default();
        assert_eq!(b.push(mk(5, 1)), Pushed::Started);
        assert_eq!(b.push(mk(5, 2)), Pushed::Replaced);
        match b.push(mk(6, 3)) {
            Pushed::Finished(f) => assert_eq!((f.tick.t, f.tick.last_hits), (5, 2)),
            other => panic!("unexpected {other:?}"),
        }
        assert!(matches!(b.push(mk(4, 0)), Pushed::Late(_)));
        assert_eq!(b.pending_t(), Some(6));
    }
}

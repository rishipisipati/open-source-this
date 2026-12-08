//! Lenient Dota 2 GSI packet parsing.
//!
//! Every section and field is optional. Unknown fields are ignored. A field with an
//! unexpected type (a string where a number belongs, an object where a section belongs)
//! becomes `None` instead of failing the whole packet; numbers sent as strings are accepted.

use serde::de::{Deserialize, DeserializeOwned, Deserializer};
use serde_json::{Map, Value};

/// A value that never fails to deserialize: wrong shapes become `None`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lenient<T>(pub Option<T>);

impl<'de, T: DeserializeOwned> Deserialize<'de> for Lenient<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Ok(Lenient(serde_json::from_value(v).ok()))
    }
}

/// Integer field: accepts JSON numbers (truncated), numeric strings and booleans.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Int(pub Option<i64>);

impl<'de> Deserialize<'de> for Int {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Ok(Int(match v {
            Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
            Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f as i64),
            Value::Bool(b) => Some(i64::from(b)),
            _ => None,
        }))
    }
}

/// Boolean field: accepts booleans, 0/1 and "true"/"false".
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flag(pub Option<bool>);

impl<'de> Deserialize<'de> for Flag {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Ok(Flag(match v {
            Value::Bool(b) => Some(b),
            Value::Number(n) => n.as_i64().map(|i| i != 0),
            Value::String(s) => match s.trim() {
                "true" | "1" => Some(true),
                "false" | "0" => Some(false),
                _ => None,
            },
            _ => None,
        }))
    }
}

/// String field: accepts strings and numbers (match ids arrive both ways).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Text(pub Option<String>);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        Ok(Text(match v {
            Value::String(s) => Some(s),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }))
    }
}

impl Int {
    pub fn i32(self) -> Option<i32> {
        self.0
            .map(|v| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Packet {
    pub provider: Lenient<Provider>,
    pub map: Lenient<MapSection>,
    pub player: Lenient<PlayerSection>,
    pub hero: Lenient<HeroSection>,
    pub items: Lenient<Map<String, Value>>,
    pub abilities: Lenient<Map<String, Value>>,
    pub auth: Lenient<Auth>,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Provider {
    pub name: Text,
    pub appid: Int,
    pub version: Int,
    pub timestamp: Int,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct MapSection {
    pub matchid: Text,
    pub game_time: Int,
    pub clock_time: Int,
    pub daytime: Flag,
    pub game_state: Text,
    pub win_team: Text,
    pub radiant_score: Int,
    pub dire_score: Int,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct PlayerSection {
    pub steamid: Text,
    pub name: Text,
    pub team_name: Text,
    pub kills: Int,
    pub deaths: Int,
    pub assists: Int,
    pub last_hits: Int,
    pub denies: Int,
    pub kill_streak: Int,
    pub gold: Int,
    pub gold_reliable: Int,
    pub gold_unreliable: Int,
    pub gold_from_hero_kills: Int,
    pub gold_from_creep_kills: Int,
    pub gold_from_income: Int,
    pub gold_from_shared: Int,
    pub gpm: Int,
    pub xpm: Int,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct HeroSection {
    pub id: Int,
    pub name: Text,
    pub level: Int,
    pub alive: Flag,
    pub respawn_seconds: Int,
    pub buyback_cost: Int,
    pub buyback_cooldown: Int,
    pub health: Int,
    pub max_health: Int,
    pub mana: Int,
    pub max_mana: Int,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Auth {
    pub token: Text,
}

/// Game states that create or update a match. Everything else (menus, hero select,
/// strategy time, spectating) only counts as a connection heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    PreGame,
    InProgress,
    PostGame,
    Other,
}

impl Packet {
    pub fn from_value(v: Value) -> Packet {
        serde_json::from_value(v).unwrap_or_default()
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Packet, serde_json::Error> {
        let v: Value = serde_json::from_slice(bytes)?;
        Ok(Self::from_value(v))
    }

    pub fn token(&self) -> Option<&str> {
        self.auth.0.as_ref().and_then(|a| a.token.0.as_deref())
    }

    pub fn phase(&self) -> Phase {
        match self.map.0.as_ref().and_then(|m| m.game_state.0.as_deref()) {
            Some("DOTA_GAMERULES_STATE_PRE_GAME") => Phase::PreGame,
            Some("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS") => Phase::InProgress,
            Some("DOTA_GAMERULES_STATE_POST_GAME") => Phase::PostGame,
            _ => Phase::Other,
        }
    }

    pub fn clock_time(&self) -> Option<i32> {
        self.map.0.as_ref().and_then(|m| m.clock_time.i32())
    }

    /// Hero id when the hero section names a real hero (id > 0).
    pub fn hero_id(&self) -> Option<i32> {
        self.hero
            .0
            .as_ref()
            .and_then(|h| h.id.i32())
            .filter(|id| *id > 0)
    }

    pub fn hero_name(&self) -> Option<&str> {
        self.hero.0.as_ref().and_then(|h| h.name.0.as_deref())
    }

    /// `map.matchid`, ignoring "0" and empty strings.
    pub fn match_key(&self) -> Option<&str> {
        self.map
            .0
            .as_ref()
            .and_then(|m| m.matchid.0.as_deref())
            .filter(|s| !s.is_empty() && *s != "0")
    }

    pub fn team(&self) -> Option<Team> {
        self.player
            .0
            .as_ref()
            .and_then(|p| p.team_name.0.as_deref())
            .and_then(Team::parse)
    }

    pub fn win_team(&self) -> Option<Team> {
        self.map
            .0
            .as_ref()
            .and_then(|m| m.win_team.0.as_deref())
            .and_then(Team::parse)
    }

    pub fn steam_id(&self) -> Option<&str> {
        self.player.0.as_ref().and_then(|p| p.steamid.0.as_deref())
    }

    /// True when the packet carries the sections a match needs (map, player, hero).
    pub fn has_game_sections(&self) -> bool {
        self.map.0.is_some() && self.player.0.is_some() && self.hero_id().is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Team {
    Radiant,
    Dire,
}

impl Team {
    pub fn parse(s: &str) -> Option<Team> {
        match s.to_ascii_lowercase().as_str() {
            "radiant" => Some(Team::Radiant),
            "dire" => Some(Team::Dire),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Team::Radiant => "radiant",
            Team::Dire => "dire",
        }
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/gsi_in_progress.json");

    #[test]
    fn parses_captured_style_payload() {
        let p = Packet::from_slice(FIXTURE.as_bytes()).unwrap_or_default();
        assert_eq!(p.phase(), Phase::InProgress);
        assert_eq!(p.clock_time(), Some(1090));
        assert_eq!(p.hero_id(), Some(11));
        assert_eq!(p.hero_name(), Some("npc_dota_hero_nevermore"));
        assert_eq!(p.match_key(), Some("8031244107"));
        assert_eq!(p.team(), Some(Team::Radiant));
        assert_eq!(p.token(), Some("3QpV1lV8mWcJ0fXo2b7yZQkq9u4tRrsA"));
        let player = p.player.0.clone().unwrap_or_default();
        assert_eq!(player.last_hits.0, Some(171));
        assert_eq!(player.gold_unreliable.0, Some(1670));
        assert!(p
            .items
            .0
            .as_ref()
            .is_some_and(|i| i.contains_key("teleport0")));
        assert!(p.has_game_sections());
    }

    #[test]
    fn missing_sections_are_fine() {
        let p = Packet::from_slice(br#"{"auth":{"token":"x"},"provider":{"name":"Dota 2"}}"#)
            .unwrap_or_default();
        assert_eq!(p.phase(), Phase::Other);
        assert_eq!(p.hero_id(), None);
        assert!(!p.has_game_sections());
        assert_eq!(p.token(), Some("x"));
    }

    #[test]
    fn wrong_types_degrade_to_none() {
        let p = Packet::from_slice(
            br#"{"map":{"clock_time":"42","matchid":8031244107,"daytime":1},
                 "player":{"kills":"oops","gold":12.7,"team2":{"player0":{}}},
                 "hero":"nope", "items": "nope", "auth":{"token":7}}"#,
        )
        .unwrap_or_default();
        assert_eq!(p.clock_time(), Some(42));
        assert_eq!(p.match_key(), Some("8031244107"));
        let player = p.player.0.clone().unwrap_or_default();
        assert_eq!(player.kills.0, None);
        assert_eq!(player.gold.0, Some(12));
        assert!(p.hero.0.is_none());
        assert!(p.items.0.is_none());
        assert_eq!(p.token(), Some("7"));
    }

    #[test]
    fn spectator_and_menu_states_are_other() {
        let p = Packet::from_slice(
            br#"{"map":{"game_state":"DOTA_GAMERULES_STATE_HERO_SELECTION","matchid":"0"}}"#,
        )
        .unwrap_or_default();
        assert_eq!(p.phase(), Phase::Other);
        assert_eq!(p.match_key(), None);
    }

    #[test]
    fn invalid_json_is_an_error() {
        assert!(Packet::from_slice(b"{not json").is_err());
    }
}

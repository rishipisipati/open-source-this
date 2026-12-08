//! Embedded hero and item tables.
//!
//! Source: the `dotaconstants` npm package (https://github.com/odota/dotaconstants),
//! MIT License, Copyright (c) OpenDota. `scripts/gen-constants.mjs` converts it into
//! `data/items.json` and `data/heroes.json` (ids, names, display names, costs, two flags).
//! Unknown names (a newer patch) cost 0 and get a display name derived from the id string.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

const ITEMS_JSON: &str = include_str!("../data/items.json");
const HEROES_JSON: &str = include_str!("../data/heroes.json");

/// Cost of a TP scroll when the table lacks it.
pub const TP_FALLBACK_COST: i32 = 100;
pub const TP_SCROLL: &str = "item_tpscroll";

#[derive(Debug, Clone, Deserialize)]
pub struct ItemInfo {
    pub id: i32,
    pub name: String,
    pub display_name: String,
    pub cost: i32,
    pub consumable: bool,
    pub neutral: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct HeroRef {
    pub id: i32,
    pub name: String,
    pub display_name: String,
}

#[derive(Deserialize)]
struct ItemsFile {
    items: Vec<ItemInfo>,
}

#[derive(Deserialize)]
struct HeroesFile {
    heroes: Vec<HeroRef>,
}

pub struct Constants {
    items: HashMap<String, ItemInfo>,
    heroes_by_id: HashMap<i32, HeroRef>,
}

static TABLE: OnceLock<Constants> = OnceLock::new();

/// The embedded table. The JSON is generated and checked by the unit tests below, so a
/// parse failure can only come from a broken regeneration; it then degrades to an empty
/// table (every item costs 0) instead of crashing the server.
pub fn table() -> &'static Constants {
    TABLE.get_or_init(|| {
        let items: Vec<ItemInfo> = serde_json::from_str::<ItemsFile>(ITEMS_JSON)
            .map(|f| f.items)
            .unwrap_or_default();
        let heroes: Vec<HeroRef> = serde_json::from_str::<HeroesFile>(HEROES_JSON)
            .map(|f| f.heroes)
            .unwrap_or_default();
        Constants {
            items: items.into_iter().map(|i| (i.name.clone(), i)).collect(),
            heroes_by_id: heroes.into_iter().map(|h| (h.id, h)).collect(),
        }
    })
}

impl Constants {
    pub fn item(&self, name: &str) -> Option<&ItemInfo> {
        self.items.get(name)
    }

    /// Cost used for net worth. Unknown items and neutral items count 0.
    pub fn item_cost(&self, name: &str) -> i32 {
        match self.items.get(name) {
            Some(i) if !i.neutral => i.cost,
            _ => 0,
        }
    }

    pub fn item_display_name(&self, name: &str) -> String {
        match self.items.get(name) {
            Some(i) => i.display_name.clone(),
            None => derive_display_name(name.strip_prefix("item_").unwrap_or(name)),
        }
    }

    /// Items that count for item timings: cost >= 1000, not consumable, not neutral.
    pub fn is_timing_item(&self, name: &str) -> bool {
        matches!(self.items.get(name), Some(i) if i.cost >= 1000 && !i.consumable && !i.neutral)
    }

    pub fn tp_cost(&self) -> i32 {
        self.items
            .get(TP_SCROLL)
            .map(|i| i.cost)
            .filter(|c| *c > 0)
            .unwrap_or(TP_FALLBACK_COST)
    }

    pub fn hero(&self, id: i32) -> Option<&HeroRef> {
        self.heroes_by_id.get(&id)
    }

    /// Hero reference for API output; unknown ids keep the GSI name and derive a display name.
    pub fn hero_ref(&self, id: i32, npc_name: &str) -> HeroRef {
        match self.heroes_by_id.get(&id) {
            Some(h) => h.clone(),
            None => HeroRef {
                id,
                name: npc_name.to_string(),
                display_name: derive_display_name(
                    npc_name.strip_prefix("npc_dota_hero_").unwrap_or(npc_name),
                ),
            },
        }
    }

    pub fn hero_count(&self) -> usize {
        self.heroes_by_id.len()
    }

    pub fn item_count(&self) -> usize {
        self.items.len()
    }
}

/// `black_king_bar` -> `Black King Bar`.
pub fn derive_display_name(key: &str) -> String {
    key.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    #[test]
    fn table_loads() {
        let t = table();
        assert!(t.item_count() > 300);
        assert!(t.hero_count() > 100);
        assert_eq!(t.item_cost("item_blink"), 2250);
        assert_eq!(t.item_display_name("item_blink"), "Blink Dagger");
        assert_eq!(t.tp_cost(), 100);
        assert_eq!(
            t.hero(11).map(|h| h.display_name.as_str()),
            Some("Shadow Fiend")
        );
    }

    #[test]
    fn unknown_names_are_lenient() {
        let t = table();
        assert_eq!(t.item_cost("item_from_next_patch"), 0);
        assert_eq!(
            t.item_display_name("item_from_next_patch"),
            "From Next Patch"
        );
        let h = t.hero_ref(999, "npc_dota_hero_new_guy");
        assert_eq!(h.display_name, "New Guy");
    }

    #[test]
    fn timing_items_exclude_consumables_and_cheap() {
        let t = table();
        assert!(t.is_timing_item("item_black_king_bar"));
        assert!(!t.is_timing_item("item_tpscroll"));
        assert!(!t.is_timing_item("item_bottle"));
        assert!(!t.is_timing_item("item_magic_wand"));
    }
}

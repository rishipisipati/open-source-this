//! Net worth = current gold + cost of every held item (slots, backpack, stash, TP).
//! Neutral items and unknown items count 0. Charges are ignored (a 3-charge TP stack
//! counts one scroll), which matches how Dota's own net-worth display treats stacks closely enough.

use crate::constants::table;
use crate::tick::Inventory;

pub fn items_value(inv: &Inventory) -> i32 {
    let t = table();
    inv.slots
        .iter()
        .chain(inv.stash.iter())
        .chain(std::iter::once(&inv.teleport))
        .filter_map(|s| s.as_deref())
        .map(|name| t.item_cost(name))
        .fold(0i32, i32::saturating_add)
}

pub fn net_worth(gold: i32, inv: &Inventory) -> i32 {
    gold.max(0).saturating_add(items_value(inv))
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    fn inv(slots: &[&str]) -> Inventory {
        let mut i = Inventory::default();
        for (k, s) in slots.iter().enumerate().take(9) {
            i.slots[k] = Some((*s).to_string());
        }
        i
    }

    #[test]
    fn sums_known_items() {
        let i = inv(&["item_blink", "item_power_treads"]);
        assert_eq!(net_worth(1000, &i), 1000 + 2250 + 1400);
    }

    #[test]
    fn stash_and_tp_count_neutral_does_not() {
        let mut i = Inventory::default();
        i.stash[0] = Some("item_black_king_bar".into());
        i.teleport = Some("item_tpscroll".into());
        i.neutral = Some("item_blink".into()); // even a priced item in neutral0 counts 0
        assert_eq!(net_worth(0, &i), 4050 + 100);
    }

    #[test]
    fn unknown_items_cost_zero_and_negative_gold_clamps() {
        let i = inv(&["item_not_in_table"]);
        assert_eq!(net_worth(-5, &i), 0);
    }
}

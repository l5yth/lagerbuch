// SPDX-FileCopyrightText: 2026-2027 l5yth
// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The free and used slots of each storage compartment.
//!
//! Syndicator writes every slot of a bag or tab, up to the size the game
//! reports, and stores an empty slot as an empty table. Counting those
//! entries needs the layout, because shape alone cannot tell a free slot: a
//! bag position without a bag is an empty table as well, and so is the
//! `slots` member of a tab the addon has not scanned yet. Items are found at
//! any depth (see [`crate::inventory`]); slots are read from this fixed
//! layout:
//!
//! ```text
//! slot field         bags, bank, bankTabs, void; the bank of a guild or warband
//! └── container      a bag, a tab or a void page
//!     └── slot list  the container's `slots` member if that is a table,
//!         │          else the container itself
//!         └── slot   a table: used with a numeric `itemID`, free without
//! ```
//!
//! A value that is not a table is neither a container nor a slot.

use super::Location;
use crate::lua::{Table, Value};

/// The slot fields of a character, by the location they fill.
///
/// The bank has two fields: `bank` holds the bags of the old bank, `bankTabs`
/// the tabs that replaced them.
const SLOT_FIELDS: [(Location, &[&str]); 3] = [
    (Location::Bags, &["bags"]),
    (Location::Bank, &["bank", "bankTabs"]),
    (Location::Void, &["void"]),
];

/// The slots the addon recorded in one storage compartment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Slots {
    /// Slots without an item.
    pub free: u64,
    /// Slots that hold an item.
    pub used: u64,
}

impl Slots {
    /// Returns the free slots, or `None` if the addon recorded no slot at all.
    ///
    /// `None` means unknown: a bank never opened, void storage never visited,
    /// a guild bank without a viewable tab. A full compartment is `Some(0)`.
    pub fn known_free(self) -> Option<u64> {
        (self.free > 0 || self.used > 0).then_some(self.free)
    }
}

/// Counts the slots of a character's bags, bank and void storage, in that
/// order.
///
/// `character` is the character's entry in `Characters`.
pub(super) fn of_character(character: &Value) -> Vec<(Location, Slots)> {
    let fields = |names: &[&str]| count(names.iter().map(|name| character.get(name)));
    SLOT_FIELDS
        .iter()
        .map(|&(location, names)| (location, fields(names)))
        .collect()
}

/// Counts the slots of every container in `fields` together.
///
/// Each element is the value of one slot field, or `None` where the holder
/// lacks it. The fields of one compartment are counted in one call: a
/// character's `bank` and `bankTabs`, or the `bank` of every warband entry.
pub(super) fn count<'a>(fields: impl IntoIterator<Item = Option<&'a Value>>) -> Slots {
    let mut slots = Slots::default();
    let containers = fields
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
        .flat_map(Table::values)
        .filter_map(Value::as_table);
    for container in containers {
        // A tab keeps its slots in `slots`; a bag or a void page is the list
        // of its slots itself.
        let list = container.get("slots").and_then(Value::as_table);
        let entries = list.unwrap_or(container).values();
        for slot in entries.filter_map(Value::as_table) {
            // The same test that makes a table an item in `collect`.
            if slot.get("itemID").and_then(Value::as_f64).is_some() {
                slots.used += 1;
            } else {
                slots.free += 1;
            }
        }
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Inventory;
    use crate::lua;

    /// A small file in Syndicator's layout that holds the odd cases.
    const EDGE_CASES: &str = include_str!("../../tests/fixtures/edge-cases.lua");

    fn inventory(source: &str) -> Inventory {
        let root = lua::parse(source.as_bytes()).expect("the source should parse");
        Inventory::from_lua(&root).expect("the source should hold data")
    }

    fn slots(free: u64, used: u64) -> Slots {
        Slots { free, used }
    }

    #[test]
    fn a_character_has_bag_bank_and_void_slots() {
        let inventory = inventory(EDGE_CASES);
        let hilda = &inventory.characters[inventory.find("Hilda Kupferkessel-RP").unwrap()];
        // Bags: one free slot in the first bag; the second position holds no
        // bag. Bank: two items on a tab, one in the old bank, and a second
        // tab never scanned. Void: an item, a free slot and a number.
        assert_eq!(
            hilda.slots,
            [
                (Location::Bags, slots(1, 2)),
                (Location::Bank, slots(0, 3)),
                (Location::Void, slots(1, 1)),
            ]
        );
    }

    #[test]
    fn a_character_without_slot_fields_has_empty_compartments() {
        let inventory = inventory(EDGE_CASES);
        let elsewhere = &inventory.characters[0];
        assert_eq!(
            elsewhere.slots,
            [
                (Location::Bags, Slots::default()),
                (Location::Bank, Slots::default()),
                (Location::Void, Slots::default()),
            ]
        );
    }

    #[test]
    fn guild_tabs_without_recorded_slots_add_nothing() {
        let inventory = inventory(EDGE_CASES);
        // "Anonymous-RP" has no bank at all.
        assert_eq!(inventory.guilds[0].slots, Slots::default());
        // "Zur Probe-RP" has one full tab and one the character cannot view.
        assert_eq!(inventory.guilds[1].slots, slots(0, 1));
    }

    #[test]
    fn the_warband_sums_its_entries() {
        assert_eq!(inventory(EDGE_CASES).warband.slots, slots(2, 1));
    }

    #[test]
    fn values_that_are_not_tables_are_neither_containers_nor_slots() {
        let source = r#"SYNDICATOR_DATA = { ["Characters"] = { ["A-B"] = {
["bags"] = { 5, "x", { 1, "two", {}, { ["itemID"] = 7 } }, { ["slots"] = 3, {} } },
["bank"] = "closed",
["void"] = { { ["slots"] = { {}, { ["itemID"] = "seven" } } } },
} } }"#;
        // The last bag has a `slots` member that is no table, so its own
        // values are its slots. An `itemID` that is no number is no item.
        assert_eq!(
            inventory(source).characters[0].slots,
            [
                (Location::Bags, slots(2, 1)),
                (Location::Bank, Slots::default()),
                (Location::Void, slots(2, 0)),
            ]
        );
    }

    #[test]
    fn unknown_is_told_apart_from_full() {
        assert_eq!(Slots::default().known_free(), None);
        assert_eq!(slots(0, 3).known_free(), Some(0));
        assert_eq!(slots(2, 0).known_free(), Some(2));
        assert_eq!(slots(1, 1).known_free(), Some(1));
    }
}

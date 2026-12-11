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

//! The inventory that the Syndicator addon records.
//!
//! Syndicator is the storage backend of the Baganator bag addon. It keeps
//! everything in one global, `SYNDICATOR_DATA`:
//!
//! ```text
//! SYNDICATOR_DATA
//! ├── Characters["Name-Realm"]
//! │   ├── details        name, realm, guild, class, race, faction
//! │   ├── money          copper
//! │   ├── bags           list of bags, each a list of slots
//! │   ├── bank, bankTabs bank slots, old and new layout
//! │   ├── mail, auctions, void
//! │   ├── equipped       worn gear
//! │   └── containerInfo  the bag items themselves
//! ├── Guilds["Guild-Realm"]   details, money, bank
//! └── Warband[n]              money, bank
//! ```
//!
//! [`Inventory::from_lua`] turns that tree into flat lists of [`Stack`]s per
//! holder. Item tables are recognised by their `itemID` field wherever they
//! sit below a known field, so the nesting of bags, tabs and slots does not
//! have to match one particular version of the addon.
//!
//! Free slots are the exception: [`slots`] counts them from a fixed layout,
//! because an empty slot and a bag position without a bag look alike.

pub mod slots;

use crate::lua::{Table, Value};
use slots::Slots;
use std::collections::BTreeMap;
use std::fmt;

/// Where an item sits.
///
/// The order of the variants is the order in which locations are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Location {
    /// Carried in a bag.
    Bags,
    /// In the character's own bank.
    Bank,
    /// Attached to a mail in the mailbox.
    Mail,
    /// Listed on the auction house.
    Auctions,
    /// Worn, or equipped as a bag. Syndicator counts both as equipped.
    Equipped,
    /// In void storage.
    Void,
    /// In the bank of the character's guild.
    GuildBank,
    /// In the account-wide warband bank.
    WarbandBank,
}

impl Location {
    /// Every location, in listing order.
    pub const ALL: [Location; 8] = [
        Location::Bags,
        Location::Bank,
        Location::Mail,
        Location::Auctions,
        Location::Equipped,
        Location::Void,
        Location::GuildBank,
        Location::WarbandBank,
    ];

    /// Short lower-case identifier, used on the command line and in JSON.
    pub fn id(self) -> &'static str {
        match self {
            Location::Bags => "bags",
            Location::Bank => "bank",
            Location::Mail => "mail",
            Location::Auctions => "auctions",
            Location::Equipped => "equipped",
            Location::Void => "void",
            Location::GuildBank => "guild",
            Location::WarbandBank => "warband",
        }
    }

    /// Looks a location up by its [`id`](Location::id).
    pub fn from_id(id: &str) -> Option<Location> {
        Location::ALL
            .into_iter()
            .find(|location| location.id() == id)
    }
}

/// One stack of an item, as the addon recorded it in one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stack {
    /// Item id of the game.
    pub id: u64,
    /// Display name, taken from the item link. `item:<id>` if there is none.
    pub name: String,
    /// Quality tier: 0 poor, 1 common, 2 uncommon, 3 rare, 4 epic and up.
    pub quality: u8,
    /// Whether the item is bound and cannot change hands.
    pub bound: bool,
    /// Number of pieces in the stack.
    pub count: u64,
    /// Where the stack sits.
    pub location: Location,
}

/// A character and everything it holds itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    /// Key in the file: `Name-Realm`.
    pub key: String,
    /// Character name.
    pub name: String,
    /// Realm name.
    pub realm: String,
    /// Key of the character's guild in [`Inventory::guilds`], if it has one.
    pub guild: Option<String>,
    /// Class token as the game reports it, for example `WARRIOR`.
    pub class: String,
    /// Race name.
    pub race: String,
    /// Faction name.
    pub faction: String,
    /// Money in copper.
    pub money: u64,
    /// Every recorded stack, in file order.
    pub stacks: Vec<Stack>,
    /// Slots of the bags, the bank and void storage, in that order.
    pub slots: Vec<(Location, Slots)>,
}

/// A store shared between characters: a guild bank or the warband bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    /// Key in the file: `Guild-Realm` for a guild, empty for the warband.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Realm name. Empty for the warband.
    pub realm: String,
    /// Money in copper.
    pub money: u64,
    /// Every recorded stack, in file order.
    pub stacks: Vec<Stack>,
    /// Slots of all its tabs.
    pub slots: Slots,
}

/// One item as one holder owns it: all its stacks merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Item id of the game.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Quality tier, see [`Stack::quality`].
    pub quality: u8,
    /// Whether the pieces are bound.
    pub bound: bool,
    /// Pieces per location, in [`Location`] order, without empty locations.
    pub places: Vec<(Location, u64)>,
    /// Pieces of each stack, by location in the order of
    /// [`places`](Item::places); within a location, largest first.
    pub stacks: Vec<(Location, Vec<u64>)>,
}

impl Item {
    /// Total number of pieces across all places.
    ///
    /// Sums saturate, here and wherever counts are added up: a corrupt file
    /// with absurd numbers yields the largest value instead of an overflow.
    pub fn count(&self) -> u64 {
        let counts = self.places.iter().map(|(_, count)| *count);
        counts.fold(0, u64::saturating_add)
    }
}

/// Why an inventory could not be built or queried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file has no `SYNDICATOR_DATA` table, so it is not Syndicator's.
    NoData,
    /// No character matches the query.
    UnknownCharacter {
        /// What was asked for.
        query: String,
        /// Keys of the characters the file does contain.
        known: Vec<String>,
    },
    /// The query names a character that exists on several realms.
    AmbiguousCharacter {
        /// What was asked for.
        query: String,
        /// Keys of all characters that match.
        matches: Vec<String>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoData => formatter.write_str(
                "no SYNDICATOR_DATA table found; expected Syndicator.lua from \
                 WTF/Account/<account>/SavedVariables",
            ),
            Error::UnknownCharacter { query, known } => write!(
                formatter,
                "no character matches '{query}'; the file has: {}",
                known.join(", ")
            ),
            Error::AmbiguousCharacter { query, matches } => write!(
                formatter,
                "'{query}' matches several characters; use one of: {}",
                matches.join(", ")
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Everything one `Syndicator.lua` records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    /// All characters, sorted by key.
    pub characters: Vec<Character>,
    /// All guild banks, sorted by key.
    pub guilds: Vec<Pool>,
    /// The warband bank. Empty if the file has none.
    pub warband: Pool,
}

/// Fields of a character table that hold items, and what each one means.
const CHARACTER_FIELDS: [(&str, Location); 8] = [
    ("bags", Location::Bags),
    ("bank", Location::Bank),
    ("bankTabs", Location::Bank),
    ("mail", Location::Mail),
    ("auctions", Location::Auctions),
    ("equipped", Location::Equipped),
    ("containerInfo", Location::Equipped),
    ("void", Location::Void),
];

impl Inventory {
    /// Builds the inventory from a parsed `Syndicator.lua`.
    ///
    /// `root` is what [`crate::lua::parse`] returns. Unknown fields are
    /// ignored and missing ones read as empty, so files written by older or
    /// newer versions of the addon still load.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoData`] if `root` has no `SYNDICATOR_DATA` table.
    pub fn from_lua(root: &Table) -> Result<Inventory, Error> {
        let data = root
            .get("SYNDICATOR_DATA")
            .and_then(Value::as_table)
            .ok_or(Error::NoData)?;
        // Lua writes tables in hash order, which changes between saves.
        // Sorting by key keeps the output stable.
        let mut characters: Vec<Character> = named(data.get("Characters"))
            .map(|(key, value)| character(key, value))
            .collect();
        characters.sort_by(|a, b| a.key.cmp(&b.key));
        let mut guilds: Vec<Pool> = named(data.get("Guilds"))
            .map(|(key, value)| guild(key, value))
            .collect();
        guilds.sort_by(|a, b| a.key.cmp(&b.key));
        let mut warband = Pool {
            key: String::new(),
            name: "Warband".to_string(),
            realm: String::new(),
            money: 0,
            stacks: Vec::new(),
            slots: Slots::default(),
        };
        let warbands = data.get("Warband").and_then(Value::as_table);
        for entry in warbands.into_iter().flat_map(Table::values) {
            warband.money = warband.money.saturating_add(money(entry));
            collect(
                entry.get("bank"),
                Location::WarbandBank,
                &mut warband.stacks,
            );
        }
        let banks = warbands.into_iter().flat_map(Table::values);
        warband.slots = slots::count(banks.map(|entry| entry.get("bank")));
        Ok(Inventory {
            characters,
            guilds,
            warband,
        })
    }

    /// Finds a character and returns its index in [`Inventory::characters`].
    ///
    /// `query` is either the exact key (`Name-Realm`) or just the character
    /// name, compared without regard to case.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownCharacter`] if nothing matches and
    /// [`Error::AmbiguousCharacter`] if a bare name exists on several realms.
    pub fn find(&self, query: &str) -> Result<usize, Error> {
        if let Some(index) = self.characters.iter().position(|c| c.key == query) {
            return Ok(index);
        }
        let wanted = query.to_lowercase();
        let matches: Vec<usize> = (0..self.characters.len())
            .filter(|&index| self.characters[index].name.to_lowercase() == wanted)
            .collect();
        let key = |index: usize| self.characters[index].key.clone();
        match matches.as_slice() {
            [index] => Ok(*index),
            [] => Err(Error::UnknownCharacter {
                query: query.to_string(),
                known: (0..self.characters.len()).map(key).collect(),
            }),
            several => Err(Error::AmbiguousCharacter {
                query: query.to_string(),
                matches: several.iter().copied().map(key).collect(),
            }),
        }
    }

    /// Returns the guild banks of the given characters, each one once, in
    /// [`Inventory::guilds`] order. Indices out of range are ignored.
    pub fn guilds_of(&self, characters: &[usize]) -> Vec<&Pool> {
        let wanted: Vec<&str> = characters
            .iter()
            .filter_map(|&index| self.characters.get(index)?.guild.as_deref())
            .collect();
        self.guilds
            .iter()
            .filter(|guild| wanted.contains(&guild.key.as_str()))
            .collect()
    }
}

/// Merges stacks into one [`Item`] per distinct item.
///
/// Only stacks in one of `locations` are counted. Two stacks are the same
/// item if id, name and bound state agree; the name is part of the identity
/// because randomly enchanted gear shares one id across different names.
/// Each item keeps the pieces of its stacks per location, largest first, and
/// their sum per location. The result is sorted by name without regard to
/// case, then by id.
pub fn items(stacks: &[Stack], locations: &[Location]) -> Vec<Item> {
    let mut merged: BTreeMap<(String, u64, bool), Item> = BTreeMap::new();
    for stack in stacks {
        if !locations.contains(&stack.location) {
            continue;
        }
        let key = (stack.name.to_lowercase(), stack.id, stack.bound);
        let item = merged.entry(key).or_insert_with(|| Item {
            id: stack.id,
            name: stack.name.clone(),
            quality: stack.quality,
            bound: stack.bound,
            places: Vec::new(),
            stacks: Vec::new(),
        });
        match item.stacks.iter_mut().find(|(l, _)| *l == stack.location) {
            Some((_, counts)) => counts.push(stack.count),
            None => item.stacks.push((stack.location, vec![stack.count])),
        }
    }
    let mut items: Vec<Item> = merged.into_values().collect();
    for item in &mut items {
        item.stacks.sort_by_key(|(location, _)| *location);
        for (_, counts) in &mut item.stacks {
            // Largest first, so the order says nothing about slot positions.
            counts.sort_unstable_by(|a, b| b.cmp(a));
        }
        let sum = |counts: &[u64]| counts.iter().copied().fold(0, u64::saturating_add);
        let places = item.stacks.iter().map(|(l, counts)| (*l, sum(counts)));
        item.places = places.collect();
    }
    items
}

/// Iterates over the string-keyed entries of `value` if it is a table.
fn named(value: Option<&Value>) -> impl Iterator<Item = (&str, &Value)> {
    let table = value.and_then(Value::as_table);
    table.into_iter().flat_map(Table::named)
}

/// Reads the string field `name` of an optional table; empty if absent.
fn text(table: Option<&Value>, name: &str) -> String {
    let value = table.and_then(|t| t.get(name)).and_then(Value::as_str);
    value.unwrap_or_default().to_string()
}

/// Reads the `money` field of a holder table; zero if absent.
fn money(holder: &Value) -> u64 {
    // A float-to-integer cast saturates and maps NaN to zero, so a negative
    // or nonsensical amount cannot wrap around.
    holder.get("money").and_then(Value::as_f64).unwrap_or(0.0) as u64
}

/// Builds a character from its entry in `Characters`.
fn character(key: &str, value: &Value) -> Character {
    let details = value.get("details");
    // The key is `Name-Realm`. It is the fallback when `details` is absent.
    let (key_name, key_realm) = key.rsplit_once('-').unwrap_or((key, ""));
    let or = |found: String, fallback: &str| {
        if found.is_empty() {
            fallback.to_string()
        } else {
            found
        }
    };
    let mut stacks = Vec::new();
    for (field, location) in CHARACTER_FIELDS {
        collect(value.get(field), location, &mut stacks);
    }
    Character {
        key: key.to_string(),
        name: or(text(details, "character"), key_name),
        realm: or(text(details, "realm"), key_realm),
        guild: Some(text(details, "guild")).filter(|guild| !guild.is_empty()),
        class: text(details, "className"),
        race: text(details, "race"),
        faction: text(details, "faction"),
        money: money(value),
        stacks,
        slots: slots::of_character(value),
    }
}

/// Builds a guild bank from its entry in `Guilds`.
fn guild(key: &str, value: &Value) -> Pool {
    let details = value.get("details");
    let name = text(details, "guild");
    let mut stacks = Vec::new();
    collect(value.get("bank"), Location::GuildBank, &mut stacks);
    Pool {
        key: key.to_string(),
        name: if name.is_empty() {
            key.to_string()
        } else {
            name
        },
        realm: text(details, "realm"),
        money: money(value),
        stacks,
        slots: slots::count([value.get("bank")]),
    }
}

/// Appends every item found at or below `value` to `out`.
///
/// A table with an `itemID` is an item. Any other table is a container of
/// some kind (a bag, a tab, a list of slots, an empty slot) and is searched.
/// The recursion is bounded by [`crate::lua::MAX_DEPTH`].
fn collect(value: Option<&Value>, location: Location, out: &mut Vec<Stack>) {
    let Some(table) = value.and_then(Value::as_table) else {
        return;
    };
    match table.get("itemID").and_then(Value::as_f64) {
        Some(id) => out.push(stack(table, id as u64, location)),
        None => table
            .values()
            .for_each(|child| collect(Some(child), location, out)),
    }
}

/// Builds a stack from an item table.
fn stack(table: &Table, id: u64, location: Location) -> Stack {
    let number = |name: &str| table.get(name).and_then(Value::as_f64);
    let link = table.get("itemLink").and_then(Value::as_str);
    let name = link.and_then(link_name).map(str::to_string);
    Stack {
        id,
        name: name.unwrap_or_else(|| format!("item:{id}")),
        quality: number("quality").map_or(1, |quality| quality as u8),
        bound: table.get("isBound") == Some(&Value::Bool(true)),
        count: number("itemCount").map_or(1, |count| count as u64),
        location,
    }
}

/// Extracts the display name from an item hyperlink.
///
/// A link looks like `|cnIQ1:|Hitem:6948:…:|h[Hearthstone]|h|r`. Everything
/// but the text between `|h[` and `]|h` is dropped. That includes the crafter
/// id (`Player-…`) which the game embeds in the link of every crafted item.
fn link_name(link: &str) -> Option<&str> {
    let start = link.find("|h[")? + 3;
    let end = link.rfind("]|h")?;
    link.get(start..end).filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua;

    /// A small file in Syndicator's layout that holds the odd cases.
    const SOURCE: &str = include_str!("../tests/fixtures/edge-cases.lua");

    fn inventory() -> Inventory {
        let root = lua::parse(SOURCE.as_bytes()).expect("the sample should parse");
        Inventory::from_lua(&root).expect("the sample should hold data")
    }

    fn hilda(inventory: &Inventory) -> &Character {
        &inventory.characters[inventory.find("Hilda Kupferkessel-RP").unwrap()]
    }

    #[test]
    fn locations_round_trip_through_their_ids() {
        for location in Location::ALL {
            assert_eq!(Location::from_id(location.id()), Some(location));
        }
        assert_eq!(Location::from_id("Bags"), None);
        assert_eq!(Location::from_id(""), None);
    }

    #[test]
    fn a_file_without_syndicator_data_is_rejected() {
        let root = lua::parse(b"OTHER = {}").unwrap();
        assert_eq!(Inventory::from_lua(&root), Err(Error::NoData));
        let root = lua::parse(b"SYNDICATOR_DATA = 1").unwrap();
        assert_eq!(Inventory::from_lua(&root), Err(Error::NoData));
    }

    #[test]
    fn an_empty_data_table_is_an_empty_inventory() {
        let root = lua::parse(b"SYNDICATOR_DATA = {}").unwrap();
        let inventory = Inventory::from_lua(&root).unwrap();
        assert!(inventory.characters.is_empty());
        assert!(inventory.guilds.is_empty());
        assert_eq!(inventory.warband.money, 0);
        assert!(inventory.warband.stacks.is_empty());
    }

    #[test]
    fn characters_are_sorted_by_key() {
        let keys: Vec<String> = inventory()
            .characters
            .into_iter()
            .map(|character| character.key)
            .collect();
        assert_eq!(
            keys,
            [
                "Hilda Kupferkessel-Elsewhere",
                "Hilda Kupferkessel-RP",
                "Solo"
            ]
        );
    }

    #[test]
    fn character_details_are_read() {
        let inventory = inventory();
        let hilda = hilda(&inventory);
        assert_eq!(hilda.name, "Hilda Kupferkessel");
        assert_eq!(hilda.realm, "RP");
        assert_eq!(hilda.guild.as_deref(), Some("Zur Probe-RP"));
        assert_eq!(hilda.class, "WARRIOR");
        assert_eq!(hilda.race, "Dwarf");
        assert_eq!(hilda.faction, "Alliance");
        assert_eq!(hilda.money, 12345);
    }

    #[test]
    fn missing_details_fall_back_to_the_key() {
        let inventory = inventory();
        let other = &inventory.characters[0];
        assert_eq!(other.name, "Hilda Kupferkessel");
        assert_eq!(other.realm, "Elsewhere");
        assert_eq!(other.guild, None);
        assert_eq!(other.class, "");
        assert_eq!(other.money, 0, "a negative amount reads as zero");
        assert!(other.stacks.is_empty());
        let solo = &inventory.characters[2];
        assert_eq!((solo.name.as_str(), solo.realm.as_str()), ("Solo", ""));
    }

    #[test]
    fn stacks_carry_location_and_defaults() {
        let inventory = inventory();
        let stacks = &hilda(&inventory).stacks;
        let found: Vec<(u64, &str, u64, Location)> = stacks
            .iter()
            .map(|s| (s.id, s.name.as_str(), s.count, s.location))
            .collect();
        assert_eq!(
            found,
            [
                (2770, "Copper Ore", 20, Location::Bags),
                (2770, "Copper Ore", 5, Location::Bags),
                (9779, "Bandit Cloak of the Bear", 1, Location::Bank),
                (2770, "Copper Ore", 3, Location::Bank),
                (9779, "Bandit Cloak of the Owl", 1, Location::Bank),
                (4240, "Woolen Bag", 2, Location::Mail),
                (10938, "Lesser Magic Essence", 7, Location::Auctions),
                (6786, "item:6786", 1, Location::Equipped),
                (4240, "Woolen Bag", 1, Location::Equipped),
                (111, "item:111", 1, Location::Void),
            ]
        );
        // Quality defaults to common, bound to false.
        assert_eq!(stacks[1].quality, 1);
        assert!(!stacks[1].bound);
        assert_eq!(stacks[2].quality, 2);
        assert!(stacks[2].bound);
    }

    #[test]
    fn item_names_never_carry_the_link() {
        let inventory = inventory();
        for stack in &hilda(&inventory).stacks {
            assert!(!stack.name.contains("Player-"), "{}", stack.name);
            assert!(!stack.name.contains('|'), "{}", stack.name);
        }
    }

    #[test]
    fn link_names() {
        assert_eq!(link_name("|Hitem:1|h[Name]|h|r"), Some("Name"));
        assert_eq!(link_name("|h[A [B] C]|h"), Some("A [B] C"));
        assert_eq!(link_name("|h[]|h"), None);
        assert_eq!(link_name("]|h|h["), None);
        assert_eq!(link_name("|h[open"), None);
        assert_eq!(link_name("plain"), None);
    }

    #[test]
    fn guilds_and_warband_are_read() {
        let inventory = inventory();
        let names: Vec<&str> = inventory.guilds.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Anonymous-RP", "Zur Probe"]);
        let guild = &inventory.guilds[1];
        assert_eq!((guild.realm.as_str(), guild.money), ("RP", 88));
        assert_eq!(guild.stacks.len(), 1);
        assert_eq!(guild.stacks[0].location, Location::GuildBank);
        assert_eq!(guild.stacks[0].count, 40);
        // Several warbands add up.
        assert_eq!(inventory.warband.money, 101);
        assert_eq!(inventory.warband.stacks.len(), 1);
        assert_eq!(inventory.warband.stacks[0].location, Location::WarbandBank);
    }

    #[test]
    fn find_by_key_and_by_name() {
        let inventory = inventory();
        assert_eq!(inventory.find("Hilda Kupferkessel-RP"), Ok(1));
        assert_eq!(inventory.find("solo"), Ok(2));
        assert_eq!(
            inventory.find("hilda kupferkessel"),
            Err(Error::AmbiguousCharacter {
                query: "hilda kupferkessel".into(),
                matches: vec![
                    "Hilda Kupferkessel-Elsewhere".into(),
                    "Hilda Kupferkessel-RP".into()
                ],
            })
        );
        assert_eq!(
            inventory.find("Nobody"),
            Err(Error::UnknownCharacter {
                query: "Nobody".into(),
                known: vec![
                    "Hilda Kupferkessel-Elsewhere".into(),
                    "Hilda Kupferkessel-RP".into(),
                    "Solo".into()
                ],
            })
        );
    }

    #[test]
    fn errors_explain_themselves() {
        let inventory = inventory();
        assert!(Error::NoData.to_string().contains("SYNDICATOR_DATA"));
        let unknown = inventory.find("Nobody").unwrap_err().to_string();
        assert_eq!(
            unknown,
            "no character matches 'Nobody'; the file has: \
             Hilda Kupferkessel-Elsewhere, Hilda Kupferkessel-RP, Solo"
        );
        let ambiguous = inventory.find("Hilda Kupferkessel").unwrap_err();
        assert_eq!(
            ambiguous.to_string(),
            "'Hilda Kupferkessel' matches several characters; use one of: \
             Hilda Kupferkessel-Elsewhere, Hilda Kupferkessel-RP"
        );
        let boxed: Box<dyn std::error::Error> = Box::new(ambiguous);
        assert!(boxed.to_string().contains("several"));
    }

    #[test]
    fn guilds_of_selected_characters() {
        let inventory = inventory();
        let keys = |characters: &[usize]| -> Vec<&str> {
            let guilds = inventory.guilds_of(characters);
            guilds.iter().map(|guild| guild.key.as_str()).collect()
        };
        assert_eq!(keys(&[1]), ["Zur Probe-RP"]);
        assert_eq!(keys(&[1, 1]), ["Zur Probe-RP"]);
        assert!(keys(&[0]).is_empty(), "no guild");
        assert!(keys(&[2]).is_empty(), "guild not in the file");
        assert!(keys(&[99]).is_empty(), "index out of range");
    }

    #[test]
    fn items_merge_stacks_per_location() {
        let inventory = inventory();
        let merged = items(&hilda(&inventory).stacks, &Location::ALL);
        let totals: Vec<(&str, u64)> = merged
            .iter()
            .map(|item| (item.name.as_str(), item.count()))
            .collect();
        assert_eq!(
            totals,
            [
                ("Bandit Cloak of the Bear", 1),
                ("Bandit Cloak of the Owl", 1),
                ("Copper Ore", 28),
                ("item:111", 1),
                ("item:6786", 1),
                ("Lesser Magic Essence", 7),
                ("Woolen Bag", 3),
            ]
        );
        assert_eq!(
            merged[2].places,
            [(Location::Bags, 25), (Location::Bank, 3)]
        );
        assert_eq!(
            merged[2].stacks,
            [(Location::Bags, vec![20, 5]), (Location::Bank, vec![3])]
        );
        assert_eq!(
            merged[6].places,
            [(Location::Mail, 2), (Location::Equipped, 1)]
        );
        assert_eq!(
            merged[6].stacks,
            [(Location::Mail, vec![2]), (Location::Equipped, vec![1])]
        );
    }

    #[test]
    fn items_keep_their_stacks_largest_first() {
        let stack = |count, location| Stack {
            id: 1,
            name: "Thing".into(),
            quality: 1,
            bound: false,
            count,
            location,
        };
        let stacks = [
            stack(2, Location::Mail),
            stack(5, Location::Bags),
            stack(1, Location::Bags),
            stack(7, Location::Bags),
        ];
        let merged = items(&stacks, &Location::ALL);
        assert_eq!(
            merged[0].stacks,
            [(Location::Bags, vec![7, 5, 1]), (Location::Mail, vec![2])]
        );
        assert_eq!(
            merged[0].places,
            [(Location::Bags, 13), (Location::Mail, 2)]
        );
        assert_eq!(merged[0].count(), 15);
    }

    #[test]
    fn items_respect_the_location_filter() {
        let inventory = inventory();
        let merged = items(&hilda(&inventory).stacks, &[Location::Bank]);
        let names: Vec<&str> = merged.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Bandit Cloak of the Bear",
                "Bandit Cloak of the Owl",
                "Copper Ore"
            ]
        );
        assert_eq!(merged[2].count(), 3);
        assert_eq!(merged[2].stacks, [(Location::Bank, vec![3])]);
        assert!(items(&hilda(&inventory).stacks, &[]).is_empty());
    }

    #[test]
    fn bound_and_unbound_pieces_stay_apart() {
        let stack = |bound| Stack {
            id: 1,
            name: "Thing".into(),
            quality: 1,
            bound,
            count: 2,
            location: Location::Bags,
        };
        let merged = items(&[stack(true), stack(false), stack(true)], &Location::ALL);
        let found: Vec<(bool, u64)> = merged.iter().map(|i| (i.bound, i.count())).collect();
        assert_eq!(found, [(false, 2), (true, 4)]);
    }

    #[test]
    fn absurd_counts_saturate_instead_of_overflowing() {
        let source = br#"SYNDICATOR_DATA = {
["Characters"] = { ["A-B"] = { ["bags"] = {
{ ["itemID"] = 1, ["itemCount"] = 1e308 }, { ["itemID"] = 1, ["itemCount"] = 1e308 },
}, ["mail"] = { { ["itemID"] = 1, ["itemCount"] = 1e308 } } } },
["Warband"] = { { ["money"] = 1e308 }, { ["money"] = 1e308 } },
}"#;
        let inventory = Inventory::from_lua(&lua::parse(source).unwrap()).unwrap();
        assert_eq!(inventory.warband.money, u64::MAX);
        let merged = items(&inventory.characters[0].stacks, &Location::ALL);
        assert_eq!(merged[0].places[0], (Location::Bags, u64::MAX));
        assert_eq!(merged[0].count(), u64::MAX);
        // The stacks keep their own pieces; only the sums saturate.
        assert_eq!(
            merged[0].stacks[0],
            (Location::Bags, vec![u64::MAX, u64::MAX])
        );
    }

    #[test]
    fn places_come_out_in_location_order() {
        let stack = |location| Stack {
            id: 1,
            name: "Thing".into(),
            quality: 1,
            bound: false,
            count: 1,
            location,
        };
        let stacks = [stack(Location::Mail), stack(Location::Bags)];
        let merged = items(&stacks, &Location::ALL);
        assert_eq!(merged[0].places, [(Location::Bags, 1), (Location::Mail, 1)]);
    }
}

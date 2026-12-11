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

//! Checks a whole file against itself.
//!
//! Besides the raw slots in `SYNDICATOR_DATA`, the addon keeps its own
//! per-item totals for every character in `SYNDICATOR_SUMMARIES`. The two
//! are computed by different code. If the totals this crate derives from the
//! slots equal the addon's totals for every item of every character, the
//! slots were read the way the addon reads them.
//!
//! The addon keeps no slot totals. Instead, the used slots of every
//! compartment, read from the fixed layout of
//! [`lagerbuch::inventory::slots`], must equal the stacks found there at any
//! depth. Where they agree, the stacks a document lists for a compartment
//! and its free count add up to every slot the addon recorded there.
//!
//! The same checks run on the synthetic fixture and, if present, on a real
//! file at `tests/private/Syndicator.lua`. That path is ignored by git: a
//! real file names every character of an account and must not be committed.

use lagerbuch::inventory::{Inventory, Location};
use lagerbuch::json;
use lagerbuch::lua::{self, Table, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Pieces per (item id, location id).
type Counts = BTreeMap<(u64, String), u64>;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/Syndicator.lua")
}

/// The real file, if the developer has put one in place.
fn private() -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/private/Syndicator.lua");
    if !path.exists() {
        eprintln!("skipped: no tests/private/Syndicator.lua");
        return None;
    }
    Some(path)
}

fn load(path: &Path) -> (Table, Inventory) {
    let source = std::fs::read(path).expect("the file should be readable");
    let root = lua::parse(&source).expect("the file should parse");
    let inventory = Inventory::from_lua(&root).expect("the file should hold Syndicator data");
    (root, inventory)
}

/// The addon's own totals for one character.
fn summarised(summary: &Value) -> Counts {
    let mut counts = Counts::new();
    for (key, places) in summary.as_table().expect("a summary is a table").named() {
        let id = key.strip_prefix("item:").and_then(|id| id.parse().ok());
        let id: u64 = id.unwrap_or_else(|| panic!("unexpected summary key {key}"));
        for (place, count) in places.as_table().expect("places are a table").named() {
            let count = count.as_f64().expect("a count is a number") as u64;
            // The addon keeps entries for items that have since left.
            if count > 0 {
                counts.insert((id, place.to_string()), count);
            }
        }
    }
    counts
}

/// Compares every summarised character with the slots; returns how many.
fn compare_with_summaries(path: &Path) -> usize {
    let (root, inventory) = load(path);
    let realms = root
        .get("SYNDICATOR_SUMMARIES")
        .and_then(|summaries| summaries.get("Characters"))
        .and_then(|characters| characters.get("ByRealm"))
        .and_then(Value::as_table)
        .expect("the file should carry summaries");
    let mut compared = 0;
    for (realm, characters) in realms.named() {
        for (name, summary) in characters.as_table().expect("a realm is a table").named() {
            // Summaries are filed under the realm name without spaces and
            // hyphens.
            let character = inventory
                .characters
                .iter()
                .find(|c| c.name == name && c.realm.replace([' ', '-'], "") == realm)
                .unwrap_or_else(|| panic!("{name}-{realm} is summarised but has no slots"));
            let mut counted = Counts::new();
            for stack in &character.stacks {
                let key = (stack.id, stack.location.id().to_string());
                *counted.entry(key).or_default() += stack.count;
            }
            assert_eq!(counted, summarised(summary), "{name}-{realm}");
            compared += 1;
        }
    }
    compared
}

/// Compares the used slots of every compartment with the stacks found in it;
/// returns how many compartments were compared.
fn compare_slots_with_stacks(path: &Path) -> usize {
    let (_, inventory) = load(path);
    let mut compared = 0;
    for character in &inventory.characters {
        for (location, slots) in &character.slots {
            let stacks = character.stacks.iter().filter(|s| s.location == *location);
            let stacks = stacks.count() as u64;
            assert_eq!(slots.used, stacks, "{}: {}", character.key, location.id());
            compared += 1;
        }
    }
    for bank in inventory.guilds.iter().chain([&inventory.warband]) {
        assert_eq!(bank.slots.used, bank.stacks.len() as u64, "{}", bank.name);
        compared += 1;
    }
    compared
}

/// Renders each character alone and looks for anything that is not theirs.
fn assert_single_character_documents_are_clean(path: &Path) {
    let (_, inventory) = load(path);
    for (index, character) in inventory.characters.iter().enumerate() {
        let options = json::Options {
            characters: vec![index],
            locations: Location::ALL.to_vec(),
            money: true,
            snapshot: None,
        };
        let document = json::render(&inventory, &options);
        assert!(
            !document.contains("Player-"),
            "{}: crafter id",
            character.key
        );
        assert!(!document.contains("|H"), "{}: item link", character.key);
        for other in &inventory.characters {
            if other.name != character.name {
                let leaked = document.contains(&other.name);
                assert!(!leaked, "{}: names {}", character.key, other.name);
            }
        }
    }
}

#[test]
fn fixture_agrees_with_its_summaries() {
    assert_eq!(compare_with_summaries(&fixture()), 3);
}

#[test]
fn fixture_documents_are_clean() {
    assert_single_character_documents_are_clean(&fixture());
}

#[test]
fn private_file_agrees_with_its_summaries() {
    if let Some(path) = private() {
        let compared = compare_with_summaries(&path);
        assert!(compared > 0, "no character was compared");
        eprintln!("compared {compared} characters with the addon's summaries");
    }
}

#[test]
fn private_file_documents_are_clean() {
    if let Some(path) = private() {
        assert_single_character_documents_are_clean(&path);
    }
}

#[test]
fn fixture_slots_match_its_stacks() {
    // Bags, bank and void of three characters, one guild bank, the warband.
    assert_eq!(compare_slots_with_stacks(&fixture()), 11);
}

#[test]
fn private_file_slots_match_its_stacks() {
    if let Some(path) = private() {
        let compared = compare_slots_with_stacks(&path);
        assert!(compared > 0, "no compartment was compared");
        eprintln!("compared the slots of {compared} compartments with their stacks");
    }
}

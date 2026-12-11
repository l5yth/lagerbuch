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

//! Damaged input must be refused, never crash.
//!
//! The fixture is mutated a few thousand times in a fixed pseudo-random
//! sequence: bytes are overwritten, runs are cut out, syntax is spliced in
//! and the tail is chopped off. Every variant goes through the whole
//! pipeline. Any result is acceptable except a panic.

use lagerbuch::inventory::{Inventory, Location};
use lagerbuch::{json, lua};

/// Bytes that matter to the parser, spliced in to break its expectations.
const SYNTAX: &[u8] = b"{}[]=,;\"'\\-.0123456789eExX_ntrue nil\r\n";

/// Xorshift64: small, fast and the same on every machine.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number below `bound`, which must not be zero.
    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

/// Applies one random mutation to `bytes`.
fn mutate(bytes: &mut Vec<u8>, random: &mut Random) {
    if bytes.is_empty() {
        bytes.push(b'{');
        return;
    }
    let at = random.below(bytes.len());
    match random.below(5) {
        0 => bytes[at] = random.next() as u8,
        1 => bytes[at] = SYNTAX[random.below(SYNTAX.len())],
        2 => bytes.insert(at, SYNTAX[random.below(SYNTAX.len())]),
        3 => {
            let end = (at + 1 + random.below(40)).min(bytes.len());
            bytes.drain(at..end);
        }
        _ => bytes.truncate(at),
    }
}

/// Runs the whole pipeline; returns whether the input was accepted.
fn survives(bytes: &[u8]) -> bool {
    let Ok(root) = lua::parse(bytes) else {
        return false;
    };
    let Ok(inventory) = Inventory::from_lua(&root) else {
        return false;
    };
    let options = json::Options {
        characters: (0..inventory.characters.len()).collect(),
        locations: Location::ALL.to_vec(),
        money: true,
        snapshot: Some(0),
    };
    let document = json::render(&inventory, &options);
    assert!(document.starts_with("{\n") && document.ends_with("}\n"));
    true
}

#[test]
fn mutated_fixtures_never_panic() {
    let original = include_bytes!("fixtures/Syndicator.lua");
    assert!(survives(original), "the pristine fixture must be accepted");
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let (mut accepted, mut refused) = (0, 0);
    for round in 0..3_000 {
        let mut bytes = original.to_vec();
        // One to four mutations: light damage parses more often and so
        // reaches the later stages; heavy damage exercises the parser.
        for _ in 0..=round % 4 {
            mutate(&mut bytes, &mut random);
        }
        if survives(&bytes) {
            accepted += 1;
        } else {
            refused += 1;
        }
    }
    // Both outcomes must occur, or the test exercises only half the code.
    assert!(accepted > 100, "only {accepted} variants were accepted");
    assert!(refused > 100, "only {refused} variants were refused");
}

#[test]
fn hostile_shapes_are_handled() {
    let deep = format!("A = {}", "{".repeat(100_000));
    assert!(!survives(deep.as_bytes()));
    assert!(!survives(b"SYNDICATOR_DATA = \"not a table\""));
    assert!(!survives(b"\xff\xfe\x00\x00"));
    assert!(!survives(b""));
    // Wrong types in every place a table or number is expected.
    let odd = br#"SYNDICATOR_DATA = {
["Characters"] = { ["A-B"] = 1, ["C-D"] = { ["bags"] = "x", ["money"] = "y", ["details"] = 5 },
["E"] = { ["bags"] = { { ["itemID"] = "seven" }, { ["itemID"] = -1, ["itemCount"] = -5, ["quality"] = 1e99, ["itemLink"] = 7 } } } },
["Guilds"] = 3,
["Warband"] = { 1, "two", { ["bank"] = true, ["money"] = 1e308 }, { ["money"] = 1e308 } },
}"#;
    assert!(survives(odd));
}

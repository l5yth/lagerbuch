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

//! Turns the World of Warcraft inventory that the Syndicator addon records
//! into a small JSON document.
//!
//! Syndicator, the storage backend of the Baganator bag addon, saves what
//! every character holds to
//! `WTF/Account/<account>/SavedVariables/Syndicator.lua`. That file is Lua
//! source. It lists every character of the account, and its item links
//! carry the ids of the players who crafted the items. This crate reads the
//! file and writes only what a stock list needs: names, ids, counts, stacks
//! and locations, and the free slots of bags, banks and void storage, for
//! the characters that were asked for.
//!
//! The work happens in three steps, one module each:
//!
//! 1. [`lua`] parses the file into a tree of values without running it.
//! 2. [`inventory`] finds the characters, guild banks, items and free slots
//!    in the tree.
//! 3. [`json`] writes the selection as JSON.
//!
//! [`cli`] wires the steps to the command line.
//!
//! ```
//! use lagerbuch::inventory::{Inventory, Location};
//! use lagerbuch::{json, lua};
//!
//! let source = br#"
//! SYNDICATOR_DATA = {
//! ["Characters"] = {
//! ["Hilda-RP"] = {
//! ["money"] = 4200,
//! ["bags"] = {
//! {
//! {
//! ["itemID"] = 6948,
//! ["itemCount"] = 1,
//! ["itemLink"] = "|cnIQ1:|Hitem:6948::::::::1:1491::75:::::::|h[Hearthstone]|h|r",
//! },
//! },
//! },
//! },
//! },
//! }
//! "#;
//! let root = lua::parse(source)?;
//! let inventory = Inventory::from_lua(&root)?;
//! let options = json::Options {
//!     characters: vec![inventory.find("Hilda")?],
//!     locations: Location::ALL.to_vec(),
//!     money: true,
//!     snapshot: None,
//! };
//! let document = json::render(&inventory, &options);
//! assert!(document.contains(r#""name": "Hearthstone""#));
//! assert!(document.contains(r#""where": {"bags": 1}, "stacks": {"bags": [1]}"#));
//! // One bag with one slot, which the Hearthstone fills; no bank or void.
//! assert!(document.contains(r#""free": {"bags": 0, "bank": null, "void": null}"#));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod cli;
pub mod inventory;
pub mod json;
pub mod lua;

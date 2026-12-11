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

//! The JSON document.
//!
//! [`render`] writes an [`Inventory`] as JSON:
//!
//! ```json
//! {
//!   "format": 1,
//!   "generator": "lagerbuch 0.2.0",
//!   "snapshot": "2026-12-10T12:02:11Z",
//!   "characters": [
//!     {
//!       "name": "Hilda Kupferkessel",
//!       "realm": "RP",
//!       "guild": "Zur Probe",
//!       "class": "WARRIOR",
//!       "race": "Dwarf",
//!       "faction": "Alliance",
//!       "money": 123456,
//!       "free": {"bags": 12, "bank": 40, "void": null},
//!       "items": [
//!         {"id": 2770, "name": "Copper Ore", "quality": 1, "bound": false, "count": 47, "where": {"bags": 27, "bank": 20}, "stacks": {"bags": [20, 7], "bank": [20]}}
//!       ]
//!     }
//!   ],
//!   "guilds": [
//!     {
//!       "name": "Zur Probe",
//!       "realm": "RP",
//!       "money": 7700,
//!       "free": 97,
//!       "items": [
//!         {"id": 2589, "name": "Linen Cloth", "quality": 1, "bound": false, "count": 40, "stacks": [20, 20]}
//!       ]
//!     }
//!   ],
//!   "warband": {
//!     "money": 250,
//!     "free": 98,
//!     "items": []
//!   }
//! }
//! ```
//!
//! * `format` is [`FORMAT`]. It changes when a reader would break; added
//!   members such as `free` and `stacks` do not change it.
//! * `snapshot` is when the game last wrote the file, in UTC. It is absent
//!   if that is unknown.
//! * `characters` holds the selected characters only. `guild` is `null` for
//!   a character without one.
//! * `free` counts the empty slots the addon recorded: per compartment for a
//!   character (`bags`, `bank`, `void`), one number for a guild or warband
//!   bank. It is `null` where the addon recorded no slot at all.
//! * `items` has one entry per item, sorted by name, with all stacks merged.
//!   `count` is the total and `where` splits it by location: `bags`, `bank`,
//!   `mail`, `auctions`, `equipped`, `void`. `stacks` lists the pieces of
//!   every stack, largest first, by location like `where`. Items of a guild
//!   or warband bank have no `where`, and their `stacks` is one list.
//! * `quality` is the tier of the game: 0 poor, 1 common, 2 uncommon,
//!   3 rare, 4 epic, 5 legendary.
//! * `money` is in copper. It is absent everywhere if money is left out.
//! * `guilds` holds the guild banks of the selected characters. It is empty
//!   if guild banks are left out.
//! * `warband` is the account-wide bank, or `null` if it is left out.
//!
//! The layout is stable and line-oriented: one item per line, so that a
//! committed file produces small diffs.
//!
//! Item links never reach the output. The game embeds the id of the
//! crafting player in the link of every crafted item; only the display name
//! is kept.

use crate::inventory::slots::Slots;
use crate::inventory::{Character, Inventory, Item, Location, Pool, items};
use std::fmt::Display;

/// Version of the document layout, written as `format`.
pub const FORMAT: u32 = 1;

/// Value of the `generator` member.
const GENERATOR: &str = concat!("lagerbuch ", env!("CARGO_PKG_VERSION"));

/// What goes into the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Indices into [`Inventory::characters`], in output order. Indices out
    /// of range are ignored; a repeated index is written twice.
    pub characters: Vec<usize>,
    /// Locations to include. Everything stored elsewhere is left out.
    pub locations: Vec<Location>,
    /// Whether money amounts are written.
    pub money: bool,
    /// When the source file was last written, in seconds since the Unix
    /// epoch.
    pub snapshot: Option<u64>,
}

/// Writes the inventory as a JSON document that ends with a newline.
///
/// See the [module documentation](self) for the layout.
pub fn render(inventory: &Inventory, options: &Options) -> String {
    let characters: Vec<String> = options
        .characters
        .iter()
        .filter_map(|&index| inventory.characters.get(index))
        .map(|character| self::character(character, inventory, options))
        .collect();
    let mut guilds = Vec::new();
    if options.locations.contains(&Location::GuildBank) {
        for guild in inventory.guilds_of(&options.characters) {
            guilds.push(pool(guild, true, options.money, 2));
        }
    }
    let warband = if options.locations.contains(&Location::WarbandBank) {
        pool(&inventory.warband, false, options.money, 1)
    } else {
        "null".to_string()
    };
    let mut members = vec![
        member("format", FORMAT),
        member("generator", string(GENERATOR)),
    ];
    if let Some(epoch) = options.snapshot {
        members.push(member("snapshot", string(&timestamp(epoch))));
    }
    members.push(member("characters", block('[', ']', &characters, 1)));
    members.push(member("guilds", block('[', ']', &guilds, 1)));
    members.push(member("warband", warband));
    block('{', '}', &members, 0) + "\n"
}

/// Writes one character as an object nested two levels deep.
fn character(character: &Character, inventory: &Inventory, options: &Options) -> String {
    let guild = character.guild.as_deref().map(|key| {
        // Prefer the name the guild entry itself carries. If the file has no
        // such entry, the key is `Name-Realm` and the name is its head.
        let entry = inventory.guilds.iter().find(|guild| guild.key == key);
        let head = key.rsplit_once('-').map_or(key, |(name, _)| name);
        string(entry.map_or(head, |guild| guild.name.as_str()))
    });
    let mut members = vec![
        member("name", string(&character.name)),
        member("realm", string(&character.realm)),
        member("guild", guild.unwrap_or_else(|| "null".to_string())),
        member("class", string(&character.class)),
        member("race", string(&character.race)),
        member("faction", string(&character.faction)),
    ];
    if options.money {
        members.push(member("money", character.money));
    }
    members.push(member("free", free(&character.slots, &options.locations)));
    let lines: Vec<String> = items(&character.stacks, &options.locations)
        .iter()
        .map(|item| self::item(item, true))
        .collect();
    members.push(member("items", block('[', ']', &lines, 3)));
    block('{', '}', &members, 2)
}

/// Writes a guild or warband bank as an object nested `depth` levels deep.
///
/// `named` adds the `name` and `realm` members, which the warband lacks.
fn pool(pool: &Pool, named: bool, money: bool, depth: usize) -> String {
    let mut members = Vec::new();
    if named {
        members.push(member("name", string(&pool.name)));
        members.push(member("realm", string(&pool.realm)));
    }
    if money {
        members.push(member("money", pool.money));
    }
    members.push(member("free", or_null(pool.slots.known_free())));
    let lines: Vec<String> = items(&pool.stacks, &Location::ALL)
        .iter()
        .map(|item| self::item(item, false))
        .collect();
    members.push(member("items", block('[', ']', &lines, depth + 1)));
    block('{', '}', &members, depth)
}

/// Writes the free slots of a character's compartments as a one-line object.
///
/// Compartments outside `locations` are left out; one in which the addon
/// recorded no slot is `null`.
fn free(slots: &[(Location, Slots)], locations: &[Location]) -> String {
    let entries: Vec<String> = slots
        .iter()
        .filter(|(location, _)| locations.contains(location))
        .map(|(location, slots)| format!("\"{}\": {}", location.id(), or_null(slots.known_free())))
        .collect();
    format!("{{{}}}", entries.join(", "))
}

/// Writes one item as a single-line object.
///
/// With `places`, as for a character, `where` and `stacks` split the pieces
/// by location. Without, as for a guild or warband bank, `stacks` is one
/// list.
fn item(item: &Item, places: bool) -> String {
    let mut line = format!(
        "{{\"id\": {}, \"name\": {}, \"quality\": {}, \"bound\": {}, \"count\": {}",
        item.id,
        string(&item.name),
        item.quality,
        item.bound,
        item.count()
    );
    if places {
        let entries: Vec<String> = item
            .places
            .iter()
            .map(|(location, count)| format!("\"{}\": {count}", location.id()))
            .collect();
        line.push_str(&format!(", \"where\": {{{}}}", entries.join(", ")));
        let entries: Vec<String> = item
            .stacks
            .iter()
            .map(|(location, counts)| format!("\"{}\": {}", location.id(), list(counts)))
            .collect();
        line.push_str(&format!(", \"stacks\": {{{}}}", entries.join(", ")));
    } else {
        let all = item.stacks.iter().flat_map(|(_, counts)| counts.iter());
        let mut counts: Vec<u64> = all.copied().collect();
        // A bank's stacks share one location; sorting keeps largest first
        // should that ever change.
        counts.sort_unstable_by(|a, b| b.cmp(a));
        line.push_str(&format!(", \"stacks\": {}", list(&counts)));
    }
    line + "}"
}

/// Writes numbers as a one-line JSON array.
fn list(numbers: &[u64]) -> String {
    let entries: Vec<String> = numbers.iter().map(u64::to_string).collect();
    format!("[{}]", entries.join(", "))
}

/// Writes a count, or `null` if it is unknown.
fn or_null(count: Option<u64>) -> String {
    count.map_or_else(|| "null".to_string(), |count| count.to_string())
}

/// Writes `"key": value`. The key must not need escaping.
fn member(key: &str, value: impl Display) -> String {
    format!("\"{key}\": {value}")
}

/// Lays `members` out one per line between `open` and `close`.
///
/// `depth` is the nesting level of the brackets themselves; the members are
/// indented one level further. Without members the brackets close at once.
fn block(open: char, close: char, members: &[String], depth: usize) -> String {
    if members.is_empty() {
        return format!("{open}{close}");
    }
    let outer = "  ".repeat(depth);
    let inner = "  ".repeat(depth + 1);
    let body = members.join(&format!(",\n{inner}"));
    format!("{open}\n{inner}{body}\n{outer}{close}")
}

/// Quotes and escapes `text` as a JSON string.
fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control < ' ' => out.push_str(&format!("\\u{:04x}", control as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Formats seconds since the Unix epoch as an ISO 8601 UTC timestamp.
fn timestamp(epoch: u64) -> String {
    let (days, seconds) = (epoch / 86_400, epoch % 86_400);
    // "Civil from days" by Howard Hinnant. The count is shifted so that an
    // era of 400 years starts on 1 March, which puts the leap day last.
    let shifted = days + 719_468;
    let (era, day_of_era) = (shifted / 146_097, shifted % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3_600,
        seconds % 3_600 / 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua;

    const SOURCE: &str = r#"
SYNDICATOR_DATA = {
["Characters"] = {
["Hilda-RP"] = {
["details"] = {
["guild"] = "Zur Probe-RP",
["className"] = "WARRIOR",
["race"] = "Dwarf",
["faction"] = "Alliance",
["character"] = "Hilda",
["realm"] = "RP",
},
["money"] = 123456,
["bags"] = {
{
{
["itemCount"] = 27,
["itemID"] = 2770,
["quality"] = 1,
["itemLink"] = "|cnIQ1:|Hitem:2770|h[Copper Ore]|h|r",
},
{
["itemID"] = 6948,
["isBound"] = true,
["itemLink"] = "|cnIQ1:|Hitem:6948|h[Hearthstone]|h|r",
},
{
},
},
},
["bankTabs"] = {
{
["slots"] = {
{
["itemCount"] = 20,
["itemID"] = 2770,
["itemLink"] = "|cnIQ1:|Hitem:2770|h[Copper Ore]|h|r",
},
},
},
},
["equipped"] = {
{
["itemID"] = 6786,
["itemLink"] = "|cnIQ1:|Hitem:6786::::::::1:1::::::::Player-1-0000AAAA:|h[Simple Dress]|h|r",
},
},
},
["Loner-RP"] = {
["details"] = {
["guild"] = "Gone-RP",
},
},
["Nobody-RP"] = {
},
},
["Guilds"] = {
["Zur Probe-RP"] = {
["money"] = 7700,
["details"] = {
["guild"] = "Zur Probe",
["realm"] = "RP",
},
["bank"] = {
{
["slots"] = {
{
["itemID"] = 2589,
["itemCount"] = 40,
["itemLink"] = "|cnIQ1:|Hitem:2589|h[Linen Cloth]|h|r",
},
},
},
},
},
},
["Warband"] = {
{
["money"] = 250,
["bank"] = {
{
["slots"] = {
{
["itemID"] = 2842,
["quality"] = 2,
["itemLink"] = "|cnIQ2:|Hitem:2842|h[Silver Bar]|h|r",
},
{
},
},
},
},
},
},
}
"#;

    fn inventory() -> Inventory {
        let root = lua::parse(SOURCE.as_bytes()).expect("the sample should parse");
        Inventory::from_lua(&root).expect("the sample should hold data")
    }

    fn options(characters: &[usize]) -> Options {
        Options {
            characters: characters.to_vec(),
            locations: Location::ALL.to_vec(),
            money: true,
            snapshot: Some(1_796_904_131),
        }
    }

    #[test]
    fn a_full_document() {
        let expected = r#"{
  "format": 1,
  "generator": "lagerbuch VERSION",
  "snapshot": "2026-12-10T12:02:11Z",
  "characters": [
    {
      "name": "Hilda",
      "realm": "RP",
      "guild": "Zur Probe",
      "class": "WARRIOR",
      "race": "Dwarf",
      "faction": "Alliance",
      "money": 123456,
      "free": {"bags": 1, "bank": 0, "void": null},
      "items": [
        {"id": 2770, "name": "Copper Ore", "quality": 1, "bound": false, "count": 47, "where": {"bags": 27, "bank": 20}, "stacks": {"bags": [27], "bank": [20]}},
        {"id": 6948, "name": "Hearthstone", "quality": 1, "bound": true, "count": 1, "where": {"bags": 1}, "stacks": {"bags": [1]}},
        {"id": 6786, "name": "Simple Dress", "quality": 1, "bound": false, "count": 1, "where": {"equipped": 1}, "stacks": {"equipped": [1]}}
      ]
    }
  ],
  "guilds": [
    {
      "name": "Zur Probe",
      "realm": "RP",
      "money": 7700,
      "free": 0,
      "items": [
        {"id": 2589, "name": "Linen Cloth", "quality": 1, "bound": false, "count": 40, "stacks": [40]}
      ]
    }
  ],
  "warband": {
    "money": 250,
    "free": 1,
    "items": [
      {"id": 2842, "name": "Silver Bar", "quality": 2, "bound": false, "count": 1, "stacks": [1]}
    ]
  }
}
"#;
        let expected = expected.replace("VERSION", env!("CARGO_PKG_VERSION"));
        assert_eq!(render(&inventory(), &options(&[0])), expected);
    }

    #[test]
    fn nothing_selected_is_still_a_document() {
        let mut options = options(&[]);
        options.snapshot = None;
        options.locations = vec![];
        let expected = format!(
            "{{\n  \"format\": 1,\n  \"generator\": \"{GENERATOR}\",\n  \"characters\": [],\n  \
             \"guilds\": [],\n  \"warband\": null\n}}\n"
        );
        assert_eq!(render(&inventory(), &options), expected);
    }

    #[test]
    fn money_can_be_left_out() {
        let mut options = options(&[0]);
        options.money = false;
        let document = render(&inventory(), &options);
        assert!(!document.contains("\"money\""), "{document}");
        assert!(document.contains("\"faction\": \"Alliance\",\n      \"free\": {\"bags\": 1,"));
        assert!(document.contains("\"realm\": \"RP\",\n      \"free\": 0,\n      \"items\": ["));
        assert!(document.contains("\"warband\": {\n    \"free\": 1,\n    \"items\": ["));
    }

    #[test]
    fn free_slots_follow_the_locations() {
        let mut options = options(&[0]);
        options.locations = vec![Location::Bags, Location::Void];
        let document = render(&inventory(), &options);
        assert!(
            document.contains("\"free\": {\"bags\": 1, \"void\": null},"),
            "{document}"
        );
        options.locations = vec![Location::Mail];
        let document = render(&inventory(), &options);
        assert!(document.contains("\"free\": {},"), "{document}");
    }

    #[test]
    fn a_bank_without_recorded_slots_is_null() {
        let empty = Pool {
            key: String::new(),
            name: "Warband".into(),
            realm: String::new(),
            money: 0,
            stacks: Vec::new(),
            slots: Slots::default(),
        };
        assert_eq!(
            pool(&empty, false, false, 1),
            "{\n    \"free\": null,\n    \"items\": []\n  }"
        );
    }

    #[test]
    fn skipped_locations_drop_their_items() {
        let mut options = options(&[0]);
        options.locations = vec![Location::Bank];
        let document = render(&inventory(), &options);
        assert!(document.contains("\"count\": 20, \"where\": {\"bank\": 20}"));
        assert!(document.contains("\"where\": {\"bank\": 20}, \"stacks\": {\"bank\": [20]}}"));
        assert!(document.contains("\"free\": {\"bank\": 0},"));
        assert!(!document.contains("Hearthstone"));
        assert!(!document.contains("Simple Dress"));
        assert!(document.contains("\"guilds\": [],"));
        assert!(document.contains("\"warband\": null"));
    }

    #[test]
    fn guild_names_fall_back_to_the_key_or_null() {
        let document = render(&inventory(), &options(&[1, 2, 99]));
        // The guild of the second character is not in the file.
        assert!(document.contains(
            "\"name\": \"Loner\",\n      \"realm\": \"RP\",\n      \"guild\": \"Gone\","
        ));
        assert!(
            document.contains(
                "\"name\": \"Nobody\",\n      \"realm\": \"RP\",\n      \"guild\": null,"
            )
        );
        assert!(document.contains("\"items\": []"));
        assert!(document.contains("\"guilds\": [],"));
        assert_eq!(
            document.matches("\"class\"").count(),
            2,
            "index 99 is ignored"
        );
    }

    #[test]
    fn only_selected_characters_and_no_links_are_written() {
        let document = render(&inventory(), &options(&[1]));
        assert!(!document.contains("Hilda"));
        assert!(!document.contains("Zur Probe"));
        let document = render(&inventory(), &options(&[0]));
        assert!(!document.contains("Player-"));
        assert!(!document.contains("|H"));
        assert!(!document.contains("Loner"));
    }

    #[test]
    fn strings_are_escaped() {
        assert_eq!(string("plain"), r#""plain""#);
        assert_eq!(string("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(string("\n\r\t"), r#""\n\r\t""#);
        assert_eq!(string("\u{1}\u{1f}"), r#""\u0001\u001f""#);
        assert_eq!(string("Käse ✓"), "\"Käse ✓\"");
        assert_eq!(string(""), "\"\"");
    }

    #[test]
    fn blocks() {
        assert_eq!(block('[', ']', &[], 3), "[]");
        let members = ["1".to_string(), "2".to_string()];
        assert_eq!(block('[', ']', &members, 0), "[\n  1,\n  2\n]");
        assert_eq!(block('{', '}', &members[..1], 1), "{\n    1\n  }");
    }

    #[test]
    fn timestamps() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(timestamp(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(timestamp(951_868_800), "2000-03-01T00:00:00Z");
        assert_eq!(timestamp(1_709_251_199), "2024-02-29T23:59:59Z");
        assert_eq!(timestamp(1_767_225_599), "2025-12-31T23:59:59Z");
        assert_eq!(timestamp(1_767_225_600), "2026-01-01T00:00:00Z");
        assert_eq!(timestamp(1_796_904_131), "2026-12-10T12:02:11Z");
        assert_eq!(timestamp(4_107_542_400), "2100-03-01T00:00:00Z");
    }
}

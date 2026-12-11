<!--
SPDX-FileCopyrightText: 2026 l5yth
SPDX-License-Identifier: Apache-2.0
-->

# lagerbuch

Turns the World of Warcraft inventory that the Syndicator addon records into
a small JSON stock list.

Syndicator is the storage backend of the Baganator bag addon. It saves what
every character of an account holds to

    WTF/Account/<account>/SavedVariables/Syndicator.lua

That file is not fit to publish. It lists every character of the account, and
the link of every crafted item carries the id of the player who made it.
`lagerbuch` reads the file and writes only what a stock list needs: item ids,
names, counts and locations, for the characters you name.

## Build

    cargo build --release

No dependencies. Rust 1.85 or newer.

## Use

    lagerbuch Syndicator.lua -c "Hilda Kupferkessel" -o inventory.json

| Option | Effect |
| --- | --- |
| `-c`, `--character <NAME>` | Character to include, as `Name-Realm` or just the name. Repeat for several. Default: all characters. |
| `-o`, `--output <FILE>` | Write to `FILE` instead of standard output. |
| `-s`, `--skip <LOCATIONS>` | Leave out locations, comma-separated: `bags`, `bank`, `mail`, `auctions`, `equipped`, `void`, `guild`, `warband`. |
| `--no-money` | Leave out all money amounts. |
| `-l`, `--list` | Print the character keys in the file and exit. |

The game rewrites the file on logout and on `/reload`. Bank, mail and guild
bank are only as fresh as the last visit to each.

Exit code 0 on success, 1 if the file cannot be read or understood, 2 for
wrong arguments.

## Output

```json
{
  "format": 1,
  "generator": "lagerbuch 0.1.0",
  "snapshot": "2026-12-10T12:02:11Z",
  "characters": [
    {
      "name": "Hilda Kupferkessel",
      "realm": "RP",
      "guild": "Zur Probe",
      "class": "WARRIOR",
      "race": "Dwarf",
      "faction": "Alliance",
      "money": 123456,
      "items": [
        {"id": 2770, "name": "Copper Ore", "quality": 1, "bound": false, "count": 47, "where": {"bags": 27, "bank": 20}}
      ]
    }
  ],
  "guilds": [
    {
      "name": "Zur Probe",
      "realm": "RP",
      "money": 7700,
      "items": [
        {"id": 2589, "name": "Linen Cloth", "quality": 1, "bound": false, "count": 40}
      ]
    }
  ],
  "warband": {
    "money": 250,
    "items": []
  }
}
```

- `format` changes when a reader would break.
- `snapshot` is the modification time of the input file in UTC: the moment
  the game last wrote it. A copy made without preserving times loses it.
- `items` has one entry per item, sorted by name, all stacks merged. `count`
  is the total; `where` splits it by location. `equipped` covers worn gear
  and the equipped bags themselves, as in the addon.
- `quality`: 0 poor, 1 common, 2 uncommon, 3 rare, 4 epic, 5 legendary.
- `bound`: the item cannot change hands.
- `money` is in copper: 123456 is 12 gold, 34 silver, 56 copper.
- `guilds` holds the guild banks of the selected characters; `warband` is the
  account-wide bank. With `--skip guild` the list is empty; with
  `--skip warband` the value is `null`.

One item per line: a committed file produces small diffs.

## What stays out

- Every character you did not name.
- Item links, and with them the crafter ids (`Player-…`).
- Slot positions, icons, auction ids, currencies, addon settings.

What stays in for a named character: name, realm, guild, class, race,
faction, money, its guild's bank and the warband bank. The warband bank
belongs to the whole account, not to one character. Use `--skip` and
`--no-money` to narrow it.

The account id is only part of the path. It never appears in the file or in
the output.

## Design

Three steps, one module each:

1. `lua` parses the file into a tree. It reads literals only and runs
   nothing, so the file does not have to be trusted.
2. `inventory` finds characters, guild banks and items in the tree. An item
   is any table with an `itemID`, wherever it sits below a known field. The
   nesting of bags, tabs and slots may change between addon versions.
3. `json` writes the selection.

`cargo doc --open` has the details.

## Tests

    cargo test

- Unit tests in every module.
- `tests/end_to_end.rs` runs the binary against a synthetic fixture and
  compares with a golden document.
- `tests/consistency.rs` compares the totals derived from the slots with the
  totals the addon keeps itself in `SYNDICATOR_SUMMARIES`, item by item, and
  checks that a single-character document names nobody else. To run the same
  checks on your own data, put your file at `tests/private/Syndicator.lua`.
  Git ignores that path.
- `tests/robustness.rs` feeds 3000 damaged variants of the fixture through
  the whole pipeline. None may panic.

Coverage: `cargo tarpaulin --follow-exec`.

## License

Apache-2.0. The repository follows the [REUSE](https://reuse.software)
specification; check with `reuse lint`.

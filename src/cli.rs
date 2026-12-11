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

//! The command line.
//!
//! [`run`] is the whole program behind `main`: it reads the arguments, the
//! input file and its modification time, and writes JSON or an error. It
//! takes its output streams as parameters so that tests can call it
//! in-process.

use crate::inventory::{Inventory, Location};
use crate::{json, lua};
use std::fmt::Display;
use std::fs;
use std::io::Write;
use std::time::UNIX_EPOCH;

/// The help text.
pub const USAGE: &str = "\
Usage: lagerbuch [OPTIONS] <Syndicator.lua>

Reads the SavedVariables file of the Syndicator addon and writes the
inventory it records as JSON.

Options:
  -c, --character <NAME>  Character to include, as \"Name-Realm\" or just the
                          name. Repeat for several. Default: all characters.
  -o, --output <FILE>     Write to FILE instead of standard output.
  -s, --skip <LOCATIONS>  Leave out these locations, comma-separated:
                          bags, bank, mail, auctions, equipped, void,
                          guild, warband.
      --no-money          Leave out all money amounts.
  -l, --list              Print the character keys in the file and exit.
  -h, --help              Print this help and exit.
  -V, --version           Print the version and exit.
";

/// What `--version` prints.
const VERSION: &str = concat!("lagerbuch ", env!("CARGO_PKG_VERSION"), "\n");

/// Why the program stops early.
#[derive(Debug, PartialEq, Eq)]
enum Failure {
    /// The arguments make no sense. Exit code 2, and the usage is shown.
    Usage(String),
    /// The arguments are fine but the work failed. Exit code 1.
    Runtime(String),
}

/// The parsed command line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Arguments {
    /// Path of the `Syndicator.lua` to read.
    input: Option<String>,
    /// Characters to include, as typed. Empty means all.
    characters: Vec<String>,
    /// Path to write to instead of standard output.
    output: Option<String>,
    /// Locations to leave out.
    skip: Vec<Location>,
    /// Leave out money amounts.
    no_money: bool,
    /// Print the character keys instead of the document.
    list: bool,
    /// Print the usage.
    help: bool,
    /// Print the version.
    version: bool,
}

impl Arguments {
    /// Parses the arguments that follow the program name.
    fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Arguments, String> {
        let mut parsed = Arguments::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
            match arg.as_str() {
                "-h" | "--help" => parsed.help = true,
                "-V" | "--version" => parsed.version = true,
                "-l" | "--list" => parsed.list = true,
                "--no-money" => parsed.no_money = true,
                "-c" | "--character" => parsed.characters.push(value()?),
                "-o" | "--output" => parsed.output = Some(value()?),
                "-s" | "--skip" => {
                    for id in value()?.split(',').map(str::trim) {
                        let unknown = || format!("unknown location '{id}'");
                        let location = Location::from_id(id).ok_or_else(unknown)?;
                        parsed.skip.push(location);
                    }
                }
                option if option.len() > 1 && option.starts_with('-') => {
                    return Err(format!("unknown option '{option}'"));
                }
                _ if parsed.input.is_none() => parsed.input = Some(arg.clone()),
                _ => return Err(format!("unexpected argument '{arg}'")),
            }
        }
        Ok(parsed)
    }
}

/// Runs the program and returns its exit code.
///
/// `args` are the command-line arguments without the program name. Output
/// goes to `stdout` unless `--output` names a file; diagnostics go to
/// `stderr`.
///
/// The exit code is 0 on success, 1 if the input could not be read or
/// understood or the output could not be written, and 2 if the arguments
/// are wrong.
pub fn run<I>(args: I, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = String>,
{
    let (code, message) = match execute(args, stdout) {
        Ok(()) => return 0,
        Err(Failure::Usage(message)) => (2, format!("{message}\n\n{USAGE}")),
        Err(Failure::Runtime(message)) => (1, format!("{message}\n")),
    };
    // If standard error is gone as well there is nobody left to tell.
    let _ = write!(stderr, "lagerbuch: {message}");
    code
}

/// Does the work of [`run`], reporting failure as a value.
fn execute<I>(args: I, stdout: &mut dyn Write) -> Result<(), Failure>
where
    I: IntoIterator<Item = String>,
{
    let args = Arguments::parse(args).map_err(Failure::Usage)?;
    if args.help {
        return print(stdout, USAGE);
    }
    if args.version {
        return print(stdout, VERSION);
    }
    let Some(input) = &args.input else {
        return Err(Failure::Usage("no input file given".to_string()));
    };
    let source = fs::read(input).map_err(|error| runtime(input, error))?;
    let root = lua::parse(&source).map_err(|error| runtime(input, error))?;
    let inventory = Inventory::from_lua(&root).map_err(|error| runtime(input, error))?;
    if args.list {
        let keys: Vec<&str> = inventory.characters.iter().map(|c| &*c.key).collect();
        return print(stdout, &(keys.join("\n") + "\n"));
    }
    // Keep the order in which characters were asked for, each one once.
    let mut characters: Vec<usize> = Vec::new();
    for query in &args.characters {
        let index = inventory
            .find(query)
            .map_err(|error| runtime(input, error))?;
        if !characters.contains(&index) {
            characters.push(index);
        }
    }
    if args.characters.is_empty() {
        characters.extend(0..inventory.characters.len());
    }
    let options = json::Options {
        characters,
        locations: Location::ALL
            .into_iter()
            .filter(|location| !args.skip.contains(location))
            .collect(),
        money: !args.no_money,
        snapshot: modified(input),
    };
    let document = json::render(&inventory, &options);
    match &args.output {
        Some(path) => fs::write(path, document).map_err(|error| runtime(path, error)),
        None => print(stdout, &document),
    }
}

/// Writes `text` to standard output.
fn print(stdout: &mut dyn Write, text: &str) -> Result<(), Failure> {
    let written = stdout.write_all(text.as_bytes());
    written.map_err(|error| runtime("standard output", error))
}

/// Builds a runtime failure of the form `context: error`.
fn runtime(context: &str, error: impl Display) -> Failure {
    Failure::Runtime(format!("{context}: {error}"))
}

/// Returns when `path` was last modified, in seconds since the Unix epoch.
///
/// The game rewrites the file on logout and on every interface reload, so
/// this is the moment the recorded inventory was true.
fn modified(path: &str) -> Option<u64> {
    let time = fs::metadata(path).and_then(|meta| meta.modified()).ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::path::PathBuf;

    const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/Syndicator.lua");

    /// Runs the program in-process; returns exit code, stdout and stderr.
    fn lagerbuch(args: &[&str]) -> (u8, String, String) {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let args = args.iter().map(|arg| arg.to_string());
        let code = run(args, &mut stdout, &mut stderr);
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("output should be UTF-8");
        (code, text(stdout), text(stderr))
    }

    /// A path in the temporary directory that no other test uses.
    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("lagerbuch-{}-{name}", std::process::id()))
    }

    fn parse(args: &[&str]) -> Result<Arguments, String> {
        Arguments::parse(args.iter().map(|arg| arg.to_string()))
    }

    /// A writer that refuses everything, like a closed pipe.
    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("closed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("closed"))
        }
    }

    #[test]
    fn arguments_are_parsed() {
        assert_eq!(parse(&[]), Ok(Arguments::default()));
        let parsed = parse(&[
            "-c",
            "One",
            "file.lua",
            "--character",
            "Two-RP",
            "-o",
            "out.json",
            "--skip",
            "equipped, void",
            "-s",
            "guild",
            "--no-money",
        ]);
        let expected = Arguments {
            input: Some("file.lua".into()),
            characters: vec!["One".into(), "Two-RP".into()],
            output: Some("out.json".into()),
            skip: vec![Location::Equipped, Location::Void, Location::GuildBank],
            no_money: true,
            ..Arguments::default()
        };
        assert_eq!(parsed, Ok(expected));
        let flags = parse(&["--list", "--help", "--version", "--output", "x"]).unwrap();
        assert!(flags.list && flags.help && flags.version);
        let flags = parse(&["-l", "-h", "-V", "-"]).unwrap();
        assert!(flags.list && flags.help && flags.version);
        assert_eq!(flags.input.as_deref(), Some("-"));
    }

    #[test]
    fn bad_arguments_are_refused() {
        let message = |args: &[&str]| parse(args).unwrap_err();
        assert_eq!(message(&["-c"]), "-c needs a value");
        assert_eq!(message(&["--output"]), "--output needs a value");
        assert_eq!(message(&["-s"]), "-s needs a value");
        assert_eq!(message(&["-s", "bags,attic"]), "unknown location 'attic'");
        assert_eq!(message(&["--frobnicate"]), "unknown option '--frobnicate'");
        assert_eq!(message(&["a.lua", "b.lua"]), "unexpected argument 'b.lua'");
    }

    #[test]
    fn help_and_version() {
        assert_eq!(
            lagerbuch(&["--help"]),
            (0, USAGE.to_string(), String::new())
        );
        let (code, stdout, stderr) = lagerbuch(&["-V"]);
        assert_eq!(code, 0);
        assert_eq!(stdout, format!("lagerbuch {}\n", env!("CARGO_PKG_VERSION")));
        assert_eq!(stderr, "");
    }

    #[test]
    fn usage_errors_exit_with_2_and_show_the_usage() {
        let (code, stdout, stderr) = lagerbuch(&[]);
        assert_eq!((code, stdout.as_str()), (2, ""));
        assert_eq!(stderr, format!("lagerbuch: no input file given\n\n{USAGE}"));
        let (code, _, stderr) = lagerbuch(&["--nope", SAMPLE]);
        assert_eq!(code, 2);
        assert!(stderr.starts_with("lagerbuch: unknown option '--nope'\n\nUsage:"));
    }

    #[test]
    fn unreadable_input_exits_with_1() {
        let missing = scratch("missing.lua");
        let missing = missing.to_str().unwrap();
        let (code, stdout, stderr) = lagerbuch(&[missing]);
        assert_eq!((code, stdout.as_str()), (1, ""));
        assert!(
            stderr.starts_with(&format!("lagerbuch: {missing}: ")),
            "{stderr}"
        );
        assert!(!stderr.contains("Usage:"));
    }

    #[test]
    fn malformed_input_names_the_line() {
        let path = scratch("malformed.lua");
        fs::write(&path, "SYNDICATOR_DATA = {\n[\"Characters\"] = oops,\n}\n").unwrap();
        let (code, _, stderr) = lagerbuch(&[path.to_str().unwrap()]);
        fs::remove_file(&path).unwrap();
        assert_eq!(code, 1);
        assert!(stderr.contains(": line 2: unexpected name"), "{stderr}");
    }

    #[test]
    fn a_file_of_another_addon_is_refused() {
        let path = scratch("other.lua");
        fs::write(&path, "BAGANATOR_CONFIG = {\n}\n").unwrap();
        let (code, _, stderr) = lagerbuch(&[path.to_str().unwrap()]);
        fs::remove_file(&path).unwrap();
        assert_eq!(code, 1);
        assert!(
            stderr.contains("no SYNDICATOR_DATA table found"),
            "{stderr}"
        );
    }

    #[test]
    fn list_prints_the_keys() {
        let (code, stdout, stderr) = lagerbuch(&["--list", SAMPLE]);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert_eq!(
            stdout,
            "Bruno Kupferkessel-RP\nEinsiedler-RP\nHilda Kupferkessel-RP\n"
        );
    }

    #[test]
    fn all_characters_go_to_standard_output_by_default() {
        let (code, stdout, stderr) = lagerbuch(&[SAMPLE]);
        assert_eq!((code, stderr.as_str()), (0, ""));
        assert!(stdout.starts_with("{\n  \"format\": 1,\n"));
        assert!(stdout.ends_with("}\n"));
        assert!(
            stdout.contains("\"snapshot\": \"20"),
            "the fixture has an mtime"
        );
        for name in ["Bruno Kupferkessel", "Einsiedler", "Hilda Kupferkessel"] {
            assert!(stdout.contains(&format!("\"name\": \"{name}\"")), "{name}");
        }
    }

    #[test]
    fn selected_characters_keep_their_order_and_appear_once() {
        let (code, stdout, _) = lagerbuch(&[
            SAMPLE,
            "-c",
            "hilda kupferkessel",
            "-c",
            "Bruno Kupferkessel-RP",
            "-c",
            "Hilda Kupferkessel-RP",
        ]);
        assert_eq!(code, 0);
        let hilda = stdout.find("\"name\": \"Hilda Kupferkessel\"").unwrap();
        let bruno = stdout.find("\"name\": \"Bruno Kupferkessel\"").unwrap();
        assert!(hilda < bruno);
        assert_eq!(stdout.matches("\"class\"").count(), 2);
        assert!(!stdout.contains("Einsiedler"));
    }

    #[test]
    fn an_unknown_character_exits_with_1() {
        let (code, stdout, stderr) = lagerbuch(&[SAMPLE, "-c", "Nobody"]);
        assert_eq!((code, stdout.as_str()), (1, ""));
        assert!(stderr.contains("no character matches 'Nobody'; the file has: Bruno"));
    }

    #[test]
    fn skip_and_no_money_shape_the_document() {
        let (code, stdout, _) = lagerbuch(&[
            SAMPLE,
            "-c",
            "Hilda Kupferkessel",
            "--skip",
            "equipped,guild,warband",
            "--no-money",
        ]);
        assert_eq!(code, 0);
        assert!(!stdout.contains("\"equipped\""));
        assert!(!stdout.contains("\"money\""));
        assert!(stdout.contains("\"guilds\": [],\n  \"warband\": null\n"));
        assert!(stdout.contains("\"where\": {\"bags\": 27, \"bank\": 20}"));
    }

    #[test]
    fn output_goes_to_a_file_when_asked() {
        let path = scratch("out.json");
        let (code, stdout, stderr) = lagerbuch(&[SAMPLE, "-o", path.to_str().unwrap()]);
        let written = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!((code, stdout.as_str(), stderr.as_str()), (0, "", ""));
        assert!(written.starts_with("{\n  \"format\": 1,\n"));
    }

    #[test]
    fn an_unwritable_output_exits_with_1() {
        let path = scratch("no-such-directory").join("out.json");
        let path = path.to_str().unwrap();
        let (code, _, stderr) = lagerbuch(&[SAMPLE, "-o", path]);
        assert_eq!(code, 1);
        assert!(
            stderr.starts_with(&format!("lagerbuch: {path}: ")),
            "{stderr}"
        );
    }

    #[test]
    fn a_closed_standard_output_exits_with_1() {
        let mut stderr = Vec::new();
        let args = [SAMPLE.to_string()];
        assert_eq!(run(args, &mut Broken, &mut stderr), 1);
        let stderr = String::from_utf8(stderr).unwrap();
        assert_eq!(stderr, "lagerbuch: standard output: closed\n");
        // With standard error closed too, only the exit code is left.
        assert_eq!(run(["--help".to_string()], &mut Broken, &mut Broken), 1);
        assert!(Broken.flush().is_err());
    }

    #[test]
    fn modification_time_is_read() {
        assert!(modified(SAMPLE).is_some());
        assert_eq!(
            modified(scratch("missing-for-mtime").to_str().unwrap()),
            None
        );
    }
}

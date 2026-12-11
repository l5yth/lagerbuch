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

//! End-to-end tests: the built binary against the synthetic fixture.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, UNIX_EPOCH};

/// 2026-12-10T12:02:11Z, the modification time the golden document expects.
const SNAPSHOT: u64 = 1_796_904_131;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn lagerbuch(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lagerbuch"))
        .args(args)
        .output()
        .expect("the binary should start")
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("output should be UTF-8")
}

/// Copies the fixture to a scratch file with a fixed modification time, so
/// that the `snapshot` member is the same on every machine.
fn dated_copy(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("lagerbuch-e2e-{}-{name}", std::process::id()));
    fs::copy(fixture("Syndicator.lua"), &path).expect("the fixture should copy");
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(SNAPSHOT))
        .expect("the modification time should be settable");
    path
}

#[test]
fn the_whole_fixture_matches_the_golden_document() {
    let input = dated_copy("golden.lua");
    let output = lagerbuch(&[input.to_str().unwrap()]);
    fs::remove_file(&input).unwrap();
    assert!(output.status.success());
    assert_eq!(text(&output.stderr), "");
    let expected = fs::read_to_string(fixture("expected.json")).unwrap();
    assert_eq!(text(&output.stdout), expected);
}

#[test]
fn one_character_leaves_the_others_and_all_links_out() {
    let input = fixture("Syndicator.lua");
    let output = lagerbuch(&[input.to_str().unwrap(), "-c", "Hilda Kupferkessel"]);
    assert!(output.status.success());
    let document = text(&output.stdout);
    assert!(document.contains("\"name\": \"Hilda Kupferkessel\""));
    assert!(document.contains("\"guild\": \"Zur Probe\""));
    for absent in ["Bruno", "Einsiedler", "Player-", "|H", "itemLink"] {
        assert!(!document.contains(absent), "{absent} leaked");
    }
}

#[test]
fn output_file_and_list() {
    let input = fixture("Syndicator.lua");
    let input = input.to_str().unwrap();
    let target = std::env::temp_dir().join(format!("lagerbuch-e2e-{}.json", std::process::id()));
    let output = lagerbuch(&[input, "--output", target.to_str().unwrap(), "--no-money"]);
    let written = fs::read_to_string(&target).unwrap();
    fs::remove_file(&target).unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(written.starts_with("{\n  \"format\": 1,"));
    assert!(!written.contains("\"money\""));

    let output = lagerbuch(&["--list", input]);
    assert_eq!(
        text(&output.stdout),
        "Bruno Kupferkessel-RP\nEinsiedler-RP\nHilda Kupferkessel-RP\n"
    );
}

#[test]
fn failures_set_the_exit_code() {
    let usage = lagerbuch(&[]);
    assert_eq!(usage.status.code(), Some(2));
    assert!(text(&usage.stderr).starts_with("lagerbuch: no input file given\n\nUsage:"));

    let missing = lagerbuch(&["/nonexistent/Syndicator.lua"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(text(&missing.stderr).starts_with("lagerbuch: /nonexistent/Syndicator.lua: "));
    assert!(missing.stdout.is_empty());

    let input = fixture("Syndicator.lua");
    let unknown = lagerbuch(&[input.to_str().unwrap(), "-c", "Nobody"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(text(&unknown.stderr).contains("no character matches 'Nobody'"));
}

#[test]
fn help_and_version() {
    let help = lagerbuch(&["--help"]);
    assert!(help.status.success());
    assert!(text(&help.stdout).starts_with("Usage: lagerbuch [OPTIONS] <Syndicator.lua>"));
    let version = lagerbuch(&["--version"]);
    assert_eq!(
        text(&version.stdout),
        format!("lagerbuch {}\n", env!("CARGO_PKG_VERSION"))
    );
}

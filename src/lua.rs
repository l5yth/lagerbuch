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

//! Reader for the Lua that World of Warcraft writes into `SavedVariables`.
//!
//! The game serialises addon state as a list of global assignments whose
//! right-hand sides are literals:
//!
//! ```lua
//! SOME_GLOBAL = {
//! ["key"] = "value",
//! [42] = true,
//! {
//! }, -- [1]
//! }
//! ```
//!
//! [`parse`] reads that subset of Lua 5.1 and nothing more: nested tables,
//! strings with the 5.1 escapes, numbers, booleans, `nil` and `--` line
//! comments. It evaluates no expressions and calls no functions, so a file
//! can be read without trusting it. Long brackets (`[[…]]`, `--[[…]]`) are
//! not supported; the game never writes them.
//!
//! ```
//! let root = lagerbuch::lua::parse(b"ANSWER = { [\"n\"] = 42 }").unwrap();
//! let n = root.get("ANSWER").and_then(|v| v.get("n")).and_then(|v| v.as_f64());
//! assert_eq!(n, Some(42.0));
//! ```

use std::fmt;

/// Deepest table nesting that [`parse`] accepts.
///
/// The parser recurses once per nesting level. The limit keeps a hostile or
/// corrupt file from exhausting the stack, and it bounds the recursion of
/// every consumer that walks the resulting tree.
pub const MAX_DEPTH: usize = 128;

/// A Lua value as it appears in a `SavedVariables` file.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `nil`.
    Nil,
    /// `true` or `false`.
    Bool(bool),
    /// Any number. Lua 5.1 has a single numeric type, a double.
    Num(f64),
    /// A string. Bytes that are not valid UTF-8 are replaced with U+FFFD.
    Str(String),
    /// A table.
    Table(Table),
}

impl Value {
    /// Returns the table if this value is one.
    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Value::Table(table) => Some(table),
            _ => None,
        }
    }

    /// Returns the string slice if this value is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// Returns the number if this value is one.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Num(number) => Some(*number),
            _ => None,
        }
    }

    /// Looks up the string key `name` if this value is a table.
    ///
    /// Shorthand for `self.as_table()?.get(name)`, so lookups chain without
    /// unwrapping at every level.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.as_table()?.get(name)
    }
}

/// A key of a keyed table entry.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    /// `[true] = …` or `[false] = …`.
    Bool(bool),
    /// `[42] = …`.
    Num(f64),
    /// `["name"] = …` or `name = …`.
    Str(String),
}

/// A Lua table: a positional part and a keyed part, both in source order.
///
/// The two parts are kept apart exactly as the file spells them. An entry
/// written as `[1] = x` lands in [`Table::fields`], not in [`Table::items`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// Positional values. The first one has Lua index 1.
    pub items: Vec<Value>,
    /// Keyed entries.
    pub fields: Vec<(Key, Value)>,
}

impl Table {
    /// Returns the value stored under the string key `name`.
    ///
    /// If the key occurs more than once the last occurrence wins, as it does
    /// when Lua evaluates the constructor.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.fields.iter().rev().find_map(|(key, value)| match key {
            Key::Str(text) if text == name => Some(value),
            _ => None,
        })
    }

    /// Iterates over the entries that have string keys, in source order.
    pub fn named(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.fields.iter().filter_map(|(key, value)| match key {
            Key::Str(text) => Some((text.as_str(), value)),
            _ => None,
        })
    }

    /// Iterates over every value: positional ones first, then keyed ones.
    pub fn values(&self) -> impl Iterator<Item = &Value> {
        let keyed = self.fields.iter().map(|(_, value)| value);
        self.items.iter().chain(keyed)
    }
}

/// Why a file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Line of the offending input, counted from 1.
    pub line: usize,
    /// What was wrong there.
    pub message: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Parses a `SavedVariables` file.
///
/// Every global assignment in the file becomes a string-keyed field of the
/// returned table, in file order. The input is taken as bytes because Lua
/// strings are byte strings; a leading UTF-8 byte order mark is skipped.
///
/// # Errors
///
/// Returns a [`ParseError`] carrying the line number when the input is not
/// the Lua subset described in the [module documentation](self), or when
/// tables nest deeper than [`MAX_DEPTH`].
pub fn parse(source: &[u8]) -> Result<Table, ParseError> {
    let mut parser = Parser {
        source,
        pos: 0,
        depth: 0,
    };
    if source.starts_with(b"\xEF\xBB\xBF") {
        parser.pos = 3;
    }
    let mut root = Table::default();
    loop {
        parser.skip_trivia();
        if parser.peek().is_none() {
            return Ok(root);
        }
        let name = parser.name()?;
        parser.skip_trivia();
        parser.expect(b'=', "expected '=' after a global name")?;
        let value = parser.value()?;
        root.fields.push((Key::Str(name), value));
        parser.skip_trivia();
        if parser.peek() == Some(b';') {
            parser.pos += 1;
        }
    }
}

/// Cursor over the input plus the current table nesting depth.
struct Parser<'a> {
    source: &'a [u8],
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    /// The byte under the cursor, or `None` at the end of the input.
    fn peek(&self) -> Option<u8> {
        self.source.get(self.pos).copied()
    }

    /// Builds an error that points at the line under the cursor.
    fn error(&self, message: &'static str) -> ParseError {
        let consumed = &self.source[..self.pos.min(self.source.len())];
        let line = 1 + consumed.iter().filter(|&&byte| byte == b'\n').count();
        ParseError { line, message }
    }

    /// Consumes `byte` or fails with `message`.
    fn expect(&mut self, byte: u8, message: &'static str) -> Result<(), ParseError> {
        if self.peek() != Some(byte) {
            return Err(self.error(message));
        }
        self.pos += 1;
        Ok(())
    }

    /// Skips whitespace and `--` comments up to the end of their line.
    fn skip_trivia(&mut self) {
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() {
                self.pos += 1;
            } else if self.source[self.pos..].starts_with(b"--") {
                while !matches!(self.peek(), None | Some(b'\n')) {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    /// Reads an identifier: a letter or underscore, then letters, digits and
    /// underscores.
    fn name(&mut self) -> Result<String, ParseError> {
        let start = self.pos;
        if !matches!(self.peek(), Some(b'_' | b'a'..=b'z' | b'A'..=b'Z')) {
            return Err(self.error("expected a name"));
        }
        while matches!(self.peek(), Some(byte) if byte == b'_' || byte.is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        Ok(String::from_utf8_lossy(&self.source[start..self.pos]).into_owned())
    }

    /// Reads any value, skipping the trivia in front of it.
    fn value(&mut self) -> Result<Value, ParseError> {
        self.skip_trivia();
        match self.peek() {
            Some(b'{') => self.table(),
            Some(b'"' | b'\'') => self.string().map(Value::Str),
            Some(b'-' | b'.' | b'0'..=b'9') => self.number().map(Value::Num),
            Some(b'_' | b'a'..=b'z' | b'A'..=b'Z') => self.keyword(),
            Some(_) => Err(self.error("unexpected character")),
            None => Err(self.error("unexpected end of input")),
        }
    }

    /// Reads `true`, `false` or `nil`. Any other bare word is an error,
    /// because it would be a variable reference and nothing is evaluated.
    fn keyword(&mut self) -> Result<Value, ParseError> {
        let start = self.pos;
        match self.name()?.as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            "nil" => Ok(Value::Nil),
            _ => {
                self.pos = start;
                Err(self.error("unexpected name; only true, false and nil are values"))
            }
        }
    }

    /// Reads a decimal or `0x` hexadecimal number with an optional minus.
    fn number(&mut self) -> Result<f64, ParseError> {
        let start = self.pos;
        let negative = self.peek() == Some(b'-');
        if negative {
            self.pos += 1;
        }
        let digits = self.pos;
        let rest = &self.source[digits..];
        let hex = rest.starts_with(b"0x") || rest.starts_with(b"0X");
        if hex {
            self.pos += 2;
        }
        while let Some(byte) = self.peek() {
            // A sign belongs to the number only directly after a decimal
            // exponent marker, as in `1e-5`.
            let exponent_sign = !hex
                && matches!(byte, b'+' | b'-')
                && matches!(self.source[self.pos - 1], b'e' | b'E');
            if !(byte.is_ascii_hexdigit() || byte == b'.' || exponent_sign) {
                break;
            }
            self.pos += 1;
        }
        let text = String::from_utf8_lossy(&self.source[digits..self.pos]);
        let magnitude = if hex {
            u64::from_str_radix(&text[2..], 16).ok().map(|n| n as f64)
        } else {
            text.parse::<f64>().ok()
        };
        match magnitude {
            Some(magnitude) if negative => Ok(-magnitude),
            Some(magnitude) => Ok(magnitude),
            None => {
                self.pos = start;
                Err(self.error("malformed number"))
            }
        }
    }

    /// Reads a string delimited by the quote character under the cursor.
    fn string(&mut self) -> Result<String, ParseError> {
        let quote = self.source[self.pos];
        self.pos += 1;
        let mut bytes = Vec::new();
        loop {
            match self.peek() {
                None | Some(b'\n') => return Err(self.error("unterminated string")),
                Some(byte) if byte == quote => {
                    self.pos += 1;
                    return Ok(String::from_utf8_lossy(&bytes).into_owned());
                }
                Some(b'\\') => {
                    self.pos += 1;
                    self.escape(&mut bytes)?;
                }
                Some(byte) => {
                    bytes.push(byte);
                    self.pos += 1;
                }
            }
        }
    }

    /// Decodes one Lua 5.1 escape sequence; the cursor is past the backslash.
    fn escape(&mut self, out: &mut Vec<u8>) -> Result<(), ParseError> {
        let Some(byte) = self.peek() else {
            return Err(self.error("unterminated string"));
        };
        self.pos += 1;
        match byte {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'a' => out.push(0x07),
            b'b' => out.push(0x08),
            b'f' => out.push(0x0C),
            b'v' => out.push(0x0B),
            // A backslash before a line break continues the string. Windows
            // clients write CRLF; both forms yield a single newline.
            b'\r' => {
                out.push(b'\n');
                if self.peek() == Some(b'\n') {
                    self.pos += 1;
                }
            }
            b'0'..=b'9' => {
                // `\ddd`: up to three decimal digits naming one byte.
                let mut code = u32::from(byte - b'0');
                for _ in 0..2 {
                    let Some(digit @ b'0'..=b'9') = self.peek() else {
                        break;
                    };
                    code = code * 10 + u32::from(digit - b'0');
                    self.pos += 1;
                }
                let Ok(code) = u8::try_from(code) else {
                    return Err(self.error("decimal escape above 255"));
                };
                out.push(code);
            }
            // `\\`, `\"`, `\'`, a backslash before a bare newline, and any
            // unknown escape: the character stands for itself.
            other => out.push(other),
        }
        Ok(())
    }

    /// Reads a table constructor; the cursor is on the opening brace.
    fn table(&mut self) -> Result<Value, ParseError> {
        if self.depth == MAX_DEPTH {
            return Err(self.error("tables nested too deeply"));
        }
        self.depth += 1;
        self.pos += 1;
        let mut table = Table::default();
        loop {
            self.skip_trivia();
            match self.peek() {
                None => return Err(self.error("unterminated table")),
                Some(b'}') => break,
                Some(b'[') => {
                    let key = self.bracketed_key()?;
                    let value = self.value()?;
                    table.fields.push((key, value));
                }
                Some(b'_' | b'a'..=b'z' | b'A'..=b'Z') => {
                    // Either `name = value` or a bare keyword used as a
                    // positional value. Read the word, then look for '='.
                    let start = self.pos;
                    let name = self.name()?;
                    self.skip_trivia();
                    if self.peek() == Some(b'=') {
                        self.pos += 1;
                        let value = self.value()?;
                        table.fields.push((Key::Str(name), value));
                    } else {
                        self.pos = start;
                        let value = self.value()?;
                        table.items.push(value);
                    }
                }
                Some(_) => {
                    let value = self.value()?;
                    table.items.push(value);
                }
            }
            self.skip_trivia();
            match self.peek() {
                Some(b',' | b';') => self.pos += 1,
                Some(b'}') => {}
                _ => return Err(self.error("expected ',' or '}' in a table")),
            }
        }
        self.pos += 1;
        self.depth -= 1;
        Ok(Value::Table(table))
    }

    /// Reads `[key] =`; the cursor is on the opening bracket.
    fn bracketed_key(&mut self) -> Result<Key, ParseError> {
        self.pos += 1;
        let start = self.pos;
        let key = match self.value()? {
            Value::Str(text) => Key::Str(text),
            Value::Num(number) => Key::Num(number),
            Value::Bool(flag) => Key::Bool(flag),
            Value::Nil | Value::Table(_) => {
                self.pos = start;
                return Err(self.error("a table key must be a string, number or boolean"));
            }
        };
        self.skip_trivia();
        self.expect(b']', "expected ']' after a table key")?;
        self.skip_trivia();
        self.expect(b'=', "expected '=' after a table key")?;
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses `G = <literal>` and returns the value.
    fn value(literal: &str) -> Value {
        let root = parse(format!("G = {literal}").as_bytes()).expect("literal should parse");
        root.get("G").expect("G should be assigned").clone()
    }

    /// Parses `source` and returns the error it must produce.
    fn failure(source: &str) -> ParseError {
        parse(source.as_bytes()).expect_err("source should be rejected")
    }

    fn text(s: &str) -> Value {
        Value::Str(s.to_string())
    }

    #[test]
    fn empty_input_is_an_empty_root() {
        assert_eq!(parse(b""), Ok(Table::default()));
        assert_eq!(parse(b" \r\n\t-- only a comment"), Ok(Table::default()));
    }

    #[test]
    fn byte_order_mark_is_skipped() {
        let root = parse(b"\xEF\xBB\xBFA = 1").unwrap();
        assert_eq!(root.get("A"), Some(&Value::Num(1.0)));
    }

    #[test]
    fn globals_keep_file_order_and_allow_semicolons() {
        let root = parse(b"B = 2;\nA = 1\n_c9 = nil").unwrap();
        let names: Vec<&str> = root.named().map(|(name, _)| name).collect();
        assert_eq!(names, ["B", "A", "_c9"]);
        assert_eq!(root.get("_c9"), Some(&Value::Nil));
    }

    #[test]
    fn scalars() {
        assert_eq!(value("true"), Value::Bool(true));
        assert_eq!(value("false"), Value::Bool(false));
        assert_eq!(value("nil"), Value::Nil);
        assert_eq!(value("42"), Value::Num(42.0));
        assert_eq!(value("-7"), Value::Num(-7.0));
        assert_eq!(value("3.25"), Value::Num(3.25));
        assert_eq!(value(".5"), Value::Num(0.5));
        assert_eq!(value("1e3"), Value::Num(1000.0));
        assert_eq!(value("1E+3"), Value::Num(1000.0));
        assert_eq!(value("-2.5e-1"), Value::Num(-0.25));
        assert_eq!(value("0x1F"), Value::Num(31.0));
        assert_eq!(value("-0XfF"), Value::Num(-255.0));
        assert_eq!(value("1800000000"), Value::Num(1_800_000_000.0));
    }

    #[test]
    fn strings_and_escapes() {
        assert_eq!(value(r#""plain""#), text("plain"));
        assert_eq!(value("'single \"quoted\"'"), text("single \"quoted\""));
        assert_eq!(value(r#""a\"b\\c\'d""#), text("a\"b\\c'd"));
        assert_eq!(value(r#""\n\r\t""#), text("\n\r\t"));
        assert_eq!(value(r#""\a\b\f\v""#), text("\u{7}\u{8}\u{c}\u{b}"));
        assert_eq!(value(r#""\65\066\0679\q""#), text("ABC9q"));
        assert_eq!(value("\"one\\\ntwo\""), text("one\ntwo"));
        assert_eq!(value("\"one\\\r\ntwo\\\rthree\""), text("one\ntwo\nthree"));
        assert_eq!(value("\"Grüße aus Köln\""), text("Grüße aus Köln"));
        assert_eq!(value(r#""\255""#), text("\u{fffd}"));
        // The hyperlink syntax of the game survives untouched.
        let link = r#""|cnIQ1:|Hitem:6948::::::::1:1491::75:::::::|h[Hearthstone]|h|r""#;
        assert_eq!(
            value(link),
            text("|cnIQ1:|Hitem:6948::::::::1:1491::75:::::::|h[Hearthstone]|h|r")
        );
    }

    #[test]
    fn tables_split_positional_and_keyed_entries() {
        let table = value(
            "{\n\"first\", -- [1]\nnil, -- [2]\ntrue,\n[\"name\"] = \"x\",\n[515] = 5,\n\
             [true] = 1;\nbare = {},\n{\n},\n}",
        );
        let table = table.as_table().unwrap();
        assert_eq!(
            table.items,
            [
                text("first"),
                Value::Nil,
                Value::Bool(true),
                Value::Table(Table::default())
            ]
        );
        assert_eq!(
            table.fields,
            [
                (Key::Str("name".into()), text("x")),
                (Key::Num(515.0), Value::Num(5.0)),
                (Key::Bool(true), Value::Num(1.0)),
                (Key::Str("bare".into()), Value::Table(Table::default())),
            ]
        );
        assert_eq!(table.values().count(), 8);
        assert_eq!(table.named().count(), 2);
    }

    #[test]
    fn table_without_trailing_separator() {
        let table = value("{1,2}");
        assert_eq!(
            table.as_table().unwrap().items,
            [Value::Num(1.0), Value::Num(2.0)]
        );
    }

    #[test]
    fn duplicate_keys_resolve_to_the_last_one() {
        let table = value(r#"{ ["k"] = 1, ["k"] = 2 }"#);
        assert_eq!(table.get("k"), Some(&Value::Num(2.0)));
        assert_eq!(table.get("missing"), None);
    }

    #[test]
    fn accessors_return_none_for_other_types() {
        let number = Value::Num(1.0);
        assert!(number.as_table().is_none());
        assert!(number.as_str().is_none());
        assert!(number.get("x").is_none());
        assert!(Value::Nil.as_f64().is_none());
        assert_eq!(text("s").as_str(), Some("s"));
        assert_eq!(number.as_f64(), Some(1.0));
    }

    #[test]
    fn crlf_line_endings_count_as_one_line_each() {
        let error = failure("A = {\r\n1,\r\n?\r\n}");
        assert_eq!(error.line, 3);
        assert_eq!(error.message, "unexpected character");
    }

    #[test]
    fn nesting_up_to_the_limit_is_accepted() {
        let source = format!("G = {}{}", "{".repeat(MAX_DEPTH), "}".repeat(MAX_DEPTH));
        assert!(parse(source.as_bytes()).is_ok());
    }

    #[test]
    fn nesting_beyond_the_limit_is_rejected() {
        let source = format!("G = {}", "{".repeat(MAX_DEPTH + 1));
        assert_eq!(failure(&source).message, "tables nested too deeply");
    }

    #[test]
    fn malformed_input_reports_what_and_where() {
        let cases = [
            ("1 = 2", "expected a name"),
            ("A 1", "expected '=' after a global name"),
            ("A =", "unexpected end of input"),
            ("A = ?", "unexpected character"),
            (
                "A = other",
                "unexpected name; only true, false and nil are values",
            ),
            ("A = -", "malformed number"),
            ("A = 1.2.3", "malformed number"),
            ("A = 0x", "malformed number"),
            ("A = 12ab", "malformed number"),
            ("A = \"open", "unterminated string"),
            ("A = \"open\nB = 1", "unterminated string"),
            ("A = \"open\\", "unterminated string"),
            ("A = \"\\256\"", "decimal escape above 255"),
            ("A = {", "unterminated table"),
            ("A = { 1 2 }", "expected ',' or '}' in a table"),
            ("A = { 1", "expected ',' or '}' in a table"),
            (
                "A = { [nil] = 1 }",
                "a table key must be a string, number or boolean",
            ),
            (
                "A = { [{}] = 1 }",
                "a table key must be a string, number or boolean",
            ),
            ("A = { [1 = 1 }", "expected ']' after a table key"),
            ("A = { [1] 1 }", "expected '=' after a table key"),
            ("A = { [?] = 1 }", "unexpected character"),
            ("A = { [1] = ? }", "unexpected character"),
            ("A = { x = ? }", "unexpected character"),
            (
                "A = { x }",
                "unexpected name; only true, false and nil are values",
            ),
            ("A = { ? }", "unexpected character"),
        ];
        for (source, message) in cases {
            assert_eq!(failure(source).message, message, "source: {source}");
        }
    }

    #[test]
    fn errors_point_at_the_offending_line() {
        let error = failure("A = {\n[\"ok\"] = 1,\n[\"bad\"] = oops,\n}");
        assert_eq!(error.line, 3);
        assert_eq!(
            error.to_string(),
            "line 3: unexpected name; only true, false and nil are values"
        );
        // The error type is usable wherever a boxed error is expected.
        let boxed: Box<dyn std::error::Error> = Box::new(error);
        assert!(boxed.to_string().starts_with("line 3"));
    }
}

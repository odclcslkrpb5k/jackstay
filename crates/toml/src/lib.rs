//! Reads the TOML (1.1) of `config.toml` (docs/daemon.md, "Configuration"): tables, dotted keys
//! and inline tables of strings, whole numbers and booleans, in every spelling TOML has for them.
//! No setting takes an array, a decimal number, a date or a time, so those are refused, by name and
//! place ([`Error::unsupported`]); everything else means what the `toml` crate says it does, which
//! the tests and the fuzzer hold it to.
//!
//! An error says where and what, and never echoes the file.
#![deny(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::string_slice,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

mod reader;

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;

use reader::{Problem, Reader};

/// How deep tables may nest, dotted keys counted: reading and dropping them recurse.
pub const MAX_DEPTH: usize = 80;

/// Why a text is refused, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// From 1.
    pub line: usize,
    /// In characters, from 1.
    pub column: usize,
    /// What is wrong there.
    pub reason: &'static str,
    /// Whether it may be TOML, but of a kind no setting takes.
    pub unsupported: bool,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}, column {}: {}", self.line, self.column, self.reason)
    }
}

impl std::error::Error for Error {}

/// A value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    String(String),
    Integer(i64),
    Boolean(bool),
    Table(Table),
}

impl Value {
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        if let Value::String(s) = self { Some(s) } else { None }
    }

    #[must_use]
    pub fn as_integer(&self) -> Option<i64> {
        if let Value::Integer(n) = self { Some(*n) } else { None }
    }

    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        if let Value::Boolean(b) = self { Some(*b) } else { None }
    }

    #[must_use]
    pub fn as_table(&self) -> Option<&Table> {
        if let Value::Table(t) = self { Some(t) } else { None }
    }
}

/// How a table came to be, which decides what may still add to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Made {
    /// On the way to another's header: `a` by `[a.b]`. Its own header may still come.
    OnTheWay,
    /// By a dotted key: `a` by `a.b = 1`. Other dotted keys may add to it, no header may name it.
    Dotted,
    /// By its header, once.
    Header,
    /// Written whole in braces: nothing adds to it.
    Inline,
}

/// A table: its keys in order of their names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    entries: BTreeMap<String, Value>,
    made: Made,
}

impl Table {
    fn new(made: Made) -> Self {
        Table { entries: BTreeMap::new(), made }
    }

    /// Each key and its value, in order of the keys.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// The table `key` leads to on the way to another, made if there is none, as `made`.
    fn step(&mut self, key: Key, made: Made) -> Result<&mut Table, Problem> {
        let next = self.entries.entry(key.name).or_insert_with(|| Value::Table(Table::new(made)));
        let Value::Table(next) = next else {
            return Err(Problem::at(key.start, "this key has a value already"));
        };
        match (made, next.made) {
            (_, Made::Inline) => {
                Err(Problem::at(key.start, "a table in braces cannot be added to"))
            }
            (Made::Dotted, Made::Header) => {
                Err(Problem::at(key.start, "this table has a header, and only it may add to it"))
            }
            (Made::Dotted, _) => {
                next.made = Made::Dotted;
                Ok(next)
            }
            _ => Ok(next),
        }
    }

    /// The table `[path]` opens.
    fn open(&mut self, path: Path) -> Result<&mut Table, Problem> {
        let mut table = self;
        for key in path.parents {
            table = table.step(key, Made::OnTheWay)?;
        }
        let start = path.last.start;
        match table.entries.entry(path.last.name) {
            Entry::Vacant(e) => match e.insert(Value::Table(Table::new(Made::Header))) {
                Value::Table(t) => Ok(t),
                _ => Err(Problem::at(start, "not a table")),
            },
            Entry::Occupied(e) => match e.into_mut() {
                Value::Table(t) if t.made == Made::OnTheWay => {
                    t.made = Made::Header;
                    Ok(t)
                }
                _ => Err(Problem::at(start, "this table or key is there already")),
            },
        }
    }

    /// Sets the key at `path` to `value`.
    fn set(&mut self, path: Path, value: Value) -> Result<(), Problem> {
        let mut table = self;
        for key in path.parents {
            table = table.step(key, Made::Dotted)?;
        }
        match table.entries.entry(path.last.name) {
            Entry::Vacant(e) => {
                e.insert(value);
                Ok(())
            }
            Entry::Occupied(_) => {
                Err(Problem::at(path.last.start, "this table or key is there already"))
            }
        }
    }
}

/// One part of a key, and where it starts.
struct Key {
    name: String,
    start: usize,
}

/// A key: the tables it leads through and its last part.
struct Path {
    parents: Vec<Key>,
    last: Key,
}

impl Path {
    /// How many tables deep `self` leads from `depth`, if that is not too deep.
    fn depth(&self, depth: usize) -> Result<usize, Problem> {
        Some(depth.saturating_add(self.parents.len()).saturating_add(1))
            .filter(|&d| d <= MAX_DEPTH)
            .ok_or_else(|| Problem::unsupported(self.last.start, "tables nested too deep"))
    }
}

/// Reads a whole text.
///
/// # Errors
/// The first thing wrong with it, and where.
pub fn parse(text: &str) -> Result<Table, Error> {
    document(&mut Reader::new(text)).map_err(|p| p.place(text))
}

fn document(r: &mut Reader<'_>) -> Result<Table, Problem> {
    r.eat("\u{feff}");
    let mut root = Table::new(Made::Header);
    let mut table = &mut root;
    let mut depth = 0;
    loop {
        r.blanks();
        let start = r.at();
        match r.peek() {
            None => return Ok(root),
            Some('#' | '\r' | '\n') => {}
            Some('[') => {
                r.next();
                if r.eat("[") {
                    return Err(Problem::unsupported(
                        start,
                        "an array of tables, which no setting takes",
                    ));
                }
                let path = key(r)?;
                r.expect("]", "expected ] after the table's name")?;
                depth = path.depth(0)?;
                table = root.open(path)?;
            }
            Some(_) => key_value(r, table, depth, true)?,
        }
        r.end_of_line()?;
    }
}

/// `key = value`, into `table`, which is `depth` deep; on `one_line`, or with lines breaking
/// around the `=`.
fn key_value(
    r: &mut Reader<'_>,
    table: &mut Table,
    depth: usize,
    one_line: bool,
) -> Result<(), Problem> {
    let gap = |r: &mut Reader<'_>| {
        r.blanks();
        if one_line { Ok(()) } else { r.blank_lines() }
    };
    let path = key(r)?;
    gap(r)?;
    r.expect("=", "expected = after the key")?;
    gap(r)?;
    let value = value(r, path.depth(depth)?)?;
    table.set(path, value)
}

/// A key, dotted or not, with the blanks around it.
fn key(r: &mut Reader<'_>) -> Result<Path, Problem> {
    let mut parents = Vec::new();
    loop {
        r.blanks();
        let start = r.at();
        let name = match r.peek() {
            Some('"') => r.basic_string()?,
            Some('\'') => r.literal_string()?,
            _ => r.take_while(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-').to_owned(),
        };
        // Only a quoted key may be empty.
        if r.at() == start {
            return Err(Problem::at(start, "expected a key"));
        }
        r.blanks();
        let key = Key { name, start };
        if !r.eat(".") {
            return Ok(Path { parents, last: key });
        }
        parents.push(key);
    }
}

/// A value; what is in it, if it is a table, is `depth` deep.
fn value(r: &mut Reader<'_>, depth: usize) -> Result<Value, Problem> {
    let start = r.at();
    match r.peek() {
        Some('"') if r.eat("\"\"\"") => r.multi_line_basic().map(Value::String),
        Some('"') => r.basic_string().map(Value::String),
        Some('\'') if r.eat("'''") => r.multi_line_literal().map(Value::String),
        Some('\'') => r.literal_string().map(Value::String),
        Some('{') => inline_table(r, depth).map(Value::Table),
        Some('[') => Err(Problem::unsupported(start, "an array, which no setting takes")),
        _ => {
            let word = r.take_while(|c| c.is_ascii_alphanumeric() || "+-._:".contains(c));
            match word {
                "true" => Ok(Value::Boolean(true)),
                "false" => Ok(Value::Boolean(false)),
                "" => Err(Problem::at(start, "expected a value")),
                _ => integer(word).map(Value::Integer).ok_or_else(|| {
                    let sign = word.strip_prefix(['+', '-']).unwrap_or(word);
                    if sign.chars().all(|c| c.is_ascii_digit() || c == '_') && sign != "_" {
                        Problem::at(
                            start,
                            "not a whole number (no leading 0, _ only between digits, at most \
                             9223372036854775807)",
                        )
                    } else if sign.starts_with(|c: char| c.is_ascii_digit())
                        || ["inf", "nan"].contains(&sign)
                    {
                        Problem::unsupported(
                            start,
                            "not a whole number (no setting takes a decimal, a date or a time)",
                        )
                    } else {
                        Problem::at(start, "not a value (text goes in quotes)")
                    }
                }),
            }
        }
    }
}

/// `{ key = value, … }`: over several lines, with comments and a last comma, if it likes. Lines may
/// break around the `=` too, which TOML does not say but the `toml` crate takes, and it read this
/// file first.
fn inline_table(r: &mut Reader<'_>, depth: usize) -> Result<Table, Problem> {
    r.expect("{", "expected {")?;
    let mut table = Table::new(Made::Inline);
    loop {
        r.blank_lines()?;
        if r.eat("}") {
            return Ok(table);
        }
        key_value(r, &mut table, depth, false)?;
        r.blank_lines()?;
        if !r.eat(",") {
            r.expect("}", "expected , or } after the value")?;
            return Ok(table);
        }
    }
}

/// A whole number: decimal with a sign or none, or hexadecimal, octal or binary without; `_`
/// between digits.
fn integer(word: &str) -> Option<i64> {
    let prefixes = [("0x", 16), ("0o", 8), ("0b", 2)];
    let based = prefixes.iter().find_map(|(p, base)| Some((word.strip_prefix(p)?, *base)));
    let (digits, base) =
        based.unwrap_or_else(|| (word.strip_prefix(['+', '-']).unwrap_or(word), 10));
    // Every part between underscores has digits only, and at least one.
    if !digits.split('_').all(|p| !p.is_empty() && p.chars().all(|c| c.is_digit(base))) {
        return None;
    }
    if base == 10 && digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    let sign = if word.starts_with('-') { "-" } else { "" };
    i64::from_str_radix(&format!("{sign}{}", digits.replace('_', "")), base).ok()
}

//! A small TOML 1.0 reader for policy files (D97), because HUN has no
//! dependencies. Every key keeps its line number for error messages.
//!
//! Three parts of TOML have no use in a policy and are refused with a
//! message: dates and times, arrays of tables (`[[name]]`) and multi-line
//! strings. Everything else follows TOML 1.0, including its rules against
//! defining a key or a table twice. Integers and floats both become `f64`.

use super::PolicyError;

/// Deepest nesting of arrays, inline tables and dotted keys. A policy needs
/// 3; the cap keeps a hostile file from overflowing the stack.
const MAX_DEPTH: usize = 16;

#[derive(Debug)]
pub enum Value {
    Str(String),
    Num(f64),
    Bool,
    Array(Vec<Value>),
    Table(Table),
}

#[derive(Debug)]
pub struct Entry {
    pub key: String,
    pub line: usize,
    pub value: Value,
}

#[derive(Debug)]
pub struct Table {
    /// In file order, which is the order of the joints in the program.
    pub entries: Vec<Entry>,
    made: Made,
}

/// How a table came to exist, which decides who may still add to it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Made {
    /// `a` in `[a.b]`: a later `[a]` may still define it.
    Implied,
    /// `[a]`.
    Header,
    /// `a` in `a.b = 1`.
    Dotted,
    /// `a = { ... }`: closed.
    Inline,
}

impl Table {
    fn new(made: Made) -> Table {
        Table { entries: Vec::new(), made }
    }

    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    fn insert(&mut self, key: Key, value: Value) -> Result<(), PolicyError> {
        if let Some(old) = self.get(&key.name) {
            return Err(twice(&key, old.line));
        }
        self.entries.push(Entry { key: key.name, line: key.line, value });
        Ok(())
    }

    /// The table `key`, made if it does not exist. `made` is `Implied` on
    /// the way to a header and `Dotted` on the way to a dotted key.
    fn enter(&mut self, key: &Key, made: Made) -> Result<&mut Table, PolicyError> {
        let at = match self.entries.iter().position(|e| e.key == key.name) {
            Some(at) => at,
            None => {
                let value = Value::Table(Table::new(made));
                self.entries.push(Entry { key: key.name.clone(), line: key.line, value });
                self.entries.len() - 1
            }
        };
        let entry = &mut self.entries[at];
        let line = entry.line;
        match &mut entry.value {
            // A dotted key may not add to a table that has its own header.
            Value::Table(t) if t.made != Made::Inline && !(made == Made::Dotted && t.made == Made::Header) => {
                if made == Made::Dotted {
                    t.made = Made::Dotted;
                }
                Ok(t)
            }
            _ => Err(twice(key, line)),
        }
    }
}

#[derive(Clone)]
struct Key {
    name: String,
    line: usize,
}

fn error(line: usize, message: impl Into<String>) -> PolicyError {
    PolicyError { line: Some(line), message: message.into() }
}

fn twice(key: &Key, before: usize) -> PolicyError {
    error(key.line, format!("'{}' is already defined on line {before}", key.name))
}

struct Reader<'a> {
    rest: &'a str,
    line: usize,
}

pub fn read(src: &str) -> Result<Table, PolicyError> {
    // PowerShell 5.1 writes a BOM; the HUN lexer skips one too (D35).
    let src = src.strip_prefix('\u{feff}').unwrap_or(src).replace("\r\n", "\n");
    let mut r = Reader { rest: &src, line: 1 };
    let mut root = Table::new(Made::Header);
    let mut section: Vec<Key> = Vec::new();
    loop {
        r.skip_lines()?;
        match r.peek() {
            None => return Ok(root),
            Some('[') => {
                section = r.header()?;
                define(&mut root, &section)?;
            }
            Some(_) => {
                let mut table = &mut root;
                for key in &section {
                    // The header has just defined it, so this only walks.
                    table = table.enter(key, Made::Implied)?;
                }
                r.pair(table, 0)?;
            }
        }
        r.end_of_line()?;
    }
}

/// `[a.b.c]`
fn define(root: &mut Table, path: &[Key]) -> Result<(), PolicyError> {
    let (last, parents) = path.split_last().expect("a header has a key");
    let mut table = root;
    for key in parents {
        table = table.enter(key, Made::Implied)?;
    }
    match table.entries.iter_mut().find(|e| e.key == last.name) {
        None => table.insert(last.clone(), Value::Table(Table::new(Made::Header))),
        Some(entry) => match &mut entry.value {
            Value::Table(t) if t.made == Made::Implied => {
                t.made = Made::Header;
                entry.line = last.line;
                Ok(())
            }
            _ => Err(twice(last, entry.line)),
        },
    }
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn eat(&mut self, text: &str) -> bool {
        match self.rest.strip_prefix(text) {
            Some(rest) => {
                self.rest = rest;
                self.line += text.matches('\n').count();
                true
            }
            None => false,
        }
    }

    /// Take the longest run of characters that pass `keep`.
    fn take(&mut self, keep: impl Fn(char) -> bool) -> &str {
        let end = self.rest.find(|c| !keep(c)).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at(end);
        self.rest = rest;
        taken
    }

    fn found(&self) -> String {
        match self.peek() {
            None => "the end of the file".into(),
            Some('\n') => "the end of the line".into(),
            Some(c) => format!("{c:?}"),
        }
    }

    fn fail<T>(&self, message: impl Into<String>) -> Result<T, PolicyError> {
        Err(error(self.line, message))
    }

    fn skip_spaces(&mut self) {
        self.take(|c| c == ' ' || c == '\t');
    }

    /// Spaces, then a comment if there is one.
    fn skip_comment(&mut self) -> Result<(), PolicyError> {
        self.skip_spaces();
        if self.peek() == Some('#') {
            self.take(|c| c == '\t' || !c.is_ascii_control());
            if !matches!(self.peek(), None | Some('\n')) {
                return self.fail(format!("a comment may not hold the control character {}", self.found()));
            }
        }
        Ok(())
    }

    fn skip_lines(&mut self) -> Result<(), PolicyError> {
        loop {
            self.skip_comment()?;
            if !self.eat("\n") {
                return Ok(());
            }
        }
    }

    fn end_of_line(&mut self) -> Result<(), PolicyError> {
        self.skip_comment()?;
        match self.peek() {
            None | Some('\n') => Ok(()),
            Some(_) => self.fail(format!("expected the end of the line, found {}", self.found())),
        }
    }

    fn header(&mut self) -> Result<Vec<Key>, PolicyError> {
        self.eat("[");
        if self.peek() == Some('[') {
            return self.fail("arrays of tables, [[name]], are not used in a policy; write [name]");
        }
        let path = self.keys()?;
        if !self.eat("]") {
            return self.fail(format!("expected ']' at the end of the table name, found {}", self.found()));
        }
        Ok(path)
    }

    /// `a`, `"a"`, `a.b.c`, with the spaces around it.
    fn keys(&mut self) -> Result<Vec<Key>, PolicyError> {
        let mut keys = Vec::new();
        loop {
            self.skip_spaces();
            let line = self.line;
            let name = match self.peek() {
                Some('"' | '\'') => self.string()?,
                _ => self.take(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-').to_string(),
            };
            if name.is_empty() && !self.rest.starts_with(['.', ']', '=', ' ']) {
                return self.fail(format!("expected a name, found {}", self.found()));
            }
            if name.is_empty() {
                return self.fail("a name is empty");
            }
            keys.push(Key { name, line });
            if keys.len() > MAX_DEPTH {
                return self.fail("the name has too many parts");
            }
            self.skip_spaces();
            if !self.eat(".") {
                return Ok(keys);
            }
        }
    }

    /// `key = value`, stored in `table`.
    fn pair(&mut self, table: &mut Table, depth: usize) -> Result<(), PolicyError> {
        let mut keys = self.keys()?;
        let last = keys.pop().expect("keys returns at least one");
        if !self.eat("=") {
            return self.fail(format!("expected '=' after '{}', found {}", last.name, self.found()));
        }
        let mut table = table;
        for key in &keys {
            table = table.enter(key, Made::Dotted)?;
        }
        self.skip_spaces();
        let value = self.value(depth)?;
        table.insert(last, value)
    }

    fn value(&mut self, depth: usize) -> Result<Value, PolicyError> {
        if depth > MAX_DEPTH {
            return self.fail("the value is nested too deep");
        }
        match self.peek() {
            Some('"' | '\'') => self.string().map(Value::Str),
            Some('[') => self.array(depth),
            Some('{') => self.inline_table(depth),
            _ => self.plain(),
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, PolicyError> {
        let opened = self.line;
        self.eat("[");
        let mut items = Vec::new();
        loop {
            self.skip_lines()?;
            if self.eat("]") {
                return Ok(Value::Array(items));
            }
            if self.peek().is_none() {
                return Err(error(opened, "the array is not closed with ']'"));
            }
            items.push(self.value(depth + 1)?);
            self.skip_lines()?;
            if !self.eat(",") && !matches!(self.peek(), None | Some(']')) {
                return self.fail(format!("expected ',' or ']' in the array, found {}", self.found()));
            }
        }
    }

    fn inline_table(&mut self, depth: usize) -> Result<Value, PolicyError> {
        self.eat("{");
        let mut table = Table::new(Made::Inline);
        self.skip_spaces();
        if self.eat("}") {
            return Ok(Value::Table(table));
        }
        loop {
            self.pair(&mut table, depth + 1)?;
            self.skip_spaces();
            if self.eat("}") {
                close(&mut table);
                return Ok(Value::Table(table));
            }
            if !self.eat(",") {
                return self.fail(format!("expected ',' or '}}' in the inline table, found {}", self.found()));
            }
        }
    }

    /// A one-line string, in double or single quotes.
    fn string(&mut self) -> Result<String, PolicyError> {
        let literal = self.peek() == Some('\'');
        let quote = if literal { "'" } else { "\"" };
        if self.rest.starts_with(&quote.repeat(3)) {
            return self.fail("multi-line strings are not used in a policy");
        }
        self.eat(quote);
        let mut out = String::new();
        loop {
            if self.eat(quote) {
                return Ok(out);
            }
            match self.peek() {
                None | Some('\n') => return self.fail(format!("the string is not closed with {quote}")),
                Some('\\') if !literal => out.push(self.escape()?),
                Some(c) if c != '\t' && c.is_ascii_control() => {
                    return self.fail(format!("a string may not hold the control character {c:?}"));
                }
                Some(c) => {
                    self.rest = &self.rest[c.len_utf8()..];
                    out.push(c);
                }
            }
        }
    }

    fn escape(&mut self) -> Result<char, PolicyError> {
        self.eat("\\");
        for (text, c) in
            [("b", '\u{8}'), ("t", '\t'), ("n", '\n'), ("f", '\u{c}'), ("r", '\r'), ("\"", '"'), ("\\", '\\')]
        {
            if self.eat(text) {
                return Ok(c);
            }
        }
        for (text, digits) in [("u", 4), ("U", 8)] {
            if self.eat(text) {
                let code = self.rest.get(..digits).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
                if let Some(c) = code.and_then(|d| u32::from_str_radix(d, 16).ok()).and_then(char::from_u32) {
                    self.rest = &self.rest[digits..];
                    return Ok(c);
                }
                return self.fail(format!("the escape \\{text} needs {digits} hex digits of a character"));
            }
        }
        self.fail(format!("unknown escape in a string: a backslash and {}; for a backslash write \\\\", self.found()))
    }

    /// A number, `true` or `false`.
    fn plain(&mut self) -> Result<Value, PolicyError> {
        let line = self.line;
        let word = self.take(|c| c.is_ascii_alphanumeric() || "+-_.:".contains(c)).to_string();
        if word.is_empty() {
            return self.fail(format!("expected a value, found {}", self.found()));
        }
        if word == "true" || word == "false" {
            return Ok(Value::Bool);
        }
        match number(&word) {
            Some(v) if v == 0.0 && underflowed(&word) => Err(error(
                line,
                format!("the number {word} is too small for a 64-bit float and would become 0; write 0 or a larger value (D93)"),
            )),
            Some(v) => Ok(Value::Num(v)),
            None => Err(error(
                line,
                format!("'{word}' is not a value a policy can hold: write a number such as 0.5, a string in quotes, or an array"),
            )),
        }
    }
}

/// Nothing may be added to an inline table later, nor to the tables that
/// dotted keys made inside it.
fn close(table: &mut Table) {
    table.made = Made::Inline;
    for entry in &mut table.entries {
        if let Value::Table(t) = &mut entry.value {
            close(t);
        }
    }
}

/// A TOML integer or float. The rules are stricter than Rust's: no leading
/// zero, digits on both sides of the point, `_` only between digits.
fn number(word: &str) -> Option<f64> {
    let unsigned = word.strip_prefix(['+', '-']).unwrap_or(word);
    let sign = if word.starts_with('-') { -1.0 } else { 1.0 };
    match unsigned {
        "inf" => return Some(sign * f64::INFINITY),
        "nan" => return Some(f64::NAN),
        _ => {}
    }
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = word.strip_prefix(prefix) {
            let digits = plain_digits(digits, radix)?;
            return i64::from_str_radix(&digits, radix).ok().map(|n| n as f64);
        }
    }
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((m, e)) => (m, Some(e)),
        None => (unsigned, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (mantissa, None),
    };
    let mut text = plain_digits(whole, 10)?;
    if text.len() > 1 && text.starts_with('0') {
        return None;
    }
    if let Some(f) = fraction {
        text = format!("{text}.{}", plain_digits(f, 10)?);
    }
    if let Some(e) = exponent {
        let digits = plain_digits(e.strip_prefix(['+', '-']).unwrap_or(e), 10)?;
        text = format!("{text}e{}{digits}", if e.starts_with('-') { "-" } else { "" });
    }
    let value = sign * text.parse::<f64>().ok()?;
    // An integer has no negative zero: `-0` is 0, while `-0.0` stays.
    let integer = fraction.is_none() && exponent.is_none();
    Some(if integer && value == 0.0 { 0.0 } else { value })
}

/// `1_000` -> `1000`; `None` unless every `_` stands between two digits.
fn plain_digits(text: &str, radix: u32) -> Option<String> {
    let ok = text.split('_').all(|part| !part.is_empty() && part.chars().all(|c| c.is_digit(radix)));
    ok.then(|| text.replace('_', ""))
}

/// The word reads as a number other than 0 (the lexer's rule, D93).
fn underflowed(word: &str) -> bool {
    word.split(['e', 'E']).next().unwrap_or("").contains(|c| ('1'..='9').contains(&c))
}

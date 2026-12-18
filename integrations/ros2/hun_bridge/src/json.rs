//! A small JSON reader for the audit log replay (D74). Std only, like the
//! rest of the bridge.
//!
//! Numbers keep their source text, so two numbers written by the bridge's
//! own encoder compare equal exactly when their text is equal; nothing is
//! lost or rounded by a round trip through `f64`. Objects keep key order.

/// A parsed JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// The number as written.
    Num(String),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    /// The value under `key` when this is an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => n.parse().ok(),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }

    /// Compact JSON text. For anything the bridge wrote, this is the text
    /// it wrote.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn write(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Num(n) => out.push_str(n),
            Value::Str(s) => out.push_str(&crate::json_str(s)),
            Value::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out);
                }
                out.push(']');
            }
            Value::Obj(kv) => {
                out.push('{');
                for (i, (k, v)) in kv.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&crate::json_str(k));
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// Deepest nesting accepted. The log's records are three levels deep; the
/// limit keeps a hostile line from exhausting the stack.
const MAX_DEPTH: usize = 64;

/// Parse one JSON text. `None` if it is not exactly one valid value
/// (surrounding whitespace allowed).
pub fn parse(s: &str) -> Option<Value> {
    let b = s.as_bytes();
    let mut i = 0;
    let v = value(b, &mut i, 0)?;
    ws(b, &mut i);
    (i == b.len()).then_some(v)
}

fn ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && matches!(b[*i], b' ' | b'\t' | b'\n' | b'\r') {
        *i += 1;
    }
}

fn value(b: &[u8], i: &mut usize, depth: usize) -> Option<Value> {
    if depth > MAX_DEPTH {
        return None;
    }
    ws(b, i);
    match *b.get(*i)? {
        b'n' => lit(b, i, "null", Value::Null),
        b't' => lit(b, i, "true", Value::Bool(true)),
        b'f' => lit(b, i, "false", Value::Bool(false)),
        b'"' => string(b, i).map(Value::Str),
        b'[' => {
            *i += 1;
            let mut out = Vec::new();
            ws(b, i);
            if b.get(*i) == Some(&b']') {
                *i += 1;
                return Some(Value::Arr(out));
            }
            loop {
                out.push(value(b, i, depth + 1)?);
                ws(b, i);
                match *b.get(*i)? {
                    b',' => *i += 1,
                    b']' => {
                        *i += 1;
                        return Some(Value::Arr(out));
                    }
                    _ => return None,
                }
            }
        }
        b'{' => {
            *i += 1;
            let mut out = Vec::new();
            ws(b, i);
            if b.get(*i) == Some(&b'}') {
                *i += 1;
                return Some(Value::Obj(out));
            }
            loop {
                ws(b, i);
                if b.get(*i) != Some(&b'"') {
                    return None;
                }
                let k = string(b, i)?;
                ws(b, i);
                if b.get(*i) != Some(&b':') {
                    return None;
                }
                *i += 1;
                let v = value(b, i, depth + 1)?;
                out.push((k, v));
                ws(b, i);
                match *b.get(*i)? {
                    b',' => *i += 1,
                    b'}' => {
                        *i += 1;
                        return Some(Value::Obj(out));
                    }
                    _ => return None,
                }
            }
        }
        b'-' | b'0'..=b'9' => number(b, i),
        _ => None,
    }
}

fn lit(b: &[u8], i: &mut usize, word: &str, v: Value) -> Option<Value> {
    if b[*i..].starts_with(word.as_bytes()) {
        *i += word.len();
        Some(v)
    } else {
        None
    }
}

fn number(b: &[u8], i: &mut usize) -> Option<Value> {
    let start = *i;
    if b[*i] == b'-' {
        *i += 1;
    }
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > s
    };
    if !digits(i) {
        return None;
    }
    if b.get(*i) == Some(&b'.') {
        *i += 1;
        if !digits(i) {
            return None;
        }
    }
    if matches!(b.get(*i), Some(b'e' | b'E')) {
        *i += 1;
        if matches!(b.get(*i), Some(b'+' | b'-')) {
            *i += 1;
        }
        if !digits(i) {
            return None;
        }
    }
    Some(Value::Num(std::str::from_utf8(&b[start..*i]).ok()?.to_string()))
}

fn string(b: &[u8], i: &mut usize) -> Option<String> {
    // b[*i] is the opening quote.
    *i += 1;
    let mut out = String::new();
    loop {
        let c = *b.get(*i)?;
        match c {
            b'"' => {
                *i += 1;
                return Some(out);
            }
            b'\\' => {
                *i += 1;
                match *b.get(*i)? {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = |i: usize| -> Option<u32> {
                            u32::from_str_radix(std::str::from_utf8(b.get(i..i + 4)?).ok()?, 16).ok()
                        };
                        let hi = hex(*i + 1)?;
                        *i += 4;
                        let ch = if (0xD800..0xDC00).contains(&hi) {
                            // A surrogate pair: \uD83D\uDE00.
                            if b.get(*i + 1..*i + 3) != Some(b"\\u") {
                                return None;
                            }
                            let lo = hex(*i + 3)?;
                            if !(0xDC00..0xE000).contains(&lo) {
                                return None;
                            }
                            *i += 6;
                            char::from_u32(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00))?
                        } else {
                            char::from_u32(hi)?
                        };
                        out.push(ch);
                    }
                    _ => return None,
                }
                *i += 1;
            }
            c if c < 0x20 => return None,
            _ => {
                // Copy one UTF-8 character (the input is a &str).
                let len = match c {
                    0x00..=0x7F => 1,
                    0xC0..=0xDF => 2,
                    0xE0..=0xEF => 3,
                    _ => 4,
                };
                out.push_str(std::str::from_utf8(b.get(*i..*i + len)?).ok()?);
                *i += len;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_what_the_bridge_writes() {
        for s in [
            "{\"type\":\"step\",\"verdict\":\"accepted\",\"outcomes\":[{\"joint\":\"j1\",\"outcome\":\"commanded\",\"from_ai\":true}],\"trap\":null,\"n\":-1.5e-7}",
            "[]",
            "{}",
            "\"a\\\"b\\\\c\\n\\u0001\"",
            "[0.30000000000000004,1e300,-0.0]",
        ] {
            assert_eq!(parse(s).unwrap().to_json(), s);
        }
    }

    #[test]
    fn rejects_what_is_not_one_json_value() {
        for s in ["", "{", "{\"a\":1,}", "[1,]", "01x", "\"unterminated", "{\"a\" 1}", "nul", "1 2", "-", "1.", "\"\u{1}\""] {
            assert!(parse(s).is_none(), "{s:?}");
        }
        let deep = "[".repeat(200) + &"]".repeat(200);
        assert!(parse(&deep).is_none(), "too deep");
    }

    #[test]
    fn reads_escapes_and_non_ascii() {
        assert_eq!(parse("\"\\u00e9\\ud83d\\ude00 หุ่น\"").unwrap(), Value::Str("é😀 หุ่น".into()));
        assert!(parse("\"\\ud83d\"").is_none(), "a lone high surrogate");
    }
}

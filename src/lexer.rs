//! HUN v0.1 lexer. Tokens carry line numbers for compile errors (SPEC §9).

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    // number literal: value, unit suffix ("" = dimensionless or i32 if integer text)
    Num(f64, String, bool), // (value, unit, is_integer_text)
    Str(String),
    Sym(String), // operators / punctuation: { } ( ) : , = .. < > + - * / ; -> etc.
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    /// B86: 1-based column of the token start within its line.
    pub col: usize,
}

pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    // D35.1: a UTF-8 BOM at position 0 (PowerShell 5.1 writes one) is
    // skipped, never an error; a BOM anywhere else stays unexpected.
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut line_start = 0usize;
    // SPEC §1: first line must be `hun 0`. Checked by parser via tokens? Check here cheaply:
    // we keep lexer general; parser validates.
    let is_id_start = |c: char| c.is_ascii_alphabetic() || c == '_';
    let is_id_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' { line += 1; line_start = i + 1; i += 1; continue; }
        if c.is_whitespace() { i += 1; continue; }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' { i += 1; }
            continue;
        }
        let start_line = line;
        let start_col = i - line_start + 1;
        if is_id_start(c) {
            // B64: non-finite literals checked BEFORE the longest-identifier
            // scan, because a unit suffix is identifier characters too
            // (`NaNrad` would otherwise lex as one Ident). Match `NaN`/`inf`
            // only when what follows is a known unit suffix (longest first,
            // not glued to further identifier chars) or a non-identifier
            // boundary; `NaNfoo`/`infinity` stay plain identifiers.
            let word_at = |i: usize, word: &str| -> bool {
                let wc: Vec<char> = word.chars().collect();
                chars.get(i..i + wc.len()).map(|s| s == wc.as_slice()).unwrap_or(false)
            };
            let mut handled = false;
            for lit in ["NaN", "inf"] {
                if word_at(i, lit) {
                    let after_lit = i + lit.chars().count();
                    let rest: String = chars[after_lit..].iter().take(8).collect();
                    let mut unit: Option<&str> = None;
                    for u in ["rad/s2", "rad/s", "m/s2", "m/s", "kg/s", "N/s", "deg", "rad", "kg", "mm", "m", "s", "N", "J"] {
                        if rest.starts_with(u) {
                            let after = chars.get(after_lit + u.chars().count()).copied();
                            if !matches!(after, Some(ch) if is_id_char(ch)) {
                                unit = Some(u);
                                break;
                            }
                        }
                    }
                    let boundary_ok = match chars.get(after_lit).copied() {
                        None => true,
                        Some(ch) => !is_id_char(ch),
                    };
                    if unit.is_some() || boundary_ok {
                        let v = if lit == "NaN" { f64::NAN } else { f64::INFINITY };
                        let unit_s = unit.unwrap_or("");
                        out.push(Token { tok: Tok::Num(v, unit_s.to_string(), false), line: start_line, col: start_col });
                        i = after_lit + unit_s.chars().count();
                        handled = true;
                        break;
                    }
                }
            }
            if handled { continue; }
            let s = i;
            while i < chars.len() && is_id_char(chars[i]) { i += 1; }
            let w: String = chars[s..i].iter().collect();
            out.push(Token { tok: Tok::Ident(w), line: start_line, col: start_col });
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let s = i;
            let mut has_dot = false;
            let mut has_exp = false;
            while i < chars.len() {
                let d = chars[i];
                if d.is_ascii_digit() { i += 1; }
                else if d == '.' && !has_dot && !has_exp
                    && !(i + 1 < chars.len() && chars[i + 1] == '.') { has_dot = true; i += 1; }
                else if (d == 'e' || d == 'E') && !has_exp {
                    has_exp = true; i += 1;
                    if i < chars.len() && (chars[i] == '-' || chars[i] == '+') { i += 1; }
                } else { break; }
            }
            let num_text: String = chars[s..i].iter().collect();
            // unit suffix: longest match rad, m/s, rad/s, N, m, s
            let rest: String = chars[i..].iter().take(8).collect();
            let mut unit = String::new();
            for u in ["rad/s2", "rad/s", "m/s2", "m/s", "kg/s", "N/s", "deg", "rad", "kg", "mm", "m", "s", "N", "J"] {
                if rest.starts_with(u) {
                    let after = chars.get(i + u.chars().count()).copied();
                    // unit must not be glued to identifier chars (e.g. `1sec` is not `1s`)
                    if !matches!(after, Some(ch) if is_id_char(ch)) {
                        unit = u.to_string();
                        i += u.chars().count();
                        break;
                    }
                }
            }
            let v: f64 = num_text.parse().map_err(|_| format!("line {start_line}: bad number '{num_text}'"))?;
            // D93: a literal with a nonzero digit before its exponent that
            // parses to 0 underflowed (`1e-400`); it is not the 0 it reads as.
            let mantissa = num_text.split(['e', 'E']).next().unwrap_or("");
            if v == 0.0 && mantissa.chars().any(|d| ('1'..='9').contains(&d)) {
                return Err(format!("line {start_line}: number literal '{num_text}' is too small for a 64-bit float and would become 0; write 0 or a larger value (SPEC §3, D93)"));
            }
            let is_int_text = !has_dot && !has_exp;
            out.push(Token { tok: Tok::Num(v, unit, is_int_text), line: start_line, col: start_col });
            continue;
        }
        if c == '"' {
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '"' { closed = true; i += 1; break; }
                if chars[i] == '\n' { break; }
                s.push(chars[i]); i += 1;
            }
            if !closed { return Err(format!("line {start_line}: unterminated string")); }
            out.push(Token { tok: Tok::Str(s), line: start_line, col: start_col });
            continue;
        }
        // `..<` must win over `..` + `<` (SPEC §7 `for i in 0..<N>`)
        let three: String = chars[i..].iter().take(3).collect();
        if three == "..<" {
            out.push(Token { tok: Tok::Sym("..<".into()), line: start_line, col: start_col });
            i += 3; continue;
        }
        // symbols: try two-char first
        let two: String = chars[i..].iter().take(2).collect();
        if ["..", "->", "<=", ">=", "==", "!=", "&&", "||"].contains(&two.as_str()) {
            out.push(Token { tok: Tok::Sym(two), line: start_line, col: start_col });
            i += 2; continue;
        }
        if "{}():,=<>+-*/;!".contains(c) {
            out.push(Token { tok: Tok::Sym(c.to_string()), line: start_line, col: start_col });
            i += 1; continue;
        }
        return Err(format!("line {start_line}: unexpected character '{c}'"));
    }
    out.push(Token { tok: Tok::Eof, line, col: i - line_start + 1 });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // B86 regression: `Token.col` is documented as the 1-based column of
    // the token start WITHIN ITS LINE. `line_start` must advance at every
    // '\n'; otherwise every token after line 1 reports a whole-file
    // character offset instead of a column.
    #[test]
    fn column_is_per_line_not_file_offset() {
        let src = "hun 0\nrobot r {\n  joints: s: rad\n}\n";
        let toks = lex(src).expect("lex");
        let j = toks
            .iter()
            .find(|t| matches!(&t.tok, Tok::Ident(s) if s == "joints"))
            .expect("joints token");
        assert_eq!(j.line, 3, "joints is on line 3");
        assert_eq!(j.col, 3, "joints starts at column 3 of line 3 (two spaces, then text); got {}", j.col);
        assert_eq!((toks[0].line, toks[0].col), (1, 1), "first token is line 1 col 1");
    }

    // D35.1: a UTF-8 BOM (PowerShell 5.1 writes one) at the very start of
    // the file must be accepted, not a COMPILE_ERROR. Only the first
    // character is stripped; a BOM elsewhere stays an error.
    #[test]
    fn leading_bom_is_accepted() {
        let plain = "hun 0\nrobot r {\n  joints: s: rad\n}\n";
        let with_bom = format!("\u{feff}{plain}");
        let a = lex(plain).expect("plain lexes");
        let b = lex(&with_bom).expect("BOM-prefixed source must lex");
        assert_eq!(a.len(), b.len());
        assert_eq!((b[0].line, b[0].col), (1, 1), "first real token stays at line 1 col 1");
        // a mid-file BOM is not whitespace: still an error, never eaten
        assert!(lex("hun 0\n\u{feff}robot r {}\n").is_err(), "mid-file BOM must stay an error");
    }
}

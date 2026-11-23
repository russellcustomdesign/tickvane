//! Minimal strict JSON parser (std-only, ADR 0002). Numbers are kept as text so no precision is lost.

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self { Json::Obj(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v), _ => None }
    }
    pub fn str(&self) -> Option<&str> { match self { Json::Str(s) => Some(s), _ => None } }
    /// String or number, as text (Coinbase sends some counters as either).
    pub fn text(&self) -> Option<&str> { match self { Json::Str(s) | Json::Num(s) => Some(s), _ => None } }
    pub fn arr(&self) -> Option<&[Json]> { match self { Json::Arr(a) => Some(a), _ => None } }
    pub fn u64(&self) -> Option<u64> { self.text()?.parse().ok() }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError { pub pos: usize, pub msg: &'static str }

pub fn parse(s: &str) -> Result<Json, JsonError> {
    let mut p = P { b: s.as_bytes(), i: 0, depth: 0 };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() { return Err(p.err("trailing characters")); }
    Ok(v)
}

struct P<'a> { b: &'a [u8], i: usize, depth: usize }

impl P<'_> {
    fn err(&self, msg: &'static str) -> JsonError { JsonError { pos: self.i, msg } }
    fn ws(&mut self) { while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') { self.i += 1; } }
    fn lit(&mut self, w: &[u8], v: Json) -> Result<Json, JsonError> {
        if self.b[self.i..].starts_with(w) { self.i += w.len(); Ok(v) } else { Err(self.err("bad literal")) }
    }

    fn value(&mut self) -> Result<Json, JsonError> {
        if self.i >= self.b.len() { return Err(self.err("unexpected end")); }
        match self.b[self.i] {
            b'{' => self.obj(),
            b'[' => self.arr(),
            b'"' => Ok(Json::Str(self.string()?)),
            b't' => self.lit(b"true", Json::Bool(true)),
            b'f' => self.lit(b"false", Json::Bool(false)),
            b'n' => self.lit(b"null", Json::Null),
            b'-' | b'0'..=b'9' => self.num(),
            _ => Err(self.err("unexpected character")),
        }
    }

    fn enter(&mut self) -> Result<(), JsonError> {
        self.depth += 1;
        if self.depth > 64 { Err(self.err("nesting too deep")) } else { Ok(()) }
    }

    fn obj(&mut self) -> Result<Json, JsonError> {
        self.enter()?;
        self.i += 1;
        let mut kv = vec![];
        self.ws();
        if self.b.get(self.i) == Some(&b'}') { self.i += 1; self.depth -= 1; return Ok(Json::Obj(kv)); }
        loop {
            self.ws();
            if self.b.get(self.i) != Some(&b'"') { return Err(self.err("expected key")); }
            let k = self.string()?;
            self.ws();
            if self.b.get(self.i) != Some(&b':') { return Err(self.err("expected ':'")); }
            self.i += 1;
            self.ws();
            let v = self.value()?;
            kv.push((k, v));
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b'}') => { self.i += 1; self.depth -= 1; return Ok(Json::Obj(kv)); }
                _ => return Err(self.err("expected ',' or '}'")),
            }
        }
    }

    fn arr(&mut self) -> Result<Json, JsonError> {
        self.enter()?;
        self.i += 1;
        let mut v = vec![];
        self.ws();
        if self.b.get(self.i) == Some(&b']') { self.i += 1; self.depth -= 1; return Ok(Json::Arr(v)); }
        loop {
            self.ws();
            v.push(self.value()?);
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => self.i += 1,
                Some(b']') => { self.i += 1; self.depth -= 1; return Ok(Json::Arr(v)); }
                _ => return Err(self.err("expected ',' or ']'")),
            }
        }
    }

    fn num(&mut self) -> Result<Json, JsonError> {
        let start = self.i;
        if self.b[self.i] == b'-' { self.i += 1; }
        let digits = |p: &mut Self| { let s = p.i; while p.i < p.b.len() && p.b[p.i].is_ascii_digit() { p.i += 1; } p.i - s };
        let n = digits(self);
        if n == 0 { return Err(self.err("bad number")); }
        if n > 1 && self.b[self.i - n] == b'0' { return Err(self.err("leading zero")); }
        if self.b.get(self.i) == Some(&b'.') { self.i += 1; if digits(self) == 0 { return Err(self.err("bad fraction")); } }
        if matches!(self.b.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'+' | b'-')) { self.i += 1; }
            if digits(self) == 0 { return Err(self.err("bad exponent")); }
        }
        Ok(Json::Num(String::from_utf8_lossy(&self.b[start..self.i]).into_owned()))
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let h = self.b.get(self.i..self.i + 4).ok_or_else(|| self.err("short \\u escape"))?;
        let v = u32::from_str_radix(std::str::from_utf8(h).map_err(|_| self.err("bad \\u"))?, 16).map_err(|_| self.err("bad \\u"))?;
        self.i += 4;
        Ok(v)
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.i += 1;
        let mut out = String::new();
        loop {
            let start = self.i;
            while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\' && self.b[self.i] >= 0x20 { self.i += 1; }
            out.push_str(std::str::from_utf8(&self.b[start..self.i]).map_err(|_| self.err("invalid utf-8"))?);
            match self.b.get(self.i) {
                Some(b'"') => { self.i += 1; return Ok(out); }
                Some(b'\\') => {
                    self.i += 1;
                    let c = *self.b.get(self.i).ok_or_else(|| self.err("bad escape"))?;
                    self.i += 1;
                    match c {
                        b'"' => out.push('"'), b'\\' => out.push('\\'), b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'), b'f' => out.push('\u{c}'), b'n' => out.push('\n'), b'r' => out.push('\r'), b't' => out.push('\t'),
                        b'u' => {
                            let mut cp = self.hex4()?;
                            if (0xD800..0xDC00).contains(&cp) {
                                if !self.b[self.i..].starts_with(b"\\u") { return Err(self.err("lone surrogate")); }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) { return Err(self.err("bad surrogate pair")); }
                                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                            }
                            out.push(char::from_u32(cp).ok_or_else(|| self.err("bad code point"))?);
                        }
                        _ => return Err(self.err("bad escape")),
                    }
                }
                Some(_) => return Err(self.err("control character in string")),
                None => return Err(self.err("unterminated string")),
            }
        }
    }
}

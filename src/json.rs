//! Just enough JSON: escaping for what we send, and a small bounded parser for what Discord replies.

/// Appends `s` as a quoted JSON string.
pub fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                out.push_str("\\u00");
                let n = c as u32;
                out.push(char::from_digit(n >> 4, 16).unwrap_or('0'));
                out.push(char::from_digit(n & 15, 16).unwrap_or('0'));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self, key: &str) -> Option<f64> {
        match self.get(key) {
            Some(Value::Num(n)) => Some(*n),
            _ => None,
        }
    }
}

const MAX_DEPTH: u32 = 32;

pub fn parse(src: &[u8]) -> Option<Value> {
    let mut p = Parser { s: src, i: 0 };
    let v = p.value(0)?;
    p.ws();
    (p.i == src.len()).then_some(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while matches!(self.s.get(self.i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> Option<()> {
        self.ws();
        (self.s.get(self.i) == Some(&c)).then(|| self.i += 1)
    }
    fn word(&mut self, w: &[u8], v: Value) -> Option<Value> {
        self.s.get(self.i..)?.starts_with(w).then(|| {
            self.i += w.len();
            v
        })
    }
    fn value(&mut self, depth: u32) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.ws();
        match *self.s.get(self.i)? {
            b'n' => self.word(b"null", Value::Null),
            b't' => self.word(b"true", Value::Bool(true)),
            b'f' => self.word(b"false", Value::Bool(false)),
            b'"' => self.string().map(Value::Str),
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                if self.eat(b']').is_some() {
                    return Some(Value::Arr(v));
                }
                loop {
                    v.push(self.value(depth + 1)?);
                    if self.eat(b',').is_none() {
                        self.eat(b']')?;
                        return Some(Value::Arr(v));
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                if self.eat(b'}').is_some() {
                    return Some(Value::Obj(v));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    self.eat(b':')?;
                    v.push((k, self.value(depth + 1)?));
                    if self.eat(b',').is_none() {
                        self.eat(b'}')?;
                        return Some(Value::Obj(v));
                    }
                }
            }
            _ => {
                let start = self.i;
                while matches!(self.s.get(self.i), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok().map(Value::Num)
            }
        }
    }
    fn hex4(&mut self) -> Option<u16> {
        let h = self.s.get(self.i..self.i + 4)?;
        let mut n = 0u16;
        for &b in h {
            n = n << 4 | (b as char).to_digit(16)? as u16;
        }
        self.i += 4;
        Some(n)
    }
    fn string(&mut self) -> Option<String> {
        if self.s.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.s.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    let ch = match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'"' | b'\\' | b'/' => e as char,
                        b'u' => {
                            let hi = self.hex4()?;
                            let mut units = vec![hi];
                            if (0xD800..0xDC00).contains(&hi) && self.s.get(self.i..self.i + 2) == Some(b"\\u") {
                                self.i += 2;
                                units.push(self.hex4()?);
                            }
                            out.extend_from_slice(String::from_utf16_lossy(&units).as_bytes());
                            continue;
                        }
                        _ => return None,
                    };
                    let mut b = [0; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut b).as_bytes());
                }
                c => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        for s in ["", "a\"b\\c", "\n\t\u{1}", "héllo 🎮 مرحبا"] {
            let mut q = String::new();
            quote(&mut q, s);
            assert_eq!(parse(q.as_bytes()), Some(Value::Str(s.into())));
        }
    }
    #[test]
    fn hostile() {
        assert!(parse(&vec![b'['; 100_000]).is_none());
        for s in ["", "{", "{\"a\"", "\"\\u12", "\"\\uD800\\u", "[1,]", "nul", "1 2", "{\"a\":}"] {
            assert!(parse(s.as_bytes()).is_none(), "{s}");
        }
        assert_eq!(parse(br#""\ud83c\udfae""#), Some(Value::Str("🎮".into())));
        // Every truncation and many corruptions of a real message must fail cleanly, never crash.
        let m = br#"{"cmd":"DISPATCH","data":{"v":1,"user":{"id":"1","username":"b\u00f6b","flags":0}},"evt":"READY","nonce":null}"#;
        assert_eq!(parse(m).unwrap().get("data").unwrap().get("user").unwrap().text("username"), Some("böb"));
        for n in 0..m.len() {
            assert!(parse(&m[..n]).is_none());
            for b in [0u8, 0xff, b'"', b'\\', b'{', b']'] {
                let mut x = m.to_vec();
                x[n] = b;
                let _ = parse(&x);
            }
        }
    }
}

use std::collections::BTreeSet;

use crate::error::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

pub fn parse_stored(bytes: &[u8]) -> Result<Json, Error> {
    let trimmed = strip_one_newline(bytes);
    parse(trimmed)
}

pub fn parse(bytes: &[u8]) -> Result<Json, Error> {
    scan_float_tokens(bytes)?;
    let mut p = Parser { bytes, i: 0 };
    p.skip_ws();
    let v = p.value()?;
    p.skip_ws();
    if p.i != p.bytes.len() {
        return Err(Error::schema("trailing data"));
    }
    Ok(v)
}

pub fn canonicalize(v: &Json) -> Vec<u8> {
    let mut out = Vec::new();
    write_canon(v, &mut out);
    out
}

pub fn strip_one_newline(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\n").unwrap_or(bytes)
}

fn scan_float_tokens(bytes: &[u8]) -> Result<(), Error> {
    let mut i = 0;
    let mut in_str = false;
    let mut escape = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if b == b'-' || b.is_ascii_digit() {
            let start = i;
            if b == b'-' {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && matches!(bytes[i], b'.' | b'e' | b'E') {
                return Err(Error::schema("floating-point numbers are rejected"));
            }
            if start == i {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    Ok(())
}

fn write_canon(v: &Json, out: &mut Vec<u8>) {
    match v {
        Json::Null => out.extend_from_slice(b"null"),
        Json::Bool(true) => out.extend_from_slice(b"true"),
        Json::Bool(false) => out.extend_from_slice(b"false"),
        Json::Int(n) => out.extend_from_slice(n.to_string().as_bytes()),
        Json::Str(s) => write_str(s, out),
        Json::Arr(items) => {
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write_canon(item, out);
            }
            out.push(b']');
        }
        Json::Obj(fields) => {
            let mut keys: Vec<&(String, Json)> = fields.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            out.push(b'{');
            for (i, (k, val)) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                write_str(k, out);
                out.push(b':');
                write_canon(val, out);
            }
            out.push(b'}');
        }
    }
}

fn write_str(s: &str, out: &mut Vec<u8>) {
    out.push(b'"');
    for c in s.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\u{08}' => out.extend_from_slice(b"\\b"),
            '\u{0c}' => out.extend_from_slice(b"\\f"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 => {
                out.extend_from_slice(format!("\\u{:04x}", c as u32).as_bytes());
            }
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out.push(b'"');
}

struct Parser<'a> {
    bytes: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while self.i < self.bytes.len()
            && matches!(self.bytes[self.i], b' ' | b'\n' | b'\r' | b'\t')
        {
            self.i += 1;
        }
    }

    fn peek(&self) -> Result<u8, Error> {
        self.bytes
            .get(self.i)
            .copied()
            .ok_or_else(|| Error::schema("unexpected end of json"))
    }

    fn bump(&mut self) -> Result<u8, Error> {
        let b = self.peek()?;
        self.i += 1;
        Ok(b)
    }

    fn value(&mut self) -> Result<Json, Error> {
        self.skip_ws();
        match self.peek()? {
            b'n' => self.lit(b"null", Json::Null),
            b't' => self.lit(b"true", Json::Bool(true)),
            b'f' => self.lit(b"false", Json::Bool(false)),
            b'"' => Ok(Json::Str(self.string()?)),
            b'[' => self.array(),
            b'{' => self.object(),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(Error::schema("invalid json value")),
        }
    }

    fn lit(&mut self, lit: &[u8], v: Json) -> Result<Json, Error> {
        if self.bytes.get(self.i..self.i + lit.len()) == Some(lit) {
            self.i += lit.len();
            Ok(v)
        } else {
            Err(Error::schema("invalid json literal"))
        }
    }

    fn array(&mut self) -> Result<Json, Error> {
        self.bump()?;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek()? == b']' {
            self.bump()?;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_ws();
            match self.bump()? {
                b',' => {
                    self.skip_ws();
                }
                b']' => return Ok(Json::Arr(items)),
                _ => return Err(Error::schema("invalid json array")),
            }
        }
    }

    fn object(&mut self) -> Result<Json, Error> {
        self.bump()?;
        self.skip_ws();
        let mut fields = Vec::new();
        let mut seen = BTreeSet::new();
        if self.peek()? == b'}' {
            self.bump()?;
            return Ok(Json::Obj(fields));
        }
        loop {
            self.skip_ws();
            if self.peek()? != b'"' {
                return Err(Error::schema("object key must be a string"));
            }
            let key = self.string()?;
            if !seen.insert(key.clone()) {
                return Err(Error::schema("duplicate object key"));
            }
            self.skip_ws();
            if self.bump()? != b':' {
                return Err(Error::schema("expected colon"));
            }
            let val = self.value()?;
            fields.push((key, val));
            self.skip_ws();
            match self.bump()? {
                b',' => {
                    self.skip_ws();
                }
                b'}' => return Ok(Json::Obj(fields)),
                _ => return Err(Error::schema("invalid json object")),
            }
        }
    }

    fn string(&mut self) -> Result<String, Error> {
        if self.bump()? != b'"' {
            return Err(Error::schema("expected string"));
        }
        let mut out = String::new();
        loop {
            let b = self.bump()?;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let e = self.bump()?;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut hex = [0u8; 4];
                            for slot in &mut hex {
                                *slot = self.bump()?;
                            }
                            let s = std::str::from_utf8(&hex)
                                .map_err(|_| Error::schema("invalid unicode escape"))?;
                            let cp = u32::from_str_radix(s, 16)
                                .map_err(|_| Error::schema("invalid unicode escape"))?;
                            let ch = char::from_u32(cp)
                                .ok_or_else(|| Error::schema("invalid unicode escape"))?;
                            out.push(ch);
                        }
                        _ => return Err(Error::schema("invalid string escape")),
                    }
                }
                b if b < 0x20 => return Err(Error::schema("unescaped control in string")),
                b if b < 0x80 => out.push(b as char),
                _ => {
                    let start = self.i - 1;
                    let width = utf8_width(b).ok_or_else(|| Error::schema("invalid utf-8"))?;
                    let end = start + width;
                    let slice = self
                        .bytes
                        .get(start..end)
                        .ok_or_else(|| Error::schema("invalid utf-8"))?;
                    let s =
                        std::str::from_utf8(slice).map_err(|_| Error::schema("invalid utf-8"))?;
                    out.push_str(s);
                    self.i = end;
                }
            }
        }
    }

    fn number(&mut self) -> Result<Json, Error> {
        let start = self.i;
        if self.peek()? == b'-' {
            self.i += 1;
        }
        let first = self.peek()?;
        if first == b'0' {
            self.i += 1;
            if self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
                return Err(Error::schema("leading zero in number"));
            }
        } else if first.is_ascii_digit() {
            self.i += 1;
            while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
                self.i += 1;
            }
        } else {
            return Err(Error::schema("invalid number"));
        }
        if self.i < self.bytes.len() && matches!(self.bytes[self.i], b'.' | b'e' | b'E') {
            return Err(Error::schema("floating-point numbers are rejected"));
        }
        let text = std::str::from_utf8(&self.bytes[start..self.i])
            .map_err(|_| Error::schema("invalid number"))?;
        if text.contains('.') || text.contains('e') || text.contains('E') {
            return Err(Error::schema("floating-point numbers are rejected"));
        }
        let n: i64 = text
            .parse()
            .map_err(|_| Error::schema("integer out of range"))?;
        let as_f = n as f64;
        if as_f.fract() != 0.0 {
            return Err(Error::schema("floating-point numbers are rejected"));
        }
        Ok(Json::Int(n))
    }
}

fn utf8_width(b: u8) -> Option<usize> {
    if b & 0b1000_0000 == 0 {
        Some(1)
    } else if b & 0b1110_0000 == 0b1100_0000 {
        Some(2)
    } else if b & 0b1111_0000 == 0b1110_0000 {
        Some(3)
    } else if b & 0b1111_1000 == 0b1111_0000 {
        Some(4)
    } else {
        None
    }
}

pub fn obj_get<'a>(v: &'a Json, key: &str) -> Option<&'a Json> {
    match v {
        Json::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, val)| val),
        _ => None,
    }
}

pub fn require_obj(v: &Json) -> Result<&[(String, Json)], Error> {
    match v {
        Json::Obj(fields) => Ok(fields),
        _ => Err(Error::schema("expected object")),
    }
}

pub fn exact_keys(fields: &[(String, Json)], allowed: &[&str]) -> Result<(), Error> {
    if fields.len() != allowed.len() {
        return Err(Error::schema("unknown or missing key"));
    }
    for key in allowed {
        if !fields.iter().any(|(k, _)| k == key) {
            return Err(Error::schema("unknown or missing key"));
        }
    }
    for (k, _) in fields {
        if !allowed.contains(&k.as_str()) {
            return Err(Error::schema("unknown or missing key"));
        }
    }
    Ok(())
}

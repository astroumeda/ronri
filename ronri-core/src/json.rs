//! Just enough JSON.
#[macro_export]
macro_rules! obj {
    ($($k:literal: $v:expr),* $(,)?) => { $crate::json::Json::Obj(vec![$(($k.to_string(), $v.into())),*]) };
}
#[macro_export]
macro_rules! arr {
    ($($v:expr),* $(,)?) => { $crate::json::Json::Arr(vec![$($v.into()),*]) };
}

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    /// A whole number that does not fit, in digits.
    Big(String),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}
use Json::*;

impl From<&str> for Json {
    fn from(s: &str) -> Json {
        Str(s.into())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Json {
        Str(s)
    }
}
impl From<&String> for Json {
    fn from(s: &String) -> Json {
        Str(s.clone())
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Bool(b)
    }
}
impl From<i64> for Json {
    fn from(b: i64) -> Json {
        Int(b)
    }
}
impl From<usize> for Json {
    fn from(b: usize) -> Json {
        Int(b as i64)
    }
}
impl From<f64> for Json {
    fn from(b: f64) -> Json {
        Num(b)
    }
}
impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(b: Option<T>) -> Json {
        b.map_or(Null, Into::into)
    }
}
impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(b: Vec<T>) -> Json {
        Arr(b.into_iter().map(Into::into).collect())
    }
}

impl Json {
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Obj(xs) => xs.iter().find(|x| x.0 == key).map_or(&Null, |x| &x.1),
            _ => &Null,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn arr(&self) -> &[Json] {
        match self {
            Arr(x) => x,
            _ => &[],
        }
    }
    pub fn read(s: &str) -> Option<Json> {
        let mut r = Read { b: s.as_bytes(), s, i: 0 };
        let v = r.value()?;
        r.space();
        (r.i == s.len()).then_some(v)
    }
    pub fn write(&self, out: &mut String) {
        match self {
            Null => *out += "null",
            Bool(b) => *out += if *b { "true" } else { "false" },
            Int(i) => *out += &i.to_string(),
            Big(s) => *out += s,
            Num(x) => *out += &crate::text::repr(*x),
            Str(s) => text(s, out),
            Arr(xs) => {
                out.push('[');
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    x.write(out);
                }
                out.push(']');
            }
            Obj(xs) => {
                out.push('{');
                for (i, (k, x)) in xs.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    text(k, out);
                    out.push(':');
                    x.write(out);
                }
                out.push('}');
            }
        }
    }
    pub fn show(&self) -> String {
        let mut s = String::new();
        self.write(&mut s);
        s
    }
    /// As Python writes it: json.dumps(…, ensure_ascii=False)
    pub fn python(&self) -> String {
        fn word(s: &str) -> String {
            let mut out = String::new();
            text(s, &mut out);
            out.replace("\\u000d", "\\r").replace("\\u0009", "\\t").replace("\\u0008", "\\b").replace("\\u000c", "\\f")
        }
        match self {
            Num(x) if x.is_nan() => "NaN".into(),
            Num(x) if x.is_infinite() => if *x > 0.0 { "Infinity" } else { "-Infinity" }.into(),
            Str(s) => word(s),
            Arr(xs) => format!("[{}]", xs.iter().map(|x| x.python()).collect::<Vec<_>>().join(", ")),
            Obj(xs) => format!("{{{}}}", xs.iter().map(|(k, x)| format!("{}: {}", word(k), x.python())).collect::<Vec<_>>().join(", ")),
            x => x.show(),
        }
    }
    /// Python's idea of an empty value.
    pub fn empty(&self) -> bool {
        match self {
            Null => true,
            Bool(b) => !b,
            Int(i) => *i == 0,
            Num(x) => *x == 0.0,
            Str(s) => s.is_empty(),
            Arr(x) => x.is_empty(),
            Obj(x) => x.is_empty(),
            Big(_) => false,
        }
    }
    pub fn int(&self) -> Option<i64> {
        match self {
            Int(i) => Some(*i),
            Num(x) if x.fract() == 0.0 => Some(*x as i64),
            _ => None,
        }
    }
    /// Where two values differ first, if they do.
    pub fn differs(&self, other: &Json, at: &str) -> Option<String> {
        let short = |x: &Json| x.show().chars().take(300).collect::<String>();
        match (self, other) {
            (Arr(a), Arr(b)) => {
                if let Some(d) = a.iter().zip(b).enumerate().find_map(|(i, (x, y))| x.differs(y, &format!("{at}[{i}]"))) {
                    return Some(d);
                }
                (a.len() != b.len()).then(|| {
                    let k = a.len().min(b.len());
                    format!("{at}: {} and {} entries; the first extra one is {}", a.len(), b.len(), short(a.get(k).or(b.get(k)).unwrap()))
                })
            }
            (Obj(a), Obj(b)) if a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| y.0 == x.0)) => a.iter().find_map(|(k, x)| x.differs(other.get(k), &format!("{at}.{k}"))),
            (Int(a), Num(b)) | (Num(b), Int(a)) if *a as f64 == *b => None,
            _ => (self != other).then(|| format!("{at}: {} | {}", short(self), short(other))),
        }
    }
}

fn text(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => *out += "\\\"",
            '\\' => *out += "\\\\",
            '\n' => *out += "\\n",
            c if (c as u32) < 32 => *out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Read<'a> {
    b: &'a [u8],
    s: &'a str,
    i: usize,
}
impl Read<'_> {
    fn space(&mut self) {
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.s[self.i..].starts_with(w).then(|| {
            self.i += w.len();
            v
        })
    }
    fn string(&mut self) -> Option<String> {
        self.i += 1;
        let mut out = String::new();
        loop {
            let a = self.i;
            while !matches!(self.b.get(self.i)?, b'"' | b'\\') {
                self.i += 1;
            }
            out += &self.s[a..self.i];
            self.i += 1;
            if self.b[self.i - 1] == b'"' {
                return Some(out);
            }
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'n' => out.push('\n'),
                b't' => out.push('\t'),
                b'r' => out.push('\r'),
                b'b' => out.push('\x08'),
                b'f' => out.push('\x0c'),
                b'u' => {
                    let mut hex = || {
                        let v = u32::from_str_radix(self.s.get(self.i..self.i + 4)?, 16).ok()?;
                        self.i += 4;
                        Some(v)
                    };
                    let mut u = hex()?;
                    if (0xD800..0xDC00).contains(&u) && self.b.get(self.i) == Some(&b'\\') {
                        self.i += 2;
                        let v = u32::from_str_radix(self.s.get(self.i..self.i + 4)?, 16).ok()?;
                        self.i += 4;
                        u = 0x10000 + ((u - 0xD800) << 10) + (v.wrapping_sub(0xDC00) & 0x3FF);
                    }
                    out.push(char::from_u32(u).unwrap_or('\u{FFFD}'));
                }
                c => out.push(c as char),
            }
        }
    }
    fn value(&mut self) -> Option<Json> {
        self.space();
        match *self.b.get(self.i)? {
            b'n' => self.word("null", Null),
            b'N' => self.word("NaN", Num(f64::NAN)),
            b'I' => self.word("Infinity", Num(f64::INFINITY)),
            b'-' if self.s[self.i..].starts_with("-I") => self.word("-Infinity", Num(f64::NEG_INFINITY)),
            b't' => self.word("true", Bool(true)),
            b'f' => self.word("false", Bool(false)),
            b'"' => self.string().map(Str),
            open @ (b'[' | b'{') => {
                self.i += 1;
                let (mut xs, mut kv) = (vec![], vec![]);
                loop {
                    self.space();
                    if matches!(self.b.get(self.i)?, b']' | b'}') {
                        self.i += 1;
                        break;
                    }
                    if open == b'{' {
                        let k = self.string()?;
                        self.space();
                        self.i += 1;
                        kv.push((k, self.value()?));
                    } else {
                        xs.push(self.value()?);
                    }
                    self.space();
                    if self.b.get(self.i) == Some(&b',') {
                        self.i += 1;
                    }
                }
                Some(if open == b'{' { Obj(kv) } else { Arr(xs) })
            }
            _ => {
                let a = self.i;
                while self.b.get(self.i).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    self.i += 1;
                }
                let t = &self.s[a..self.i];
                let digits = t.strip_prefix('-').unwrap_or(t);
                if digits.len() > 18 && digits.bytes().all(|c| c.is_ascii_digit()) && t.parse::<i64>().is_err() {
                    return Some(Big(t.into()));
                }
                t.parse().map(Int).or_else(|_| t.parse().map(Num)).ok()
            }
        }
    }
}

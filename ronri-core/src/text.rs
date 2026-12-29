//! Text as Python sees it: classes of characters, stripping, numbers in print, similar words, and paths.
use crate::tables::{ALPHA, BOTH, DIGIT, FULL, ORDER, SPACE, WORD};

fn within(c: char, table: &[(u32, u32)]) -> bool {
    let c = c as u32;
    let k = table.partition_point(|r| r.1 < c);
    k < table.len() && table[k].0 <= c
}
pub fn is_word(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric() || c == '_'
    } else {
        within(c, WORD)
    }
}
pub fn is_digit(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_digit()
    } else {
        within(c, DIGIT)
    }
}
pub fn is_space(c: char) -> bool {
    if c.is_ascii() {
        matches!(c, '\t'..='\r' | '\x1c'..=' ')
    } else {
        within(c, SPACE)
    }
}
pub fn is_alnum(c: char) -> bool {
    c != '_' && is_word(c)
}
pub fn is_alpha(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphabetic()
    } else {
        within(c, ALPHA)
    }
}
pub fn lower1(c: char) -> char {
    if c == 'ſ' {
        return 's';
    }
    let mut it = c.to_lowercase();
    match (it.next(), it.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}
pub fn upper1(c: char) -> char {
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

pub fn ch(s: &str) -> Vec<char> {
    s.chars().collect()
}
pub fn st(c: &[char]) -> String {
    c.iter().collect()
}
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}
pub fn lstrip(s: &str) -> &str {
    s.trim_start_matches(is_space)
}
pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}
/// str.split() without arguments.
pub fn fields(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|x| !x.is_empty()).collect()
}
pub fn len(s: &str) -> usize {
    s.chars().count()
}
/// s[a:b] in characters.
pub fn cut(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}
/// str.partition: before, whether it was found, after.
pub fn partition<'a>(s: &'a str, at: &str) -> (&'a str, bool, &'a str) {
    match s.split_once(at) {
        Some((a, b)) => (a, true, b),
        None => (s, false, ""),
    }
}
/// No value twice, in the order of first appearance.
pub fn once(xs: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for x in xs {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

pub fn nfkc(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    let order = |c: char| ORDER.binary_search_by_key(&(c as u32), |x| x.0).map_or(0, |k| ORDER[k].1);
    let mut d: Vec<char> = vec![];
    for c in s.chars() {
        let u = c as u32;
        if (0xAC00..=0xD7A3).contains(&u) {
            let k = u - 0xAC00;
            let part = |x: u32| char::from_u32(x).unwrap();
            d.extend([part(0x1100 + k / 588), part(0x1161 + k % 588 / 28)]);
            if k % 28 > 0 {
                d.push(part(0x11A7 + k % 28));
            }
        } else if let Ok(k) = FULL.binary_search_by_key(&u, |x| x.0) {
            d.extend(FULL[k].1.chars());
        } else {
            d.push(c);
        }
    }
    let mut i = 0;
    while i < d.len() {
        let mut j = i;
        while j < d.len() && order(d[j]) > 0 {
            j += 1;
        }
        d[i..j].sort_by_key(|&c| order(c));
        i = j + 1;
    }
    let (mut out, mut base, mut last): (Vec<char>, Option<usize>, i32) = (vec![], None, -1);
    for c in d {
        let o = order(c) as i32;
        if let Some(b) = base {
            if last < o || last == -1 {
                let (x, y) = (out[b] as u32, c as u32);
                let made = if (0x1100..0x1113).contains(&x) && (0x1161..0x1176).contains(&y) {
                    Some(0xAC00 + ((x - 0x1100) * 21 + y - 0x1161) * 28)
                } else if (0xAC00..0xD7A4).contains(&x) && (x - 0xAC00) % 28 == 0 && (0x11A8..0x11C3).contains(&y) {
                    Some(x + y - 0x11A7)
                } else {
                    BOTH.binary_search_by_key(&(x, y), |t| (t.0, t.1)).ok().map(|k| BOTH[k].2)
                };
                if let Some(m) = made {
                    out[b] = char::from_u32(m).unwrap();
                    continue;
                }
            }
        }
        if o == 0 {
            base = Some(out.len());
            last = -1;
        } else {
            last = o;
        }
        out.push(c);
    }
    out.into_iter().collect()
}

/// Digits and the exponent of the first one, from Rust's shortest or rounded scientific form.
fn scientific(s: &str) -> (String, i32) {
    let (m, e) = s.split_once('e').unwrap();
    (m.replace('.', ""), e.parse().unwrap())
}
fn spell(neg: bool, digits: &str, e: i32, fixed: bool, point: bool) -> String {
    let n = digits.len() as i32;
    let body = if !fixed {
        let tail = if n > 1 { format!(".{}", &digits[1..]) } else { String::new() };
        format!("{}{}e{}{:02}", &digits[..1], tail, if e < 0 { '-' } else { '+' }, e.abs())
    } else if e < 0 {
        format!("0.{}{}", "0".repeat((-e - 1) as usize), digits)
    } else if n > e + 1 {
        format!("{}.{}", &digits[..(e + 1) as usize], &digits[(e + 1) as usize..])
    } else {
        format!("{}{}{}", digits, "0".repeat((e + 1 - n) as usize), if point { ".0" } else { "" })
    };
    if neg {
        format!("-{body}")
    } else {
        body
    }
}
/// repr(float)
pub fn repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.into();
    }
    let (d, e) = scientific(&format!("{:e}", x.abs()));
    spell(x.is_sign_negative(), &d, e, (-4..16).contains(&e), true)
}
/// f"{x:g}"
pub fn general(x: f64) -> String {
    if !x.is_finite() {
        return repr(x);
    }
    let (d, e) = scientific(&format!("{:.5e}", x.abs()));
    let d = d.trim_end_matches('0');
    spell(x.is_sign_negative(), if d.is_empty() { "0" } else { d }, e, (-4..6).contains(&e), false)
}
/// repr(str)
pub fn quoted(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::from(q);
    for c in s.chars() {
        match c {
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 32 || c as u32 == 127 => out += &format!("\\x{:02x}", c as u32),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

/// How alike two words are, as difflib's SequenceMatcher(None, a, b).ratio() has it.
fn ratio(a: &[char], b: &[char]) -> f64 {
    if a.len() + b.len() == 0 {
        return 1.0;
    }
    let common = |c: char| b.len() >= 200 && b.iter().filter(|&&x| x == c).count() > b.len() / 100 + 1;
    let (mut todo, mut same) = (vec![(0, a.len(), 0, b.len())], 0);
    while let Some((alo, ahi, blo, bhi)) = todo.pop() {
        let (mut bi, mut bj, mut size) = (alo, blo, 0);
        let mut row = vec![0usize; b.len() + 1];
        for i in alo..ahi {
            let mut new = vec![0usize; b.len() + 1];
            if !common(a[i]) {
                for j in blo..bhi {
                    if a[i] == b[j] {
                        let k = if j > blo { row[j] } else { 0 } + 1;
                        new[j + 1] = k;
                        if k > size {
                            (bi, bj, size) = (i + 1 - k, j + 1 - k, k);
                        }
                    }
                }
            }
            row = new;
        }
        while bi > alo && bj > blo && a[bi - 1] == b[bj - 1] {
            (bi, bj, size) = (bi - 1, bj - 1, size + 1);
        }
        while bi + size < ahi && bj + size < bhi && a[bi + size] == b[bj + size] {
            size += 1;
        }
        if size > 0 {
            same += size;
            if alo < bi && blo < bj {
                todo.push((alo, bi, blo, bj));
            }
            if bi + size < ahi && bj + size < bhi {
                todo.push((bi + size, ahi, bj + size, bhi));
            }
        }
    }
    2.0 * same as f64 / (a.len() + b.len()) as f64
}
/// The most similar of the options, if it is similar enough.
pub fn close<S: AsRef<str>>(word: &str, options: impl IntoIterator<Item = S>, cutoff: f64) -> Option<String> {
    let w = ch(word);
    let mut best: Option<(f64, String)> = None;
    for o in options {
        let o = o.as_ref();
        let r = ratio(&ch(o), &w);
        if r >= cutoff && best.as_ref().is_none_or(|(b, x)| (r, o) > (*b, x.as_str())) {
            best = Some((r, o.to_string()));
        }
    }
    best.map(|x| x.1)
}
pub fn suggest<S: AsRef<str>>(word: &str, options: impl IntoIterator<Item = S>) -> String {
    close(word, options, 0.5).map_or(String::new(), |x| format!("did you mean {x}?"))
}

// ---- paths, always with / ----
pub fn normal(p: &str) -> String {
    if p.is_empty() {
        return ".".into();
    }
    let root = if p.starts_with("//") && !p.starts_with("///") { "//" } else if p.starts_with('/') { "/" } else { "" };
    let mut out: Vec<&str> = vec![];
    for x in p.split('/') {
        if x.is_empty() || x == "." {
            continue;
        }
        if x != ".." || root.is_empty() && out.is_empty() || out.last() == Some(&"..") {
            out.push(x);
        } else {
            out.pop();
        }
    }
    let s = format!("{root}{}", out.join("/"));
    if s.is_empty() {
        ".".into()
    } else {
        s
    }
}
pub fn joined(a: &str, b: &str) -> String {
    if b.starts_with('/') || a.is_empty() {
        b.into()
    } else if a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}
pub fn folder(p: &str) -> String {
    match p.rfind('/') {
        None => String::new(),
        Some(k) => {
            let head = &p[..k + 1];
            let cut = head.trim_end_matches('/');
            if cut.is_empty() { head } else { cut }.into()
        }
    }
}
pub fn filename(p: &str) -> &str {
    &p[p.rfind('/').map_or(0, |k| k + 1)..]
}
/// The path without its extension.
pub fn stem(p: &str) -> &str {
    let at = p.len() - filename(p).len();
    match p[at..].rfind('.') {
        Some(k) if p[at..at + k].chars().any(|c| c != '.') => &p[..at + k],
        _ => p,
    }
}

pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, &b| (0..8).fold(c ^ b as u32, |c, _| if c & 1 > 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
}

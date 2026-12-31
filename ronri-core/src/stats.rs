//! Statistics as they are reported in the text, computed again.
//!
//!     t(38) = 2.10, p = .042          does the p follow from the statistic and its degrees of freedom?
//!     d = 0.66, 95% CI [0.02, 1.30]   does the interval contain the estimate?
//!     12 of 40 participants (30%)     is the percentage right?
//!
//! Rounding is allowed for. Nothing here can tell whether the right test was used.
use crate::output::western;
use crate::re;
use crate::re::{Re, M};
use crate::text::*;
use std::sync::OnceLock;

const NUM: &str = r"[-−]?\s?(?:\d+(?:,\d{3})*(?:\.\d+)?|\.\d+)(?![\d])";
struct Patterns {
    /// t: 1 with 2 or 3, F: 4 with 5 6 or 7 8, chi squared: 9 with 10 or 11, r: 12 with 13, z: 14; the value is 15
    tests: Re,
    /// sign, value, two ways to write a power of ten
    p: Re,
    /// name, estimate, ends
    interval: Re,
    /// part, whole, percentage
    share: Re,
}
fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let (df, start) = (r"(?:df\s*=\s*)?(\d+(?:\.\d+)?)", r"(?<![A-Za-z\d_\\.])");
        let tests = [
            start,
            r"(?:(t)\s*_?\s*(?:\(\s*DF\s*\)|(?<=_)DF)|(F)\s*_?\s*(?:\(\s*DF\s*[,;]\s*DF\s*\)|(?<=_)DF\s*,\s*DF)",
            r"|(χ)\s*(?:\^?2|²)?\s*_?\s*(?:\(\s*DF\s*(?:[,;]\s*[Nn]\s*=\s*[\d,]+\s*)?\)|(?<=_)DF)\s*(?:\^2|²)?|(r)\s*\(\s*DF\s*\)|([zZ]))\s*=\s*(NUM)",
        ];
        let power = r"(?:\s*(?:×|x|·|\*)\s*10\s*\^?\s*([-−]?\d+)|[eE]([-−]?\d+))?";
        let p = [r"(?<![A-Za-z\d_\\])[pP](?:[- ]values?)?\s*(=|<|>|≤|≥)\s*(NUM)", power, r"(?!\s*(?:[kMGhm]?Pa|atm|k?bar|mmHg|Torr|psi|[kMG]?eV|kg|N)\b)"];
        let interval = [
            r"(?<![A-Za-z\d_\\])([dgrbBMβηκΔμ]|OR|HR|RR|AUC|ICC|[Mm]ean|[Dd]ifference)\s*=\s*(NUM)\s*%?\s*[,;]?\s*[(\[]?\s*\d+(?:\.\d+)?\s*%\s*(?:CI|confidence interval)",
            r"\s*[:=]?\s*[\[(]?\s*(NUM)\s*%?\s*(?:,|;|to|–|--)\s*(NUM)",
        ];
        let share = r"(?<![\d.,/])(\d+(?:,\d{3})*)\s*(?:/|(?:out )?of(?: the| all)?)\s*(\d+(?:,\d{3})*)(?:\s+[a-z][a-z\-]*){0,4}\s*[(\[]\s*(\d+(?:\.\d+)?)\s*%";
        let new = |parts: &[&str]| Re::new(&parts.concat().replace("DF", df).replace("NUM", NUM), "");
        Patterns { tests: new(&tests), p: new(&p), interval: new(&interval), share: Re::new(share, "") }
    })
}

// ---- distributions ----
/// The logarithm of the gamma function for positive x (Lanczos, with the constants that Python uses).
fn lgamma(x: f64) -> f64 {
    #[allow(clippy::excessive_precision)]
    const UP: [f64; 13] = [
        23531376880.410759688572007674451636754734846804940,
        42919803642.649098768957899047001988850926355848959,
        35711959237.355668049440185451547166705960488635843,
        17921034426.037209699919755754458931112671403265390,
        6039542586.3520280050642916443072979210699388420708,
        1439720407.3117216736632230727949123939715485786372,
        248874557.86205415651146038641322942321632125127801,
        31426415.585400194380614231628318205362874684987640,
        2876370.6289353724412254090516208496135991145378768,
        186056.26539522349504029498971604569928220784236328,
        8071.6720023658162106380029022722506138218516325024,
        210.82427775157934587250973392071336271166969580291,
        2.5066282746310002701649081771338373386264310793408,
    ];
    const DOWN: [f64; 13] = [0.0, 39916800.0, 120543840.0, 150917976.0, 105258076.0, 45995730.0, 13339535.0, 2637558.0, 357423.0, 32670.0, 1925.0, 66.0, 1.0];
    const G: f64 = 6.024680040776729583740234375;
    if x == 1.0 || x == 2.0 {
        return 0.0;
    }
    if x < 1e-20 {
        return -x.ln();
    }
    let (mut a, mut b) = (0.0, 0.0);
    if x < 5.0 {
        for i in (0..13).rev() {
            (a, b) = (a * x + UP[i], b * x + DOWN[i]);
        }
    } else {
        for i in 0..13 {
            (a, b) = (a / x + UP[i], b / x + DOWN[i]);
        }
    }
    (a / b).ln() - G + (x - 0.5) * ((x + G - 0.5).ln() - 1.0)
}
/// 1 - erf(x) for x >= 0.
fn erfc(x: f64) -> f64 {
    const ROOT: f64 = 1.772453850905516027298167483341145182798;
    let sq = x * x;
    if x < 1.5 {
        let (mut acc, mut k) = (0.0, 25.5);
        for _ in 0..25 {
            acc = 2.0 + sq * acc / k;
            k -= 1.0;
        }
        return 1.0 - acc * x * (-sq).exp() / ROOT;
    }
    if x >= 30.0 {
        return 0.0;
    }
    let (mut a, mut da, mut p, mut p0, mut q, mut q0) = (0.0, 0.5, 1.0, 0.0, 0.5 + sq, 1.0);
    for _ in 0..50 {
        a += da;
        da += 2.0;
        let b = da + sq;
        (p, p0) = (b * p - a * p0, p);
        (q, q0) = (b * q - a * q0, q);
    }
    p / q * x * (-sq).exp() / ROOT
}
const TINY: f64 = 1e-300;
fn away(d: f64) -> f64 {
    if d.abs() > TINY {
        d
    } else {
        TINY
    }
}
/// The regularised incomplete beta function, by its continued fraction.
fn beta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 || x >= 1.0 {
        return if x <= 0.0 { 0.0 } else { 1.0 };
    }
    if x > (a + 1.0) / (a + b + 2.0) {
        return 1.0 - beta(b, a, 1.0 - x);
    }
    let front = (lgamma(a + b) - lgamma(a) - lgamma(b) + a * x.ln() + b * (-x).ln_1p()).exp() / a;
    let (mut c, mut d) = (1.0, 1.0 / away(1.0 - (a + b) * x / (a + 1.0)));
    let mut out = d;
    for m in 1..5000 {
        let m = m as f64;
        for top in [m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m)), -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0))] {
            d = 1.0 / away(1.0 + top * d);
            c = away(1.0 + top / c);
            out *= d * c;
        }
        if (d * c - 1.0).abs() < 1e-14 {
            break;
        }
    }
    front * out
}
/// The upper regularised incomplete gamma function.
fn gamma_tail(a: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 1.0;
    }
    let front = (-x + a * x.ln() - lgamma(a)).exp();
    if x < a + 1.0 {
        let (mut term, mut total, mut n) = (1.0 / a, 1.0 / a, a);
        while f64::abs(term) > f64::abs(total) * 1e-16 {
            n += 1.0;
            term *= x / n;
            total += term;
        }
        return 1.0 - total * front;
    }
    let (mut b, mut c) = (x + 1.0 - a, 1.0 / TINY);
    let mut d = 1.0 / b;
    let mut out = d;
    for i in 1..100_000 {
        let i = i as f64;
        let an = -i * (i - a);
        b += 2.0;
        d = 1.0 / away(an * d + b);
        c = away(b + an / c);
        out *= d * c;
        if (d * c - 1.0).abs() < 1e-15 {
            break;
        }
    }
    front * out
}
/// Two-tailed for t, r and z.
pub fn p_value(kind: char, x: f64, df: &[f64]) -> f64 {
    match kind {
        'r' if x.abs() >= 1.0 => 0.0,
        'r' => p_value('t', x * (df[0] / (1.0 - x * x)).sqrt(), df),
        'z' => erfc(x.abs() / 2f64.sqrt()),
        't' => beta(df[0] / 2.0, 0.5, df[0] / (df[0] + x * x)),
        'F' if x > 0.0 => beta(df[1] / 2.0, df[0] / 2.0, df[1] / (df[1] + df[0] * x)),
        'F' => 1.0,
        _ => gamma_tail(df[0] / 2.0, x / 2.0),
    }
}

// ---- the text, without its markup ----
fn sign(word: &str) -> Option<&'static str> {
    Some(match word {
        "chi" => "χ",
        "eta" => "η",
        "beta" => "β",
        "kappa" => "κ",
        "Delta" => "Δ",
        "mu" => "μ",
        "leq" | "le" | "leqslant" => "≤",
        "geq" | "ge" | "geqslant" => "≥",
        "lt" => "<",
        "gt" => ">",
        "times" => "×",
        "cdot" => "·",
        "approx" => "≈",
        "sim" => "~",
        "lbrack" => "[",
        "rbrack" => "]",
        _ => return None,
    })
}
/// What a reader sees, and where each character of it stands in the source.
pub fn bare(text: &[char], start: usize, end: usize) -> (Vec<char>, Vec<usize>) {
    let (mut out, mut at) = (vec![], vec![]);
    let mut k = start;
    let text = &text[..end];
    let piece = re!(
        r"\\val\s*\{[^{}]*\}\s*\{([^{}]*)\}|\\(?:label|cite\w*|(?:[cC]|auto|name|eq|page)?ref)\*?(?:\[[^\]]*\])*\s*\{[^{}]*\}|\\states\s*\{[^{}]*\}|\\([a-zA-Z]+)\*?\s*|\\([%&#_$])|\\.|(\s*\n\s*\n\s*)|[{}$]|(--(?=\s*[\d.]))|~"
    );
    let copy = |a: usize, b: usize, out: &mut Vec<char>, at: &mut Vec<usize>| {
        out.extend(text[a..b].iter().map(|c| if *c == '\n' { ' ' } else { *c }));
        at.extend(a..b);
    };
    for m in piece.all(text, start) {
        copy(k, m.start(), &mut out, &mut at);
        k = m.end();
        let mut put = |s: &str, i: usize| {
            for c in s.chars() {
                out.push(c);
                at.push(i);
            }
        };
        if let Some((a, b)) = m.span(1) {
            out.extend(&text[a..b]);
            at.extend(a..b);
        } else if let Some(w) = m.opt(2) {
            put(sign(&w).unwrap_or(if re!(r"math|text|emph|left$|right$|rm$|it$|bf$|big|Big|val$").mat(&w).is_some() { "" } else { " " }), m.start());
        } else if m.has(3) {
            put(&m.s(3), m.start() + 1);
        } else if m.has(4) {
            put("\n", m.start());
        } else if m.has(5) {
            put("–", m.start());
        } else if matches!(text[m.start()], '~' | '\\') {
            put(if m.s(0) != "\\!" { " " } else { "" }, m.start());
        }
    }
    copy(k, end, &mut out, &mut at);
    at.push(end);
    (out, at)
}

fn decimals(t: &str) -> usize {
    t.split_once('.').map_or(0, |x| len(x.1))
}
/// A printed number and half of its last digit.
fn number(t: &str) -> (f64, f64) {
    let t = re!(r"[\s,]").sub(t, "").replace('−', "-");
    (western(&t), 0.5 * 10f64.powf(-(decimals(&t) as f64)))
}
/// A p value in the style of the text, .042 or 0.042.
fn show_p(p: f64, like: &str) -> String {
    let places = decimals(like).max(3);
    let lead = like.starts_with('0');
    if p < 0.0005 {
        return format!("< {}.001", if lead { "0" } else { "" });
    }
    let s = format!("{p:.places$}");
    format!("= {}", if lead || s.starts_with('1') { &s } else { &s[1..] })
}

pub struct Finding {
    pub start: usize,
    pub msg: String,
    pub notes: Vec<&'static str>,
    pub fix: Option<(usize, usize, String)>,
}
const SLACK: f64 = 1e-9;
fn fits(op: &str, p: f64, half: f64, lo: f64, hi: f64) -> bool {
    match op {
        "=" => p - half <= hi + SLACK && p + half >= lo - SLACK,
        "<" | "≤" => lo < p + SLACK,
        _ => hi > p - SLACK,
    }
}
fn words(m: &M) -> String {
    fields(&m.s(0)).join(" ")
}

fn examine(source: &[char], start: usize, end: usize) -> Vec<Finding> {
    let (text, at) = bare(source, start, end);
    let whole = st(&text);
    let mut out: Vec<Finding> = vec![];
    let paragraph = |i: usize| {
        let a = text[..i].iter().rposition(|c| *c == '\n').map_or(0, |k| k + 1);
        let b = text[i..].iter().position(|c| *c == '\n').map_or(text.len(), |k| i + k);
        st(&text[a..b])
    };
    let Patterns { tests, p: said, interval, share } = patterns();
    let tests = tests.all(&text, 0);
    let one_sided = !tests.is_empty() && re!(r"\b(?:one|1)[- ](?:tailed|sided)|\bdirectional (?:test|hypothes)|片側", "i").is(&whole);
    let adjusted = !tests.is_empty()
        && re!(r"Bonferroni|\bHolm\b|Greenhouse|Huynh|Benjamini|\bFDR\b|false discovery|Tukey|Šidák|Sidak|(?:corrected|adjusted|correction) (?:for|p\b|P\b)|多重比較", "i").is(&whole);
    for (i, m) in tests.iter().enumerate() {
        let kind = [(1, 't'), (4, 'F'), (9, 'c'), (12, 'r'), (14, 'z')].iter().find(|k| m.has(k.0)).unwrap().1;
        let df: Vec<f64> = [2, 3, 5, 6, 7, 8, 10, 11, 13].iter().filter(|k| m.has(**k)).map(|k| western(&m.s(*k))).collect();
        let (x, half) = number(&m.s(15));
        let mut tell = |msg: String| out.push(Finding { start: at[m.start()], msg: format!("{}: {msg}", words(m)), notes: vec![], fix: None });
        if kind != 'z' && (df.is_empty() || df.iter().any(|d| *d <= 0.0)) {
            continue;
        }
        if kind == 'r' && x.abs() > 1.0 {
            tell("a correlation lies between -1 and 1".into());
            continue;
        }
        if matches!(kind, 'F' | 'c') && x < 0.0 {
            tell(format!("{} cannot be negative", if kind == 'F' { "F" } else { "χ²" }));
            continue;
        }
        let stop = (m.end() + 160).min(tests.get(i + 1).map_or(text.len(), |n| n.start()));
        let mut rest = &text[m.end()..stop];
        if let Some(k) = re!("\n|[.!?。]\\s+(?=[A-Z\u{3040}-\u{9fff}])").find(rest, 0) {
            rest = &rest[..k.start()];
        }
        let Some(q) = said.find(rest, 0) else { continue };
        if kind == 'z' && re!(r"[^\s,;()]").find(&rest[..q.start()], 0).is_some() {
            continue; // z and p can be a depth and a pressure
        }
        if re!(r"permutation|bootstrap|randomi[sz]ation test|\bexact\b|Monte Carlo|並べ替え", "i").is(&paragraph(m.start())) {
            continue;
        }
        let op = q.s(1);
        let (mut p, mut h) = number(&q.s(2));
        let tens = [3, 4].iter().find_map(|k| q.opt(*k)).filter(|x| !x.is_empty()).unwrap_or("0".into()).replace('−', "-");
        let by = 10f64.powi(western(&tens).clamp(-400.0, 300.0) as i32);
        p *= by;
        h *= by;
        if p > 1.0 || p <= 0.0 {
            let (msg, notes) = if p <= 0.0 { ("never 0", vec!["write p < .001"]) } else { ("at most 1", vec![]) };
            out.push(Finding { start: at[m.end() + q.start()], msg: format!("{}: a p value is {msg}", words(&q)), notes, fix: None });
            continue;
        }
        let (lo, hi) = (p_value(kind, x.abs() + half, &df), p_value(kind, (x.abs() - half).max(0.0), &df));
        if fits(&op, p, h, lo, hi) {
            continue;
        }
        let halved = matches!(kind, 't' | 'r' | 'z') && fits(&op, p, h, lo / 2.0, hi / 2.0);
        if halved && one_sided || adjusted && p + h > hi {
            continue;
        }
        let real = p_value(kind, x, &df);
        let mut notes = vec![];
        if (real < 0.05) != (p < 0.05 || p <= 0.05 && matches!(op.as_str(), "<" | "≤")) {
            notes.push("this decides whether p is below .05");
        }
        if halved {
            notes.push("it would fit a one-tailed test; if it is one, say so in the text");
        } else if kind != 'z' && !adjusted {
            notes.push("if p was corrected for several comparisons, say so in the text");
        }
        let (a, b) = q.span(2).map(|(a, b)| (at[m.end() + a], at[m.end() + b - 1] + 1)).unwrap();
        let good = show_p(real, strip(&q.s(2)));
        let line = source[..a].iter().rposition(|c| *c == '\n').map_or(0, |k| k + 1).max(a.saturating_sub(60));
        let plain = op == "=" && tens == "0" && a <= b && re!(r"0?\.\d+").full(&st(&source[a..b])).is_some() && good.starts_with('=') && !st(&source[line..a]).contains("\\val");
        let msg = format!("{} gives p {good}, but the text says {}", words(m), words(&q));
        out.push(Finding { start: at[m.start()], msg, notes, fix: plain.then(|| (a, b, good[2..].into())) });
    }
    for m in interval.all(&text, 0) {
        let ((x, h), (a, ha), (b, hb)) = (number(&m.s(2)), number(&m.s(3)), number(&m.s(4)));
        let ends = |mid: &str| format!("{}{mid}{}", strip(&m.s(3)), strip(&m.s(4)));
        let msg = if a > b {
            format!("the interval from {} ends before it begins", ends(" to "))
        } else if x + h < a - ha || x - h > b + hb {
            format!("{} = {} lies outside its own confidence interval, {}", m.s(1), strip(&m.s(2)), ends(" to "))
        } else {
            continue;
        };
        out.push(Finding { start: at[m.start()], msg, notes: vec![], fix: None });
    }
    for m in share.all(&text, 0) {
        let (a, b, (c, h)) = (number(&m.s(1)).0, number(&m.s(2)).0, number(&m.s(3)));
        if 0.0 < b && a <= b && (100.0 * a / b - c).abs() > 2.0 * h + 1e-9 {
            let good = format!("{:.*}", decimals(&m.s(3)), 100.0 * a / b);
            let (s, e) = m.span(3).map(|(s, e)| (at[s], at[e - 1] + 1)).unwrap();
            let same = s <= e && st(&source[s..e]) == m.s(3);
            let msg = format!("{} of {} is {good}%, but the text says {}%", m.s(1), m.s(2), m.s(3));
            out.push(Finding { start: at[m.start()], msg, notes: vec![], fix: same.then_some((s, e, good)) });
        }
    }
    out.sort_by_key(|f| f.start);
    out
}

/// What is wrong in a text whose comments are masked.
pub fn of_paper(clean: &[char]) -> Vec<Finding> {
    let begin = re!(r"\\begin\s*\{document\}").find(clean, 0).map_or(0, |m| m.end());
    let stop = re!(r"\\end\s*\{document\}|\\begin\s*\{thebibliography\}").find(clean, 0).map_or(clean.len(), |m| m.start());
    examine(clean, begin.min(stop), stop)
}

//! Regular expressions that behave like Python's `re` on text of characters: the patterns of Ronri rely on its exact
//! rules (backtracking, look-around, back-references, what \w and \s are). Positions are counted in characters.
use crate::text::{is_digit, is_space, is_word, lower1, upper1};
use std::borrow::Cow;

#[derive(Clone, Debug)]
enum Item {
    Range(char, char),
    Word(bool),
    Digit(bool),
    Space(bool),
}

#[derive(Clone, Debug)]
struct Set {
    not: bool,
    fold: bool,
    items: Vec<Item>,
    ascii: [bool; 128],
}

impl Set {
    fn new(not: bool, fold: bool, items: Vec<Item>) -> Set {
        let mut s = Set { not, fold, items, ascii: [false; 128] };
        for k in 0..128u8 {
            s.ascii[k as usize] = s.slow(k as char);
        }
        s
    }
    fn slow(&self, c: char) -> bool {
        let one = |c: char| {
            self.items.iter().any(|i| match i {
                Item::Range(a, b) => *a <= c && c <= *b,
                Item::Word(yes) => is_word(c) == *yes,
                Item::Digit(yes) => is_digit(c) == *yes,
                Item::Space(yes) => is_space(c) == *yes,
            })
        };
        (one(c) || self.fold && (one(lower1(c)) || one(upper1(c)))) != self.not
    }
    fn has(&self, c: char) -> bool {
        if (c as u32) < 128 {
            self.ascii[c as usize]
        } else {
            self.slow(c)
        }
    }
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Set(Set),
    Start(bool),
    End(bool),
    Last,
    Edge(bool),
    Group(usize, Box<Node>),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Rep(Box<Node>, usize, usize, bool),
    Look(bool, bool, Box<Node>),
    Back(usize),
}

enum Op {
    Set(Set),
    Start(bool),
    End(bool),
    Last,
    Edge(bool),
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    /// What was kept in the second place, now in the first.
    Copy(usize, usize),
    /// Leaves a loop whose body matched nothing.
    Moved(usize, usize),
    Many(Set, usize, usize, bool),
    Look(bool, bool, usize, usize),
    Back(usize),
    Done,
}

enum Undo {
    Try(usize, usize),
    Slot(usize, usize),
    Less(usize, usize, usize),
    More(usize, usize, usize),
}

const NONE: usize = usize::MAX;

pub struct Re {
    ops: Vec<Op>,
    slots: usize,
    groups: usize,
    first: Option<([bool; 128], bool)>,
    /// For the first two characters, if they are ASCII: which can follow which, as bits.
    second: Option<Box<[u128; 128]>>,
}

/// A match. Group 0 is the whole of it.
#[derive(Clone, Debug)]
pub struct M<'t> {
    pub text: Cow<'t, [char]>,
    spans: Vec<Option<(usize, usize)>>,
}

impl<'t> M<'t> {
    pub fn start(&self) -> usize {
        self.spans[0].unwrap().0
    }
    pub fn end(&self) -> usize {
        self.spans[0].unwrap().1
    }
    pub fn span(&self, i: usize) -> Option<(usize, usize)> {
        self.spans[i]
    }
    pub fn has(&self, i: usize) -> bool {
        self.spans[i].is_some()
    }
    pub fn opt(&self, i: usize) -> Option<String> {
        self.spans[i].map(|(a, b)| self.text[a..b].iter().collect())
    }
    /// The text of a group, empty if it took no part.
    pub fn s(&self, i: usize) -> String {
        self.opt(i).unwrap_or_default()
    }
    pub fn groups(&self) -> usize {
        self.spans.len()
    }
    pub fn last(&self) -> usize {
        (1..self.spans.len()).rev().find(|&i| self.spans[i].is_some()).unwrap_or(0)
    }
    /// What follows the match.
    pub fn rest(&self) -> String {
        self.text[self.end()..].iter().collect()
    }
}

struct Parser {
    p: Vec<char>,
    i: usize,
    groups: usize,
    fold: bool,
    multi: bool,
    dot: bool,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.p.get(self.i).copied()
    }
    fn eat(&mut self, s: &str) -> bool {
        let n = s.chars().count();
        if self.p[self.i..].iter().take(n).copied().eq(s.chars()) {
            self.i += n;
            true
        } else {
            false
        }
    }
    fn alt(&mut self) -> Node {
        let mut out = vec![self.cat()];
        while self.eat("|") {
            out.push(self.cat());
        }
        if out.len() == 1 {
            out.pop().unwrap()
        } else {
            Node::Alt(out)
        }
    }
    fn cat(&mut self) -> Node {
        let mut out = vec![];
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let mut x = self.atom();
            loop {
                let (lo, hi) = match self.peek() {
                    Some('*') => (0, NONE),
                    Some('+') => (1, NONE),
                    Some('?') => (0, 1),
                    Some('{') => match self.count() {
                        Some(r) => r,
                        None => break,
                    },
                    _ => break,
                };
                if self.peek() != Some('}') || lo != 0 || hi != NONE {
                    self.i += 1;
                }
                let greedy = !self.eat("?");
                x = Node::Rep(Box::new(x), lo, hi, greedy);
            }
            out.push(x);
        }
        if out.len() == 1 {
            out.pop().unwrap()
        } else if out.is_empty() {
            Node::Empty
        } else {
            Node::Cat(out)
        }
    }
    /// {m}, {m,}, {,n}, {m,n}; leaves the position at the closing brace. Anything else is an ordinary brace.
    fn count(&mut self) -> Option<(usize, usize)> {
        let end = self.p[self.i..].iter().position(|&c| c == '}')? + self.i;
        let body: String = self.p[self.i + 1..end].iter().collect();
        let (a, b) = match body.split_once(',') {
            Some((a, b)) => (a, b),
            None => (body.as_str(), body.as_str()),
        };
        if body.is_empty() || !(a.to_string() + b).chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        self.i = end;
        Some((a.parse().unwrap_or(0), b.parse().unwrap_or(NONE)))
    }
    fn set(&self, not: bool, items: Vec<Item>) -> Node {
        Node::Set(Set::new(not, self.fold, items))
    }
    fn class(c: char) -> Option<Item> {
        Some(match c {
            'w' | 'W' => Item::Word(c == 'w'),
            'd' | 'D' => Item::Digit(c == 'd'),
            's' | 'S' => Item::Space(c == 's'),
            _ => return None,
        })
    }
    fn escaped(&mut self, c: char) -> char {
        match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'f' => '\x0c',
            'v' => '\x0b',
            '0' => '\0',
            'u' | 'x' => {
                let n = if c == 'u' { 4 } else { 2 };
                let hex: String = self.p[self.i..self.i + n].iter().collect();
                self.i += n;
                char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap()
            }
            _ => c,
        }
    }
    fn atom(&mut self) -> Node {
        let c = self.p[self.i];
        self.i += 1;
        match c {
            '.' => {
                if self.dot {
                    self.set(true, vec![])
                } else {
                    self.set(true, vec![Item::Range('\n', '\n')])
                }
            }
            '^' => Node::Start(self.multi),
            '$' => Node::End(self.multi),
            '[' => {
                let not = self.eat("^");
                let mut items = vec![];
                let mut begin = true;
                loop {
                    let mut c = self.p[self.i];
                    self.i += 1;
                    if c == ']' && !begin {
                        break;
                    }
                    begin = false;
                    if c == '\\' {
                        let e = self.p[self.i];
                        self.i += 1;
                        if let Some(x) = Self::class(e) {
                            items.push(x);
                            continue;
                        }
                        c = if e == 'b' { '\x08' } else { self.escaped(e) };
                    }
                    if self.peek() == Some('-') && self.p.get(self.i + 1).is_some_and(|&x| x != ']') {
                        self.i += 1;
                        let mut d = self.p[self.i];
                        self.i += 1;
                        if d == '\\' {
                            let e = self.p[self.i];
                            self.i += 1;
                            d = self.escaped(e);
                        }
                        items.push(Item::Range(c, d));
                    } else {
                        items.push(Item::Range(c, c));
                    }
                }
                self.set(not, items)
            }
            '(' => {
                let x = if self.eat("?:") {
                    self.alt()
                } else if self.eat("?=") {
                    Node::Look(true, true, Box::new(self.alt()))
                } else if self.eat("?!") {
                    Node::Look(true, false, Box::new(self.alt()))
                } else if self.eat("?<=") {
                    Node::Look(false, true, Box::new(self.alt()))
                } else if self.eat("?<!") {
                    Node::Look(false, false, Box::new(self.alt()))
                } else {
                    if self.eat("?P<") {
                        while !self.eat(">") {
                            self.i += 1;
                        }
                    }
                    self.groups += 1;
                    let k = self.groups;
                    Node::Group(k, Box::new(self.alt()))
                };
                assert!(self.eat(")"), "a bracket is not closed in {}", self.p.iter().collect::<String>());
                x
            }
            '\\' => {
                let e = self.p[self.i];
                self.i += 1;
                if let Some(x) = Self::class(e) {
                    return self.set(false, vec![x]);
                }
                match e {
                    'b' => Node::Edge(true),
                    'B' => Node::Edge(false),
                    'Z' | 'z' => Node::Last,
                    'A' => Node::Start(false),
                    '1'..='9' => Node::Back(e as usize - '0' as usize),
                    _ => {
                        let c = self.escaped(e);
                        self.set(false, vec![Item::Range(c, c)])
                    }
                }
            }
            _ => self.set(false, vec![Item::Range(c, c)]),
        }
    }
}

/// The fixed length of what a look-behind matches.
fn width(x: &Node) -> usize {
    match x {
        Node::Set(_) => 1,
        Node::Group(_, x) => width(x),
        Node::Cat(xs) => xs.iter().map(width).sum(),
        Node::Alt(xs) => {
            let w = width(&xs[0]);
            assert!(xs.iter().all(|x| width(x) == w), "look-behind of varying length");
            w
        }
        Node::Rep(x, lo, hi, _) => {
            assert!(lo == hi, "look-behind of varying length");
            width(x) * lo
        }
        Node::Back(_) => panic!("back-reference in a look-behind"),
        _ => 0,
    }
}

struct Build {
    ops: Vec<Op>,
    slots: usize,
}

impl Build {
    fn put(&mut self, x: &Node) {
        match x {
            Node::Empty => {}
            Node::Set(s) => self.ops.push(Op::Set(s.clone())),
            Node::Start(m) => self.ops.push(Op::Start(*m)),
            Node::End(m) => self.ops.push(Op::End(*m)),
            Node::Last => self.ops.push(Op::Last),
            Node::Edge(y) => self.ops.push(Op::Edge(*y)),
            Node::Back(k) => self.ops.push(Op::Back(*k)),
            Node::Group(k, x) => {
                // the start is kept aside until the group is closed, so that an unfinished round leaves the last one alone
                let own = self.slots;
                self.slots += 1;
                self.ops.push(Op::Save(own));
                self.put(x);
                self.ops.push(Op::Save(2 * k + 1));
                self.ops.push(Op::Copy(2 * k, own));
            }
            Node::Cat(xs) => xs.iter().for_each(|x| self.put(x)),
            Node::Alt(xs) => {
                let mut ends = vec![];
                for (i, x) in xs.iter().enumerate() {
                    if i + 1 < xs.len() {
                        let at = self.ops.len();
                        self.ops.push(Op::Split(at + 1, 0));
                        self.put(x);
                        ends.push(self.ops.len());
                        self.ops.push(Op::Jump(0));
                        let n = self.ops.len();
                        self.ops[at] = Op::Split(at + 1, n);
                    } else {
                        self.put(x);
                    }
                }
                let n = self.ops.len();
                for e in ends {
                    self.ops[e] = Op::Jump(n);
                }
            }
            Node::Look(ahead, yes, x) => {
                let at = self.ops.len();
                let w = if *ahead { 0 } else { width(x) };
                self.ops.push(Op::Done);
                self.put(x);
                self.ops.push(Op::Done);
                let n = self.ops.len();
                self.ops[at] = Op::Look(*yes, *ahead, w, n);
            }
            Node::Rep(x, lo, hi, greedy) => {
                if let Node::Set(s) = &**x {
                    self.ops.push(Op::Many(s.clone(), *lo, *hi, *greedy));
                    return;
                }
                for _ in 0..*lo {
                    self.put(x);
                }
                let fork = |a: usize, b: usize| if *greedy { Op::Split(a, b) } else { Op::Split(b, a) };
                if *hi == NONE {
                    let own = self.slots;
                    self.slots += 1;
                    let at = self.ops.len();
                    self.ops.push(Op::Done);
                    self.ops.push(Op::Save(own));
                    self.put(x);
                    let n = self.ops.len() + 2;
                    self.ops.push(Op::Moved(own, n));
                    self.ops.push(Op::Jump(at));
                    self.ops[at] = fork(at + 1, n);
                } else {
                    let mut ats = vec![];
                    for _ in *lo..*hi {
                        ats.push(self.ops.len());
                        self.ops.push(Op::Done);
                        self.put(x);
                    }
                    let n = self.ops.len();
                    for at in ats {
                        self.ops[at] = fork(at + 1, n);
                    }
                }
            }
        }
    }
}

/// The pairs of characters a match can begin with, as sets for the first and the second; None if it can be shorter than two.
/// Several entries are alternatives.
fn pairs(x: &Node) -> Option<Vec<(Set, Set)>> {
    fn sets(x: &Node, want: usize) -> Option<Vec<Vec<Set>>> {
        Some(match x {
            Node::Set(s) => vec![vec![s.clone()]],
            Node::Group(_, x) => sets(x, want)?,
            Node::Look(..) | Node::Start(_) | Node::Edge(_) => vec![vec![]],
            Node::Rep(x, lo, hi, _) => {
                // once, more than once, or not at all
                let one = sets(x, want)?;
                let mut out = one.clone();
                if *hi > 1 {
                    out.extend(one.iter().flat_map(|a| one.iter().map(|b| a.iter().chain(b).cloned().collect())));
                }
                if *lo == 0 {
                    out.push(vec![]);
                }
                out
            }
            Node::Alt(xs) => {
                let mut out = vec![];
                for x in xs {
                    out.extend(sets(x, want)?);
                }
                out
            }
            Node::Cat(xs) => {
                let mut out: Vec<Vec<Set>> = vec![vec![]];
                for x in xs {
                    if out.iter().all(|o| o.len() >= want) {
                        break;
                    }
                    let more = sets(x, want)?;
                    if out.len() * more.len() > 40 {
                        return None;
                    }
                    out = out.iter().flat_map(|o| more.iter().map(|m| o.iter().chain(m).cloned().collect())).collect();
                }
                out
            }
            _ => return None,
        })
    }
    let all = sets(x, 2)?;
    all.into_iter().map(|mut s| if s.len() < 2 { None } else { Some((s.remove(0), s.remove(0))) }).collect()
}

/// Which characters a match can begin with. True if it can also be empty.
fn begins(x: &Node, on: &mut [bool; 128], other: &mut bool) -> bool {
    match x {
        Node::Set(s) => {
            for k in 0..128 {
                on[k] |= s.ascii[k];
            }
            *other = true;
            false
        }
        Node::Group(_, x) => begins(x, on, other),
        Node::Cat(xs) => xs.iter().all(|x| begins(x, on, other)),
        Node::Alt(xs) => xs.iter().fold(false, |e, x| begins(x, on, other) | e),
        Node::Rep(x, lo, _, _) => begins(x, on, other) | (*lo == 0),
        Node::Back(_) => {
            *on = [true; 128];
            *other = true;
            true
        }
        _ => true,
    }
}

struct Run<'a> {
    re: &'a Re,
    t: &'a [char],
    slots: Vec<usize>,
    stack: Vec<Undo>,
}

impl Run<'_> {
    fn set(&mut self, k: usize, v: usize) {
        self.stack.push(Undo::Slot(k, self.slots[k]));
        self.slots[k] = v;
    }

    fn go(&mut self, pc: usize, pos: usize, not_at: usize) -> Option<usize> {
        let (base, t) = (self.stack.len(), self.t);
        let (mut pc, mut i) = (pc, pos);
        loop {
            let ok = match &self.re.ops[pc] {
                Op::Set(s) => {
                    if i < t.len() && s.has(t[i]) {
                        i += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Op::Many(s, lo, hi, greedy) => {
                    let most = (*hi).min(t.len() - i);
                    let mut n = 0;
                    let want = if *greedy { most } else { (*lo).min(most) };
                    while n < want && s.has(t[i + n]) {
                        n += 1;
                    }
                    if n < *lo {
                        false
                    } else {
                        if *greedy {
                            if n > *lo {
                                self.stack.push(Undo::Less(pc + 1, i + lo, i + n - 1));
                            }
                        } else if n < most {
                            self.stack.push(Undo::More(pc, i + n, most - n));
                        }
                        i += n;
                        pc += 1;
                        true
                    }
                }
                Op::Start(multi) => {
                    pc += 1;
                    i == 0 || *multi && t[i - 1] == '\n'
                }
                Op::End(multi) => {
                    pc += 1;
                    i == t.len() || t[i] == '\n' && (*multi || i + 1 == t.len())
                }
                Op::Last => {
                    pc += 1;
                    i == t.len()
                }
                Op::Edge(yes) => {
                    pc += 1;
                    let (a, b) = (i > 0 && is_word(t[i - 1]), i < t.len() && is_word(t[i]));
                    (a != b) == *yes
                }
                Op::Split(a, b) => {
                    self.stack.push(Undo::Try(*b, i));
                    pc = *a;
                    true
                }
                Op::Jump(a) => {
                    pc = *a;
                    true
                }
                Op::Save(k) => {
                    pc += 1;
                    self.set(*k, i);
                    true
                }
                Op::Copy(k, from) => {
                    pc += 1;
                    self.set(*k, self.slots[*from]);
                    true
                }
                Op::Moved(k, out) => {
                    pc = if self.slots[*k] == i { *out } else { pc + 1 };
                    true
                }
                Op::Back(k) => {
                    let (a, b) = (self.slots[2 * k], self.slots[2 * k + 1]);
                    pc += 1;
                    if a == NONE || b == NONE || i + (b - a) > t.len() || t[a..b] != t[i..i + (b - a)] {
                        false
                    } else {
                        i += b - a;
                        true
                    }
                }
                Op::Look(yes, ahead, w, next) => {
                    let (yes, next, w, mark) = (*yes, *next, *w, self.stack.len());
                    let _ = ahead;
                    let hit = i >= w && self.go(pc + 1, i - w, NONE).is_some();
                    if hit && yes {
                        let mut k = mark; // what it captured stays, its other ways to match do not
                        for j in mark..self.stack.len() {
                            if matches!(self.stack[j], Undo::Slot(..)) {
                                self.stack.swap(k, j);
                                k += 1;
                            }
                        }
                        self.stack.truncate(k);
                    } else if hit {
                        while self.stack.len() > mark {
                            if let Some(Undo::Slot(k, v)) = self.stack.pop() {
                                self.slots[k] = v;
                            }
                        }
                    }
                    pc = next;
                    hit == yes
                }
                Op::Done => {
                    if i != not_at {
                        return Some(i);
                    }
                    false
                }
            };
            if ok {
                continue;
            }
            loop {
                if self.stack.len() == base {
                    return None;
                }
                match self.stack.pop().unwrap() {
                    Undo::Slot(k, v) => self.slots[k] = v,
                    Undo::Try(p, at) => {
                        pc = p;
                        i = at;
                        break;
                    }
                    Undo::Less(p, lo, at) => {
                        if at > lo {
                            self.stack.push(Undo::Less(p, lo, at - 1));
                        }
                        pc = p;
                        i = at;
                        break;
                    }
                    Undo::More(p, at, left) => {
                        if let Op::Many(s, ..) = &self.re.ops[p] {
                            if s.has(t[at]) {
                                if left > 1 {
                                    self.stack.push(Undo::More(p, at + 1, left - 1));
                                }
                                pc = p + 1;
                                i = at + 1;
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Re {
    /// Flags: i, m and s as in Python.
    pub fn new(pattern: &str, flags: &str) -> Re {
        let has = |c| flags.contains(c);
        let mut p = Parser { p: pattern.chars().collect(), i: 0, groups: 0, fold: has('i'), multi: has('m'), dot: has('s') };
        let tree = p.alt();
        assert!(p.i == p.p.len(), "cannot read the pattern {pattern}");
        let mut b = Build { ops: vec![], slots: 2 * (p.groups + 1) };
        b.put(&tree);
        b.ops.push(Op::Done);
        let (mut on, mut other) = ([false; 128], false);
        let empty = begins(&tree, &mut on, &mut other);
        let second = pairs(&tree).map(|ps| {
            let mut m = Box::new([0u128; 128]);
            for (a, b) in ps {
                let bits = (0..128).filter(|&k| b.ascii[k]).fold(0u128, |x, k| x | 1 << k);
                (0..128).filter(|&k| a.ascii[k]).for_each(|k| m[k] |= bits);
            }
            m
        });
        Re { ops: b.ops, slots: b.slots, groups: p.groups, first: if empty { None } else { Some((on, other)) }, second }
    }

    fn found<'t>(&self, text: &'t [char], run: &Run, a: usize, b: usize) -> M<'t> {
        let mut spans = vec![Some((a, b))];
        for k in 1..=self.groups {
            let (x, y) = (run.slots[2 * k], run.slots[2 * k + 1]);
            spans.push(if x == NONE || y == NONE { None } else { Some((x, y)) });
        }
        M { text: Cow::Borrowed(text), spans }
    }

    fn run<'t>(&'t self, text: &'t [char]) -> Run<'t> {
        Run { re: self, t: text, slots: vec![NONE; self.slots], stack: vec![] }
    }

    /// The next match from `from` on; it must not be empty at `not_at`.
    fn next<'t>(&self, text: &'t [char], from: usize, not_at: usize) -> Option<M<'t>> {
        let mut run = self.run(text);
        for at in from..=text.len() {
            if let Some((on, other)) = &self.first {
                match text.get(at) {
                    None => return None,
                    Some(&c) => {
                        if !(if (c as u32) < 128 { on[c as usize] } else { *other }) {
                            continue;
                        }
                        if let (Some(m), true) = (&self.second, (c as u32) < 128) {
                            match text.get(at + 1) {
                                None => return None,
                                Some(&d) if (d as u32) < 128 && m[c as usize] >> (d as u32) & 1 == 0 => continue,
                                _ => {}
                            }
                        }
                    }
                }
            }
            if let Some(end) = run.go(0, at, not_at) {
                return Some(self.found(text, &run, at, end));
            }
        }
        None
    }

    pub fn find<'t>(&self, text: &'t [char], from: usize) -> Option<M<'t>> {
        self.next(text, from, NONE)
    }

    pub fn at<'t>(&self, text: &'t [char], from: usize) -> Option<M<'t>> {
        let mut run = self.run(text);
        run.go(0, from, NONE).map(|end| self.found(text, &run, from, end))
    }

    pub fn all<'t>(&self, text: &'t [char], from: usize) -> Vec<M<'t>> {
        let (mut out, mut from, mut not_at) = (vec![], from, NONE);
        while let Some(m) = self.next(text, from, not_at) {
            from = m.end();
            not_at = if m.start() == m.end() { m.end() } else { NONE };
            out.push(m);
        }
        out
    }

    fn own(m: M) -> M<'static> {
        M { text: Cow::Owned(m.text.into_owned()), spans: m.spans }
    }

    // ---- the same for short strings ----
    pub fn search(&self, s: &str) -> Option<M<'static>> {
        self.find(&s.chars().collect::<Vec<_>>(), 0).map(Self::own)
    }
    pub fn is(&self, s: &str) -> bool {
        self.find(&s.chars().collect::<Vec<_>>(), 0).is_some()
    }
    pub fn mat(&self, s: &str) -> Option<M<'static>> {
        self.at(&s.chars().collect::<Vec<_>>(), 0).map(Self::own)
    }
    pub fn full(&self, s: &str) -> Option<M<'static>> {
        let t: Vec<char> = s.chars().collect();
        let mut run = self.run(&t);
        // every way to match is tried until one reaches the end
        let mut end = run.go(0, 0, NONE);
        while let Some(e) = end {
            if e == t.len() {
                return Some(Self::own(self.found(&t, &run, 0, e)));
            }
            end = run.again();
        }
        None
    }
    pub fn subf(&self, s: &str, mut f: impl FnMut(&M) -> String) -> String {
        let t: Vec<char> = s.chars().collect();
        let (mut out, mut k) = (String::with_capacity(s.len()), 0);
        for m in self.all(&t, 0) {
            out.extend(&t[k..m.start()]);
            out += &f(&m);
            k = m.end();
        }
        if k == 0 && out.is_empty() {
            return s.to_string();
        }
        out.extend(&t[k..]);
        out
    }
    /// `to` can hold \1 and \2.
    pub fn sub(&self, s: &str, to: &str) -> String {
        self.subf(s, |m| {
            let (mut out, mut it) = (String::new(), to.chars());
            while let Some(c) = it.next() {
                match c {
                    '\\' => match it.next() {
                        Some(d) if d.is_ascii_digit() => out += &m.s(d as usize - '0' as usize),
                        Some(d) => out.push(d),
                        None => {}
                    },
                    _ => out.push(c),
                }
            }
            out
        })
    }
    pub fn split(&self, s: &str) -> Vec<String> {
        let t: Vec<char> = s.chars().collect();
        let (mut out, mut k) = (vec![], 0);
        for m in self.all(&t, 0) {
            out.push(t[k..m.start()].iter().collect());
            k = m.end();
        }
        out.push(t[k..].iter().collect());
        out
    }
}

impl Run<'_> {
    /// The next way to match after one that was not good enough.
    fn again(&mut self) -> Option<usize> {
        while let Some(u) = self.stack.pop() {
            match u {
                Undo::Slot(k, v) => self.slots[k] = v,
                Undo::Try(p, at) => return self.resume(p, at),
                Undo::Less(p, lo, at) => {
                    if at > lo {
                        self.stack.push(Undo::Less(p, lo, at - 1));
                    }
                    return self.resume(p, at);
                }
                Undo::More(p, at, left) => {
                    if let Op::Many(s, ..) = &self.re.ops[p] {
                        if s.has(self.t[at]) {
                            if left > 1 {
                                self.stack.push(Undo::More(p, at + 1, left - 1));
                            }
                            return self.resume(p + 1, at + 1);
                        }
                    }
                }
            }
        }
        None
    }
    fn resume(&mut self, pc: usize, at: usize) -> Option<usize> {
        // what is left on the stack belongs to this match as well
        let got = self.go(pc, at, NONE);
        if got.is_some() {
            got
        } else {
            self.again()
        }
    }
}

/// A pattern that is read once: re!(r"\d+") or re!(r"\d+", "i").
#[macro_export]
macro_rules! re {
    ($p:expr) => {
        $crate::re!($p, "")
    };
    ($p:expr, $f:expr) => {{
        static R: std::sync::OnceLock<$crate::re::Re> = std::sync::OnceLock::new();
        R.get_or_init(|| $crate::re::Re::new($p, $f))
    }};
}

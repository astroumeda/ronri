//! The foundation against what Python did with the same patterns and words.
use ronri_core::{json::Json, re::Re, text::*};

#[test]
fn patterns() {
    let data = std::fs::read_to_string("golden/regex.jsonl").unwrap();
    let mut lines = data.lines();
    let texts: Vec<Vec<char>> = Json::read(lines.next().unwrap()).unwrap().get("texts").arr().iter().map(|x| ch(x.str().unwrap())).collect();
    let (mut bad, mut n) = (0, 0);
    for l in lines {
        let c = Json::read(l).unwrap();
        let (p, f) = (c.arr()[0].str().unwrap(), c.arr()[1].str().unwrap());
        let r = Re::new(p, f);
        for (i, t) in texts.iter().enumerate() {
            let got: Json = r
                .all(t, 0)
                .iter()
                .map(|m| (0..).map_while(|g| (g < m.groups()).then(|| m.span(g).map_or(vec![-1i64, -1], |(a, b)| vec![a as i64, b as i64]))).collect::<Vec<_>>())
                .collect::<Vec<_>>()
                .into();
            let end = Json::Int(r.at(t, 0).map_or(-1, |m| m.end() as i64));
            n += 1;
            let full = c.arr()[4].arr().get(i).is_none_or(|x| *x == Json::Int(r.full(&st(t)).is_some() as i64));
            if let Some(d) = got.differs(&c.arr()[2].arr()[i], "").or_else(|| end.differs(&c.arr()[3].arr()[i], "match")).or((!full).then(|| "fullmatch".into())) {
                bad += 1;
                if bad < 12 {
                    println!("{p}  [{f}]\n   on {:?}\n   {d}", st(&t[..t.len().min(100)]));
                }
            }
        }
    }
    println!("{n} searches, {bad} differ");
    assert_eq!(bad, 0);
}

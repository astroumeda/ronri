//! The names of units. Symbol, factor to the base units, dimension, prefixes it is used with.
pub type Symbol = (&'static str, f64, &'static [(&'static str, i64)], &'static str);
#[rustfmt::skip]
#[allow(clippy::excessive_precision, clippy::approx_constant)]
pub static SYMBOLS: &[Symbol] = &[
    ("s", 1.0, &[("s", 1)], "fpnμumk"), ("m", 1.0, &[("m", 1)], "fpnμumcdk"), ("g", 0.001, &[("kg", 1)], "fpnμumk"), ("A", 1.0, &[("A", 1)], "fpnμumk"),
    ("K", 1.0, &[("K", 1)], "nμumk"), ("mol", 1.0, &[("mol", 1)], "fpnμumk"), ("cd", 1.0, &[("cd", 1)], "mk"), ("L", 0.001, &[("m", 3)], "fpnμumcd"),
    ("l", 0.001, &[("m", 3)], "fpnμumcd"), ("Hz", 1.0, &[("s", -1)], "mkMGTP"), ("N", 1.0, &[("kg", 1), ("m", 1), ("s", -2)], "pnμumkM"),
    ("Pa", 1.0, &[("kg", 1), ("m", -1), ("s", -2)], "μumhkMGT"), ("J", 1.0, &[("kg", 1), ("m", 2), ("s", -2)], "fpnμumkMGTP"),
    ("W", 1.0, &[("kg", 1), ("m", 2), ("s", -3)], "fpnμumkMGTP"), ("C", 1.0, &[("A", 1), ("s", 1)], "fpnμum"),
    ("V", 1.0, &[("kg", 1), ("m", 2), ("s", -3), ("A", -1)], "fpnμumkMG"), ("F", 1.0, &[("kg", -1), ("m", -2), ("s", 4), ("A", 2)], "fpnμum"),
    ("Ω", 1.0, &[("kg", 1), ("m", 2), ("s", -3), ("A", -2)], "μumkMGT"), ("ohm", 1.0, &[("kg", 1), ("m", 2), ("s", -3), ("A", -2)], "kM"),
    ("S", 1.0, &[("kg", -1), ("m", -2), ("s", 3), ("A", 2)], "pnμum"), ("Wb", 1.0, &[("kg", 1), ("m", 2), ("s", -2), ("A", -1)], "mμu"),
    ("T", 1.0, &[("kg", 1), ("s", -2), ("A", -1)], "fpnμum"), ("H", 1.0, &[("kg", 1), ("m", 2), ("s", -2), ("A", -2)], "pnμum"),
    ("lm", 1.0, &[("cd", 1)], "k"), ("lx", 1.0, &[("cd", 1), ("m", -2)], "mk"), ("Bq", 1.0, &[("s", -1)], "mkMGT"),
    ("Gy", 1.0, &[("m", 2), ("s", -2)], "μumk"), ("Sv", 1.0, &[("m", 2), ("s", -2)], "nμum"), ("kat", 1.0, &[("mol", 1), ("s", -1)], "pnμum"),
    ("min", 60.0, &[("s", 1)], ""), ("h", 3600.0, &[("s", 1)], ""), ("d", 86400.0, &[("s", 1)], ""), ("week", 604800.0, &[("s", 1)], ""),
    ("month", 2629800.0, &[("s", 1)], ""), ("yr", 31557600.0, &[("s", 1)], ""), ("Wh", 3600.0, &[("kg", 1), ("m", 2), ("s", -2)], "mkMGT"),
    ("eV", 1.602176634e-19, &[("kg", 1), ("m", 2), ("s", -2)], "nμumkMGT"), ("cal", 4.184, &[("kg", 1), ("m", 2), ("s", -2)], "k"),
    ("erg", 1e-07, &[("kg", 1), ("m", 2), ("s", -2)], ""), ("bar", 100000.0, &[("kg", 1), ("m", -1), ("s", -2)], "μumk"),
    ("atm", 101325.0, &[("kg", 1), ("m", -1), ("s", -2)], ""), ("mmHg", 133.322387415, &[("kg", 1), ("m", -1), ("s", -2)], ""),
    ("Torr", 133.32236842105263, &[("kg", 1), ("m", -1), ("s", -2)], "m"), ("psi", 6894.757293168, &[("kg", 1), ("m", -1), ("s", -2)], ""),
    ("M", 1000.0, &[("mol", 1), ("m", -3)], "fpnμum"), ("t", 1000.0, &[("kg", 1)], "kMG"), ("Da", 1.66053906892e-27, &[("kg", 1)], "kM"),
    ("ha", 10000.0, &[("m", 2)], ""), ("Å", 1e-10, &[("m", 1)], ""), ("au", 149597870700.0, &[("m", 1)], ""),
    ("pc", 3.085677581491367e+16, &[("m", 1)], "kMG"), ("ly", 9460730472580800.0, &[("m", 1)], ""), ("inch", 0.0254, &[("m", 1)], ""),
    ("ft", 0.3048, &[("m", 1)], ""), ("yd", 0.9144, &[("m", 1)], ""), ("mi", 1609.344, &[("m", 1)], ""), ("mph", 0.44704, &[("m", 1), ("s", -1)], ""),
    ("lb", 0.45359237, &[("kg", 1)], ""), ("oz", 0.028349523125, &[("kg", 1)], ""), ("rpm", 0.016666666666666666, &[("s", -1)], ""),
    ("rad", 1.0, &[], "nμum"), ("sr", 1.0, &[], ""), ("°", 0.017453292519943295, &[], ""), ("%", 0.01, &[], ""), ("‰", 0.001, &[], ""),
    ("ppm", 1e-06, &[], ""), ("ppb", 1e-09, &[], ""), ("bit", 1.0, &[("bit", 1)], "kMGT"), ("B", 8.0, &[("bit", 1)], "kMGTP"),
    ("KB", 8000.0, &[("bit", 1)], ""), ("KiB", 8192.0, &[("bit", 1)], ""), ("MiB", 8388608.0, &[("bit", 1)], ""),
    ("GiB", 8589934592.0, &[("bit", 1)], ""), ("bp", 1.0, &[("bp", 1)], "kMG"), ("pixel", 1.0, &[("pixel", 1)], ""), ("dB", 1.0, &[("dB", 1)], ""),
    ("pH", 1.0, &[("pH", 1)], ""), ("°C", 1.0, &[("K", 1)], ""), ("°F", 0.5555555555555556, &[("K", 1)], ""), ("USD", 1.0, &[("USD", 1)], ""),
    ("EUR", 1.0, &[("EUR", 1)], ""), ("GBP", 1.0, &[("GBP", 1)], ""), ("JPY", 1.0, &[("JPY", 1)], ""),
];
#[rustfmt::skip]
pub static PREFIX: &[(&str, f64)] = &[("f", 1e-15), ("p", 1e-12), ("n", 1e-09), ("μ", 1e-06), ("u", 1e-06), ("m", 0.001), ("c", 0.01), ("d", 0.1), ("h", 100.0), ("k", 1000.0), ("M", 1000000.0), ("G", 1000000000.0), ("T", 1000000000000.0), ("P", 1000000000000000.0)];
#[rustfmt::skip]
pub static ALIAS: &[(&str, &str)] = &[
    ("sec", "s"), ("secs", "s"), ("second", "s"), ("seconds", "s"), ("秒", "s"), ("秒間", "s"), ("mins", "min"), ("minute", "min"), ("minutes", "min"),
    ("分", "min"), ("分間", "min"), ("hr", "h"), ("hrs", "h"), ("hour", "h"), ("hours", "h"), ("時間", "h"), ("day", "d"), ("days", "d"), ("日", "d"),
    ("日間", "d"), ("weeks", "week"), ("wk", "week"), ("週", "week"), ("週間", "week"), ("months", "month"), ("か月", "month"), ("ヶ月", "month"),
    ("year", "yr"), ("years", "yr"), ("年", "yr"), ("年間", "yr"), ("millisecond", "ms"), ("milliseconds", "ms"), ("ミリ秒", "ms"), ("microsecond", "μs"),
    ("microseconds", "μs"), ("マイクロ秒", "μs"), ("metre", "m"), ("metres", "m"), ("meter", "m"), ("meters", "m"), ("メートル", "m"), ("kilometre", "km"),
    ("kilometres", "km"), ("kilometer", "km"), ("kilometers", "km"), ("キロメートル", "km"), ("centimetre", "cm"), ("centimetres", "cm"),
    ("centimeter", "cm"), ("centimeters", "cm"), ("センチメートル", "cm"), ("センチ", "cm"), ("millimetre", "mm"), ("millimetres", "mm"), ("millimeter", "mm"),
    ("millimeters", "mm"), ("ミリメートル", "mm"), ("nanometre", "nm"), ("nanometres", "nm"), ("nanometer", "nm"), ("nanometers", "nm"), ("gram", "g"),
    ("grams", "g"), ("グラム", "g"), ("kilogram", "kg"), ("kilograms", "kg"), ("キログラム", "kg"), ("キロ", "kg"), ("milligram", "mg"), ("milligrams", "mg"),
    ("ミリグラム", "mg"), ("litre", "L"), ("litres", "L"), ("liter", "L"), ("liters", "L"), ("リットル", "L"), ("newton", "N"), ("newtons", "N"), ("ニュートン", "N"),
    ("joule", "J"), ("joules", "J"), ("ジュール", "J"), ("watt", "W"), ("watts", "W"), ("ワット", "W"), ("volt", "V"), ("volts", "V"), ("ボルト", "V"),
    ("ampere", "A"), ("amperes", "A"), ("amp", "A"), ("amps", "A"), ("アンペア", "A"), ("kelvin", "K"), ("kelvins", "K"), ("ケルビン", "K"), ("pascal", "Pa"),
    ("pascals", "Pa"), ("パスカル", "Pa"), ("hertz", "Hz"), ("ヘルツ", "Hz"), ("mole", "mol"), ("moles", "mol"), ("モル", "mol"), ("ohms", "ohm"),
    ("オーム", "ohm"), ("calorie", "cal"), ("calories", "cal"), ("カロリー", "cal"), ("キロカロリー", "kcal"), ("percent", "%"), ("パーセント", "%"), ("deg", "°"),
    ("degree", "°"), ("degrees", "°"), ("度", "°"), ("degC", "°C"), ("celsius", "°C"), ("degF", "°F"), ("fahrenheit", "°F"), ("radian", "rad"),
    ("radians", "rad"), ("ラジアン", "rad"), ("inches", "inch"), ("foot", "ft"), ("feet", "ft"), ("mile", "mi"), ("miles", "mi"), ("lbs", "lb"),
    ("pound", "lb"), ("pounds", "lb"), ("tonne", "t"), ("tonnes", "t"), ("トン", "t"), ("byte", "B"), ("bytes", "B"), ("バイト", "B"), ("bits", "bit"),
    ("pixels", "pixel"), ("px", "pixel"), ("画素", "pixel"), ("atmosphere", "atm"), ("atmospheres", "atm"), ("気圧", "atm"), ("yen", "JPY"), ("円", "JPY"),
    ("dollar", "USD"), ("dollars", "USD"), ("ドル", "USD"), ("euro", "EUR"), ("euros", "EUR"), ("ユーロ", "EUR"),
];
#[rustfmt::skip]
pub static MACRO: &[(&str, &str)] = &[
    ("metre", "m"), ("meter", "m"), ("second", "s"), ("gram", "g"), ("kilogram", "kg"), ("kg", "kg"), ("ampere", "A"), ("kelvin", "K"), ("mole", "mol"),
    ("candela", "cd"), ("hertz", "Hz"), ("newton", "N"), ("pascal", "Pa"), ("joule", "J"), ("watt", "W"), ("coulomb", "C"), ("volt", "V"),
    ("farad", "F"), ("ohm", "Ω"), ("siemens", "S"), ("tesla", "T"), ("henry", "H"), ("litre", "L"), ("liter", "L"), ("minute", "min"), ("hour", "h"),
    ("day", "d"), ("percent", "%"), ("degree", "°"), ("celsius", "°C"), ("degreeCelsius", "°C"), ("electronvolt", "eV"), ("dalton", "Da"),
    ("bar", "bar"), ("becquerel", "Bq"), ("gray", "Gy"), ("sievert", "Sv"), ("tonne", "t"), ("radian", "rad"), ("decibel", "dB"), ("byte", "B"),
    ("bit", "bit"), ("angstrom", "Å"), ("hectare", "ha"), ("molar", "M"), ("arbitraryunit", "?"),
];
#[rustfmt::skip]
pub static MACRO_PREFIX: &[(&str, &str)] = &[
    ("femto", "f"), ("pico", "p"), ("nano", "n"), ("micro", "μ"), ("milli", "m"), ("centi", "c"), ("deci", "d"), ("hecto", "h"), ("kilo", "k"),
    ("mega", "M"), ("giga", "G"), ("tera", "T"), ("peta", "P"),
];
#[rustfmt::skip]
pub static UNSURE: &[(&str, &str)] = &[
    ("N", "force|load|weight|tension|thrust|力|荷重|張力"), ("M", "concentration|molar|濃度"),
    ("d", "time|duration|latenc|\\bage\\b|period|interval|delay|onset|\\blag\\b|時|期間|間隔|潜時|年齢|周期|日数"),
    ("min", "time|duration|latenc|\\bage\\b|period|interval|delay|onset|\\blag\\b|時|期間|間隔|潜時|年齢|周期|日数"), ("t", "mass|weight|質量|重|体重"),
    ("F", "capacit|静電容量"), ("C", "charge|電荷"), ("B", "\\bsize|memory|file|容量"), ("T", "field|magnet|磁"), ("W", "power|電力|仕事率|出力"),
    ("MW", "power|電力|出力"), ("V", "volt|potential|bias|電圧|電位"), ("A", "current|電流"), ("H", "induct"), ("J", "energy|work|heat|エネルギー|熱|仕事"),
    ("K", "temp|温度"), ("L", "volume|体積|容量|容積"), ("l", "volume|体積|容量|容積"), ("S", "conduct"),
    ("pc", "length|distance|height|width|depth|radius|diameter|thick|displacement|position|altitude|長|距離|高さ|幅|深|半径|直径|厚|変位|位置"),
    ("au", "length|distance|height|width|depth|radius|diameter|thick|displacement|position|altitude|長|距離|高さ|幅|深|半径|直径|厚|変位|位置"), ("PC", "$^"),
    ("PB", "memory|storage|file"),
];

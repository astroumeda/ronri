"""Units of measurement, as a type system for the numbers of a paper.

    unit stats["speed"]: m/s                  what a program reports; a table says it in its header, "Time (ms)"
    unit words                                a unit of the paper's own
    unit session = 45 min
    tab:runs["A", "Distance"] > 5[km]         a number with its unit
    to(stats["time"], "min")                  the same quantity in another unit

Seconds cannot be added to metres. Seconds and milliseconds can: they are converted. A number written without a unit
is read in the unit of what it stands next to, and a value whose unit nobody gave is not checked.
"""
from __future__ import annotations

import difflib
import re
import unicodedata
from fractions import Fraction
from typing import Dict, List, Optional, Tuple


class ValueProblem(Exception):
    pass


class UnitProblem(ValueProblem):
    """Quantities of different kinds were mixed, or a unit cannot be read."""

    def __init__(self, msg: str, hint: str = ""):
        super().__init__(msg)
        self.hint = hint


Dims = Dict[str, Fraction]
D = lambda **k: {a: Fraction(b) for a, b in k.items()}
FORCE, ENERGY = D(kg=1, m=1, s=-2), D(kg=1, m=2, s=-2)
PREFIX = {"f": 1e-15, "p": 1e-12, "n": 1e-9, "μ": 1e-6, "u": 1e-6, "m": 1e-3, "c": 1e-2, "d": 1e-1, "h": 1e2, "k": 1e3, "M": 1e6, "G": 1e9, "T": 1e12, "P": 1e15}
# symbol: factor to the base units, dimension, prefixes it is used with
SYMBOLS: Dict[str, Tuple[float, Dims, str]] = {
    "s": (1, D(s=1), "fpnμumk"), "m": (1, D(m=1), "fpnμumcdk"), "g": (1e-3, D(kg=1), "fpnμumk"), "A": (1, D(A=1), "fpnμumk"), "K": (1, D(K=1), "nμumk"),
    "mol": (1, D(mol=1), "fpnμumk"), "cd": (1, D(cd=1), "mk"), "L": (1e-3, D(m=3), "fpnμumcd"), "l": (1e-3, D(m=3), "fpnμumcd"), "Hz": (1, D(s=-1), "mkMGTP"),
    "N": (1, FORCE, "pnμumkM"), "Pa": (1, D(kg=1, m=-1, s=-2), "μumhkMGT"), "J": (1, ENERGY, "fpnμumkMGTP"), "W": (1, D(kg=1, m=2, s=-3), "fpnμumkMGTP"),
    "C": (1, D(A=1, s=1), "fpnμum"), "V": (1, D(kg=1, m=2, s=-3, A=-1), "fpnμumkMG"), "F": (1, D(kg=-1, m=-2, s=4, A=2), "fpnμum"),
    "Ω": (1, D(kg=1, m=2, s=-3, A=-2), "μumkMGT"), "ohm": (1, D(kg=1, m=2, s=-3, A=-2), "kM"), "S": (1, D(kg=-1, m=-2, s=3, A=2), "pnμum"),
    "Wb": (1, D(kg=1, m=2, s=-2, A=-1), "mμu"), "T": (1, D(kg=1, s=-2, A=-1), "fpnμum"), "H": (1, D(kg=1, m=2, s=-2, A=-2), "pnμum"),
    "lm": (1, D(cd=1), "k"), "lx": (1, D(cd=1, m=-2), "mk"), "Bq": (1, D(s=-1), "mkMGT"), "Gy": (1, D(m=2, s=-2), "μumk"), "Sv": (1, D(m=2, s=-2), "nμum"), "kat": (1, D(mol=1, s=-1), "pnμum"),
    "min": (60, D(s=1), ""), "h": (3600, D(s=1), ""), "d": (86400, D(s=1), ""), "week": (604800, D(s=1), ""), "month": (2629800, D(s=1), ""), "yr": (31557600, D(s=1), ""),
    "Wh": (3600, ENERGY, "mkMGT"), "eV": (1.602176634e-19, ENERGY, "nμumkMGT"), "cal": (4.184, ENERGY, "k"), "erg": (1e-7, ENERGY, ""), "bar": (1e5, D(kg=1, m=-1, s=-2), "μumk"), "atm": (101325, D(kg=1, m=-1, s=-2), ""),
    "mmHg": (133.322387415, D(kg=1, m=-1, s=-2), ""), "Torr": (101325 / 760, D(kg=1, m=-1, s=-2), "m"), "psi": (6894.757293168, D(kg=1, m=-1, s=-2), ""), "M": (1000, D(mol=1, m=-3), "fpnμum"),
    "t": (1000, D(kg=1), "kMG"), "Da": (1.66053906892e-27, D(kg=1), "kM"), "ha": (1e4, D(m=2), ""), "Å": (1e-10, D(m=1), ""), "au": (149597870700, D(m=1), ""), "pc": (3.0856775814913673e16, D(m=1), "kMG"), "ly": (9460730472580800, D(m=1), ""),
    "inch": (.0254, D(m=1), ""), "ft": (.3048, D(m=1), ""), "yd": (.9144, D(m=1), ""), "mi": (1609.344, D(m=1), ""), "mph": (.44704, D(m=1, s=-1), ""), "lb": (.45359237, D(kg=1), ""), "oz": (.028349523125, D(kg=1), ""),
    "rpm": (1 / 60, D(s=-1), ""), "rad": (1, {}, "nμum"), "sr": (1, {}, ""), "°": (0.017453292519943295, {}, ""), "%": (.01, {}, ""), "‰": (1e-3, {}, ""), "ppm": (1e-6, {}, ""), "ppb": (1e-9, {}, ""),
    "bit": (1, D(bit=1), "kMGT"), "B": (8, D(bit=1), "kMGTP"), "KB": (8e3, D(bit=1), ""), "KiB": (8 * 2 ** 10, D(bit=1), ""), "MiB": (8 * 2 ** 20, D(bit=1), ""), "GiB": (8 * 2 ** 30, D(bit=1), ""),
    "bp": (1, D(bp=1), "kMG"), "pixel": (1, D(pixel=1), ""), "dB": (1, D(dB=1), ""), "pH": (1, D(pH=1), ""), "°C": (1, D(K=1), ""), "°F": (5 / 9, D(K=1), ""),
    "USD": (1, D(USD=1), ""), "EUR": (1, D(EUR=1), ""), "GBP": (1, D(GBP=1), ""), "JPY": (1, D(JPY=1), "")}
ZERO = {"°C": 273.15, "°F": 459.67 * 5 / 9}  # scales that do not start at zero
ALIAS = {w: k for k, ws in {
    "s": "sec secs second seconds 秒 秒間", "min": "mins minute minutes 分 分間", "h": "hr hrs hour hours 時間", "d": "day days 日 日間", "week": "weeks wk 週 週間", "month": "months か月 ヶ月", "yr": "year years 年 年間",
    "ms": "millisecond milliseconds ミリ秒", "μs": "microsecond microseconds マイクロ秒", "m": "metre metres meter meters メートル", "km": "kilometre kilometres kilometer kilometers キロメートル", "cm": "centimetre centimetres centimeter centimeters センチメートル センチ",
    "mm": "millimetre millimetres millimeter millimeters ミリメートル", "nm": "nanometre nanometres nanometer nanometers", "g": "gram grams グラム", "kg": "kilogram kilograms キログラム キロ", "mg": "milligram milligrams ミリグラム", "L": "litre litres liter liters リットル",
    "N": "newton newtons ニュートン", "J": "joule joules ジュール", "W": "watt watts ワット", "V": "volt volts ボルト", "A": "ampere amperes amp amps アンペア", "K": "kelvin kelvins ケルビン", "Pa": "pascal pascals パスカル", "Hz": "hertz ヘルツ",
    "mol": "mole moles モル", "ohm": "ohms オーム", "cal": "calorie calories カロリー", "kcal": "キロカロリー", "%": "percent パーセント", "°": "deg degree degrees 度", "°C": "degC celsius", "°F": "degF fahrenheit", "rad": "radian radians ラジアン",
    "inch": "inches", "ft": "foot feet", "mi": "mile miles", "lb": "lbs pound pounds", "t": "tonne tonnes トン", "B": "byte bytes バイト", "bit": "bits", "pixel": "pixels px 画素", "atm": "atmosphere atmospheres 気圧", "week ": "",
    "JPY": "yen 円", "USD": "dollar dollars ドル", "EUR": "euro euros ユーロ", "m/s": ""}.items() for w in ws.split()}
MACRO = {"metre": "m", "meter": "m", "second": "s", "gram": "g", "kilogram": "kg", "kg": "kg", "ampere": "A", "kelvin": "K", "mole": "mol", "candela": "cd", "hertz": "Hz", "newton": "N", "pascal": "Pa", "joule": "J", "watt": "W", "coulomb": "C",
         "volt": "V", "farad": "F", "ohm": "Ω", "siemens": "S", "tesla": "T", "henry": "H", "litre": "L", "liter": "L", "minute": "min", "hour": "h", "day": "d", "percent": "%", "degree": "°", "celsius": "°C", "degreeCelsius": "°C", "electronvolt": "eV", "dalton": "Da",
         "bar": "bar", "becquerel": "Bq", "gray": "Gy", "sievert": "Sv", "tonne": "t", "radian": "rad", "decibel": "dB", "byte": "B", "bit": "bit", "angstrom": "Å", "hectare": "ha", "molar": "M", "arbitraryunit": "?"}
MACRO_PREFIX = {"femto": "f", "pico": "p", "nano": "n", "micro": "μ", "milli": "m", "centi": "c", "deci": "d", "hecto": "h", "kilo": "k", "mega": "M", "giga": "G", "tera": "T", "peta": "P"}
SUPER = str.maketrans("⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺", "0123456789-+")
CJK = r"[\u3040-\u30ff\u4e00-\u9fff々]"
TOKEN = re.compile(rf"\s*(?:(10\^[-+]?\d+|\d+(?:\.\d+)?(?:e[-+]?\d+)?)|(°[CF]?|%|‰|\?|[A-Za-zμΩÅ]+|{CJK}+)|(\^\s*\(?\s*[-+]?\d+(?:\s*/\s*\d+|\.\d+)?\s*\)?)|([-*/()]))")

TIME = r"time|duration|latenc|\bage\b|period|interval|delay|onset|\blag\b|時|期間|間隔|潜時|年齢|周期|日数"
MASS = r"mass|weight|質量|重|体重"
SPACE = r"length|distance|height|width|depth|radius|diameter|thick|displacement|position|altitude|長|距離|高さ|幅|深|半径|直径|厚|変位|位置"
# letters that stand for something else as often as for a unit: "Participants (N)", "Effect (d)", "Mean (M)", "Score (min)"
UNSURE = {"N": r"force|load|weight|tension|thrust|力|荷重|張力", "M": r"concentration|molar|濃度", "d": TIME, "min": TIME, "t": MASS, "F": r"capacit|静電容量", "C": r"charge|電荷", "B": r"\bsize|memory|file|容量",
          "T": r"field|magnet|磁", "W": r"power|電力|仕事率|出力", "MW": r"power|電力|出力", "V": r"volt|potential|bias|電圧|電位", "A": r"current|電流", "H": r"induct", "J": r"energy|work|heat|エネルギー|熱|仕事", "K": r"temp|温度",
          "L": r"volume|体積|容量|容積", "l": r"volume|体積|容量|容積", "S": r"conduct", "pc": SPACE, "au": SPACE, "PC": r"$^", "PB": r"memory|storage|file"}
CHANGE = re.compile(r"Δ|δ|chang|differ|\brise|\bdrop|increase|decrease|\bs\.?d\b|\bs\.?e\b|std|deviation|error|差|変化|上昇|低下|偏差|誤差", re.I)
PROSE_NO = {"in", "us", "pm", "as", "am", "a", "at", "PM", "AM"}


def clean(text: str) -> str:
    """LaTeX and typography taken out: \\si{\\metre\\per\\second}, m\\,s$^{-1}$, ms⁻¹, ℃."""
    t = text.replace("\\%", "%").replace("−", "-").replace("–", "-").replace("**", "^")
    t = re.sub(r"\^?\s*\{?\s*\\(?:circ|textdegree|degree)\b\s*\}?|\^\\circ", "°", t)
    t = re.sub(r"\$?\\(?:upmu|mu|textmu|micro)\b\$?\s*(?=[A-Za-z]*)", "μ", t) if not re.search(r"\\micro\s*\\", t) else t
    t = re.sub(r"\\Omega\b", "Ω", t)
    t = re.sub(r"\\AA\b", "Å", t)
    if re.search(rf"\\(?:{'|'.join([*MACRO, *MACRO_PREFIX])})\b", t):
        t = re.sub(r"\\per\b", "/", t)
        t = re.sub(r"(\\\w+)\s*\\squared\b", r"\1^2", t)
        t = re.sub(r"(\\\w+)\s*\\cubed\b", r"\1^3", t)
        t = re.sub(r"\\square\s*((?:\\\w+)?\s*\\\w+)", r"\1^2", t)
        t = re.sub(r"\\cubic\s*((?:\\\w+)?\s*\\\w+)", r"\1^3", t)
        t = re.sub(rf"(?:\\({'|'.join(MACRO_PREFIX)})\s*)?\\({'|'.join(MACRO)})\b", lambda m: f" {MACRO_PREFIX.get(m[1], '')}{MACRO[m[2]]}", t)
        t = re.sub(r"(/\s*\w+(?:\^\d)?)\s+(?=/)", r"\1", t)
    t = re.sub(r"\\(?:cdot|times|ast)\b|[·⋅×]", "*", t)
    t = re.sub(r"\\(?:textsuperscript|sp)\b", "^", t)
    t = re.sub(r"\\(?:mathrm|text\w*|mathit|rm|operatorname|si|unit|ensuremath)\b", "", t)
    t = re.sub(r"\\[,;:!> ]|~", " ", t).replace("$", "")
    t = re.sub(r"\^\s*\{\s*([^{}]*?)\s*\}", r"^\1", t).replace("{", "").replace("}", "")
    t = re.sub(r"[⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺]+", lambda m: "^" + m[0].translate(SUPER), t)
    t = re.sub(r"\bper\b", "/", t)
    return unicodedata.normalize("NFKC", t).replace("µ", "μ").replace("Ω", "Ω")


class Unit:
    """A product of powers of symbols, kept as it was written: km/h stays km/h."""

    def __init__(self, atoms: Dict[str, Fraction], units: "Units"):
        atoms = {k: v for k, v in atoms.items() if v}
        self.zero = ZERO.get(next(iter(atoms)), 0.0) if len(atoms) == 1 and next(iter(atoms.values())) == 1 else 0.0
        if not self.zero and any(k in ZERO for k in atoms):  # per degree: a difference
            scale = {k: v for k, v in atoms.items() if k not in ZERO}
            for k in ("°C", "°F"):
                if k in atoms:
                    scale["K" if k == "°C" else "°R"] = atoms[k]
            atoms = scale
        self.atoms, self.units = atoms, units
        self.factor, self.dims = 1.0, {}
        for k, p in atoms.items():
            f, d = units.look(k)
            self.factor *= f ** float(p)
            for a, b in d.items():
                self.dims[a] = self.dims.get(a, Fraction(0)) + b * p
        self.dims = {k: v for k, v in self.dims.items() if v}

    def like(self, other: "Unit") -> bool:
        return self.dims == other.dims

    def same(self, other: "Unit") -> bool:
        return self.like(other) and abs(self.factor / other.factor - 1) < 1e-9 and abs(self.zero - other.zero) < 1e-9

    def __str__(self) -> str:
        power = lambda k, p: k if p == 1 else f"{k}^{p}" if p.denominator == 1 else f"{k}^({p})"
        up, down = [power(k, p) for k, p in self.atoms.items() if p > 0], [power(k, -p) for k, p in self.atoms.items() if p < 0]
        return (" ".join(up) or "1") + (f"/{down[0]}" if len(down) == 1 else f"/({' '.join(down)})" if down else "")

    def difference(self) -> "Unit":
        """What a difference of two such values is in: kelvins for degrees Celsius."""
        return Unit({"K" if "°C" in self.atoms else "°R": Fraction(1)}, self.units) if self.zero else self

    def times(self, other: "Unit", sign: int = 1) -> Tuple["Unit", float]:
        """The product (or quotient) and a factor: km/m is 1000, % of something is a hundredth."""
        atoms, by = {}, 1.0
        for u, s in ((self, 1), (other, sign)):
            for k, p in u.atoms.items():
                f, d = self.units.look(k)
                p = p * s
                if not d:
                    by *= f ** float(p)
                    continue
                match = next((x for x in atoms if self.units.look(x)[1] == d), None)
                if match and match != k:
                    by *= (f / self.units.look(match)[0]) ** float(p)
                atoms[match or k] = atoms.get(match or k, Fraction(0)) + p
        out = Unit(atoms, self.units)
        return (out, by) if out.dims else (Unit({}, self.units), by * out.factor)  # N/(kg m/s^2) is a plain number

    def power(self, p: Fraction) -> Tuple["Unit", float]:
        kept = {k: v * p for k, v in self.atoms.items() if self.units.look(k)[1]}
        return Unit(kept, self.units), Unit({k: v for k, v in self.atoms.items() if k not in kept}, self.units).factor ** float(p)


class Units:
    """The units a paper can use: the usual ones and its own."""

    def __init__(self) -> None:
        self.own: Dict[str, Tuple[float, Dims]] = {}
        self.names: Dict[str, str] = {}
        self.cache: Dict[str, Optional[Tuple[float, Dims]]] = {}
        self.heads: Dict[str, Optional[Unit]] = {}

    def look(self, name: str) -> Tuple[float, Dims]:
        got = self.known(name)
        if got is None:
            hit = difflib.get_close_matches(name, [*SYMBOLS, *ALIAS, *self.own, *self.names], n=1, cutoff=.75) if len(name) > 3 else []
            close = f"did you mean {hit[0]}?" if hit else ""
            raise UnitProblem(f"there is no unit \"{name}\"", f"a unit of your own is introduced with  unit {name}" + (f"  ({close})" if close else ""))
        return got

    def known(self, name: str) -> Optional[Tuple[float, Dims]]:
        if name not in self.cache:
            self.cache[name] = self.find(name)
        return self.cache[name]

    def find(self, name: str) -> Optional[Tuple[float, Dims]]:
        if name in self.own:
            return self.own[name]
        if name == "°R":
            return 5 / 9, SYMBOLS["K"][1]
        if name in SYMBOLS:
            return SYMBOLS[name][:2]
        if name[:1] in PREFIX and name[1:] in SYMBOLS and name[0] in SYMBOLS[name[1:]][2]:
            return PREFIX[name[0]] * SYMBOLS[name[1:]][0], SYMBOLS[name[1:]][1]
        if re.fullmatch(r"10\^[-+]?\d+|\d+(?:\.\d+)?(?:e[-+]?\d+)?", name):
            return (10.0 ** int(name[3:]) if name.startswith("10^") else float(name)), {}
        return None

    def canon(self, name: str) -> str:
        return name if name in self.own or name not in self.names and self.known(name) else self.names.get(name) or ALIAS.get(name) or name

    def add(self, name: str, meaning: str = "") -> None:
        """unit words  or  unit session = 45 min"""
        if not re.fullmatch(rf"[A-Za-zμΩÅ]+|{CJK}+", name):
            raise UnitProblem(f"{name} cannot be the name of a unit", "use letters only")
        if self.known(self.canon(name)):
            raise UnitProblem(f"{name} is already a unit" + ("" if name in self.own or name in self.names else f" ({self.canon(name)})"), "give it another name")
        if meaning:
            u = self.read(meaning)
            if u.zero:
                raise UnitProblem(f"{name} cannot be based on {u}", "use K")
            self.own[name] = (u.factor, u.dims)
        else:
            self.own[name] = (1.0, {name: Fraction(1)})
        for other in ([name[:-1]] if name.endswith("s") and len(name) > 2 else [name + "s"]) if name.isascii() else []:
            if not self.known(self.canon(other)):
                self.names[other] = name
        self.cache.clear()
        self.heads.clear()

    def adopt(self, other: "Units") -> None:
        """The units of an imported file."""
        for k, v in other.own.items():
            self.own.setdefault(k, v)
        for k, v in other.names.items():
            self.names.setdefault(k, v)
        self.cache.clear()
        self.heads.clear()

    def read(self, text: str) -> Unit:
        t = clean(text).strip()
        example = "examples: m/s, kg m^2, J/(kg K), \\%, or 1 for a number without a unit"
        if not t:
            raise UnitProblem("the unit is missing", example)
        toks, i = [], 0
        while i < len(t):
            m = TOKEN.match(t, i)
            if not m or m.end() == i:
                if not t[i:].strip():
                    break
                raise UnitProblem(f"\"{text.strip()}\" is not a unit", example)
            tight = m.end() - len(m[0].lstrip()) == i and i > 0
            toks.append((m.lastindex, m[m.lastindex], tight))
            i = m.end()
        atoms: Dict[str, Fraction] = {}
        self.at, self.toks, self.text = 0, toks, text.strip()
        self.product(atoms, Fraction(1))
        if self.at < len(toks):
            raise UnitProblem(f"\"{text.strip()}\" is not a unit", example)
        return Unit(atoms, self)

    def product(self, atoms: Dict[str, Fraction], sign: Fraction) -> None:
        way, divided, first = sign, False, True
        while self.at < len(self.toks):
            kind, tok, tight = self.toks[self.at]
            if tok == ")":
                return
            if tok in ("/", "*"):
                if first or self.at + 1 == len(self.toks) or tok == "*" and divided:
                    raise UnitProblem(f"\"{self.text}\" can be read in two ways" if divided else f"\"{self.text}\" is not a unit", "write  J/(kg K)  with parentheses" if divided else "")
                way, divided = (-sign if tok == "/" else sign), divided or tok == "/"
                self.at += 1
                kind, tok, tight = self.toks[self.at]
            elif divided and not first:
                raise UnitProblem(f"\"{self.text}\" can be read in two ways", "write  J/(kg K)  with parentheses")
            self.at += 1
            inner: Dict[str, Fraction] = {}
            if tok == "(":
                self.product(inner, Fraction(1))
                if self.at >= len(self.toks) or self.toks[self.at][1] != ")":
                    raise UnitProblem(f"a bracket is not closed in \"{self.text}\"")
                self.at += 1
            elif kind == 1:
                if tok != "1":
                    inner[tok] = Fraction(1)
            elif kind == 2:
                name = self.canon(tok)
                self.look(name)
                inner[name] = Fraction(1)
            else:
                raise UnitProblem(f"\"{self.text}\" is not a unit")
            p, name_only = Fraction(1), kind == 2
            if self.at < len(self.toks) and self.toks[self.at][0] == 3:
                p = Fraction(re.sub(r"[\^\s()+]", "", self.toks[self.at][1]))
                self.at += 1
            elif name_only and self.at < len(self.toks) and self.toks[self.at][2]:  # m2, s-1
                if self.toks[self.at][0] == 1 and self.toks[self.at][1].isdigit():
                    p = Fraction(self.toks[self.at][1])
                    self.at += 1
                elif self.toks[self.at][1] == "-" and self.at + 1 < len(self.toks) and self.toks[self.at + 1][1].isdigit():
                    p = -Fraction(self.toks[self.at + 1][1])
                    self.at += 2
            for k, v in inner.items():
                atoms[k] = atoms.get(k, Fraction(0)) + v * p * way
            first = False
        if first:
            raise UnitProblem(f"\"{self.text}\" is not a unit")

    def try_read(self, text: str) -> Optional[Unit]:
        try:
            return self.read(text)
        except UnitProblem:
            return None

    def of_label(self, label: str) -> Optional[Unit]:
        if label not in self.heads:
            self.heads[label] = self.read_label(label)
        return self.heads[label]

    def read_label(self, label: str) -> Optional[Unit]:
        """The unit in the head of a column: "Time (ms)", "Speed [m/s]", "Time / s", "Accuracy (mean, %)"."""
        label = unicodedata.normalize("NFKC", label.translate(SUPER) if "(" not in label and "[" not in label else label)
        m = re.search(r"\(((?:[^()]|\([^()]*\))*)\)\s*$|\[([^\[\]]*)\]\s*$", label)
        if m:
            said, named = (m[1] if m[1] is not None else m[2]).strip(), label[:m.start()]
            sure = True
        else:
            m = re.search(r"^(.*?)(?:\s+/\s*|,\s*)([^,]+)$", label)
            if not m:
                return None
            said, named, sure = m[2].strip(), m[1], False
        if re.fullmatch(r"[\d.,\s=<>]*", said):
            return None
        parts = [said] if self.fits(said, named, sure) else [x for x in re.split(r"\s*[,;±]\s*", said) if self.fits(x, named, sure)]
        found = [self.fits(x, named, sure) for x in parts]
        if len(found) != 1:
            return None
        return found[0].difference() if CHANGE.search(named) else found[0]

    def fits(self, said: str, named: str, sure: bool) -> Optional[Unit]:
        u = self.try_read(re.sub(r"^in\s+", "", said))
        if not u or not u.atoms or all(re.match(r"\d", k) and not k.startswith("10^") for k in u.atoms):
            return None
        if len(u.atoms) == 1:
            k, p = next(iter(u.atoms.items()))
            if k in self.own:
                return u if sure else None
            if p == 1 and (k in UNSURE and not re.search(UNSURE[k], named, re.I) or k in "gh" and re.search(r"effect|hedges|cohen|効果量", named, re.I)):
                return None
            if not sure and not k.startswith("%"):
                kinds = {"s": TIME, "m": SPACE, "kg": MASS}
                d = next(iter(u.dims), "")
                if len(u.dims) == 1 and u.dims[d] == 1 and d in kinds and not re.search(kinds[d], named, re.I):
                    return None
        return u

    def of_cell(self, rest: str) -> Optional[Unit]:
        """What follows the number in a cell. Single letters there mark groups as often as units."""
        u = self.try_read(rest) if rest and not re.fullmatch(r"[A-Za-z]|[\d\s.,()±*-]*", rest.strip()) else None
        return u if u and u.atoms and not any(re.match(r"\d", k) for k in u.atoms) else None

    def in_prose(self, text: str) -> Tuple[Optional[Unit], bool]:
        """The unit that follows a printed number, and whether it is certainly meant as one."""
        text = text[:120]
        lead = re.match(r"(?:\\[,;:!> ]|~|\s|\$)*", text)[0]
        m = re.match(r"\\(?:si|unit)\s*\{((?:[^{}]|\{[^{}]*\})*)\}", text[len(lead):])
        if m:
            return self.try_read(m[1]), True
        if "\n\n" in lead or re.match(r"\s*[-.,;:)!?]", text):
            return None, False
        t = clean(re.split(r"\\(?:val|states|cite\w*|ref|begin|end|item|par)\b|\n\s*\n", text)[0])
        own = [x for x in [*self.own, *self.names, *ALIAS] if re.fullmatch(f"{CJK}+", x)]
        m = re.match(rf"\s*({'|'.join(sorted(own, key=len, reverse=True))})(?!の\d)", t)
        if m:
            return self.try_read(m[1]), True
        word = r"(?:°[CF]?|%|‰|[A-Za-zμΩÅ]+)(?:\^\(?[-+]?\d+(?:/\d+)?\)?|-?\d+(?![\w.]))?"
        m = re.match(rf"\s*({word})", t)
        if not m:
            return None, False
        best, end = m[1], m.end()
        while True:
            m = re.match(rf"\s*([*/])\s*(\((?:[^()]*)\)|{word})", t[end:]) or re.match(rf"()((?:\s+{word})*?\s+(?:°[CF]?|[A-Za-zμΩÅ]+)(?:\^\(?[-+]?\d+\)?|-\d+))", t[end:])
            if not m or not self.try_read(best + m[1] + m[2]):
                if m and m[1] == "/":  # "s per word": a rate in something unknown
                    return None, False
                break
            best, end = best + (m[1] or " ") + m[2], end + m.end()
        u = self.try_read(best)
        if not u or best in PROSE_NO:
            return None, False
        return u, not (len(best) == 1 and best not in "smgh%°" or best in UNSURE and best != "min")


# ---- numbers that know their unit ----
BARE = "bare"  # a number written in the expression: it takes the unit of what it stands next to


class Q(float):
    """A number and its unit: a Unit, BARE, or None if nobody said."""
    unit = BARE
    places: Optional[int] = None
    source = ""      # where a value without a unit comes from
    made = False     # its unit is the result of a multiplication or division

    def __str__(self) -> str:
        n = f"{int(self)}" if self == int(self) and abs(self) < 1e15 else f"{float(self):g}"
        return f"{n} {self.unit}" if isinstance(self.unit, Unit) and self.unit.atoms else n


def q(value: float, unit=BARE, places: Optional[int] = None, source: str = "") -> Q:
    out = Q(value)
    out.unit, out.places, out.source = unit, places, source
    return out


def lift(x) -> Q:
    return x if isinstance(x, Q) else q(float(x))


def convert(x: float, a: Unit, b: Unit) -> float:
    if a.same(b):
        return float(x)
    return (float(x) * a.factor + a.zero) / b.factor - b.zero / b.factor if a.zero or b.zero else float(x) * (a.factor / b.factor)


class Calc:
    """Arithmetic with units. `text` gives the words for an operand in a message; `vague` collects values without a unit."""

    def __init__(self) -> None:
        self.vague: Dict[str, str] = {}
        self.guess: Dict[str, str] = {}  # numbers read in a unit that stands nowhere

    def meet(self, a: Q, b: Q, what: str, ta: str, tb: str) -> Tuple[Q, Q, object]:
        """Both in the same unit, or an error. A table cell keeps its unit, since it is rounded there."""
        ua, ub = a.unit, b.unit
        if isinstance(ua, Unit) and isinstance(ub, Unit):
            if not ua.like(ub):
                raise UnitProblem(f"{ta} is in {ua} and {tb} in {ub}, so they cannot be {what}" if ua.atoms and ub.atoms else f"{ta if ua.atoms else tb} is in {ua if ua.atoms else ub}, but {tb if ua.atoms else ta} has no unit, so they cannot be {what}")
            if b.places is not None and a.places is None:
                return q(convert(a, ua, ub), ub), b, ub
            return a, q(convert(b, ub, ua), ua, b.places if ua.same(ub) else None), ua
        for x, other in ((a, ub), (b, ua)):
            if x.unit is None and isinstance(other, Unit) and other.atoms and x.source:
                self.vague.setdefault(x.source, str(other))
        unit = ua if isinstance(ua, Unit) else ub if isinstance(ub, Unit) else None if ua is None or ub is None else BARE
        return a, b, unit

    def add(self, a: Q, b: Q, sign: int, ta: str, tb: str) -> Q:
        ua, ub = a.unit, b.unit
        if isinstance(ua, Unit) and isinstance(ub, Unit) and ua.like(ub) and (ua.zero or ub.zero):
            if ua.zero and ub.zero:
                if sign > 0:
                    raise UnitProblem(f"{ta} and {tb} are temperatures in {ua}, which cannot be added", "add a difference, in K, or take the mean")
                return q((a * ua.factor + ua.zero - b * ub.factor - ub.zero) / ua.factor, ua.difference())
            if ua.zero:
                return q(a + sign * b * ub.factor / ua.factor, ua)
            if sign > 0:
                return q(b + a * ua.factor / ub.factor, ub)
        x, y, unit = self.meet(a, b, "added" if sign > 0 else "subtracted", ta, tb)
        return q(float(x) + sign * float(y), unit, source=a.source or b.source)

    def ratio(self, x: Q, t: str) -> None:
        if isinstance(x.unit, Unit) and x.unit.zero:
            raise UnitProblem(f"{t} is in {x.unit}, a scale whose zero is arbitrary, so it cannot be multiplied or divided",
                              f"convert it:  to({t}, \"K\")   or, if it is a difference, give it in K")

    def multiply(self, a: Q, b: Q, sign: int, ta: str, tb: str) -> Q:
        value = float(a) * float(b) if sign > 0 else float(a) / float(b)
        for x, t in ((a, ta), (b, tb)):
            self.ratio(x, t)
        ua, ub = a.unit, b.unit
        if ua is None or ub is None:
            return q(value, None, source=(a if ua is None else b).source)
        if ub is BARE:
            return q(value, ua)
        if ua is BARE:
            if sign > 0:
                return q(value, ub)
            unit, by = ub.power(Fraction(-1))
        else:
            unit, by = ua.times(ub, sign)
        out = q(value * by, unit)
        out.made = bool(unit.atoms)
        return out

    def power(self, a: Q, b: Q, ta: str, tb: str) -> Q:
        if isinstance(b.unit, Unit):
            b = self.pure(b, tb, "an exponent")
        if isinstance(a.unit, Unit):
            self.ratio(a, ta)
            p = Fraction(float(b)).limit_denominator(12)
            if a.unit.dims and abs(float(p) - float(b)) > 1e-9:
                raise UnitProblem(f"{ta} is in {a.unit}, which cannot be raised to the power {float(b):g}")
            unit, by = a.unit.power(p) if a.unit.dims else (Unit({}, a.unit.units), a.unit.factor ** float(b))
            return q(float(a) ** float(b) * by, unit)
        return q(float(a) ** float(b), None if None in (a.unit, b.unit) else BARE, source=a.source or b.source)

    def pure(self, x: Q, t: str, what: str) -> Q:
        if isinstance(x.unit, Unit):
            if x.unit.dims:
                raise UnitProblem(f"{t} is in {x.unit}, but {what} has to be a number without a unit", "the units in it have to cancel; divide it by a quantity of the same kind")
            return q(float(x) * x.unit.factor, Unit({}, x.unit.units))
        return x

    def together(self, xs: List[Q], what: str) -> List[Q]:
        first = next((x for x in xs if isinstance(x.unit, Unit)), None)
        if first is None:
            unit = None if any(x.unit is None for x in xs) else BARE
            return [q(float(x), unit, source=x.source) for x in xs]
        return [q(float(self.meet(first, x, what, "one value", "another")[1]) if not (x.places is not None and isinstance(x.unit, Unit)) else convert(x, x.unit, first.unit) if x.unit.like(first.unit) else float(self.meet(first, x, what, "one value", "another")[1]), first.unit) for x in xs]

    def to(self, x: Q, unit: Unit, t: str) -> Q:
        if not isinstance(x.unit, Unit):
            return q(float(x), unit)
        if not x.unit.like(unit):
            raise UnitProblem(f"{t} is in {x.unit}, which is not {'a number without a unit' if not unit.atoms else f'a quantity in {unit}'}")
        return q(convert(x, x.unit, unit), unit)


COMMON = Units()
SPELL = re.compile(r"(\"[^\"]*\"|'[^']*')|(?<![\w.\])])(\d+(?:\.\d+)?(?:[eE][-+]?\d+)?|\.\d+)\[\s*([^\[\]\"']*[^\d\s\[\]\"'][^\[\]\"']*|1)\s*\]")


def spell(expr: str) -> str:
    """5[m/s] is short for to(5, "m/s")."""
    return SPELL.sub(lambda m: m[0] if m[1] else f'to({m[2]}, "{m[3].strip()}")', expr.replace("[\\%]", "[%]"))

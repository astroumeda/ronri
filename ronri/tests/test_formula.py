"""The formulas of the text: explained symbols and units."""
import random
import unittest

from ronri.check import check
from ronri.edit import Editor
from ronri.formula import canon, of_paper
from ronri.library import cautions
from ronri.parser import parse
from ronri.units import Units

U = Units()
UNITS = {canon(k): U.read(v) for k, v in {"v": "m/s", "m": "kg", "g": "m/s^2", "t": "s", "x": "m", "F": "N", "b": "kg/s", "E": "J", "k": "N/m", "T": "K", "k_B": "J/K", "p": "Pa", "V": "m^3", "S": "J/K",
                                          "\\rho": "kg/m^3", "A": "m^2", "L": "m", "\\omega": "1/s", "c": "kg/m", "P": "s", "\\theta": "rad"}.items()}


def units(eq, env="equation"):
    doc = f"\\begin{{document}}\\begin{{{env}}}{eq}\\end{{{env}}}\\end{{document}}"
    return [(f.code, f.msg) for f in of_paper(doc, U, UNITS) if f.code != "symbol"]


def symbols(doc):
    return [f.msg.split(" never")[0].rsplit(" ", 1)[0] for f in of_paper("\\begin{document}" + doc + "\\end{document}", U, {}) if f.code == "symbol"]


class Formulas(unittest.TestCase):
    def test_formulas_that_fit(self):
        for eq in [r"F = m g", r"F = -b v", r"E = \frac{1}{2} m v^2 + m g x", r"E=1/2 m v^2", r"v_t = \sqrt{\frac{m g}{c}}", r"\frac{dv}{dt} = g - \frac{b}{m} v", r"\frac{d^2 x}{dt^2} = -\frac{k}{m} x", r"m\ddot{x} + b\dot{x} + kx = 0",
                   r"x(t) = x_0 + \int_0^t v(s)\,ds", r"x(t) = x_0 + \int_0^t v\,dt", r"v(t) = v_0 \exp\left(-\frac{b t}{m}\right)", r"v = v_0 e^{-bt/m}", r"dE = T dS - p\,dV", r"F = \tfrac12 \rho A v^2", r"P = 2\pi\sqrt{L/g}", r"\omega = \sqrt{k/m}",
                   r"x = L_0 \cos(\omega t + \phi)", r"g = 9.8\,\mathrm{m/s^2}", r"g \approx \SI{9.81}{m/s^2}", r"\frac{\partial \rho}{\partial t} + \nabla\cdot(\rho v) = 0", r"\bar{v} = \frac{1}{n}\sum_{i=1}^{n} v_i", r"v \propto m", r"m(g + v/t) = F",
                   r"v(t+\Delta t) = v(t) + g\Delta t", r"\begin{aligned} F &= m g \\ &= -b v \end{aligned}", r"E = mg x \quad \text{for } x > 0", r"\frac{d}{dt}\left(m v\right) = F", r"\sin^2(\omega t) + \cos^2 \omega t = 1", r"|v| < 3\,\text{m/s}",
                   r"\langle v^2 \rangle = 3 k_B T/m", r"mg/bv = 1", r"P(A|B) = 3", r"\left\{ v \right\}^2 = 2 g x", r"\ddot\theta = -\frac{g}{L}\sin\theta", r"a = b + c, \qquad v = \val{s}{3.2}\,\mathrm{m/s}", r"v \to 0", r"x^{12} = L^{10} x^2"]:
            if eq.startswith("P(A") or "nabla" in eq or eq.startswith("a = b"):
                self.assertNotIn("math", [c for c, _ in units(eq)], eq)
            else:
                self.assertEqual([], units(eq), eq)

    def test_formulas_that_do_not(self):
        for eq, msg in [(r"F = m v", "$F$ is in kg m/s^2, but $m v$ is in kg m/s"), (r"v = \sqrt{m g}", "$v$ is in m/s, but $\\sqrt{m g}$ is in kg^(1/2) m^(1/2)/s"), (r"v = v_0 e^{-bt}", "the exponent $-bt$ is in kg; it has to be a plain number"),
                        (r"F = b v + k", "$b v$ is in kg m/s^2 and $k$ is in kg/s^2, so they cannot be added"), (r"x = \cos(t)", "$\\cos$ needs a plain number, but $(t)$ is in s"), (r"\frac{dv}{dt} = b v", "$\\frac{dv}{dt}$ is in m/s^2, but $b v$ is in kg m/s^2"),
                        (r"g = 9.8\,\mathrm{m/s}", "$g$ is in m/s^2, but $9.8\\,\\mathrm{m/s}$ is in m/s"), (r"v = 3", "$v$ is in m/s, but $3$ is a plain number"), (r"\begin{aligned} F &= m g \\ &= b x \end{aligned}", "$m g$ is in kg m/s^2, but $b x$ is in kg m/s")]:
            self.assertEqual([("unit", msg)], units(eq), eq)
        self.assertEqual([("unit", "$x$ is in m, but $t$ is in s")], units(r"F &= m g & x &= t \\ E &= F x", "align"))
        self.assertEqual([], units(r"F &=& m g \\ x &=& v t", "eqnarray"))
        self.assertEqual(["math"], [c for c, _ in units(r"v = \begin{cases} 1 \end{cases}")])  # says that it did not look

    def test_random_formulas(self):
        """Products built to fit are accepted, and the same ones with one factor too many are not."""
        r = random.Random(3)
        names = [k for k in UNITS if k not in ("\\theta", "P")]
        for _ in range(1500):
            up, down = r.choices(names, k=r.randrange(1, 4)), r.choices(names, k=r.randrange(3))
            dims = {}
            for xs, s in ((up, 1), (down, -1)):
                for x in xs:
                    for k, v in UNITS[x].dims.items():
                        dims[k] = dims.get(k, 0) + s * v
            decl = {**UNITS, "Q": U.read(" ".join(f"{k}^{v}" for k, v in dims.items() if v) or "1")}
            a, b = " ".join(up), " ".join(down)
            right = r.choice([f"\\frac{{{a}}}{{{b}}}", f"{a} / ({b})", f"3 \\cdot \\left( {a} \\right) \\left( {b} \\right)^{{-1}}"]) if down else a
            say = lambda eq: [f.msg for f in of_paper(f"\\begin{{document}}\\[ {eq} \\]\\end{{document}}", U, decl) if f.code != "symbol"]
            self.assertEqual([], say(f"Q = {right} + 2 {right}"), (right, dims))
            extra = r.choice(names)
            self.assertEqual(1, len(say(f"Q = {extra} {right}")), (extra, right))

    def test_nothing_makes_it_fail(self):
        r = random.Random(8)
        bits = ["v", "x_i", "\\frac", "{", "}", "(", ")", "^", "_", "=", "+", "\\sum", "\\int", "d", "\\left", "|", "\\text", "\\sqrt", "[", "]", "3", ".5", "&", "\\\\", "\\sin", "'", "/", ",", "\\mathrm", "\\dot", "\\partial", "\\SI", "\\begin{aligned}", "\\val", "\\label", "\\operatorname", "\\quad", "\\lim"]
        for _ in range(6000):
            eq = " ".join(r.choice(bits) for _ in range(r.randrange(1, 12)))
            units(eq)
            symbols(f"Say $ {eq} $ now.")

    def test_a_brace_that_is_not_closed_yet(self):
        """A chapter that is a file of its own has no \\begin{document}, and once this never came to an end."""
        for eq in (r"x = \label{y", r"x = 2 \color{red + 3", r"x = \val{a", r"x = \val{a}{b", r"x = \cite{"):
            for text in (f"Text\n$${eq}$$\nmore\n", f"Text \\({eq}\\) more", f"\\begin{{document}}\n$${eq}$$\n\\end{{document}}"):
                of_paper(text, Units(), {"x": Units().read("m")})

    def test_what_a_function_is_applied_to_is_quoted_whole(self):
        said = of_paper("$$y = \\sin a t$$", Units(), {"a": Units().read("kg"), "t": Units().read("s")})
        self.assertIn("but $a t$ is in kg s", " ".join(f.msg for f in said))

    def test_symbols(self):
        eq = "\\begin{equation} F = -b v^2 + \\mu N_0 \\end{equation}"
        self.assertEqual(["$b$, $v$, $\\mu$ and $N_0$"], symbols(eq))
        self.assertEqual(["$\\mu$"], symbols(eq + " where $b$ is the drag, $v = |\\vec v|$ the speed and $N$ the load"))
        self.assertEqual([], symbols(eq + " where $b, v$ and $\\mu > 0$ and $N_{0}$ are given"))
        for fine in [r"\[ y = \sum_{i=1}^{n} x_i \] for $x_1, \dots, x_n$ and $n$", r"\[ f(x) = \int_0^1 g(s, x)\,ds \] with $g(s, x)$", r"\[ \omega^2 = \pi e^{2} \]", r"$0 < a < 1$ \[ A = a^2 \]", "% \\[ q = z \\]\n",
                     r"\[ \mathbf{y} = \mathbf{W} \mathbf{x} \] where $\mathbf{W}$ and $\mathbf{x}$ are", r"\begin{verbatim}\[ a = b \]\end{verbatim}", r"a \\[2pt] b"]:
            self.assertEqual([], symbols(fine), fine)

    def test_results_of_tests(self):
        say = lambda x: [f.msg for f in of_paper(f"\\begin{{document}}We saw ${x}$.\\end{{document}}", U, UNITS) if f.code == "unit"]
        for fine in ("t(38) = 2.10", "t(38) = -2.10", "F(2, 57) = 3.1", "p = .02", "p < 0.001", "t = 3\\,\\mathrm{s}"):
            self.assertEqual([], say(fine), fine)
        for bad in ("t = 3", "p = 20", "v = 0.5"):
            self.assertEqual(1, len(say(bad)), bad)

    def test_in_a_paper(self):
        doc = "\\documentclass{article}\n\\usepackage{ronri}\n\\begin{document}\nThe speed $v$ and the time $t$ give\n\\begin{equation}\n  x = v + t \\label{eq:way}\n\\end{equation}\n\\begin{logic}\n  unit $v$, $v_{0}$: m/s\n  unit $t$: s\n\\end{logic}\n\\end{document}\n"
        p = parse("/x/p.tex", doc)
        self.assertEqual({"v", "v_0", "t"}, set(p.symbols))
        d = next(d for d in check(p).diags if d.code == "unit")
        self.assertEqual(("warning", 6, ["eq:way"]), (d.level, d.line, d.nodes))
        self.assertIn("cannot be added", d.msg)
        self.assertEqual(["unit"], [d.code for d in parse("/x/p.tex", doc.replace(": s\n", ": qwerty\n")).diags])
        self.assertIn("$v$ was in m/s and is now in km", cautions("/x/p.tex", doc, doc.replace("$v$, $v_{0}$: m/s", "$v$: km")))
        ed = Editor("/x/p.tex", doc.replace("eq:way", "v"))
        ed.apply(dict(op="rename", id="v", name="eq:way"))
        self.assertIn("unit $v$, $v_{0}$: m/s", ed.text)


if __name__ == "__main__":
    unittest.main()

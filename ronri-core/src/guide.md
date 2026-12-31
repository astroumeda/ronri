# Ronri: a paper as a program

The paper is one ordinary LaTeX file that loads `ronri.sty`. Statements are objects with names, inferences are lines of logic between them, and a checker runs over both. The file is the only source.

## Statements

```latex
\begin{claim}[options]{C1}
Prose of the paper. It is typeset as normal text.
\end{claim}
```

| environment | what it is |
|---|---|
| `question` | what the paper asks |
| `given` | a known fact or definition |
| `assumption` | something taken for granted |
| `evidence` | an observation; say where it comes from with `source=fig:x`, `source=self` or `cite=key` |
| `claim` | inferred from something else |
| `hypothesis` | a possibility the paper examines, without asserting it |
| `rebuttal` | an objection the paper considers |
| `conclusion` | an answer to a question; needs `answers=Q1` |

If the class or the preamble of a paper has its own `claim`, `question` and so on, write `ronriclaim`, `ronriquestion` instead. Keep whichever form the paper uses.

Options: `strength=strict|empirical|conjecture` (the strength the text claims), `under={A1,A2}` (assumptions admitted openly), `answers`, `source`, `cite`, `negates=C2`, `concede` (a rebuttal accepted as a limitation), `short={...}` (summary for the map; otherwise the first sentence).

A figure, table or equation with a `\label` is an object too, under that label: `fig:recall`, `tab:means`, `eq:period`. So are labelled `theorem`, `lemma`, `proposition`, `corollary` (claims), `definition` and `axiom` (givens).

## Logic

```latex
\begin{logic}
  tab:means, fig:recall ->[A1] C1     % both together, assuming A1
  C1, eq:model => C2                  % follows strictly
  C1 ~> K2                            % conjecture
  lambda A1: C2 => C3                 % discharges A1: C3 says "if A1, then C2"
  ... -> C4                           % support still missing (an error until filled)
  C1 -x R1                            % C1 answers the rebuttal; R1 -x C1 attacks
  from std import controlled_experiment
  C5 = controlled_experiment(treated=E1, control=E2, no_confound=A2)
  tab:means -> C6 when tab:means["Control","Recall"] - tab:means["Deprived","Recall"] > 5
  assert mean(tab:means["Recall"]) > 10
\end{logic}
```

`=>` strict, `->` empirical, `~>` conjecture. Separate lines to the same target are independent routes; a comma means all are needed. The strength of a claim is the weakest link on its best route. Assumptions travel along; a conclusion must admit every assumption it depends on. A circle with no outside support is an error.

Table cells are read from the `tabular`: `tab["row","column"]`, `tab["column"]` for a whole column, with `min max sum mean abs len round`.

## Formulas

A premise or a target can be a formula:

| written as | meaning |
|---|---|
| `C1 and C2`, `C1 or C2`, `not C1` | as usual; `or` includes both |
| `C1 xor C2`, `C1 nor C2`, `C1 nand C2` | exactly one, neither, not both |
| `C1 <=> C2` (or `iff`) | they hold together or not at all |
| `one_of(H1, H2, H3)` | exactly one of them |
| `exclusive(H1, H2, H3)` | at most one of them |
| `equivalent(C1, C2, C3)` | all or none |

```latex
\begin{logic}
  exclusive(H1, H2)              % on a line of its own: declared for the whole paper
  C1 <=>[A1] C2                  % equivalent, assuming A1 (<-> empirical, <~> conjecture)
  A3 => one_of(H1, H2, H3)       % better than declaring it bare: A3 says why there is no other possibility
  E1 -> not H1
\end{logic}
```

What follows is worked out: by elimination (one of three is left), by exclusion, across an equivalence, by cases (`H1 or H2`, and each leads to K1), and by refutation (`H1, A2 => P1` and `not P1` give `not H1`, assuming A2). Refutation needs a strict arrow, since an empirical one has exceptions. That nothing supports a statement is no evidence for its negation. If two statements that exclude each other can both be derived, that is an error.

`\begin{hypothesis}{H1}` is a possibility the paper examines without asserting it. It needs no support, but the paper should say in the end whether it is supported, excluded or open.

## Functions and classes

```latex
\begin{logic}
  def significant(data, key, alpha: number = 0.05):     % returns a value, for when, assert, test and \val
    return data["p", key] < alpha

  def tested(data: program, key: text, fair: assumption "Were the groups alike?") -> claim:
    assert data["n"] >= 20, "Is the sample large enough?"
    if significant(data, key):                          % the result decides what follows
      data ->[fair] return
    elif data["p", key] < 0.1:
      data ~>[fair] return
    else:
      pass                                              % nothing follows
  C1 = tested(stats, "Recall", fair=A1)

  class Experiment:
    data: program
    fair: assumption "Were the groups alike?"
    assert data["n"] >= 20, "Is the sample large enough?"
    def effect(key):
      return data["difference", key]
    def lowers(key) -> claim:
      return = tested(data, key, fair)
  first = Experiment(stats, fair=A1)
  C2 = first.lowers("Recall")
  C2 -> K1 when first.effect("Recall") > 5
\end{logic}
```

- Parameters have a kind: `claim`, `evidence`, `assumption`, `program`, ..., `any`, a class, or a value (`number`, `text`, or nothing). A text after the kind is the question a referee would ask; it is shown until the argument is given.
- In a body, `return` stands for the statement argued for: `data -> return`, `data -> not return`, `return = other(...)`. A failed `assert` means that the argument does not apply.
- A `def` sees only its parameters, has to stand above its first use, and cannot call itself. `class Trial(Experiment):` inherits.
- `from "tools.ronri" import Experiment` takes them from another file. `std` has `significant`, `significance_test`, `interval_test`, `controlled_experiment` and others.
- Expressions also know `x if a else b`, `any(... for k in (...))`, `all(...)`, `sqrt log exp median std`.
- Do not write a `def` that turns "not significant" into `not return`: use an interval that excludes the effect.

## Programs

```latex
\begin{logic}
  code stats = run("recall.py", "--seed", 1, reads="recall.csv")
  code plot = run("plot.py", reads="recall.csv", makes="recall.pdf")
  assert tab:means == stats["means"]        % every number of the table, at the precision printed
  stats -> C1 when stats["p"] < 0.05
\end{logic}
```

`code` names a program next to the paper: Python, R, Julia, shell, JavaScript, Octave or Lean. It reports results by printing JSON or lines such as `p = 0.01`, or by writing the JSON or CSV file named in `out="results.csv"`. They are read as `stats["p"]`, `stats["means","Control","Recall"]`, and can be used in `when`, `assert`, `test` and `\val{stats["p"]}{0.01}`. Other options: `makes=` (files it writes, such as a figure), `timeout=` (seconds, 600 by default), `keep=true` (do not repeat while code and data are unchanged), `strength=strict` (for a proof checker). Programs run only when the author presses Run and has allowed the command.

## Units

Units work like types: seconds cannot be added to metres or compared with them. Seconds and milliseconds can; they are converted.

```latex
\begin{logic}
  unit stats["speed"], stats["low"]: m/s          % what a program reports
  unit stats["share"]: \%                         % % begins a comment, so write \% or percent; 1 means no unit
  unit words                                      % a unit of the paper's own
  unit session = 45 min
  tab:runs, stats -> C1 when tab:runs["A", "Distance"] / tab:runs["A", "Time"] > 5[km/h]
  assert to(stats["time"], "min") < 3
  def fast(v: number[m/s], limit: number[m/s] = 3):
    return v > limit
\end{logic}
```

- A table says its units in the head of a column or a row: `Time (ms)`, `Speed [m/s]`, `Time / s`. A letter that often means something else, as in `Participants (N)`, counts as a unit only if the label fits it. A program can say them too: `{"speed (m/s)": 7}`, read as `stats["speed"]`, or `"units": {"speed": "m/s"}` among its results. A `unit` line is needed only for what neither says; if it says something else than the head or the program, that is an error.
- `unit stats: m/s` holds for everything `stats` reports, `unit stats["speed"]: m/s` for everything below `speed`; the more exact line counts.
- `5[m/s]` is a number with its unit, `to(x, "min")` the same quantity in another one. A bare number is read in the unit of what it is compared with or added to. A value whose unit nobody gave is not checked; once a paper has `unit` lines, there is a warning where such a value meets one that has a unit.
- Units are written `m/s`, `kg m^2`, `J/(kg K)`, `m s^-1`, `\si{\metre\per\second}`. `°C` and `°F` do not start at zero: they can be compared and subtracted (the difference is in K), but not added or multiplied; use `to(t, "K")`.
- `\val{stats["time"]}{4.0}~min` compares in minutes, whatever unit the program used. Another kind of unit in the text is an error.
- Units are checked before any program has run.

The symbols of the typeset formulas can have units too:

```latex
  unit $v$, $v_0$: m/s
  unit $m$: kg
```

Then both sides of every formula, and all terms of a sum, have to be in the same unit, and what goes into `\exp` or `\sin` has to be a plain number. `$x_i$` and `$\hat{x}$` are measured like `$x$` unless they have a line of their own. A symbol without a unit is left open. Where LaTeX can be read in two ways, as `a/bc`, both are tried. A displayed formula that cannot be read (`cases`, matrices, macros of your own) is reported as not checked.

## Numbers and symbols in the text

These are checked without any markup, and reported as warnings:

- A test and its p value: `$t(38) = 2.10$, $p = .042$`, also F, chi-square, r and z. The p value is computed from the statistic, within what rounding allows. One-tailed and corrected values pass if the text says so.
- A confidence interval has to contain its estimate, and `18 of 24 (75\%)` has to be right.
- Every symbol of a displayed formula has to be explained somewhere in the text, as in "where `$b$` is the drag".

## A paper in several files

`\input{sections/methods}` on a line of its own opens that file as a part of the paper, if it lies in the folder of the paper. You then see one text, with two marks around each part:

```latex
\input{sections/methods} %%% from here: sections/methods.tex
...
%%% to here: sections/methods.tex
```

Keep both marks exactly as they are. They exist only here, not in the files. What stands between them is written to that file. To add a file, write a new `\input` line without marks and say in the summary what belongs in it.

## What makes a statement true

Each statement is true, false or undecided, and it is recorded on what grounds:

| grounds | written as |
|---|---|
| computed | `test={stats["p"] < 0.05}` |
| literature | `cite=key` |
| judged by a person | `judged=true` (or `false`, `unsure`), `by={Name}`, `why={...}`, `on=date` |
| derived | the arrows: it follows from statements that are true |
| assumed, given, observed | nothing else is written: it is taken as true, and shown as unchecked |

For a labelled figure, table or equation, which has no options, a line of logic says it: `basis eq:motion: cite=newton1687`.

A test outranks a judgement. A statement whose support is false becomes undecided, not false. A judgement without an argument carries no more than a conjecture. `seen=` is a mark of the wording that was judged; when the wording changes, the judgement lapses.

## Abstract and sections

`\states{K1}{sentence}` ties a sentence to a statement made elsewhere. Every sentence of the abstract should state something the body establishes, with wording no stronger than its strength; background goes in `\states{}{...}`. `\val{expression}{17.8}` ties a printed number to a table or a program.

The title can state something too: `\title{\states{K1}{Sleep loss lowers recall}}`. If what it states is only a conjecture, or a hypothesis left open, it has to say so (`may`, `suggests`, a question mark), or there is a warning. A title that only names the topic needs no `\states`.

No errors means that the form of the argument is in order, no more. The result therefore lists the title, the questions and the conclusions with their strength and who judged them, for a person to compare. "Judged by: nobody" and "tied to: nothing" are facts, not faults.

Sections are ordinary `\section`s. Questions belong in the introduction, conclusions in the discussion or conclusion, and a claim should come after what it relies on.

## Numbers that are tied to nothing

`\val{expression}{17.8}` ties a printed number to a result. Two other forms say what a number is instead: `\val{}{24}` is no computed result (a definition, a setting of the study), and `\val{cite=rasch2013}{12}` is taken from a source. They print only the number.

The app lists every number that has none of these, the abstract and the conclusion first. The list is no list of errors. Years, numbers of sections and figures, and exponents are left out by themselves. A result with the same value is offered as a candidate, never tied by itself: only the author knows whether it is the same thing. When a run gives other results than the one before, the app lists what changed and where it occurs, and warns about an untied number that equals the old value. Numbers in words, in pictures and inside macros of the paper's own are not found.

## The story

A paper can hold its own story: the whole in one sentence, then in five to seven that a reader should remember. It stands in the source, before the abstract, and is not printed. A paper has at most one, and needs none.

```latex
\begin{story}[one={\states{K1}{Sleep loss lowers recall.}}]
  \beat{Q1}{Does a night without sleep matter for memory?}
  \beat{C1, C2}{Recall fell, and attention did not.}
  \beat{not H2}{So tiredness alone does not explain it.}
  \beat[why={The answer comes before the limits.}]{K1}{Sleep loss impairs consolidation.}
  \aside{Methods}{Only how it was done.}
\end{story}
```

`\beat{names}{sentence}` is a sentence and the statements it tells; `not H2` ties it to the exclusion of a hypothesis. `\aside{what}{reason}` names a section, a question or a conclusion that the story can do without. If the class has its own `story`, write `ronristory`. These are warnings:

| what differs | what settles it |
|---|---|
| a sentence is tied to nothing | tie it, or `\beat[why={...}]{}{...}` |
| a question or a conclusion is missing from the story | tell it, or `\aside{K2}{reason}` |
| no sentence belongs to a section | tie one to a statement made there, or `\aside{Methods}{reason}`. Acknowledgements and references are left out by themselves |
| the story has another order than the text | change one of them, or give the sentence a `why=` |
| a sentence is worded more strongly than the statement it tells | weaken the wording |
| a statement it tells has become false, undecided or weaker | rewrite the sentence, or repair the argument |

What is settled with a reason stays listed with it. Ronri compares ties, order and strength, and nothing else. It cannot tell whether the story is a good one, or whether a sentence means what its statement says. "No difference was found" does not say that either.

`agreed={Name}, on=, seen=, held=` record that a person agreed to exactly these sentences. The app writes them. Without them, or once a sentence, a tie or an aside has changed, the story counts as a draft. Its sentences are listed by `ronri check` too.

## The map at four levels

The map can show the paper in one sentence (with its questions and conclusions), the story, the claims, or everything. What a level leaves out is merged: an arrow through hidden boxes has the strength and the assumptions that the full calculation gives, with everything else that is needed on the way. An error, an undecided statement or an unanswered rebuttal in a hidden box is counted on the box or arrow that contains it. A paper without a story has the other three levels.

## If something did not hold

An assumption, a ground, a hypothesis or a source can be set aside to see which conclusions would become undecided or weaker (**Set Aside** in the app, `ronri whatif paper.tex A1`). Nothing in the text changes. Set aside means undecided, not false. The answer follows the arrows as they are written: a comma means that both premises are needed, and separate lines are separate ways.

## What is not printed

A paper decides how much to explain. Detail can stay in the source, and in the argument, without being printed:

| written as | not printed |
|---|---|
| `\begin{claim}[hide]{C2}` | this statement |
| `\begin{claim}[hide={The proof is routine.}]{C2}` | this statement; the text stands in its place |
| `\begin{hidden}` ... `\end{hidden}` | everything between: paragraphs, equations, figures, proofs. `\begin{hidden}[text]` prints the text instead |
| `\hide{...}`, `\hide[text]{...}` | words within a sentence |

Hidden parts are checked like all others. `\usepackage[full]{ronri}`, or *Show hidden parts* in the app, prints them. The printed text must not refer to something hidden (an error). A hidden assumption, limitation or conclusion that matters to the printed argument is reported, unless `\states` or the text in its place mentions it.

## Rules for revising

- Return the whole file. Leave everything you were not asked to change exactly as it is, preamble included.
- Do not invent observations, numbers or references. If something is missing, write `... -> C1` or say so in the summary.
- Never write, change or keep alive a `judged=` in the name of a person: only that person can judge. Suggest it in the summary instead.
- Do not tie the title to a statement, or change what it is tied to, without saying so in the summary: what the paper is about is for the author to decide.
- The story belongs to the author. If a revision makes a sentence of it untrue, too strong or out of order, do not quietly adapt the story, and do not bend the text to fit it. Leave both, say in the summary where they differ, and ask which of the two should change. The same holds for its ties, `why=` and `\aside`: change them only if you were asked to, and say so.
- Never write, change or keep alive an `agreed=`. Only a person can agree to a story.
- Do not add `\val{}{...}` to make a number leave the list, and do not tie a number to a result only because the values are the same. Say in the summary which numbers you think belong to which results.
- You cannot run programs. Do not state what one would report; use the results you were given, and leave a changed test undecided.
- Do not loosen a `test`, `when` or `assert` to make an error disappear.
- Do not change or invent a unit to make an error disappear. If you do not know what a program reports in, say so in the summary.
- Do not hide an assumption, a limitation or an unfavourable result to make the argument look better. If you hide or show anything, say so in the summary.
- Keep names stable. If you rename an object, rename it everywhere.
- Fix a logical error in the argument, not by deleting the check. Weakening a claim is a fair fix; say so.
- The author is shown every conclusion that ends up weaker, or that assumes more than before. Say in the summary why that is right.

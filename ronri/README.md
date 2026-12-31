# Ronri

Write a LaTeX paper as a program. Statements are objects with names, inferences are lines of logic, programs supply the numbers, and **Run** executes them and checks the argument before it typesets the PDF.

The `.tex` file is the only source. It stays an ordinary LaTeX paper, and the markup does not change the typeset page. To compile it elsewhere, send `ronri.sty` along with it.

## Start

Open `dist/Ronri.app`, or use the command line:

```bash
python3 -m ronri studio papers      # the editor, in the browser
python3 -m ronri run papers/a.tex   # run its programs, check, then typeset
python3 -m ronri test papers/a.tex  # run its programs and check
python3 -m ronri check papers/a.tex # check only, with the results of the last run
python3 -m ronri watch papers/a.tex # run again on every change
python3 -m ronri numbers papers/a.tex # the numbers tied to nothing, and what the last run changed
python3 -m ronri whatif papers/a.tex A1 # which conclusions would fall without A1; without a name, each in turn
python3 -m ronri graph papers/a.tex  # the map as a web page, with its four levels
python3 -m ronri adopt old.tex      # find the argument of an ordinary paper; -o new.tex marks it
python3 -m ronri github papers/a.tex # let GitHub check it at every push
```

Python 3.9 or later, no packages. Typesetting needs a TeX distribution such as MacTeX. The app uses `pdflatex`, or `lualatex` when the text contains Japanese and the like; a first line `% !TEX program = xelatex` overrides this. To rebuild the app: `mac/build.sh`.

New to it? Follow the [tutorial](ronri/tutorial/index.html) (with pictures). The app opens it from its first page and from the Help menu.

## A paper

```latex
\usepackage{ronri}
...
\begin{abstract}
\states{K1}{Sleep loss impairs memory consolidation:}
\states{C1}{participants recalled \val{tab:recall["Control","Recall"] - tab:recall["Deprived","Recall"]}{6.6} fewer words.}
\end{abstract}

\section{Results}
\begin{table} ... \label{tab:recall} \end{table}
\begin{figure} ... \label{fig:recall} \end{figure}

\begin{claim}{C1}
Sleep loss lowered recall.
\end{claim}

\begin{logic}
  tab:recall, fig:recall ->[A1] C1 when tab:recall["Control","Recall"] > tab:recall["Deprived","Recall"]
  C1 ~> K1
\end{logic}

\section{Conclusion}
\begin{conclusion}[answers=Q1, strength=conjecture, under=A1]{K1}
Sleep loss impairs memory consolidation, as far as the groups were comparable.
\end{conclusion}
```

| in a program | in the paper |
|---|---|
| variables | `question` `given` `assumption` `evidence` `claim` `hypothesis` `rebuttal` `conclusion`, `code`, and every labelled figure, table, equation and theorem |
| expressions | `=>` strict, `->` empirical, `~>` conjecture, `-x` attacks |
| logic | `and or not xor nor nand <=>`, `one_of(...)`, `exclusive(...)`; elimination, refutation and cases are worked out |
| functions | `def` for a calculation or an argument whose result decides what follows; `lambda A1: C1 => C2` discharges an assumption |
| classes | an experiment with its data, assumptions, standards and methods; inheritance |
| conditions, assertions | `when tab:x["row","column"] > 5`, `assert mean(tab:x["column"]) > 10` |
| types | a conclusion answers a question; evidence has a source; seconds are not metres |
| compile errors | circular arguments, unsupported claims, open rebuttals, hidden assumptions, claims stronger than their support, numbers that differ from the table or the program, units that do not fit, statements that are false |
| structure | sections, checked for what belongs where; every sentence of the abstract is tied to a statement of the body |

The full notation is in [ronri/guide.md](ronri/guide.md). `examples/` has a paper that passes, with its data and programs, one broken on purpose, one with equations, one without any markup, and one that decides between two hypotheses, with units.

## Formulas, functions, classes

```latex
\begin{logic}
  A1 => one_of(H1, H2)                 % and or not xor nor nand <=> one_of exclusive equivalent
  H1, G1 =>[A2] P1                     % what the hypothesis H1 predicts

  class Falls:                         % data, assumptions and standards that belong together
    data: program
    still: assumption "Could a draught have changed the speed?"
    assert data["n"] >= 10, "Are there enough drops?"
    def exponent(value: number) -> claim:
      if data["low"] <= value <= data["high"]:
        data ~>[still] return          % agreement is only a hint
      else:
        data ->[still] not return      % disagreement excludes it

  flat = Falls(filters, still=A3)
  P1 = flat.exponent(1)
\end{logic}
```

If the interval excludes 1, then P1 is false, so H1 is refuted, so H2 is what remains, and the paper shows each step with the assumptions it needed. If new data moves the interval, the same lines lead elsewhere. `examples/fall.tex` is this paper in full.

An argument that is used twice can be a `def`; a calculation, too. They are checked where they are defined and where they are used: a wrong kind of argument, a missing one, a case nobody thought of.

## Units

```latex
\begin{logic}
  unit cones["fastest"]: m/s
  assert sqrt(1 - exp(-2 * 9.8[m/s^2] * 3[m] / cones["fastest"]**2)) > 0.99
\end{logic}
```

Quantities of different kinds cannot be added or compared, and what goes into `exp` has to be a plain number. Write `3[s]` for `3[m]` and the paper does not compile. Units of one kind are converted, in the text too: `\val{stats["time"]}{4.0}~min` fits a program that reports 240 s. Tables say their units in their heads, `Time (ms)`; for a program there is the `unit` line. This works before anything has been run. Where nobody gave a unit, nothing is checked.

## Formulas and statistics in the text

`unit $v$: m/s` gives a symbol of the typeset formulas its unit. From then on both sides of every formula have to agree, so `$F = m v$` is reported. Without any markup, Ronri also reports a symbol that the text never explains, a p value that does not follow from its test (`$t(38) = 2.10$, $p = .02$` should be .042), a confidence interval that misses its estimate, and a wrong percentage in `18 of 24 (70\%)`. These are warnings.

## Truth

Every statement is true, false or undecided, and the paper records on whose word:

| mark | grounds | in the source |
|---|---|---|
| ✓ computed | a program or a table decides it | `\begin{claim}[test={stats["p"] < 0.05}]{C1}` |
| ✓ cited | a source is named for it | `[cite=rasch2013]` |
| ✓ judged | a named person decided | `[judged=true, by={N. Umeda}, why={...}]` |
| ✓ derived | it follows from true statements by the arrows of the paper | `C1, G1 -> K1` |
| ○ assumed, given, observed | taken as true; nothing here has checked it | no option |
| ✗ | a test or a person says it is false | |
| ? | undecided, for example because the program has not been run | |

A conclusion lists everything it finally rests on, such as "computed by stats; cited: G1; assuming A2". If the support of a statement is false, the statement is undecided, not false. If a test and a person disagree, the test counts and the conflict is reported. A judgement is about the wording it was made on; when that changes, it lapses.

## Programs

```latex
\begin{logic}
  code stats = run("sleep.py", reads="sleep.csv")
  code plot = run("sleep_figure.py", reads="sleep.csv", makes="sleep-recall.pdf")
  assert tab:recall == stats
\end{logic}
```

A program needs no library. It prints JSON, or lines such as `p = 0.0004`, and the paper reads them as `stats["p"]`. It can also write a JSON or CSV file named with `out=`. Python, R, Julia, shell, JavaScript, Octave and Lean files can be run, and so can anything executable. Python uses a `.venv` beside the script or the paper if there is one.

**Run** executes every program, then checks that

- each `\val{stats["difference"]}{6.6}` prints what the program reported, to the digits shown;
- each table compared with `==` has the program's numbers in all its cells, and each figure in `makes=` was drawn by this run;
- every `test`, `when` and `assert` holds.

While you write, nothing is executed. The results of the last run are used as long as the script, its arguments and the files in `reads=` are unchanged; after that, whatever depends on them is undecided until the next run. Modules that the script imports are noticed only if they are listed in `reads=` too. If the same code and data give another result, that is reported as well.

A program can do anything you can do on your computer. So the first Run shows the commands and asks. The answer is kept outside the folder of the paper, for that paper and those commands only. Claude can propose a program but never run one.

## How much to explain

Detail can stay in the source without being printed. It remains part of the argument and is checked like everything else.

```latex
\begin{claim}[hide={The proof is in the supplement.}]{C2} ... \end{claim}   % one statement; the text stands in its place
\begin{hidden} ... \end{hidden}                                            % paragraphs, equations, figures, proofs
The list \hide{of 24 common nouns} was learned once.                       % a few words
```

In the editor, select something and press ⇧⌘H, or set *In paper* to *Hidden* for an object of the map. Turn on **Show hidden parts** above the PDF (or `ronri run --full`, or `\usepackage[full]{ronri}`) to typeset everything, for example as a supplement.

What is printed must stand on its own: a reference to something hidden is an error, and a hidden assumption, limitation or conclusion that matters to the printed argument is reported.

## The editor

The Mac app follows Apple's Human Interface Guidelines: a native toolbar, sidebar and menu bar, system colours and type, light and dark appearance. Every command is also in the menus. `python3 -m ronri studio` shows the same editor in a browser.

- **Sidebar** with the sections of the paper and the objects in each. Click one to go to its source.
- **Insert** (the plus button or the menu) adds an object after the selected one.
- **Source** with completion of names, labels, table names and citations, and errors on their lines. Many have a one-click repair.
- **Map** of the argument. Drag from one box to another to connect them; the `.tex` changes accordingly. Selecting an arrow shows how strength and assumptions are computed.
  Above it, choose how much it shows: the paper in one **Sentence**, its **Story**, its **Claims**, or **All**. The plus on a box opens only that box. What is left out is merged, not dropped, and trouble inside a box is counted on its edge.
- **Set Aside**, for an assumption, a ground or a source, shows on the map which conclusions would become undecided or weaker without it. The text stays as it is.
- **Numbers** lists the numbers that are tied to no result, the abstract first, and after a run what changed and where it occurs.
- **Programs** shows each program with its results; a click inserts a number into the text, tied to its source.
- **Problems** lists what is wrong or open, with repairs. **What the Paper Says** puts the title, the story, the questions and the conclusions side by side, with their strength and who judged them, for you to compare.
- **PDF** after Run (⌘R). Click the page to find the source; the place of the cursor is marked on the page.
- **Claude** proposes revisions, which you accept change by change. New numbers and citations are pointed out, since the checker cannot know whether they are true. So is every conclusion that would end up weaker, or assume more, than now.
- **Versions** to compare with or return to an earlier state, and to see what became of the conclusions since.

Papers are kept in `~/Ronri` unless you choose another folder.

## A paper you already have

Open it like any other. As long as nothing in it is marked, the map offers **Mark Up This Paper**. Ronri lists sentences that look like claims, assumptions, evidence and so on; Claude can read the paper for a better list, with the steps between them. You pick, and may change the kind of each. The sentences stay where they are. Before anything is changed, Ronri compares the text with and without the marks, word by word and paragraph by paragraph, and refuses if they differ. The state before is kept under **Versions**.

If the class of the paper has a `claim` of its own, the marks are called `ronriclaim` and so on.

## Several files, several authors

A paper split up with `\input{sections/methods}` opens as one text. A grey line shows where each file begins, and each part is saved to its own file. Files outside the folder of the paper stay closed.

If the paper is in a git repository, **Versions** lists its commits and compares any of them with now: did a co-author's change weaken a conclusion? Two versions that git could not merge are an error, with buttons to keep one or both.

**Add the Files** under **Versions** (or `ronri github paper.tex`) writes a workflow and Ronri itself, as one file, into `.github`. Once you commit and push them, GitHub checks the argument at every push and pull request, marks problems at their lines, and warns when a conclusion got weaker. Add `--strict` in the workflow to make that an error. Programs do not run there; their last results count if `.ronri/<paper>/code.json` is committed. Ronri itself never commits or pushes.

## The story

```latex
\begin{story}[one={\states{K1}{Sleep loss lowers recall.}}]
  \beat{Q1}{Does a night without sleep matter for memory?}
  \beat{C1, C2}{Recall fell, and attention did not.}
  \beat{K1}{Sleep loss impairs consolidation.}
  \aside{Methods}{Only how it was done.}
\end{story}
```

The paper in one sentence, then in five to seven. It is kept in the source and not printed. Ronri warns when a sentence is tied to nothing, when a question, a conclusion or a section is missing from the story, when story and text have another order, when a sentence says more than its statement, and when a statement it tells has fallen since. A reason settles such a difference; it stays listed.

Claude can draft one from the paper. It stays a draft until a person agrees to it, and becomes one again when a sentence changes. Ronri compares ties, order and strength. Whether it is a good story, or a sentence means what its statement says, it cannot tell.

## How strength is computed

The strength of a route is that of its weakest link. A statement takes its best route. Assumptions add up along the route until a `lambda` turns them into an explicit "if". A conclusion has to admit whatever is left.

## What a revision does to the argument

A revision can leave a paper without errors and its conclusion weaker. So a proposal, and a version you compare with, are also measured against each other: whatever could be argued before must still be argued, at least as strongly and with no further assumptions. (In the language of categories, the old paper has to map into the new one.) What does not carry over is listed, with the line where it begins:

- a conclusion that fell from empirical to conjecture, or rests on one more assumption or limitation;
- one that lost a second way to reach it, faces a rebuttal without an answer, or is gone;
- *Check yourself*: an assumption whose wording changed, or a result that needs another run.

`ronri compare old.tex new.tex` does the same in a terminal, and fails if anything is weaker. Statements are matched by wording, then by name, so new names alone change nothing. Whether a reworded conclusion still means the same is for you to judge.

## What it does not do

"No errors in form" is all it can say. It does not know whether the title says what the paper is about, whether an important topic is missing, or whether the paper asks too much. Before you open the paper, write down in one sentence what it says, and in a few lines what it has to contain. Then compare that with the result.

A title can be tied to what it states: `\title{\states{K1}{...}}`. There is a warning if that is only a conjecture and the title does not say so. A title tied to nothing is shown as such, without a warning.

It checks the form of the argument, not the world. Whether the data are real, a cited source says what it is cited for, a program computes the right thing, or a sentence says what its arrow claims is for you and your referees to judge. Arrows are your own claims about strength; the checker holds you to them.

That one statement excludes another, or that a list of hypotheses is complete, is your claim too: it reads the names, not the sentences. `def` cannot loop or call itself, so a check always ends.

Formulas typeset in LaTeX say how they look, not what they mean. So a symbol that has no unit, or a formula with macros of your own, is not checked, and an ambiguous one gets the benefit of the doubt. A wrong unit in the head of a table is believed.

Statistics are recomputed only where test, degrees of freedom and p value stand together in the usual form. Whether it was the right test is not checked.

Macros of your own are not expanded in the logic.

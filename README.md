# Ronri

**Ronri checks a LaTeX paper the way a compiler checks a program: do the numbers in the text match the tables and the analysis, and does each conclusion rest on what the paper actually shows?**

You name the claims, the evidence and the assumptions in your `.tex` file and say what supports what. Ronri then reports, for example:

- a number in the text that differs from the table or from the output of your script
- a conclusion that is stated more strongly than its support allows
- an assumption that the conclusion needs but does not mention
- a claim that nothing supports, a circular argument, an objection left without an answer
- a revision, by a co-author or an AI, that made a conclusion weaker

**[Try it in your browser](https://astroumeda.github.io/ronri/try/)**, or see the [website](https://astroumeda.github.io/ronri/) ([日本語](https://astroumeda.github.io/ronri/ja/)).

The paper stays an ordinary LaTeX paper, and the marks do not change the typeset page. The check uses no AI and sends nothing anywhere. Only if you ask Claude for a revision from the editor is the paper sent, as a whole.

<img src="ronri/ronri/tutorial/25-fall.jpg" width="800" alt="The editor: the parts of the paper on the left, its LaTeX source in the middle, the map of its argument on the right">

## Try it

You need Python 3.9 or later, and nothing else for checking. To make the PDF as well, you need a TeX distribution such as MacTeX or TeX Live.

```bash
git clone https://github.com/astroumeda/ronri.git
cd ronri
pip install ./ronri
ronri check ronri/examples/sleep-broken.tex
```

This example is broken on purpose. Two of the eight errors it reports:

```
error[value]: the text says 12.1, but tab:recall["Deprived","Recall"] is 11.2
error[overclaim]: K1 is declared strict, but the argument only reaches conjecture
```

Then open the editor, with the examples in it:

```bash
ronri studio ronri/examples
```

## Your own paper

**Without any marks**, `ronri check paper.tex` already finds some slips, such as a p value that does not follow from its test:

```
warning[statistics]: t(38) = 1.32 gives p = .195, but the text says p = .32
```

It also reports that the paper has no question and no conclusion. That only means that none is marked yet.

**With a few marks**, it checks your numbers. Add `\usepackage{ronri}`, put `ronri.sty` (in `ronri/ronri/latex`) next to the paper, and tie a number to the table with the label `tab:recall`:

```latex
The control group recalled \val{tab:recall["Control","Recall"]}{17.8} words.
```

**With the argument marked**, it checks what follows from what:

```latex
\begin{claim}{C1}
Sleep loss lowered recall.
\end{claim}

\begin{logic}
  tab:recall ->[A1] C1     % the table supports C1, if assumption A1 holds
  C1 ~> K1                 % C1 only suggests the conclusion K1
\end{logic}
```

`ronri adopt paper.tex` proposes the marks for a paper you already have.

## What it cannot tell you

Ronri checks the form of an argument, not whether it is true. Whether the data are sound, a cited paper says what you cite it for, or an arrow is justified remains for you and your referees to judge.

Tables are read from `tabular`, `tabularx`, `tabulary` and `longtable`, but not yet from the `deluxetable` of AASTeX. Numbers can still be tied to the output of a script.

## More

- [Everything it does](ronri/README.md), and the [full notation](ronri/ronri/guide.md)
- The [tutorial](https://astroumeda.github.io/ronri/tutorial/) with pictures, and an [earlier one in Japanese](https://astroumeda.github.io/ronri/tutorial/ja/), without the chapters 13 to 15

| Folder | |
|---|---|
| [`ronri`](ronri) | the version in Python, which is the reference, with its editor and app for the Mac |
| [`ronri-core`](ronri-core) | the same in Rust, also for the browser |
| [`ronri-app`](ronri-app) | the app for the Mac and Windows |

There is no app to download yet; [ronri-app](ronri-app/README.md) says how to build it. GitHub builds and tests the one for Windows at every push, but no person has used it on a PC yet.

## Licence

[MIT](LICENSE). The apps also contain packages of others, under their own licences.

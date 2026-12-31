'use strict';
/* The page holds one truth: S.text, the LaTeX source. The map, the outline and the findings come from the server as S.v. */
const KIND = {question: 'Question', given: 'Given', assume: 'Assumption', evidence: 'Evidence', figure: 'Figure', table: 'Table', equation: 'Equation', code: 'Program', claim: 'Claim', hypothesis: 'Hypothesis', rebuttal: 'Rebuttal', conclusion: 'Conclusion'};
Object.defineProperty(KIND, 'formula', {value: 'Formula'}); // drawn on the map, but not something to insert
const HINT = {question: 'what the paper asks', given: 'a known fact or definition', assume: 'taken for granted', evidence: 'an observation', figure: 'a labelled figure, used as evidence', table: 'a labelled table; its cells can be computed with', equation: 'a labelled equation, given or derived', code: 'a program; Run executes it and its results are evidence', claim: 'inferred from something else', hypothesis: 'a possibility the paper examines, without asserting it', rebuttal: 'an objection you consider', conclusion: 'an answer to a question'};
const OWN = ['question', 'given', 'assume', 'evidence', 'claim', 'hypothesis', 'rebuttal', 'conclusion'], ENVS = {question: 'question', given: 'given', assume: 'assumption', evidence: 'evidence', claim: 'claim', hypothesis: 'hypothesis', rebuttal: 'rebuttal', conclusion: 'conclusion'};
const POWER = {3: 'strict', 2: 'empirical', 1: 'conjecture'}, OPS = {'=>': 3, '->': 2, '~>': 1};
/* on whose word a statement counts as true */
const BASIS = {computed: 'computed', literature: 'cited', judged: 'judged', derived: 'derived', imported: 'imported', assumed: 'assumed', given: 'given', reported: 'observed'}, TAKEN = ['assumed', 'given', 'reported'];
const RAN = {fresh: 'up to date', failed: 'failed', changed: 'changed since the last run', never: 'not run yet', missing: 'file missing', unknown: 'cannot be run'};
const $ = s => document.querySelector(s), hash = new URLSearchParams(location.hash.slice(1));
const token = hash.get('t') || sessionStorage.ronri || '';
if (hash.get('t')) sessionStorage.ronri = token;
/* what this computer remembers about how the person likes to look at things */
function kept(key, now) { try { if (now !== undefined) localStorage['ronri-' + key] = now; return localStorage['ronri-' + key]; } catch { } }
const S = {name: '', text: '', hash: '', v: null, sel: null, tab: 'map', undo: [], redo: [], cam: {x: 0, y: 0, k: 1}, ask: '', useFocus: true, seen: new Set(), request: null, job: null, cmp: null, adopt: null, suggestion: undefined, telling: null, told: undefined, wait: 0, run: null, running: false, draft: false, pics: {}, files: 0, page: 1, scope: 'all', related: kept('related') !== 'off', level: +(kept('level') || 4), open: new Set(), fold: null};

/* the Mac app draws the toolbar, the sidebar and the menus itself: the page tells it what they show, and it calls act() */
const MAC = window.webkit?.messageHandlers?.ronri; if (MAC) document.documentElement.classList.add('native');
/* in a browser the checker is part of the page, the papers are in its storage, and nothing can be run or typeset */
const WEB = window.ronri; if (WEB) HINT.code = 'a program; its results are evidence. It runs in the app for the Mac';
/* the app for the Mac and Windows whose inside is Rust: it answers what the server answers otherwise */
const DESK = window.desk;
const KEYS = /Mac|iP/.test(navigator.platform) ? ['⌘', '⇧⌘'] : ['Ctrl+', 'Ctrl+Shift+'];

/* ---- helpers ---- */
function h(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on')) e[k] = v; else if (k === 'c') e.style.setProperty('--c', `var(--${v})`); else if (k === 'value' || k === 'checked') e[k] = v; else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...kids.flat(9).filter(x => x !== null && x !== undefined && x !== false));
  return e;
}
const NS = 'http://www.w3.org/2000/svg';
function s(tag, props = {}, ...kids) { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(props)) if (k.startsWith('on')) e[k] = v; else if (v !== undefined) e.setAttribute(k, v); e.append(...kids.flat(9).filter(Boolean)); return e; }
async function api(path, body = {}) {
  if (WEB || DESK) return (WEB || DESK).call(path, body);
  let r;
  try { r = await fetch('/api/' + path, {method: 'POST', headers: {'Content-Type': 'application/json', 'X-Ronri-Token': token}, body: JSON.stringify(body)}); }
  catch { throw new Error('The app has stopped. Reopen it'); }
  const out = await r.json();
  if (!r.ok) throw new Error(out.error || 'That did not work');
  return out;
}
let toastTimer;
function toast(text) { $('#toast').textContent = text; clearTimeout(toastTimer); toastTimer = setTimeout(() => $('#toast').textContent = '', 4200); }
const guard = fn => async (...a) => { try { return await fn(...a); } catch (e) { toast(e.message); } };
const title = x => x[0].toUpperCase() + x.slice(1), node = id => S.v.nodes[id], sentence = t => Object.keys(S.v.nodes).some(id => t.startsWith(id)) || /^[\p{L}\d]+[:_\[(]/u.test(t) ? t : title(t), shorten = (t, n = 20) => t.length > n ? t.slice(0, n).trimEnd() + '…' : t, count = (n, w) => `${n} ${w}${n === 1 ? '' : 's'}`;

/* ---- shapes ---- */
function outline(kind, w, H) {
  if (kind === 'question' || kind === 'formula') { const r = Math.min(H / 2, 24); return `M${r},0H${w - r}A${r},${r} 0 0 1 ${w},${r}V${H - r}A${r},${r} 0 0 1 ${w - r},${H}H${r}A${r},${r} 0 0 1 0,${H - r}V${r}A${r},${r} 0 0 1 ${r},0Z`; }
  const q = w / 208, a = 12 * q;
  if (kind === 'assume') return `M${a},0H${w}L${w - a},${H}H0Z`;
  if (kind === 'evidence') return `M0,0H${w - a * 1.3}L${w},${a * 1.3}V${H}H0Z`;
  if (kind === 'rebuttal') return `M${a},0H${w - a}L${w},${H / 2}L${w - a},${H}H${a}L0,${H / 2}Z`;
  if (kind === 'hypothesis') { const c = w > 60 ? Math.min(a, H / 3) : 4.5; return `M${c},0H${w - c}L${w},${c}V${H - c}L${w - c},${H}H${c}L0,${H - c}V${c}Z`; }
  if (kind === 'code') return `M0,0H${w}V${H}H0L${7 * Math.max(q, .6)},${H / 2}Z`;
  const r = kind === 'claim' ? 10 * Math.max(q, .3) : 0;
  return r ? `M${r},0H${w - r}Q${w},0 ${w},${r}V${H - r}Q${w},${H} ${w - r},${H}H${r}Q0,${H} 0,${H - r}V${r}Q0,0 ${r},0Z` : `M0,0H${w}V${H}H0Z`;
}
function inner(kind, w, H) {
  const g = w > 60 ? 4 : 2.6;
  if (kind === 'conclusion') return `M${g},${g}H${w - g}V${H - g}H${g}Z`;
  if (kind === 'given') return `M0,${H - g}H${w}`;
  if (kind === 'evidence') { const a = w > 60 ? 15.6 : 5; return `M${w - a},0V${a}H${w}`; }
  if (kind === 'table') return w > 60 ? `M0,5H${w}M5,0V${H}` : `M0,4.5H${w}M7,0V${H}`;
  if (kind === 'equation') return w > 60 ? `M5,0V${H}M${w - 5},0V${H}` : 'M6,4.5H14M6,8.5H14';
  if (kind === 'code') return w > 60 ? `M${w - 5},0V${H}` : 'M8,4L11,6.5L8,9M12,9.5H16';
  if (kind === 'figure') return w > 60 ? `M5,5H${w - 5}V${H - 5}H5Z` : 'M2,11L7,5L11,9L14,6L18,11';
  return '';
}
function glyph(kind) {
  const k = {evidence: 'M0,0H15L20,5V13H0Z', assume: 'M4,0H20L16,13H0Z', rebuttal: 'M4,0H16L20,6.5L16,13H4L0,6.5Z'}[kind] || outline(kind, 20, 13);
  const g = s('svg', {width: 20, height: 13, 'aria-hidden': 'true'}, s('path', {class: 'glyph', d: k}), s('path', {class: 'glyph', d: inner(kind, 20, 13)}));
  g.style.setProperty('--c', `var(--${kind})`); g.style.flex = 'none'; return g;
}
function meter(n, hole) {
  if (hole) return h('span', {class: 'meter hole', title: 'support still missing'}, 'incomplete');
  return h('span', {class: 'meter', title: 'strength: ' + POWER[n], 'aria-label': POWER[n]}, [1, 2, 3].map(i => h('i', {class: i <= n && 'f'})));
}
const ICON = {close: 'M4.5,4.5L13.5,13.5M13.5,4.5L4.5,13.5', paths: 'M9,3V7.5M9,7.5L4.5,13M9,7.5L13.5,13M7.5,3H10.5M3,14.5H6M12,14.5H15', sidebar: 'M2.5,3.5H15.5V14.5H2.5zM7,3.5V14.5', back: 'M11,3.5L5.5,9L11,14.5', plus: 'M9,3V15M3,9H15', minus: 'M3,9H15', play: 'M5.5,3.8V14.2L14,9z', stop: 'M5,5H13V13H5z', undo: 'M6,3.5L3,6.5L6,9.5M3,6.5H11A4,4 0 0 1 11,14.5H7', redo: 'M12,3.5L15,6.5L12,9.5M15,6.5H7A4,4 0 0 0 7,14.5H11', help: 'M6.5,6.8A2.6,2.6 0 1 1 9.6,9.3Q9,9.6 9,10.8M9,13.6V13.7', fit: 'M3,6.5V3H6.5M11.5,3H15V6.5M15,11.5V15H11.5M6.5,15H3V11.5', doc: 'M4.5,2H10.5L14,5.5V16H4.5zM10.5,2V5.5H14M7,9H11.5M7,12H11.5', next: 'M7,4.5L11.5,9L7,13.5', trash: 'M3.5,5H14.5M7,5V3H11V5M5,5L5.7,15H12.3L13,5M7.6,7.5V12.5M10.4,7.5V12.5', down: 'M9,3V11.5M5.5,8L9,11.5L12.5,8M3.5,15H14.5', book: 'M9,4.5Q6,2.8 2.5,3.5V14Q6,13.3 9,15Q12,13.3 15.5,14V3.5Q12,2.8 9,4.5zM9,4.5V15', error: 'M9,2A7,7 0 1 0 9.01,2zM9,5.3V9.8M9,12.4V12.5', warning: 'M9,2.5L16.3,15H1.7zM9,7V10.6M9,12.7V12.8', done: 'M9,2A7,7 0 1 0 9.01,2zM5.8,9.3L8,11.5L12.3,6.8', check: 'M3.5,9.5L7.3,13.3L14.5,5', code: 'M2.5,3.5H15.5V14.5H2.5zM5.5,7L8,9L5.5,11M9.5,11.5H12.5', clock: 'M9,2A7,7 0 1 0 9.01,2zM9,5V9.3L12,11'};
const icon = (k, size = 16) => s('svg', {width: size, height: size, viewBox: '0 0 18 18', class: 'symbol' + (k === 'play' || k === 'stop' ? ' solid' : ''), 'aria-hidden': 'true', style: size > 30 ? 'stroke-width:1' : undefined}, s('path', {d: ICON[k]}));
const empty = (k, title, text, ...acts) => h('div', {class: 'empty'}, icon(k, 52), h('h2', {}, title), [text].flat().map(x => h('p', {}, x)), acts.filter(Boolean).length ? h('div', {class: 'row'}, acts) : null);
const plain = text => text.split(/(\$[^$]+\$)/).map((p, i) => i % 2 ? math(p.slice(1, -1))?.textContent ?? p.slice(1, -1) : p).join('');
/* a question that has to be answered first */
function sheet(title, body, acts, cancelled) {
  const box = h('dialog', {'aria-label': title}), close = () => { box.close(); box.remove(); };
  box.append(h('h2', {}, title), ...body.flat().filter(Boolean), h('div', {class: 'row'}, h('button', {onclick: () => { close(); cancelled?.(); }}, 'Cancel'), acts.map(([name, fn, main]) => h('button', {class: main ? 'primary' : null, onclick: async () => { if (await fn() !== false) close(); }}, name))));
  box.oncancel = () => { box.remove(); cancelled?.(); }; document.body.append(box); box.showModal(); return box;
}
const tok = (a, off, click) => h(click ? 'button' : 'span', {class: `tok${a[0] === '¬' ? ' neg' : ''}${off ? ' off' : ''}`, title: S.v.meaning[a] || (node(a) || {}).text || a, onclick: click}, a);

function truth(t, words = true) {
  if (!t) return null; const taken = t.value === 'true' && TAKEN.includes(t.basis);
  return h('span', {class: `truth ${taken ? 'taken' : t.value}`, title: t.text}, h('i', {}, taken ? '○' : {true: '✓', false: '✗', unknown: '?'}[t.value]), words ? t.value === 'unknown' ? 'undecided' : t.value === 'false' ? 'false' : BASIS[t.basis] : null);
}

/* ---- mathematics: common LaTeX as MathML; anything unknown is shown as typed ---- */
const SYM = {alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', epsilon: 'ϵ', varepsilon: 'ε', zeta: 'ζ', eta: 'η', theta: 'θ', iota: 'ι', kappa: 'κ', lambda: 'λ', mu: 'μ', nu: 'ν', xi: 'ξ', pi: 'π', rho: 'ρ', sigma: 'σ', tau: 'τ', phi: 'ϕ', varphi: 'φ', chi: 'χ', psi: 'ψ', omega: 'ω', Gamma: 'Γ', Delta: 'Δ', Theta: 'Θ', Lambda: 'Λ', Xi: 'Ξ', Pi: 'Π', Sigma: 'Σ', Phi: 'Φ', Psi: 'Ψ', Omega: 'Ω', ell: 'ℓ', hbar: 'ℏ', infty: '∞', partial: '∂', nabla: '∇', odot: '⊙', oplus: '⊕'};
const OPR = {times: '×', cdot: '⋅', pm: '±', mp: '∓', leq: '≤', le: '≤', geq: '≥', ge: '≥', neq: '≠', ne: '≠', approx: '≈', simeq: '≃', sim: '∼', equiv: '≡', propto: '∝', ll: '≪', gg: '≫', to: '→', rightarrow: '→', Rightarrow: '⇒', in: '∈', notin: '∉', subset: '⊂', subseteq: '⊆', cup: '∪', cap: '∩', forall: '∀', exists: '∃', neg: '¬', land: '∧', lor: '∨', sum: '∑', prod: '∏', int: '∫', ldots: '…', cdots: '⋯', langle: '⟨', rangle: '⟩', '{': '{', '}': '}', '|': '‖', circ: '∘', prime: '′', mid: '∣'};
const FN = ['sin', 'cos', 'tan', 'log', 'ln', 'exp', 'min', 'max', 'lim', 'det', 'arg'], ACC = {dot: '˙', ddot: '¨', hat: '^', bar: '¯', vec: '→', tilde: '~', overline: '¯'};
const ML = 'http://www.w3.org/1998/Math/MathML';
function m(tag, ...kids) { const e = document.createElementNS(ML, tag); if (tag === 'mo' && /^[()[\]|{}]$/.test(kids[0])) e.setAttribute('stretchy', 'false'); e.append(...kids); return e; }
function math(src) {
  const t = src.match(/\\[a-zA-Z]+|\\.|\d+(?:\.\d+)?|\s+|[^\s]/gu)?.filter(x => x.trim()) || []; let i = 0;
  const arg = () => { if (i >= t.length) throw 0; if (t[i] === '{') { i++; const r = row('}'); return r; } return atom(); };
  function row(end) { const out = []; while (i < t.length && t[i] !== end) out.push(scripts(atom())); if (end) { if (t[i] !== end) throw 0; i++; } return m('mrow', ...out); }
  function scripts(base) { let sub, sup; while (t[i] === '_' || t[i] === '^') t[i++] === '_' ? sub = arg() : sup = arg(); return sub && sup ? m('msubsup', base, sub, sup) : sub ? m('msub', base, sub) : sup ? m('msup', base, sup) : base; }
  function atom() {
    const x = t[i++];
    if (x === '{') return row('}'); if (x === '}' || x === '&') throw 0;
    if (x[0] === '\\') {
      const n = x.slice(1);
      if (n === 'frac' || n === 'dfrac' || n === 'tfrac') { const a = arg(); return m('mfrac', a, arg()); }
      if (n === 'sqrt') return m('msqrt', arg());
      if (ACC[n]) { const a = m('mover', arg(), m('mo', ACC[n])); a.setAttribute('accent', 'true'); return a; }
      if (['mathrm', 'text', 'mathbf', 'mathit', 'rm'].includes(n)) { if (t[i] !== '{') throw 0; i++; let w = ''; while (t[i] !== '}') { if (i >= t.length) throw 0; w += t[i++]; } i++; return m('mtext', w); }
      if (n === 'left' || n === 'right' || n === 'big' || n === 'Big') { const d = t[i++]; return m('mo', d === '.' ? '' : OPR[d?.slice(1)] || d); }
      if ([',', ';', ' ', '!', 'quad'].includes(n)) { const sp = m('mspace'); sp.setAttribute('width', n === 'quad' ? '1em' : '.2em'); return sp; }
      if (SYM[n]) return m('mi', SYM[n]); if (OPR[n]) return m('mo', OPR[n]); if (FN.includes(n)) return m('mi', n);
      throw 0;
    }
    return /^\d/.test(x) ? m('mn', x) : /^\p{L}$/u.test(x) ? m('mi', x) : m('mo', x === '-' ? '−' : x);
  }
  try { return m('math', row()); } catch { return null; }
}
const rich = text => text.split(/(\$[^$]+\$)/).map((p, i) => i % 2 ? math(p.slice(1, -1)) || p : p);


/* ---- changes ---- */
let queue = Promise.resolve(), timer, typed = 0;
function remember(typing) { const now = Date.now(); if (!(typing && now - typed < 900 && S.undo.length)) { S.undo.push([S.text, code.last ?? 0]); if (S.undo.length > 400) S.undo.shift(); } typed = typing ? now : 0; S.redo = []; }
/* typing in the source */
function changed(text) { if (text === S.text) return; remember(true); shift(S.text, text); S.text = text; S.fresh = false; clearTimeout(timer); timer = setTimeout(look, 260); bar(); }
const look = () => queue = queue.then(guard(async () => { clearTimeout(timer); if (S.fresh || !S.name) return; const text = S.text, v = await api('analyze', {name: S.name, text}); if (text !== S.text) return; S.v = v; S.fresh = true; settle(); store(); }));
/* edits made on the map */
function commit(...ops) { return queue = queue.then(guard(async () => { const text = S.text, v = await api('op', {name: S.name, text, ops}); if (text !== S.text) throw new Error('The source changed in the meantime. Try again'); take(v); if (v.focus && v.nodes[v.focus]) select({node: v.focus}, 'map'); return v; })); }
function take(v, {history = true, save = true, caret} = {}) {
  if (v.text !== S.text) { if (history) remember(); shift(S.text, v.text); }
  clearTimeout(timer); S.text = v.text; S.v = v; S.fresh = true; code.set(v.text, caret); settle(); if (save) store();
}
/* keep the selection valid and redraw */
function settle() {
  const v = S.v;
  if (S.sel?.node && !v.nodes[S.sel.node]) S.sel = null;
  if (S.aside && S.aside.v !== v) { const {what, got} = S.aside; S.aside = null; if (got.source || v.nodes[what]) setTimeout(() => S.v === v && api('aside', {name: S.name, text: S.text, what}).then(x => { if (S.v === v) { S.aside = {what, got: x, v}; map(); } }, () => { })); }
  if (S.sel?.rule !== undefined) { const k = v.rules.findIndex(r => r.target === S.sel.target && !r.silent && (r.premises.join() === S.sel.key || r.line === S.sel.line)); S.sel = k < 0 ? null : {...ruleSel(k), from: S.sel.from}; }
  if (S.sel?.attack && !v.attacks.some(a => a.src === S.sel.attack.src && a.dst === S.sel.attack.dst)) S.sel = null;
  draw();
}
/* the lines of two texts, and how many of them are the same at the start and at the end */
function ends(old, now) {
  const a = old.split('\n'), b = now.split('\n'); let i = 0, j = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++; while (j < a.length - i && j < b.length - i && a[a.length - 1 - j] === b[b.length - 1 - j]) j++;
  return [a, b, i, j];
}
/* where a line of one text is in the other */
function lineIn(old, now, line) { if (old === now) return line; const [a, b, i, j] = ends(old, now); return line <= i ? line : line > a.length - j ? line + b.length - a.length : Math.max(1, Math.min(line, b.length - j)); }
/* findings of the last run move along with the lines they belong to */
function shift(old, now) {
  if (!S.run?.diags) return; const [a, b, i, j] = ends(old, now);
  S.run.diags = S.run.diags.filter(d => !(d.line > i && d.line <= a.length - j && a.length - j - i > 0 && d.line)).map(d => d.line > a.length - j ? {...d, line: d.line + b.length - a.length} : d);
}
let chain = Promise.resolve();
const store = force => chain = chain.then(async () => {
  S.wait++;
  try { const text = S.text, name = S.name; if (!name) return; const r = await api('save', {name, text, base: force ? 'force' : S.hash}); S.hash = r.hash; S.saved = text; $('#notice').replaceChildren(); if (r.opened) await unfold(name, text); }
  catch (e) { e.message === 'conflict' ? conflict() : toast('Not saved: ' + e.message); }
  finally { S.wait--; }
});
/* an \input was written whose file exists: its text is part of the paper from now on */
async function unfold(name, text) { const v = await api('open', {name}); if (name !== S.name || S.text !== text) return; const at = code.last ?? 0, had = new Set(S.v.files.map(x => x[0])), more = [...new Set(v.files.map(x => x[0]))].filter(x => x && !had.has(x)); S.hash = v.hash; S.saved = v.text; take(v, {save: false, caret: Math.min(at, v.text.length)}); if (more.length) toast(`Opened ${more.join(', ')}`); }
/* the line of a paper in several files, as it is on disk */
const spot = line => { const x = S.v.files?.find(([f, a, b]) => a <= line && line <= b); return x ? `Line ${line - x[1] + x[3]}${x[0] ? ` of ${x[0]}` : ''}` : `Line ${line}`; };
function conflict() {
  $('#notice').replaceChildren(h('span', {}, 'This file was also changed outside the app, so saving is paused.'),
    h('button', {onclick: guard(async () => { const v = await api('open', {name: S.name}); S.hash = v.hash; take(v, {save: false}); $('#notice').replaceChildren(); })}, 'Load Outside Changes'),
    h('button', {onclick: () => store(true)}, 'Overwrite'));
}
async function travel(from, to) { if (!from.length) return; const [text, at] = from.pop(); to.push([S.text, code.last ?? 0]); typed = 0; const v = await api('analyze', {name: S.name, text}); take(v, {history: false, caret: Math.min(at, text.length)}); code.show(); }
const undo = () => queue = queue.then(guard(() => travel(S.undo, S.redo))), redo = () => queue = queue.then(guard(() => travel(S.redo, S.undo)));
async function poll() {
  if (S.name && !S.wait && !document.hidden) try {
    const name = S.name, before = S.hash, p = await api('poll', {name});
    if (name !== S.name || S.wait) return;
    if (p.hash !== before && S.hash === before && S.saved === S.text && !$('#notice').childElementCount) { const v = await api('open', {name}); if (S.saved === S.text) { S.hash = v.hash; S.saved = v.text; take(v, {save: false}); toast('Loaded changes made outside the app'); } }
    const fresh = p.proposals.filter(x => !S.seen.has(x)), news = JSON.stringify(p.request) !== JSON.stringify(S.request) || p.proposals.length !== S.seen.size || fresh.length;
    S.seen = new Set(p.proposals); S.request = p.request;
    if (fresh.length) toast('A proposal arrived. Review it under Claude');
    if (p.suggestion !== (S.suggestion || '')) { const had = S.suggestion; S.suggestion = p.suggestion; if (p.suggestion) { if (S.adopt) { S.adopt = {}; panel(true); toast('Claude has read the paper'); } else if (had !== undefined && S.v.bare) toast('Claude has read the paper. Open Mark Up This Paper to pick'); } }
    if (p.draft !== (S.told || '')) { const had = S.told; S.told = p.draft; if (p.draft) { if (S.telling) { S.telling = {}; panel(true); toast('A draft of the story arrived'); } else if (had !== undefined) toast('A draft of the story arrived. Open it under Problems, What the Paper Says'); } }
    if (S.fresh && !S.running && S.v.programs.length && JSON.stringify(p.code) !== JSON.stringify(Object.fromEntries(S.v.programs.map(x => [x.id, x.status])))) { S.fresh = false; look(); }
    if (news) { tabs(); if (S.tab === 'claude') panel(); }
  } catch { }
}
setInterval(poll, 2000);

/* ---- running ---- */
const run = guard(async (how = {}) => {
  if (WEB) return look(); if (S.running || !S.name) return; S.running = true; bar(); status();
  try {
    await look(); const name = S.name, text = S.text, going = setInterval(async () => { try { S.now = await api('progress', {name}); status(); bar(); } catch { } }, 500);
    let r; try { r = await api('run', {name, text, draft: S.draft, full: S.full && S.v.hides.length > 0, ...how}); } finally { clearInterval(going); S.now = null; }
    if (name !== S.name) return;
    if (r.stage === 'permission') { S.running = false; bar(); return permit(r.programs); }
    if (r.view) { S.pics = {}; if (S.text === text) { S.v = r.view; S.fresh = true; settle(); } else { S.fresh = false; look(); } }
    if (r.stage === 'stopped') return toast('Stopped');
    if (r.stage === 'logic') { S.tab = 'check'; toast(`Not typeset: ${count(r.errors, 'error')} in the argument`); }
    else { S.run = {...r, text, shots: {}, id: (S.run?.id || 0) + 1}; S.tab = r.pages.length && r.ok ? 'pdf' : r.pages.length ? S.tab === 'pdf' ? 'pdf' : 'check' : 'check'; toast(r.ok ? `Typeset in ${r.seconds} s` : 'LaTeX reported errors'); }
  } finally { S.running = false; if (S.name) draw(); }
});
/* programs run only after the person has seen the commands and agreed */
function permit(list) {
  const go = how => () => { run(how); };
  const box = sheet(`This paper wants to run ${list.length > 1 ? 'programs' : 'a program'} on your computer.`, [h('p', {}, 'Programs can read and change your files. Allow them only if you wrote them or trust where they came from.'), h('div', {class: 'log'}, list.map(p => `${p.id}:  ${p.command}`).join('\n')),
    h('p', {class: 'sub'}, 'This counts for this paper and exactly these commands, even after you edit the scripts. A new or changed command asks again.')],
    [['Run Without Them', go({programs: 'skip'})], ['Allow and Run', go({programs: 'allow', commands: list.map(p => p.command)}), true]]);
  document.activeElement?.blur(); box.tabIndex = -1; box.focus();
}
const finds = () => [...S.v.diags, ...(S.run?.diags || [])];

/* ---- selection: one for the source, the map, the outline and the PDF ---- */
const ruleSel = k => { const r = S.v.rules[k]; return {rule: k, target: r.target, key: r.premises.join(), line: r.line}; };
const same = (a, b) => a === b || a && b && a.node === b.node && a.rule === b.rule && a.attack?.src === b.attack?.src && a.attack?.dst === b.attack?.dst;
const lineOf = sel => !sel ? 0 : sel.node ? node(sel.node).line : sel.attack ? sel.attack.line : S.v.rules[sel.rule].line;
function select(sel, from = 'map') {
  if (sel) sel = {...sel, from}; const moved = !same(S.sel, sel) || S.sel?.from !== from; S.sel = sel; if (!moved) return;
  map(); inspector(); band(); side(); status(); controls();
  if (sel?.node && S.tab === 'map') reveal(sel.node);
  if (sel && from !== 'code' && lineOf(sel)) code.go(lineOf(sel));
  if (sel) point();
}
/* parts that stay in the source but are not printed */
const veil = (t = 'not printed in the paper') => { const e = s('svg', {width: 15, height: 12, viewBox: '0 0 15 12', class: 'veil'}, s('title', {}, t), s('path', {d: 'M1,6Q7.5,-1.5 14,6Q7.5,13.5 1,6zM3,11.5L12,.5'})); return e; };
function hideHere() {
  const {selectionStart: a, selectionEnd: b} = code.area, t = S.text, sel = S.sel?.node && node(S.sel.node);
  if (a === b || document.activeElement !== code.area) { if (!sel || sel.start < 0 || sel.kind === 'code') return toast('Select a passage of the source, or an object'); return commit({op: 'hide', id: sel.id, on: !sel.hidden}); }
  const part = t.slice(a, b), core = part.trim(), whole = core.match(/^\\begin\{hidden\}(?:\[[^\]]*\])?\n?([\s\S]*?)\n?\\end\{hidden\}$/), word = core.match(/^\\hide(?:\[[^\]]*\])?\{([\s\S]*)\}$/);
  if (whole || word) return code.replace(a + part.indexOf(core), a + part.indexOf(core) + core.length, (whole || word)[1]);
  let depth = 0; for (const x of core.matchAll(/\\[\s\S]|[{}]/g)) { depth += x[0] === '{' ? 1 : x[0] === '}' ? -1 : 0; if (depth < 0) break; }
  if (depth || (core.match(/\\begin\s*\{/g) || []).length !== (core.match(/\\end\s*\{/g) || []).length) return toast('Select a whole passage: something is opened or closed only outside of it');
  if (!/\n|\\begin/.test(core)) return code.replace(a, b, `\\hide{${part}}`);
  const from = t.lastIndexOf('\n', a - 1) + 1, end = t.indexOf('\n', t[b - 1] === '\n' ? b - 1 : b), to = end < 0 ? t.length : end;
  if (t.slice(from, a).trim() || t.slice(b, to).trim()) return toast('Select whole lines, or words within one line');
  code.replace(from, to, `\\begin{hidden}\n${t.slice(from, to)}\n\\end{hidden}`);
}
function veiled() { const t = S.text, out = new Set(); let at = 0; t.split('\n').forEach((x, i) => { const a = at + x.length - x.trimStart().length, b = at + x.trimEnd().length; if (b > a && S.v.hides.some(([p, q]) => p <= a && b <= q)) out.add(i + 1); at += x.length + 1; }); return out; }
function band() { const s = S.sel; if (!s) return code.highlight(0, -1); const n = s.node && node(s.node), a = lineOf(s); code.highlight(a || 0, n && n.start >= 0 ? a + S.text.slice(n.start, n.end).split('\n').length - 1 : a || -1); }
/* the caret moved: what is it in? */
function caret(pos) {
  if (!S.v || !S.fresh) return status(); const line = code.line(pos), at = Object.values(S.v.nodes).filter(n => n.start >= 0 && n.start <= pos && pos <= n.end).sort((a, b) => (a.end - a.start) - (b.end - b.start))[0];
  const k = S.v.rules.findIndex(r => r.line === line && !r.silent && !r.fixed), a = S.v.attacks.find(a => a.line === line), said = S.v.states.find(x => x.id && x.start <= pos && pos <= x.end && node(x.id));
  select(k >= 0 ? ruleSel(k) : a ? {attack: a} : said ? {node: said.id} : at ? {node: at.id} : null, 'code'); status(); point();
}
/* the paths through what is selected: up to all it rests on, and down to all that rests on it */
function family(sel, scope = 'all') {
  if (!sel) return null;
  const nodes = new Set(), edges = new Set(), from = e => e.a ? [e.a] : e.all, all = chart().edges, own = sel.node ? [] : all.filter(e => sel.attack ? e.cls === 'attack' && e.a === sel.attack.src && e.b === sel.attack.dst : e.rule === sel.rule), base = sel.node ? [sel.node] : sel.attack ? [sel.attack.src] : S.v.rules[sel.rule].premises, end = [sel.node || (sel.attack ? sel.attack.dst : sel.target)];
  if (!holders([...base, ...end]).length) return null;
  const walk = (start, up) => { const todo = [...start], seen = new Set(start); start.forEach(x => nodes.add(x)); while (todo.length) { const c = todo.pop(); for (const e of all) { if (up ? e.b !== c : !from(e).includes(c)) continue; edges.add(e); for (const g of up ? from(e) : [e.b]) { nodes.add(g); if (!seen.has(g)) { seen.add(g); todo.push(g); } } } } };
  own.forEach(e => { edges.add(e); [...from(e), e.b].forEach(x => nodes.add(x)); });
  if (scope !== 'down') walk(holders(base), true);
  if (scope !== 'up') walk(holders(end), false);
  return {nodes, edges};
}

/* ---- the source ---- */
const code = new CodeEditor($('#editor'), {
  change: changed, cursor: caret, undo: again => again ? redo() : undo(),
  gutter(line, ev) {
    const list = finds().filter(d => d.line === line); if (!list.length) return code.go(line, {focus: true});
    menu(ev.clientX + 8, ev.clientY + 8, list.flatMap(d => [h('p', {}, sentence(d.msg)), d.notes.map(x => h('p', {}, sentence(x))), d.fixes.map(f => h('button', {onclick: () => { closeMenu(); commit(...f.ops); }}, f.label))]).flat());
  },
  drop: guard(async files => { for (const f of files) await addPicture(f); })
});
code.words = (before, logic) => {
  const ids = ks => Object.values(S.v.nodes).filter(n => ks ? ks.includes(n.kind) : n.kind !== 'formula').map(n => ({text: n.id, hint: shorten(n.text, 46), icon: glyph(n.kind)})), hit = (word, list) => ({word, list: word ? list.filter(x => x.text.toLowerCase().includes(word.toLowerCase())).sort((a, b) => b.text.toLowerCase().startsWith(word.toLowerCase()) - a.text.toLowerCase().startsWith(word.toLowerCase())) : list}); let m;
  if ((m = before.match(/([\p{L}_][\p{L}\p{N}_:.\-]*)\[[^\[\]\n]*$/u)) && S.v.programs.some(p => p.id === m[1])) return hit(m[0], S.v.programs.find(p => p.id === m[1]).values.map(x => ({text: x.expr, hint: x.unit ? `${x.value} ${x.unit}` : x.value})));
  if (logic) {
    const line = before.split('\n').pop(); if (/[#%]/.test(line)) return null; m = line.match(/[\p{L}\p{N}_:.\-]*$/u)[0]; if (!m || /^\d/.test(m) || /-[>x]?$/.test(m)) return null;
    return hit(m, [...ids(), ...S.v.patterns.map(p => ({text: p.name, hint: p.params.map(q => q.name).join(', '), insert: `${p.name}(${p.params.map(q => q.name + '=').join(', ')})`})), ...S.v.functions.map(f => ({text: f.name, hint: `a value of ${f.params.join(', ')}`, insert: `${f.name}(\u0000)`})), ...S.v.classes.map(c => ({text: c.name, hint: `a class with ${c.params.join(', ')}`, insert: `${c.name}(${c.params.map(q => q + '=').join(', ')})`})), ...S.v.objects.flatMap(o => o.fields.map(text => ({text, hint: `field of a ${o.kind}`}))),
      ...[['exclusive', 'at most one of them holds', 'exclusive(\u0000)'], ['one_of', 'exactly one of them holds', 'one_of(\u0000)'], ['equivalent', 'they hold together or not at all', 'equivalent(\u0000)'], ['def', 'an argument or a calculation to use again', 'def \u0000(data, key):'], ['class', 'data, assumptions and standards that belong together', 'class \u0000:'], ['unit', 'what a value is measured in', 'unit \u0000: '], ['to', 'the same quantity in another unit', 'to(\u0000, "")']].map(([text, hint, insert]) => ({text, hint, insert})), ...['lambda', 'from std import', 'assert', 'when', 'mean', 'abs', 'not', 'xor', 'nor', 'nand'].map(text => ({text})), {text: 'code', hint: 'a program whose results the paper uses', insert: 'code \u0000 = run("")'}, {text: 'basis', hint: 'what makes a figure, table or equation true', insert: 'basis \u0000: cite='}]);
  }
  if (/(^|[^\\])%[^\n]*$/.test(before)) return null;
  if ((m = before.match(/\\(?:[cC]|auto|name|eq|page)?ref\{(?:[^{}]*,)?\s*([^{},]*)$/))) return hit(m[1], ids(['figure', 'table', 'equation', 'claim', 'given']).filter(x => /[:\-]/.test(x.text) || node(x.text).start >= 0 && !OWN.includes(ENVS[node(x.text).kind])));
  if ((m = before.match(/\\cite\w*(?:\[[^\]]*\])*\{(?:[^{}]*,)?\s*([^{},]*)$/))) return hit(m[1], Object.entries(S.v.bib).map(([text, hint]) => ({text, hint: shorten(hint, 60)})));
  if ((m = before.match(/\\states\{([^{}]*)$/)) || (m = before.match(/\\beat(?:\[[^\]\n]*\])?\{(?:[^{}]*,)?\s*(?:not\s+)?([^{},]*)$/))) return hit(m[1], ids());
  if ((m = before.match(/\\aside\{([^{}]*)$/))) return hit(m[1], [...S.v.outline.filter(x => x.level <= 1).map(x => ({text: x.title, hint: 'section'})), ...ids(['question', 'conclusion'])]);
  if ((m = before.match(/\\val\{[^{}]*?([\p{L}\p{N}_:.\-]*)$/u))) return m[1] ? hit(m[1], ids(['table', 'code'])) : null;
  if ((m = before.match(/\\begin\{\w+\}\[(?:[^\[\]]|\[[^\]]*\])*?([\p{L}\p{N}_:.\-]*)$/u))) return m[1] || /[=[{,]$/.test(before) ? hit(m[1], /[={][^\]]*$/.test(before.slice(before.lastIndexOf('['))) && !/,\s*\w*$/.test(before.replace(/\{[^}]*$/, '')) ? ids() : ['answers=', 'under={', 'source=', 'cite=', 'strength=strict', 'strength=empirical', 'strength=conjecture', 'concede', 'negates=', 'test={', 'hide', 'hide={', 'judged=true', 'judged=false', 'by={', 'why={'].map(text => ({text}))) : null;
  if ((m = before.match(/\\begin\{(\w*)$/))) return hit(m[1], [...OWN.map(k => { const id = nextId(k); return {text: ENVS[k], hint: HINT[k], icon: glyph(k), closes: true, insert: `${ENVS[k]}}${k === 'conclusion' ? `[answers=${Object.values(S.v.nodes).find(n => n.kind === 'question')?.id || 'Q1'}]` : ''}{${id}}\n\u0000\n\\end{${ENVS[k]}}`}; }), {text: 'logic', hint: 'the inferences', closes: true, insert: 'logic}\n  \u0000\n\\end{logic}'}, {text: 'hidden', hint: 'kept here, but not printed', closes: true, insert: 'hidden}\n\u0000\n\\end{hidden}'}, {text: 'story', hint: 'the paper in five to seven sentences, not printed', closes: true, insert: 'story}\n  \\beat{\u0000}{}\n\\end{story}'}, ...['abstract', 'equation', 'align', 'figure', 'table', 'itemize', 'enumerate'].map(text => ({text, closes: true, insert: `${text}}\n\u0000\n\\end{${text}}`}))]);
  if ((m = before.match(/\\(\w{2,})$/))) return hit(m[1], [['states', 'express a statement made elsewhere', 'states{\u0000}{}'], ['val', 'a number checked against a table or a program', 'val{\u0000}{}'], ['hide', 'kept here, but not printed', 'hide{\u0000}'], ['beat', 'a sentence of the story, and what it tells', 'beat{\u0000}{}'], ['aside', 'what the story can do without, and why', 'aside{\u0000}{}'], ['begin', '', 'begin{\u0000}'], ['section', '', 'section{\u0000}'], ['ref', '', 'ref{\u0000}'], ['cite', '', 'cite{\u0000}']].filter(x => x[0].startsWith(m[1]) && x[0] !== m[1]).map(([text, hint, insert]) => ({text, hint, insert})));
  return null;
};
const nextId = kind => { const p = {question: 'Q', given: 'G', assume: 'A', evidence: 'E', claim: 'C', hypothesis: 'H', rebuttal: 'R', conclusion: 'K', figure: 'fig:', table: 'tab:', equation: 'eq:', code: 'run'}[kind]; let k = 1; while (S.v.nodes[p + k]) k++; return p + k; };
async function addPicture(f) {
  const data = await new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result.split(',')[1]); r.onerror = no; r.readAsDataURL(f); });
  const got = await api('add_file', {name: S.name, file: f.name, data}); let id = 'fig:' + got.file.replace(/\.\w+$/, '').replace(/[^\p{L}\p{N}_\-]/gu, '-').replace(/-+$/, ''); while (node(id)) id += '-2';
  await commit({op: 'add_node', kind: 'figure', after: S.sel?.node, id, file: got.file.replace(/\.\w+$/, '')});
}
function status() {
  const box = $('#status'); if (!S.v) return; const s = S.sel, line = s && s.from !== 'code' ? lineOf(s) : code.line(), d = finds().find(x => x.line === line), n = s?.node && node(s.node);
  box.replaceChildren(h('span', {}, line ? spot(line) : ''), n ? h('span', {}, `${n.id} · ${KIND[n.kind].toLowerCase()}${n.grade && n.kind !== 'assume' ? ' · ' + (n.grade.hole ? 'support missing' : POWER[n.grade.strength] + (n.grade.assumptions.length ? ', assuming ' + n.grade.assumptions.join(', ') : '')) : ''}`) : '', n && truth(n.truth) || '', h('span', {class: d ? (d.level === 'error' ? 'bad' : 'warn') : ''}, d ? sentence(d.msg) : ''), h('span', {class: 'grow'}), h('span', {}, S.running ? S.now?.running ? `Running ${S.now.running}, ${S.now.seconds} s` : 'Running…' : S.fresh ? '' : 'Checking…'));
}

/* ---- outline: sections, and what each of them holds ---- */
const MARK = t => !t ? '' : t.value === 'true' && TAKEN.includes(t.basis) ? 'taken' : t.value;
function tree() {
  const v = S.v, bad = new Set(v.diags.filter(d => d.level === 'error').flatMap(d => d.nodes)), at = Object.values(v.nodes).filter(n => n.start >= 0), out = [];
  const obj = n => ({key: 'n ' + n.id, id: n.id, kind: n.kind, text: n.text, plain: plain(n.text), hidden: !!n.hidden, bad: bad.has(n.id), on: S.sel?.node === n.id, truth: n.kind === 'rebuttal' && n.truth?.value === 'unknown' ? null : n.truth, go: () => { select({node: n.id}, 'outline'); code.go(n.line, {focus: true, pos: n.inner[0]}); }});
  if (v.abstract) {
    const said = new Set(v.states.filter(x => x.abstract && x.id).map(x => x.id)), left = v.loose.length + Object.values(v.nodes).filter(n => n.kind === 'conclusion' && !said.has(n.id)).length;
    out.push({key: 'abstract', title: 'Abstract', level: 1, note: left ? `${left} loose` : '', hint: left ? 'Sentences or conclusions that are not tied together' : 'Every sentence is tied to the body', go: () => code.go(v.abstract, {focus: true}),
      items: [...said].filter(node).map(id => { const x = v.states.find(x => x.abstract && x.id === id); return {key: 'a ' + id, id, kind: node(id).kind, text: 'stated', plain: 'stated', hint: x.text, go: () => code.go(x.line, {focus: true})}; })});
  }
  const top = at.filter(n => n.section === null); if (top.length) out.push({key: 'top', title: 'Before the First Section', level: 1, go: () => code.go(1, {focus: true}), items: top.map(obj)});
  v.outline.forEach((x, i) => out.push({key: `s ${x.number} ${x.title}`, title: `${x.number ? x.number + '  ' : ''}${x.title}`, level: x.level, hint: x.role ? `Read as: ${x.role}` : '', go: () => code.go(x.line, {focus: true}), items: at.filter(n => n.section === i).map(obj)}));
  return out;
}
function side() {
  S.tree = tree(); if (MAC) return tell();
  $('#outline').replaceChildren(...S.tree.flatMap(x => [h('button', {class: 'sec' + (x.level > 1 ? ' sub' + Math.min(2, x.level - 1) : ''), title: x.hint, onclick: x.go}, x.title, x.note && h('span', {class: 'mark bad'}, x.note)),
    ...x.items.map(n => h('button', {class: `obj${n.hidden ? ' veiled' : ''}${n.bad ? ' bad' : ''}${n.on ? ' on' : ''}`, c: n.kind, title: n.hint || n.plain, onclick: n.go}, glyph(n.kind), h('b', {}, n.id), h('span', {}, n.text.includes('$') ? rich(n.text) : shorten(n.text, 40)), n.hidden && veil(), n.truth && h('span', {class: 'mark'}, truth(n.truth, false))))]));
}

/* ---- map ---- */
const VIA = {source: 'read off this figure, table or program', test: 'a test decides whether it is true', makes: 'the program draws this figure', matches: 'the numbers of this table are compared with the program', judged: 'a person judged it',
  declared: 'declared in a line of its own', gate: 'by the meaning of the formula', part: 'by the meaning of the formula', elimination: 'all other possibilities are excluded', exclusion: 'the two cannot both hold', equivalence: 'the two hold together or not at all', refutation: 'what it predicts did not happen', cases: 'it follows in every one of the cases'};
function map() {
  if (S.tab !== 'map') return;
  const plainPaper = S.v.bare && S.text.trim() !== '', card = $('#bare'); if (card.hidden === plainPaper) { card.hidden = !plainPaper; card.replaceChildren(plainPaper ? h('div', {class: 'card'}, h('h2', {}, 'An Ordinary LaTeX Paper'), h('p', {}, 'Nothing in it says yet what is claimed and on what grounds. Mark its own sentences as claims, assumptions and evidence, and the argument appears here. Its words stay as they are.'), h('div', {class: 'row'}, h('button', {class: 'primary', onclick: markUp}, 'Mark Up This Paper…'))) : ''); }
  levels(); if (stale()) return refold();
  const v = S.v, m = chart(), fate = S.aside?.got?.nodes, near = fate ? touched(fate) : S.related ? family(S.sel, S.scope) : null, bad = new Set(v.diags.filter(d => d.level === 'error').flatMap(d => d.nodes));
  const svg = $('#edges'); svg.setAttribute('width', m.width); svg.setAttribute('height', m.height);
  const mark = (id, color) => s('marker', {id, viewBox: '0 0 10 10', refX: 9, refY: 5, markerWidth: 11, markerHeight: 11, markerUnits: 'userSpaceOnUse', orient: 'auto'}, s('path', {d: 'M0,0L10,5L0,10z', fill: `var(--${color})`}));
  const stop = s('marker', {id: 'm-attack', viewBox: '0 0 10 14', refX: 8, refY: 7, markerWidth: 10, markerHeight: 14, markerUnits: 'userSpaceOnUse', orient: 'auto'}, s('path', {d: 'M8,0V14', stroke: 'var(--rebuttal)', 'stroke-width': 3.5}));
  svg.replaceChildren(s('defs', {}, mark('m-edge', 'edge'), mark('m-bad', 'bad'), mark('m-on', 'accent'), mark('m-answers', 'question'), stop));
  const top = [], place = {}, held = new Set(S.sel?.node ? holders([S.sel.node]) : []);
  m.edges.forEach(e => {
    const joined = e.merged === undefined ? null : m.merged[e.merged], tie = joined ? `m${e.merged} ${e.b}` : e.rule;
    const on = S.sel && (e.rule !== undefined && e.rule === S.sel.rule || S.sel.attack && e.cls === 'attack' && e.a === S.sel.attack.src && e.b === S.sel.attack.dst);
    const dim = near && !near.edges.has(e);
    const end = e.cls === 'attack' ? 'm-attack' : on ? 'm-on' : e.bad ? 'm-bad' : e.cls === 'answers' ? 'm-answers' : 'm-edge';
    const pick = ev => { ev.stopPropagation(); joined ? through(ev, joined) : e.cls === 'member' && m.level < 3 ? null : e.rule !== undefined ? select(ruleSel(e.rule)) : e.cls === 'attack' ? select({attack: {src: e.a, dst: e.b, line: e.line}}) : select({node: e.a}); };
    const line = s('path', {class: `edge ${e.cls}${e.bad ? ' bad' : ''}${e.broken ? ' broken' : ''}${on ? ' on' : ''}`, d: e.d, 'marker-end': e.arrow ? `url(#${end})` : undefined});
    svg.append(s('g', {class: dim ? 'dim' : ''}, line, e.cls === 'strict' && s('path', {class: 'core', d: e.d}), s('path', {class: 'hit', d: e.d, onclick: pick})));
    if (joined?.marks.length && !place['!' + tie]) { place['!' + tie] = 1; const mid = line.getPointAtLength(line.getTotalLength() * .5); top.push(s('g', {class: `op warnop${dim ? ' dim' : ''}`, transform: `translate(${mid.x},${mid.y})`, onclick: pick}, s('circle', {r: 9}), s('text', {}, String(joined.marks.length)), s('title', {}, joined.marks.map(x => x.text).join('; ')))); }
    if (tie !== undefined && !place[tie]) {
      const r = joined || v.rules[e.rule], lam = r.discharge.length ? 'λ ' + r.discharge.join(', ') : '', label = [['declared', 'gate', 'part'].includes(r.via) ? '' : r.via, lam, r.when && r.via !== 'test' && 'when …'].filter(Boolean).join('  ');
      const joint = m.edges.find(x => x.b === e.b && x.dot && (joined ? x.merged === e.merged : x.rule === e.rule));
      if (joint || label) {
        place[tie] = 1; const L = line.getTotalLength(), mid = joint ? {x: joint.dot[0], y: joint.dot[1] - 4} : line.getPointAtLength(L / 2), wide = label ? [...label].reduce((a, c) => a + (c > '\u2e80' ? 12 : 7), 16) : 0;
        top.push(s('g', {class: `op${on ? ' on' : ''}${near && !m.edges.some(x => x.b === e.b && (joined ? x.merged === e.merged : x.rule === e.rule) && near.edges.has(x)) ? ' dim' : ''}`, transform: `translate(${mid.x},${mid.y})`, onclick: pick},
          label ? s('rect', {x: -wide / 2, y: -11, width: wide, height: 22, rx: r.via ? 3 : 11}) : s('circle', {r: 10}),
          s('text', {class: lam && !r.via ? 'lam' : undefined}, label || '∧'), s('title', {}, [VIA[r.via] || r.via && `argument pattern ${r.via}`, lam && `discharges ${r.discharge.join(', ')}`, r.when && `holds when ${r.when}`, !label && 'all premises are needed together'].filter(Boolean).join('; '))));
      }
    }
  });
  svg.append(...top, s('path', {id: 'wire'}));
  $('#nodes').replaceChildren(...Object.values(m.boxes).map(b => {
    const n = v.nodes[b.id]; if (!n) return sentenceBox(b, near, fate, held);
    const g = n.grade, cls = ['node', n.kind, g && !g.hole && !['assume'].includes(n.kind) && 's' + g.strength, g?.hole && 'hole', bad.has(n.id) && 'bad', held.has(n.id) && 'on', near && !near.nodes.has(n.id) && 'dim', n.hidden && 'veiled', n.status, fate?.[n.id] && 'fate-' + fate[n.id]].filter(Boolean).join(' ');
    const art = s('svg', {width: b.w, height: b.h}, s('path', {class: 'shape', d: outline(n.kind, b.w, b.h)}), s('path', {class: 'inner', d: inner(n.kind, b.w, b.h)}));
    const e = h('div', {class: cls, 'data-id': n.id, tabindex: 0, role: 'button', c: n.kind, title: n.kind === 'formula' ? n.text : undefined, 'aria-label': `${KIND[n.kind]} ${n.id} ${n.text}`, onclick: ev => { ev.stopPropagation(); select({node: n.id}); }, ondblclick: () => n.start >= 0 && code.go(n.line, {focus: true, pos: n.inner[0]}), onkeydown: ev => { if (ev.key === 'Enter') select({node: n.id}); }},
      art, h('b', {}, h('span', {class: 'name'}, n.id), n.hidden && veil(), fate?.[n.id] || n.kind === 'rebuttal' && n.truth?.value === 'unknown' ? null : truth(n.truth), fate?.[n.id] ? h('span', {class: 'fate'}, FATE[fate[n.id]]) : n.status ? h('span', {}, {open: 'unanswered', refuted: 'answered', conceded: 'limitation', excluded: 'excluded', undecided: 'open'}[n.status]) : g && n.kind !== 'assume' ? meter(g.strength, g.hole) : n.truth ? null : h('span', {}, KIND[n.kind].toLowerCase())),
      n.kind === 'formula' ? null : h('p', {title: n.text, class: n.text.includes('$') && 'eq'}, rich(n.text)), m.level === 4 && n.kind === 'figure' && n.attrs.image ? picture(n.attrs.image[0]) : null, ['claim', 'conclusion', 'hypothesis'].includes(n.kind) && g?.assumptions.length ? h('div', {class: 'tokens'}, g.assumptions.map(a => tok(a))) : null,
      n.kind === 'question' ? null : h('div', {class: 'port', title: 'drag to another box to connect', onpointerdown: ev => wire(ev, n.id)}), b.outside && h('small', {class: 'apart'}, 'not in the story'), more(b));
    put(e, b); return e;
  }));
  relatedBar(fate ? null : near); asideBar();
}
/* ---- how much the map shows: one sentence, the story, the claims, everything ---- */
const LEVELS = [[1, 'Sentence', 'The paper in one sentence, its questions and its conclusions'], [2, 'Story', 'The sentences of the story, in order'], [3, 'Claims', 'Claims, hypotheses, rebuttals and conclusions. What they rest on is inside them'], [4, 'All', 'Everything']];
const hasStory = () => !!S.v.story?.beats.length, level = () => S.level === 2 && !hasStory() ? 3 : S.level;
const stale = () => level() < 4 && !(S.fold?.v === S.v && S.fold.level === level() && S.fold.open === [...S.open].join());
/* what is drawn at present: boxes, arrows, and where to find what is hidden */
function chart() {
  if (level() < 4 && S.fold?.name === S.name && S.fold.level === level()) return S.fold.got;
  return S.v.whole ||= {level: 4, boxes: Object.fromEntries(Object.values(S.v.nodes).map(n => [n.id, {id: n.id, kind: n.kind, x: n.x, y: n.y, w: 208, h: n.h, holds: 0, marks: []}])), edges: S.v.edges, merged: [], home: null, marks: [], width: S.v.width, height: S.v.height};
}
const holders = ids => { const m = chart(); return [...new Set(ids.flatMap(i => m.boxes[i] ? [i] : m.home?.[i] || []))].filter(i => m.boxes[i]); }, boxOf = id => chart().boxes[holders([id])[0]];
let folding = 0;
async function refold() {
  const v = S.v, k = level(), open = [...S.open], turn = ++folding, name = S.name, old = S.fold?.name === name && S.fold.level === k ? S.fold : null, hold = S.hold;
  try {
    const got = await api('level', {name, text: S.text, level: k, open}); if (turn !== folding || v !== S.v || name !== S.name) return;
    const was = hold && old?.got.boxes[hold], now = hold && got.boxes[hold]; S.hold = null; S.fold = {v, name, level: k, open: open.join(), got}; map();
    if (was && now) { S.cam.x += (was.x - now.x) * S.cam.k; S.cam.y += (was.y - now.y) * S.cam.k; S.auto = false; camera(); } else if (S.auto || !old) { fit(); if (S.sel?.node && boxOf(S.sel.node)) reveal(S.sel.node); }
  } catch (e) { toast(e.message); }
}
function setLevel(k) { if (k === 2 && !hasStory()) return; S.level = k; kept('level', k); S.open = new Set(); S.fold = null; S.auto = true; map(); if (k === 4) { fit(); if (S.sel?.node) reveal(S.sel.node); } tell(); }
function levels() {
  $('#levels').hidden = !S.v || S.v.bare; if (!S.v || S.v.bare) return;
  const m = stale() ? null : chart(), loose = m?.marks || [];
  keep($('#levels'), () => $('#levels').replaceChildren(h('div', {class: 'seg', role: 'group', 'aria-label': 'How much the map shows'}, LEVELS.map(([k, name, hint]) => h('button', {'aria-pressed': String(level() === k), disabled: k === 2 && !hasStory(), title: k === 2 && !hasStory() ? 'This paper has no story yet. Write one under Problems, What the Paper Says' : hint, onclick: () => setLevel(k)}, name))),
    loose.length ? h('button', {class: 'loose', title: loose.map(x => x.text).join('\n'), onclick: ev => menu(ev.clientX, ev.clientY, [h('p', {}, 'Trouble in what this level leaves out, and that leads to none of its boxes'), ...inside(loose)])}, `${loose.length} not shown`) : '', m?.together ? h('button', {class: 'loose', title: 'There are too many ways through what is hidden to draw each', onclick: ev => menu(ev.clientX, ev.clientY, [h('p', {}, 'There are too many ways through what is hidden to draw each. Such an arrow shows everything that leads to a box, with the strength that the box reaches.')])}, 'Arrows joined') : ''));
}
/* to the full map, at this object */
function showWhole(id) { closeMenu(); S.sel = null; setLevel(4); select({node: id}); centre([id]); }
const inside = marks => marks.map(x => h('button', {onclick: () => showWhole(x.id)}, sentence(x.text)));
function through(ev, m) {
  const list = xs => xs.join(', '); menu(ev.clientX, ev.clientY, [h('p', {}, h('b', {}, `${list(m.premises)} to ${m.target}`), h('br'), m.together ? 'by many ways, shown as one' : m.through.length ? `through ${list(m.through)}` : 'directly', m.with.length ? h('small', {style: 'display:block'}, `also needs ${list(m.with)}`) : '',
    h('small', {style: 'display:block'}, m.hole || m.broken ? 'Its support is not complete' : `${title(POWER[m.strength])} on this way${m.assumptions.length ? `, assuming ${list(m.assumptions)}` : ''}`)), ...inside(m.marks), ...[...m.through, ...m.with].filter(i => !m.marks.some(x => x.id === i)).slice(0, 8).map(i => h('button', {onclick: () => showWhole(i)}, `Show ${i}`, h('small', {class: 'sub'}, ' ' + shorten(node(i)?.text || '', 30))))]);
}
const put = (e, b) => e.style.cssText += `left:${b.x - b.w / 2}px;top:${b.y}px;width:${b.w}px;height:${b.h}px`;
/* the count of what is wrong inside, and the button that opens the box */
function more(b) {
  const bad = b.marks.some(x => x.what === 'error' || x.what === 'false'), stop = fn => ev => { ev.stopPropagation(); fn(ev); };
  return [b.marks.length ? h('button', {class: `inmark${bad ? ' bad' : ''}`, title: b.marks.map(x => x.text).join('\n'), 'aria-label': `${count(b.marks.length, 'problem')} inside`, onclick: stop(ev => menu(ev.clientX, ev.clientY, [h('p', {}, 'Inside, not shown at this level'), ...inside(b.marks)]))}, `${b.marks.length} inside`) : '',
    b.holds ? h('button', {class: 'unfold', title: b.open ? 'Close' : 'Show What Is Inside', 'aria-expanded': String(b.open), 'aria-label': `${b.open ? 'Close' : 'Show what is inside'} ${b.id[0] === '§' ? 'this sentence' : b.id}`, ondblclick: ev => ev.stopPropagation(), onclick: stop(() => { S.open.has(b.id) ? S.open.delete(b.id) : S.open.add(b.id); S.hold = b.id; map(); })}, icon(b.open ? 'minus' : 'plus')) : ''];
}
/* the title, the one sentence and the sentences of the story */
function sentenceBox(b, near, fate, held) {
  const worst = fate && ['undecided', 'weaker', 'aside'].find(x => b.ties?.some(i => fate[i] === x)), g = b.grade, pos = b.kind === 'title' ? S.text.search(/\\title\b/) : -1, line = b.line || (pos < 0 ? 0 : code.line(pos)), tale = S.v.story, own = b.kind === 'beat' ? b.number ? tale.beats[b.number - 1] : tale.one : null;
  const go = focus => { if (b.ties?.[0] && node(b.ties[0])) select({node: b.ties[0]}); if (line) code.go(line, {focus, ...(own ? {pos: own.start} : {})}); };
  const e = h('div', {class: ['node', b.kind, g && !g.hole && 's' + g.strength, b.kind === 'beat' && (held.has(b.id) || b.ties.some(i => held.has(i) || S.sel?.node === i)) && 'on', near && b.kind !== 'title' && !near.nodes.has(b.id) && !(b.id === '§0' && b.ties.some(i => near.nodes.has(i))) && 'dim', worst && 'fate-' + worst].filter(Boolean).join(' '), 'data-id': b.id, c: b.kind, tabindex: 0, role: 'button', 'aria-label': b.text, onclick: ev => { ev.stopPropagation(); go(false); }, ondblclick: () => go(true), onkeydown: ev => { if (ev.key === 'Enter') go(false); }},
    s('svg', {width: b.w, height: b.h}, s('path', {class: 'shape', d: outline('claim', b.w, b.h)})), h('b', {}, h('span', {class: 'name'}, b.kind === 'title' ? 'Title' : b.number ? `${b.number}` : 'In one sentence'), b.ties?.length ? h('span', {class: 'tells'}, b.ties.join(', ')) : '', worst ? h('span', {class: 'fate'}, FATE[worst]) : g ? meter(g.strength, g.hole) : ''),
    h('p', {title: b.text}, rich(b.text)), g?.assumptions.length ? h('div', {class: 'tokens'}, g.assumptions.map(a => tok(a))) : null, own?.problems.length ? h('button', {class: 'inmark left', title: own.problems.join('\n'), onclick: ev => { ev.stopPropagation(); menu(ev.clientX, ev.clientY, own.problems.map(x => h('p', {}, sentence(x)))); }}, 'differs') : null, more(b));
  put(e, b); return e;
}
function picture(file) {
  const e = h('img', {alt: '', draggable: 'false'}), key = S.name + file, put = d => d ? e.src = d : WEB ? e.replaceWith(h('small', {class: 'nopic'}, 'No preview here')) : e.style.visibility = 'hidden';
  if (S.pics[key] !== undefined) put(S.pics[key]); else { e.style.visibility = 'hidden'; api('picture', {name: S.name, image: file}).then(r => { if (r.data) { S.pics[key] = r.data; e.style.visibility = ''; } put(r.data); }).catch(() => put('')); }
  return e;
}
const headroom = () => $('#aside').hidden ? 78 : $('#aside').offsetHeight + 62;
function camera() { const {x, y, k} = S.cam; $('#stage').style.transform = `translate(${x}px,${y}px) scale(${k})`; controls(); }
function fit() { if (S.tab !== 'map') return; S.auto = true; const b = $('#map').getBoundingClientRect(), low = $('#inspector').hidden ? 0 : $('#inspector').offsetHeight, k = Math.max(.3, Math.min(1.1, b.width / chart().width, (b.height - headroom() - 20 - low) / chart().height)); S.cam = {k, x: (b.width - chart().width * k) / 2, y: headroom() - 22}; camera(); }
function zoom(f, cx, cy) { S.auto = false; const b = $('#map').getBoundingClientRect(), c = S.cam, k = Math.max(.2, Math.min(4, c.k * f)); cx ??= b.width / 2; cy ??= b.height / 2; c.x = cx - (cx - c.x) * k / c.k; c.y = cy - (cy - c.y) * k / c.k; c.k = k; camera(); }
function reveal(id) {
  const n = boxOf(id); if (!n) return; const b = $('#map').getBoundingClientRect(), c = S.cam, low = $('#inspector').hidden ? 0 : $('#inspector').offsetHeight;
  const l = (n.x - n.w / 2) * c.k + c.x, t = n.y * c.k + c.y, r = l + n.w * c.k, bt = t + n.h * c.k, H = b.height - low - 46;
  if (l < 8) c.x += 20 - l; else if (r > b.width - 8) c.x -= r - b.width + 20;
  if (t < headroom()) c.y += headroom() + 6 - t; else if (bt > H - 8) c.y -= bt - H + 20;
  camera();
}
/* bring some objects to the middle; closer, if they were too small to read */
function centre(ids, {all = false} = {}) {
  const ns = holders(ids).map(x => chart().boxes[x]), b = $('#map').getBoundingClientRect(), c = S.cam; if (!ns.length) return;
  const l = Math.min(...ns.map(n => n.x - n.w / 2)), r = Math.max(...ns.map(n => n.x + n.w / 2)), t = Math.min(...ns.map(n => n.y)), d = Math.max(...ns.map(n => n.y + n.h)), low = $('#inspector').hidden ? 0 : $('#inspector').offsetHeight, top = 92, H = b.height - top - low - 60;
  const whole = Math.min((b.width - 32) / (r - l), H / (d - t)); if (all) c.k = Math.max(.2, Math.min(1.4, whole)); else if (c.k < .7) c.k = Math.max(c.k, Math.min(.9, whole)); else if (S.auto) return;
  S.auto = false; c.x = b.width / 2 - (l + r) / 2 * c.k; c.y = top + H / 2 - (t + d) / 2 * c.k; camera();
}
/* ---- what if something did not hold? ---- */
const FATE = {aside: 'set aside', undecided: 'undecided then', weaker: 'weaker then', stands: 'stands then'}, ROOTS = ['assume', 'given', 'evidence', 'equation', 'figure', 'table', 'code'];
const touched = fate => { const hit = new Set(holders(Object.keys(fate))), nodes = new Set([...hit, ...holders(Object.values(S.v.nodes).filter(n => n.kind === 'conclusion').map(n => n.id))]); return {nodes, edges: new Set(chart().edges.filter(e => (e.a ? hit.has(e.a) : e.all.some(x => hit.has(x))) && hit.has(e.b)))}; };
const outcome = e => ({undecided: ['would be undecided', 'textbad'], weaker: [`would be weaker: ${e.after} instead of ${e.before}`, 'textwarn'], assumes: [`would hold in another way, which also assumes ${e.more?.map(a => a[0] === '¬' ? `that ${a.slice(1)} does not apply` : a).join(', ')}`, 'textwarn'], same: ['would stay as it is', ''], open: ['is not established now either', '']})[e.change];
const along = e => e.way?.length > 1 ? `, through ${e.way.slice(1).join(', ')}` : '';
const setAside = guard(async what => {
  const v = S.v; if (!what) { S.aside = null; map(); if (S.auto) fit(); return; }
  const got = await api('aside', {name: S.name, text: S.text, what}); if (v !== S.v) return; S.aside = {what, got, v}; if (S.tab !== 'map') view('map'); else map(); S.auto ? fit() : centre(Object.keys(got.nodes));
});
function asideBar() {
  const box = $('#aside'), a = S.aside; box.hidden = !a; if (!a) return;
  const n = node(a.what), {got} = a, also = Object.entries(got.also), t = S.v.story, tales = t ? [t.one, ...t.beats].filter(b => b?.ties.some(x => ['aside', 'undecided', 'weaker'].includes(got.nodes[x.id]))) : [];
  keep(box, () => box.replaceChildren(h('div', {class: 'row'}, h('strong', {style: 'flex:1'}, got.source ? `If ${a.what} Could Not Be Relied On` : `If ${a.what} Were Not Known to Hold`), h('button', {class: 'icon', title: 'Put It Back', 'aria-label': 'Put It Back', onclick: () => setAside('')}, icon('close'))),
    h('p', {class: 'sub'}, got.source ? `${got.ids.join(', ')} ${got.ids.length === 1 ? 'starts' : 'start'} from it${also.length ? ` (${also.map(([i, k]) => `${i} also cites ${k.join(', ')}`).join('; ')})` : ''}.` : rich(shorten(n?.text || '', 90))),
    ...got.ends.map(e => { const [text, cls] = outcome(e); return h('div', {class: 'use'}, h('button', {class: 'link', onclick: () => centre([e.id])}, e.id), h('span', {class: cls}, text + along(e))); }),
    tales.length ? h('div', {class: 'use'}, h('span', {class: 'textbad'}, `The story: ${tales.map(b => b.n ? `sentence ${b.n}` : 'the one sentence').join(', ')} would have to change`)) : '',
    h('small', {class: 'sub'}, 'Set aside means undecided, not false. The text stays as it is. This holds as the arrows are written: a comma means that both are needed.')));
}
/* everything the argument starts from, one by one */
function standsOn() {
  const got = S.asides?.v === S.v ? S.asides.items : null, box = h('div', {class: 'box list'});
  const run = guard(async () => { const v = S.v, {items} = await api('aside_all', {name: S.name, text: S.text}); if (v !== S.v) return; S.asides = {v, items}; if (S.tab === 'check') panel(); });
  const row = x => h('button', {class: 'say', onclick: () => setAside(x.what)}, h('b', {}, x.what), h('span', {}, x.source ? `Source of ${x.ids.join(', ')}` : rich(shorten(x.text, 100)), x.ends.map(e => h('small', {class: outcome(e)[1]}, `${e.id} ${outcome(e)[0]}${along(e)}`)), h('small', {}, x.source ? 'Cited; whether it says so is not checked' : `${x.checked ? '' : 'Nothing checks it here. '}${sentence(x.basis)}`)));
  const hit = got?.filter(x => x.ends.length), free = got?.filter(x => !x.ends.length); if (got) box.append(...hit.map(row));
  return [h('div', {class: 'row top'}, h('h2', {class: 'section', style: 'flex:1'}, 'What the Conclusions Stand On'), got ? '' : h('button', {onclick: run}, 'Set Each Aside in Turn')),
    h('p', {class: 'sub'}, got ? `${hit.length ? 'First what nothing checks. Click one to see it on the map.' : 'No conclusion changes when one of them is set aside.'}` : 'Which conclusions would change if an assumption, a ground or a source did not hold? The text stays as it is.'), hit?.length ? box : '', free?.length ? h('p', {class: 'sub'}, `No conclusion changes without ${free.map(x => x.what).join(', ')}.`) : ''];
}
/* only the paths through what is selected; the rest steps back */
function relatedBar(near) {
  const box = $('#related'), sel = S.sel; box.hidden = !near; if (!near) return;
  const n = near.nodes.size - (sel.node ? 1 : 0), way = (id, name, hint) => h('button', {'aria-pressed': String(S.scope === id), title: hint, onclick: () => { S.scope = id; map(); }}, name);
  keep(box, () => box.replaceChildren(h('span', {title: `${count(n, 'related object')}`}, `Related to ${sel.node || (sel.attack ? 'this attack' : 'this inference')}`), h('div', {class: 'seg'}, way('all', 'All', 'What it rests on and what rests on it'), way('up', 'Grounds', 'What it rests on, and what attacks it'), way('down', 'Consequences', 'What rests on it')),
    h('button', {class: 'icon', title: 'Zoom to These', 'aria-label': 'Zoom to These', onclick: () => centre([...near.nodes], {all: true})}, icon('fit')), h('button', {class: 'icon', title: 'Show Everything', 'aria-label': 'Show Everything', onclick: () => setRelated(false)}, icon('close'))));
}
function setRelated(on = !S.related) { S.related = on; kept('related', on ? 'on' : 'off'); if (S.v) map(); controls(); tell(); }
/* two fingers on the trackpad of a Mac: WebKit reports them in its own way, other browsers as a wheel with Ctrl */
for (const [id, by] of [['#map', (f, x, y) => { const b = $('#map').getBoundingClientRect(); zoom(f, x - b.left, y - b.top); }], ['#panel', (f, x, y) => zoomPage(f, x, y)]]) {
  let was = 1; const on = fn => ev => { if (id === '#panel' && S.tab !== 'pdf' || ev.target.closest?.('#inspector,#legend')) return; ev.preventDefault(); fn(ev); };
  $(id).addEventListener('gesturestart', on(() => was = 1)); $(id).addEventListener('gesturechange', on(ev => { by(ev.scale / was, ev.clientX, ev.clientY); was = ev.scale; })); $(id).addEventListener('gestureend', on(() => { }));
}
$('#panel').addEventListener('wheel', ev => { if (S.tab !== 'pdf' || !(ev.ctrlKey || ev.metaKey)) return; ev.preventDefault(); zoomPage(Math.exp(-ev.deltaY * .01), ev.clientX, ev.clientY); }, {passive: false});
$('#panel').addEventListener('scroll', () => { if (S.tab === 'pdf') sharpen(); }, {passive: true});
$('#map').addEventListener('wheel', ev => { if (ev.target.closest('#inspector,#legend')) return; ev.preventDefault(); if (ev.ctrlKey || ev.metaKey) { const b = $('#map').getBoundingClientRect(); zoom(Math.exp(-ev.deltaY * .01), ev.clientX - b.left, ev.clientY - b.top); } else { S.auto = false; S.cam.x -= ev.deltaX; S.cam.y -= ev.deltaY; camera(); } }, {passive: false});
$('#map').addEventListener('pointerdown', ev => {
  if (ev.button || ev.target.closest('.node,.hit,.op,#levels,#related,#legend,#inspector')) return;
  const x = ev.clientX - S.cam.x, y = ev.clientY - S.cam.y, sx = ev.clientX, sy = ev.clientY; let moved = false; const el = $('#map'); el.classList.add('pan');
  const move = e => { moved ||= Math.hypot(e.clientX - sx, e.clientY - sy) > 4; S.auto = false; S.cam.x = e.clientX - x; S.cam.y = e.clientY - y; camera(); };
  const up = () => { removeEventListener('pointermove', move); el.classList.remove('pan'); if (!moved && S.sel) select(null); };
  addEventListener('pointermove', move); addEventListener('pointerup', up, {once: true});
});
$('#split').addEventListener('pointerdown', ev => { ev.preventDefault(); const move = e => { $('#side').style.flex = `0 0 ${Math.max(320, Math.min(innerWidth - 420, innerWidth - e.clientX))}px`; if (S.auto) fit(); }; addEventListener('pointermove', move); addEventListener('pointerup', () => removeEventListener('pointermove', move), {once: true}); });

/* drag from box to box to connect them */
function wire(ev, src) {
  ev.preventDefault(); ev.stopPropagation(); const n = boxOf(src), x0 = n.x, y0 = n.y + n.h; let target = null;
  const move = e => { const b = $('#map').getBoundingClientRect(), x = (e.clientX - b.left - S.cam.x) / S.cam.k, y = (e.clientY - b.top - S.cam.y) / S.cam.k; $('#wire').setAttribute('d', `M${x0},${y0}L${x},${y}`); const t = document.elementFromPoint(e.clientX, e.clientY)?.closest('.node'); target = t && t.dataset.id !== src && node(t.dataset.id) ? t.dataset.id : null; document.querySelectorAll('.node').forEach(x => x.classList.toggle('target', x.dataset.id === target)); };
  addEventListener('pointermove', move);
  addEventListener('pointerup', e => { removeEventListener('pointermove', move); $('#wire').removeAttribute('d'); document.querySelectorAll('.target').forEach(x => x.classList.remove('target')); if (target) menu(e.clientX, e.clientY, links(src, target)); }, {once: true});
}
const CLS = POWER;
function arrow(cls) { const g = s('svg', {width: 34, height: 12, 'aria-hidden': 'true'}); g.append(s('path', {class: 'edge ' + cls, d: 'M0,6H27'})); if (cls === 'strict') g.append(s('path', {class: 'core', d: 'M0,6H26'})); g.append(cls === 'attack' ? s('path', {d: 'M29,0V12', stroke: 'var(--rebuttal)', 'stroke-width': 3}) : s('path', {d: 'M25,1L34,6L25,11z', fill: cls === 'answers' ? 'var(--question)' : 'var(--edge)'})); return g; }
const SUPPORT = ['formula', 'given', 'evidence', 'assume', 'claim', 'hypothesis', 'conclusion', 'figure', 'table', 'equation', 'code'];
function links(a, b) {
  const A = node(a), B = node(b), out = [h('p', {}, `${a} (${shorten(A.text, 30)}) to ${b} (${shorten(B.text, 30)})`)], add = (icon, text, op) => out.push(h('button', {onclick: () => { closeMenu(); commit(op); }}, icon, title(text)));
  if (A.kind === 'conclusion' && B.kind === 'question') add(arrow('answers'), 'answers this question', {op: 'set_node', id: a, attrs: {answers: [...new Set([...(A.attrs.answers || []), b])]}});
  if (SUPPORT.includes(A.kind) && ['claim', 'hypothesis', 'conclusion', 'assume', 'evidence', 'equation'].includes(B.kind)) {
    S.v.rules.filter(r => r.target === b && !r.via && !r.hole && !r.premises.includes(a)).forEach(r => add(h('span', {}, '∧'), `add to  ${r.premises.join(', ')} ${r.arrow} ${b}`, {op: 'add_premise', line: r.line, id: a, label: A.kind === 'assume'}));
    if (B.kind === 'evidence' && ['figure', 'table', 'code'].includes(A.kind) && B.editable) add(arrow('empirical'), 'is the source of this evidence', {op: 'set_node', id: b, attrs: {source: [a]}});
    for (const n of ['given', 'equation'].includes(A.kind) ? [3, 2, 1] : [2, 3, 1]) add(arrow(CLS[n]), {3: 'strictly implies (proof, derivation)', 2: 'supports (data)', 1: 'suggests (conjecture)'}[n], {op: 'add_rule', premises: [a], target: b, strength: n});
    if (A.kind === 'assume' && B.kind === 'conclusion' && B.editable && !(B.attrs.under || []).includes(a)) add(tok(a), 'admit that it depends on this', {op: 'set_node', id: b, attrs: {under: [...(B.attrs.under || []), a]}});
  }
  if ([A, B].every(x => ['claim', 'hypothesis', 'conclusion', 'given', 'assume', 'equation'].includes(x.kind))) { add(h('span', {class: 'sym'}, '⇔'), 'is equivalent to this', {op: 'add_relation', a, b, how: 'same'}); add(h('span', {class: 'sym'}, '⊕'), 'excludes this: at most one of the two holds', {op: 'add_relation', a, b, how: 'exclusive'}); }
  if (A.kind === 'code' && B.kind === 'table') add(glyph('table'), 'has to report the numbers of this table', {op: 'match', table: b, program: a});
  if (['rebuttal', 'claim', 'evidence', 'given', 'figure', 'table', 'code'].includes(A.kind) && B.kind !== 'question') add(arrow('attack'), B.kind === 'rebuttal' ? 'answers this rebuttal' : 'attacks', {op: 'add_attack', src: a, dst: b});
  if (out.length === 1) out.push(h('p', {}, 'These two cannot be connected.'));
  return out;
}
function menu(x, y, items) { const e = $('#menu'); e.replaceChildren(...items); e.hidden = false; const b = e.getBoundingClientRect(); e.style.left = Math.max(8, Math.min(x, innerWidth - b.width - 8)) + 'px'; e.style.top = Math.max(8, Math.min(y, innerHeight - b.height - 8)) + 'px'; e.tabIndex = -1; e.focus(); }
$('#menu').addEventListener('pointermove', ev => { if (!document.activeElement?.matches('input,select')) ev.target.closest('button:not(.primary)')?.focus(); });
$('#menu').addEventListener('keydown', ev => { const step = {ArrowDown: 1, ArrowUp: -1}[ev.key]; if (!step || ev.target.matches('select')) return; ev.preventDefault(); const all = [...ev.currentTarget.querySelectorAll('button,input,select')], i = all.indexOf(document.activeElement); all.at((i < 0 && step < 0 ? 0 : i) + step === all.length ? 0 : (i < 0 && step < 0 ? 0 : i) + step)?.focus(); });
function closeMenu() { $('#menu').hidden = true; }
addEventListener('pointerdown', ev => { if (!ev.target.closest('#menu')) closeMenu(); }, true);

/* ---- what an arrow computes ---- */
function calc(r) {
  const c = r.calc, val = (x, extra = '') => h('span', {class: 'val ' + extra}, x), join = (xs, sym) => xs.flatMap((x, i) => i ? [h('span', {class: 'sym'}, sym), x] : [x]);
  const set = a => a.length ? a.map(x => tok(x)) : h('span', {class: 'sym'}, 'none');
  if (r.hole) return h('div', {class: 'calc'}, r.silent ? 'Nothing to compute: the support is missing or has an error.' : 'The support is still open (...).');
  const nm = p => h('button', {class: 'quiet', onclick: () => select({node: p})}, p);
  return h('div', {class: 'calc'},
    h('div', {class: 'line'}, h('span', {class: 'sym'}, 'strength: weakest of'), join([...c.inputs.map(i => val([nm(i.id), meter(i.strength, i.hole)])), val([arrow(CLS[r.strength]), meter(r.strength)])], ','), h('span', {class: 'sym'}, '='), val([meter(c.out.strength, c.out.hole), c.out.hole ? '' : POWER[c.out.strength]], 'res')),
    h('div', {class: 'line'}, h('span', {class: 'sym'}, 'assumptions: all of'), join(c.inputs.map(i => val(set(i.assumptions))), '∪'), c.conceded.length ? [h('span', {class: 'sym'}, '∪'), val([c.conceded.map(x => tok(x)), 'conceded'])] : null,
      c.removed.length ? [h('span', {class: 'sym'}, 'minus λ'), val(c.removed.map(x => tok(x, true)))] : null, h('span', {class: 'sym'}, '='), val(set(c.out.assumptions), 'res')),
    r.when ? h('div', {class: 'line'}, h('span', {class: 'sym'}, 'only when'), h('code', {}, r.when)) : null);
}

/* ---- the selected thing, when it was picked outside the source ---- */
function inspector() {
  const box = $('#inspector'), sel = S.sel, open = sel && sel.from === 'map'; box.hidden = !open; $('#map').classList.toggle('open', !!open); if (!open) return;
  const field = (name, el) => h('div', {class: 'field'}, h('label', {}, name), el), pick = (now, opts, fn, name) => h('select', {'aria-label': name, onchange: e => fn(e.target.value)}, opts.map(([v, t]) => { const o = h('option', {value: v}, t); o.selected = v === now; return o; }));
  const line = (value, fn, hint, name) => h('input', {type: 'text', value, placeholder: hint, 'aria-label': name, spellcheck: 'false', onblur: e => { if (e.target.value !== value) fn(e.target.value); }, onkeydown: e => { if (e.key === 'Enter' && !e.isComposing) e.target.blur(); }});
  const go = n => h('button', {onclick: () => code.go(n, {focus: true})}, 'Go to Source'), gap = h('span', {style: 'flex:1'}), group = (title, ...kids) => h('section', {class: 'group'}, title && h('h2', {}, title), h('div', {class: 'box'}, kids));
  if (sel.attack) {
    const a = S.v.attacks.find(x => x.src === sel.attack.src && x.dst === sel.attack.dst);
    return box.replaceChildren(h('div', {class: 'headline', style: 'margin:0'}, arrow('attack'), h('strong', {}, `${a.src} ${node(a.dst).kind === 'rebuttal' ? 'answers' : 'attacks'} ${a.dst}`), gap, go(a.line), h('button', {class: 'danger', onclick: () => commit({op: 'delete_line', line: a.line})}, 'Delete')));
  }
  if (sel.rule !== undefined) {
    const r = S.v.rules[sel.rule], free = Object.values(S.v.nodes).filter(n => SUPPORT.includes(n.kind) && n.kind !== 'conclusion' && !r.premises.includes(n.id) && n.id !== r.target);
    return box.replaceChildren(h('div', {class: 'headline'}, h('strong', {}, `Inference to ${r.target}`), h('span', {class: 'sub'}, plain(node(r.target).text)), go(r.line), r.fixed ? null : h('button', {class: 'danger', onclick: () => commit({op: 'delete_line', line: r.line})}, 'Delete')), h('div', {class: 'stack'}, group('Result', calc(r)),
      r.fixed ? h('p', {class: 'sub'}, r.via === 'source' ? `Follows from source=${r.premises.join(', ')} on ${r.target}.` : (VIA[r.via] || '') + (r.when ? `: ${r.when}` : '')) : r.via ? h('p', {class: 'sub'}, `From the argument pattern ${r.via}. Change its arguments on line ${r.line}.`) : h('div', {class: 'cols'},
        group('Rule', field('Arrow', h('div', {class: 'seg'}, Object.values(OPS).map(n => h('button', {'aria-pressed': String(r.strength === n), onclick: () => commit({op: 'set_rule', line: r.line, strength: n})}, title(POWER[n]))))),
          field('Add premise', pick('', [['', 'Choose'], ...free.map(n => [n.id, `${n.id}  ${shorten(n.text, 30)}`])], v => v && commit({op: 'add_premise', line: r.line, id: v, label: node(v).kind === 'assume'}), 'Add premise')),
          field('Only when', line(r.when, v => commit({op: 'set_rule', line: r.line, when: v.trim()}), 'tab:x["row","col"] > 5', 'Condition'))),
        group('Premises', r.premises.map(p => h('div', {class: 'row'}, glyph(node(p).kind), h('span', {style: 'flex:1'}, `${p}  ${shorten(node(p).text, 34)}`), h('button', {class: 'quiet', onclick: () => commit({op: 'set_rule', line: r.line, premises: r.premises.filter(x => x !== p), labels: r.labels.filter(x => x !== p)})}, 'Remove'))),
          [...new Set([...r.discharge, ...r.calc.inputs.flatMap(i => i.assumptions)])].filter(a => a[0] !== '¬' && node(a)).map(a => h('label', {class: 'toggle'}, h('input', {type: 'checkbox', checked: r.discharge.includes(a), onchange: e => commit({op: 'set_rule', line: r.line, discharge: e.target.checked ? [...r.discharge, a] : r.discharge.filter(x => x !== a)})}), h('span', {}, `λ discharges ${a} (then ${r.target} has to say "if ${a}, …")`)))))));
  }
  const n = node(sel.node), into = S.v.rules.filter((r, _, all) => r.target === n.id && (!r.silent || !all.some(x => x.target === n.id && !x.silent))), set = c => commit({op: 'set_node', id: n.id, ...c}), attr = (k, hint, name) => field(name, line((n.attrs[k] || []).join(', '), v => set({attrs: {[k]: v.split(',').map(x => x.trim()).filter(Boolean)}}), hint, name));
  if (n.imported) return box.replaceChildren(h('div', {class: 'headline'}, glyph(n.kind), h('strong', {}, n.id)), group('', h('p', {}, n.text), h('p', {class: 'sub'}, `Imported from ${n.attrs.source}. Its strength and assumptions came with it.`)));
  if (n.kind === 'formula') return box.replaceChildren(h('div', {class: 'headline'}, glyph(n.kind), h('strong', {}, n.id), h('span', {class: 'sub'}, n.text), go(n.line)), h('div', {class: 'stack'}, group('Truth', h('p', {class: 'says'}, truth(n.truth), h('br'), h('span', {class: 'sub'}, sentence((n.truth?.text || '').replace(/^(true|false|unknown)[:;] /, ''))))), into.length ? group('Support', into.map(calc)) : null));
  const prog = S.v.programs.find(p => p.id === n.id);
  if (prog) return box.replaceChildren(h('div', {class: 'headline'}, glyph('code'), h('strong', {}, n.id), h('span', {class: 'sub'}, 'Program'), h('button', {onclick: () => { S.tab = 'code'; show(); }}, 'Show Results'), h('button', {title: 'See what the conclusions would lose without it. The text stays as it is', onclick: () => setAside(n.id)}, 'Set Aside'), go(n.line), h('button', {class: 'danger', onclick: () => commit({op: 'delete_node', id: n.id})}, 'Delete')),
    h('div', {class: 'cols'}, group('Program', field('Name', line(n.id, v => commit({op: 'rename', id: n.id, name: v.trim()}), '', 'Name')), h('p', {}, h('code', {}, prog.command))), group('Last Run', h('p', {}, `${title(RAN[prog.status])}${prog.status === 'failed' ? ': ' + prog.note : ''}`), results(prog, 6)?.[0])));
  const reason = ['claim', 'hypothesis', 'conclusion', 'assume', 'equation'].includes(n.kind);
  const extra = [(ROOTS.includes(n.kind) || ['claim', 'hypothesis'].includes(n.kind)) && h('button', {title: 'See what the conclusions would lose without it. The text stays as it is', onclick: () => setAside(n.id)}, 'Set Aside'), ROOTS.includes(n.kind) && (n.attrs.cite || []).slice(0, 2).map(k => h('button', {title: 'Every statement that starts from this source', onclick: () => setAside(k)}, `Set Aside ${k}`)), reason && n.kind !== 'equation' && h('button', {onclick: e => patternMenu(e, n)}, 'Apply a Pattern…'), !['question', 'rebuttal', 'equation'].includes(n.kind) && h('button', {onclick: () => { const id = nextId('rebuttal'); commit({op: 'add_node', kind: 'rebuttal', after: n.id, id}, {op: 'add_attack', src: id, dst: n.id}); }}, 'Add a Rebuttal'), n.kind === 'rebuttal' && h('button', {onclick: () => { const id = nextId('claim'); commit({op: 'add_node', kind: 'claim', after: n.id, id}, {op: 'add_attack', src: id, dst: n.id}); }}, 'Add an Answer'),
    ['question', 'claim', 'hypothesis', 'conclusion'].includes(n.kind) && !n.abstract && h('button', {onclick: () => commit({op: 'state', id: n.id})}, 'State in Abstract'), h('button', {onclick: () => consult('', n.id)}, 'Ask Claude…')];
  box.replaceChildren(h('div', {class: 'headline'}, glyph(n.kind), h('strong', {}, n.id), h('span', {class: 'sub'}, rich(n.text)), go(n.line), h('button', {class: 'danger', onclick: () => commit({op: 'delete_node', id: n.id})}, 'Delete')), h('div', {class: 'stack'}, h('div', {class: 'row'}, extra), h('div', {class: 'cols'},
    group('Object', field('Name', line(n.id, v => commit({op: 'rename', id: n.id, name: v.trim()}), '', 'Name')), n.editable && field('Kind', pick(n.kind, OWN.map(k => [k, KIND[k]]), v => set({kind: v}), 'Kind')),
      n.editable && ['claim', 'hypothesis', 'conclusion', 'given', 'evidence'].includes(n.kind) && field('Strength', pick(String(n.declared || ''), [['', reason ? 'As Derived' : n.kind === 'given' ? 'Strict (Default)' : 'Empirical (Default)'], ...[3, 2, 1].map(x => [String(x), title(POWER[x])])], v => set({strength: v ? +v : null}), 'Strength')),
      n.editable && [n.kind === 'conclusion' && [attr('answers', 'Q1', 'Answers'), attr('under', 'A1, A2', 'Admits')], n.kind === 'evidence' && attr('source', 'fig:results', 'Source'), n.kind === 'claim' && attr('negates', 'C3', 'Negates'),
        n.kind === 'rebuttal' && h('label', {class: 'toggle'}, h('input', {type: 'checkbox', checked: !!n.attrs.concede, onchange: e => set({attrs: {concede: e.target.checked ? ['yes'] : []}})}), 'Accept as a limitation')],
      printed(n, field, line),
      n.table.length ? h('table', {class: 'grid'}, n.table.map(r => h('tr', {}, r.map(c => h('td', {}, c))))) : null),
    n.kind !== 'question' && group('Truth', verdict(n, set, field, line)),
    reason && into.length ? group(into.length > 1 ? `Support (${n.routes} Routes)` : 'Support', into.map(calc)) : null)));
}
/* is it printed, and what stands in its place if not? */
function printed(n, field, line) {
  if (n.start < 0) return null; const put = (on, say = '') => commit({op: 'hide', id: n.id, on, say});
  if (n.hidden === 'inside') return field('In paper', h('span', {class: 'sub'}, 'No, it lies in a hidden passage'));
  return [field('In paper', h('div', {class: 'seg'}, h('button', {'aria-pressed': String(!n.hidden), onclick: () => n.hidden && put(false)}, 'Printed'), h('button', {'aria-pressed': String(!!n.hidden), title: 'keep it in the source and in the map, but leave it out of the paper', onclick: () => n.hidden || put(true)}, 'Hidden'))),
    n.hidden && field('Say instead', line(n.say, v => put(true, v), 'Nothing', 'Say instead'))];
}
/* what makes a statement true: a test, a source, a person */
function verdict(n, set, field, line) {
  const get = k => (n.attrs[k] || []).join(', '), judged = get('judged'), name = h('input', {type: 'text', value: get('by') || localStorage.judge || '', placeholder: 'Your name', 'aria-label': 'Judged by', spellcheck: 'false', onblur: () => { const v = name.value.trim(); if (v) localStorage.judge = v; if (judged && v !== get('by')) set({attrs: {by: [v]}}); }});
  const say = v => () => { const by = name.value.trim(), d = new Date(), on = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, 0)}-${String(d.getDate()).padStart(2, 0)}`; if (v === judged) return set({attrs: {judged: [], by: [], on: [], seen: [], why: []}}); if (!by) { name.focus(); return toast('A judgement needs a name'); } localStorage.judge = by; name.onblur = null; set({attrs: {judged: [v], by: [by], on: [on], seen: [n.wording]}}); };
  const whole = (k, hint, label) => field(label, line(get(k), v => set({attrs: {[k]: v.trim() ? [v.trim()] : []}}), hint, label));
  const first = S.v.programs.flatMap(p => p.values).find(x => x.number), cites = !['claim', 'hypothesis', 'conclusion', 'assume', 'rebuttal'].includes(n.kind);
  return [h('p', {class: 'says'}, truth(n.truth), h('br'), h('span', {class: 'sub'}, sentence((n.truth?.text || '').replace(/^(true|false|unknown)[:;] /, '').replace(/^judged true |^cited: (?=\S+$)/, '') || ' '))),
    whole('test', first ? first.expr + ' > 0' : 'stats["p"] < 0.05', 'Test'), cites && whole('cite', S.v.bib[Object.keys(S.v.bib)[0]] ? Object.keys(S.v.bib)[0] : 'smith2024', 'Source'),
    field('Judged', h('div', {class: 'seg'}, ['true', 'false', 'unsure'].map(v => h('button', {'aria-pressed': String(judged === v), title: judged === v ? 'click again to withdraw the judgement' : '', onclick: say(v)}, title(v))))), field('By', name), judged && whole('why', 'On what grounds', 'Because')];
}
function patternMenu(ev, n) {
  const b = ev.target.getBoundingClientRect(), choose = p => {
    const args = {}, all = Object.values(S.v.nodes), fits = (k, q) => q === 'any' ? !['question', 'rebuttal'].includes(k) : k === q || q === 'evidence' && ['figure', 'table', 'code'].includes(k) || q === 'given' && k === 'equation';
    menu(b.left, b.top - 200, [h('p', {}, `${n.id} = ${p.name}(…)`), ...p.params.map(q => { const of = S.v.objects.filter(o => o.kind === q.kind); if (['value', 'number', 'text'].includes(q.kind)) return h('div', {style: 'padding:4px 10px'}, h('div', {}, `${q.name} (${q.unit ? `in ${q.unit}` : q.kind})`), h('input', {type: 'text', 'aria-label': q.name, placeholder: q.default ?? {number: '0.05', text: 'Recall'}[q.kind] ?? '', oninput: e => { const t = e.target.value.trim(); args[q.name] = t && q.kind === 'text' && !/^["']/.test(t) ? `"${t.replaceAll('"', '')}"` : t; }}), q.question && h('small', {}, q.question)); if (!KIND[q.kind] && q.kind !== 'any') return h('div', {style: 'padding:4px 10px'}, h('div', {}, `${q.name} (${q.kind})`), h('select', {'aria-label': q.name, onchange: e => args[q.name] = e.target.value}, h('option', {value: ''}, of.length ? 'Choose' : 'None in the paper yet'), of.map(o => h('option', {value: o.name}, o.name)))); const ok = all.filter(x => fits(x.kind, q.kind) && x.id !== n.id); return h('div', {style: 'padding:4px 10px'}, h('div', {}, `${q.name} (${(KIND[q.kind] || 'anything').toLowerCase()})`), h('select', {'aria-label': q.name, onchange: e => args[q.name] = e.target.value}, h('option', {value: ''}, ok.length ? 'Choose' : 'None in the paper yet'), ok.map(x => h('option', {value: x.id}, `${x.id}  ${shorten(x.text, 28)}`))), q.question && h('small', {}, q.question)); }),
      h('button', {class: 'primary', style: 'margin:4px 10px 6px', onclick: () => { closeMenu(); commit({op: 'apply_pattern', name: p.name, target: n.id, args, std: p.std}); }}, 'Apply')]);
  };
  menu(b.left, b.top - 200, S.v.patterns.filter(p => /^[\x00-\x7f]+$/.test(p.name) || !p.std).map(p => h('button', {onclick: () => choose(p)}, h('span', {}, h('strong', {}, p.name), h('br'), h('small', {}, p.params.map(q => q.name).join(', '))))));
}

/* ---- right side ---- */
const VIEWS = {map: 'Map', pdf: 'PDF', code: 'Programs', numbers: 'Numbers', check: 'Problems', claude: 'Claude', versions: 'Versions'};
function views() {
  const v = S.v, errs = finds().filter(d => d.level === 'error').length, n = {code: v.programs.filter(p => p.status !== 'fresh').length, numbers: v.changed, check: errs || finds().length, claude: S.seen.size};
  return Object.entries(VIEWS).filter(([id]) => !WEB || id !== 'pdf').map(([id, name]) => ({id, name, n: n[id] || 0}));
}
const tabs = () => bar(), view = id => { S.tab = id; S.cmp = null; S.adopt = null; S.telling = null; show(); if (id === 'map' && S.sel?.node) reveal(S.sel.node); };
function show() { tabs(); $('#map').hidden = S.tab !== 'map'; $('#panel').hidden = S.tab === 'map'; if (S.tab === 'map') { map(); inspector(); S.auto || !S.fitted ? (S.fitted = true, fit()) : camera(); } else panel(true); controls(); }
const panels = {};
function panel(fresh) { if (S.tab === 'map') return; const box = $('#panel'), y = box.scrollTop; if (S.tab === 'pdf' && !fresh && box.dataset.run === String(S.run?.id)) return panels.pdfbar?.(); box.replaceChildren(); box.dataset.run = ''; panels[S.tab](box); const at = S.tab === 'pdf' && S.run?.at; box.scrollTop = at ? at[0] : fresh ? 0 : y; if (at) box.scrollLeft = at[1]; }

panels.pdf = box => {
  const r = S.run, head = h('div', {class: 'pane-head'}); box.append(head);
  const again = key => e => { S[key] = e.target.checked; tell(); if (S.run || key === 'draft' && S.v.errors) run(); };
  panels.pdfbar = () => { head.replaceChildren(r?.pages.length ? h('span', {class: 'intro'}, r.text === S.text ? `${count(r.pages.length, 'page')}${r.full ? ', hidden parts included' : S.v.hides.length ? `, ${count(S.v.hides.length, 'hidden part')} left out` : ''}. Click a passage to find it in the source, double-click to see it on the map.` : 'The source has changed since this run.') : '',
    r?.pages.length && S.v.hides.length ? h('label', {class: 'toggle', title: 'Also typeset the parts that are hidden from the paper'}, h('input', {type: 'checkbox', checked: S.full, onchange: again('full')}), 'Show hidden parts') : '', r?.pages.length ? h('button', {title: 'The title, the questions and the conclusions side by side', onclick: () => view('check')}, 'What It Says') : '', r?.pages.length ? h('button', {onclick: savePdf}, 'Save PDF') : ''); };
  panels.pdfbar();
  if (!r?.pages.length) return box.append(empty('doc', 'Not Typeset Yet', 'Run the paper to see it here. Its programs run first, then the argument is checked. Nothing is typeset while there are errors in it.', h('button', {class: 'primary', onclick: () => run()}, 'Run')), h('label', {class: 'toggle', style: 'justify-content:center;margin-top:-20px'}, h('input', {type: 'checkbox', checked: S.draft, onchange: again('draft')}), 'Typeset despite errors'));
  box.dataset.run = r.id;
  const seen = new IntersectionObserver(es => es.forEach(guard(async e => { const n = +e.target.dataset.page, img = e.target.querySelector('img'); if (!e.isIntersecting || img.src) return; const x = await (r.shots[n] ||= api('page', {name: S.name, page: n}).catch(e => { delete r.shots[n]; throw e; })); r.shots[n] = x.data || x; if (!img.src) img.src = r.shots[n]; sharpen(); })), {root: box, rootMargin: '900px'});
  box.append(h('div', {class: 'sheets', style: `--zoom:${S.page}`}, r.pages.map(([w, H], i) => { let found; const p = h('div', {class: 'sheet', 'data-page': i + 1, style: `aspect-ratio:${w}/${H}`, onclick: ev => { if (ev.detail > 1) return; const b = p.getBoundingClientRect(); found = pick(r, i + 1, (ev.clientX - b.left) / b.width * w, (ev.clientY - b.top) / b.height * H); }, ondblclick: async () => { await found; if (S.sel) across(); else toast('This passage belongs to no object of the argument'); }}, h('img', {alt: `page ${i + 1}`, src: r.shots[i + 1]?.length ? r.shots[i + 1] : undefined})); if (!r.shots[i + 1]?.length) seen.observe(p); return p; })));
  point(); sharpen();
};
const savePdf = guard(async () => { if (!S.run?.pages.length) return toast('Run the paper first'); const x = await api('save_pdf', {name: S.name}); toast('Saved ' + x.file); await api('reveal', {file: x.file}); });
/* a click on a page: the source goes there, and what stands there is selected */
const boxesOf = (r, line) => (r.boxes ||= {})[line] ||= api('to_page', {name: S.name, line}).then(x => x.boxes, () => { delete r.boxes[line]; return []; });
const pick = guard(async (r, page, x, y) => {
  const got = await api('to_line', {name: S.name, page, x, y}); if (!got.line || r !== S.run) return; if (!S.fresh) await look();
  const line = Math.min(lineIn(r.text, S.text, got.line), code.rows.length), a = code.start(line), b = a + code.rows[line - 1].text.length;
  const here = [...S.v.states.filter(q => q.id && node(q.id)), ...Object.values(S.v.nodes).filter(n => n.start >= 0)].filter(q => q.start <= b && q.end >= a); let pos;
  if (here.some(q => q.start > a)) {
    // several may share the line: how far into the paragraph was the click?
    const rows = (await boxesOf(r, got.line)).filter(q => q.page === page && q.w > 4).sort((p, q) => p.y - q.y), far = q => Math.max(q.y - y, y - q.y - q.h, 0), k = rows.reduce((m, q, i) => far(q) < far(rows[m]) ? i : m, 0), row = rows[k];
    const at = a + (row ? (k + Math.max(0, Math.min(1, (x - row.x) / row.w))) / rows.length : 0) * (b - a), off = q => Math.max(q.start - at, at - q.end, 0), best = here.sort((p, q) => off(p) - off(q) || (p.end - p.start) - (q.end - q.start))[0];
    pos = Math.round(Math.max(a, best.start, Math.min(b, best.end, at)));
  }
  code.go(line, {focus: true, pos}); caret(pos ?? a); r.picked = S.sel;
});
/* the lines of the source that print an object: its own, and those that state it elsewhere */
function printedAt(id) {
  const n = node(id), all = S.run?.full, out = [], veiled = q => !all && S.v.hides.some(([a, b]) => a <= q.start && q.end <= b);
  for (const q of [...(n.start >= 0 && !['formula', 'code'].includes(n.kind) && (all || !n.hidden) ? [n] : []), ...S.v.states.filter(q => q.id === id && !q.title)]) if (!veiled(q)) for (let k = code.line(q.start), end = code.line(q.end); k <= end; k++) if (code.rows[k - 1]?.text.trim()) out.push(k);
  return [...new Set(out)];
}
/* what of the selection can be seen in the PDF; when it is not printed itself, the nearest that is */
function places(sel) {
  const ids = sel.node ? [sel.node] : sel.attack ? [sel.attack.src, sel.attack.dst] : [sel.target, ...S.v.rules[sel.rule].premises], lines = [...new Set(ids.flatMap(printedAt))]; if (lines.length) return {lines};
  const seen = new Set(ids); let row = ids;
  while (row.length) { const next = []; for (const down of [true, false]) for (const e of S.v.edges) for (const a of e.a ? [e.a] : e.all) { const [f, g] = down ? [a, e.b] : [e.b, a]; if (row.includes(f) && !seen.has(g)) { seen.add(g); next.push(g); } } for (const id of next) { const lines = printedAt(id); if (lines.length) return {lines, instead: id}; } row = next; }
  return {lines: []};
}
/* show the selection, or the line that is being written, on the PDF */
let pointing, pointed = 0;
function point(asked) {
  const r = S.run; if (S.tab !== 'pdf' || !r?.pages.length || r.text !== S.text && !asked) return; clearTimeout(pointing);
  pointing = setTimeout(async () => {
    const sel = S.sel, typed = document.activeElement === code.area && !asked && code.line(), found = sel ? places(sel) : {lines: []}, lines = [...new Set([typed, ...(found.instead && !asked ? [] : found.lines)].filter(Boolean))].slice(0, 14), turn = ++pointed;
    const got = (await Promise.all(lines.map(x => boxesOf(r, lineIn(S.text, r.text, x))))).flat(); if (turn !== pointed || r !== S.run || S.tab !== 'pdf') return;
    document.querySelectorAll('.hit0').forEach(e => e.remove()); const box = $('#panel').getBoundingClientRect(), hits = [];
    for (const b of got.filter((b, i, all) => all.findIndex(x => x.page === b.page && Math.abs(x.y - b.y) < 2 && Math.abs(x.x - b.x) < 2) === i).slice(0, 40)) { const p = document.querySelector(`.sheet[data-page="${b.page}"]`), [w, H] = r.pages[b.page - 1] || []; if (!p || b.h > H * .6 || b.w < 4 || b.h < 2) continue; const e = h('div', {class: 'hit0' + (asked ? ' flash' : ''), style: `left:${b.x / w * 100 - 1}%;top:${b.y / H * 100 - .2}%;width:${b.w / w * 100 + 1}%;height:${b.h / H * 100 + .4}%`}); p.append(e); hits.push(e); }
    if (asked && sel) { const name = sel.node || 'This'; if (!hits.length) toast(`${name} is not printed in the PDF`); else if (found.instead) toast(`${name} is not printed itself. This is ${found.instead}, which it is linked to`); }
    // its own place first, unless the person comes back to the one chosen here before
    const seen = (asked && !same(sel, r.picked) ? hits.slice(0, 1) : hits).some(e => { const at = e.getBoundingClientRect(); return at.top >= box.top + 20 && at.bottom <= box.bottom - 20 && at.left < box.right - 40 && at.right > box.left + 40; }); if (!hits.length || seen) return;
    const at = hits[0].getBoundingClientRect(), side = at.left < box.left || at.left > box.right - 60 ? at.left - box.left - 30 : 0; $('#panel').scrollBy({top: at.top - box.top - box.height / 3, left: side, behavior: document.hidden || matchMedia('(prefers-reduced-motion:reduce)').matches ? 'auto' : 'smooth'});
  }, asked ? 0 : 220);
}
/* from the map to the PDF and back, with what is selected */
function across() {
  if (WEB || !S.name) return; const sel = S.sel;
  if (S.tab === 'map') { if (!S.run?.pages.length) return toast('Run the paper first. Then it can be shown in the PDF'); view('pdf'); return point(true); }
  view('map'); if (!sel) return; const ids = sel.node ? [sel.node] : sel.attack ? [sel.attack.src, sel.attack.dst] : [sel.target, ...S.v.rules[sel.rule].premises];
  centre(ids); document.querySelectorAll('.node').forEach(e => e.classList.toggle('flash', holders(ids).includes(e.dataset.id)));
}

/* ---- the size of the pages ---- */
function zoomPage(f, cx, cy) {
  const box = $('#panel'), all = [...box.querySelectorAll('.sheet')], b = box.getBoundingClientRect(), z = Math.max(.4, Math.min(5, S.page * f)); if (!all.length) return; cx ??= b.left + b.width / 2; cy ??= b.top + b.height / 2;
  // what is under the pointer stays there
  const p = all.find(e => e.getBoundingClientRect().bottom > cy) || all.at(-1), was = p.getBoundingClientRect(), fx = (cx - was.left) / was.width, fy = (cy - was.top) / was.height;
  S.page = z; box.querySelector('.sheets').style.setProperty('--zoom', z); const now = p.getBoundingClientRect(); box.scrollLeft += now.left + fx * now.width - cx; box.scrollTop += now.top + fy * now.height - cy; controls(); sharpen();
}
/* a page that is shown large is drawn again with more dots; one out of sight gives them back */
let sharpening;
function sharpen() {
  const box = $('#panel'); if (S.run) S.run.at = [box.scrollTop, box.scrollLeft]; clearTimeout(sharpening);
  sharpening = setTimeout(() => {
    const r = S.run, b = box.getBoundingClientRect(); if (S.tab !== 'pdf' || !r?.pages.length) return; r.sharp ||= new Map();
    for (const p of box.querySelectorAll('.sheet')) {
      const n = +p.dataset.page, img = p.querySelector('img'), at = p.getBoundingClientRect(), plain = typeof r.shots[n] === 'string' && r.shots[n]; if (!plain) continue;
      const need = at.width * devicePixelRatio / r.pages[n - 1][0], k = at.bottom < b.top || at.top > b.bottom || need < 2.2 ? 0 : need < 4.4 ? 4 : 6, key = `${n} ${k}`; p.dataset.sharp = k;
      if (!k) { if (img.src !== plain) img.src = plain; continue; }
      if (!r.sharp.has(key)) { r.sharp.set(key, api('page', {name: S.name, page: n, sharp: k}).then(x => x.data, () => { r.sharp.delete(key); return ''; })); if (r.sharp.size > 8) r.sharp.delete(r.sharp.keys().next().value); }
      r.sharp.get(key).then(x => { if (x && r === S.run && p.isConnected && p.dataset.sharp === String(k) && img.src !== x) img.src = x; });
    }
  }, 160);
}
const zoomBy = f => S.tab === 'pdf' ? zoomPage(f) : S.tab === 'map' && zoom(f), zoomFit = () => S.tab === 'pdf' ? zoomPage(1 / S.page) : fit();

/* ---- programs ---- */
function results(p, most = 200) {
  if (!p.values.length) return p.status === 'fresh' ? h('p', {class: 'sub'}, 'It ran, but printed no results that can be read by name.') : null;
  return [h('table', {class: 'outs'}, p.values.slice(0, most).map(x => h('tr', {}, h('td', {}, x.key), h('td', {}, x.value, x.unit && h('span', {class: 'sub'}, ` ${x.unit}`)), h('td', {}, x.number && h('button', {title: `Insert \\val{${x.expr}}{${x.value}} at the caret`, onclick: () => insertValue(x)}, 'Insert'))))), p.values.length > most && h('p', {class: 'sub'}, `and ${p.values.length - most} more`)];
}
function insertValue(x) { const at = code.last ?? 0, row = code.line(at), was = code.rows[row - 1]; if (was?.in === 'logic' || at < S.text.indexOf('\\begin{document}')) return toast('Place the caret in the text first, where the number should appear'); code.replace(at, at, `\\val{${x.expr.replace(/([%#&])/g, '\\$1')}}{${x.value}}${/^[A-Za-z%/ ]+$/.test(x.unit || '') ? `~${x.unit.replace('%', '\\%')}` : ''}`); }
const addCode = guard(async file => { let id = file.replace(/^.*\//, '').replace(/\.\w+$/, '').replace(/[^\p{L}\p{N}_]+/gu, '_').replace(/^[\d_]+/, '') || 'run'; while (node(id)) id += '2'; await commit({op: 'add_code', id, file}); });
async function codeMenu(spot) {
  const {files} = await api('scripts', {name: S.name}).catch(e => { toast(e.message); return {files: []}; }), used = new Set(S.v.programs.map(p => p.file)), free = files.filter(f => !used.has(f)).slice(0, 14);
  if (WEB) return menu(...spot, [h('p', {}, free.length ? 'Programs that came with this paper' : 'No other program came with this paper. Programs are run in the app for the Mac; their results come along when the paper is imported.'), free.map(f => h('button', {onclick: () => { closeMenu(); addCode(f); }}, glyph('code'), f))].flat());
  const name = h('input', {type: 'text', placeholder: 'analysis.py', 'aria-label': 'Name of a new script'}), make = guard(async () => { if (!name.value.trim()) return name.focus(); const {file} = await api('new_script', {name: S.name, file: name.value}); closeMenu(); await addCode(file); await api('open_script', {name: S.name, file}); });
  name.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) make(); };
  menu(...spot, [h('p', {}, free.length ? 'Programs in the folder of this paper' : 'There is no other program in the folder of this paper.'), free.map(f => h('button', {onclick: () => { closeMenu(); addCode(f); }}, glyph('code'), f)), h('p', {}, 'New script'), h('div', {class: 'row', style: 'padding:2px 10px 6px'}, name, h('button', {class: 'primary', onclick: make}, 'Create'))].flat());
}
panels.code = box => {
  const list = S.v.programs, add = h('button', {onclick: e => codeMenu(under(e))}, 'Add a Program…');
  if (!list.length) return box.append(empty('code', 'No Programs', ['Connect a program, and the paper is checked against its results. It can be in Python, R, Julia, a shell script, JavaScript, Octave or Lean, and reports by printing JSON or lines such as p = 0.0004.', 'The paper then uses stats["p"] in numbers, tests, conditions and assertions.'], add));
  box.append(h('div', {class: 'pane-head'}, h('p', {class: 'intro'}, WEB ? 'The paper is checked against what these programs reported when they last ran. A browser cannot run them; the app for the Mac can.' : 'Run executes these programs first, then checks the paper against what they report.'), add));
  list.forEach(p => box.append(h('div', {class: 'card prog'}, h('div', {class: 'row'}, glyph('code'), h('strong', {}, p.id), h('span', {class: ['failed', 'missing', 'unknown'].includes(p.status) ? 'textbad' : 'sub', style: 'flex:1'}, title(RAN[p.status]), p.time ? ` (${p.time}, ${p.seconds} s)` : ''), WEB ? '' : h('button', {onclick: guard(() => api('open_script', {name: S.name, file: p.file}))}, 'Open Script'), h('button', {onclick: () => code.go(p.line, {focus: true})}, spot(p.line))),
    h('p', {class: 'says'}, h('code', {}, p.command)), p.note && p.status !== 'never' && p.status !== 'changed' ? h('p', {class: 'textbad says'}, p.note) : null, results(p),
    p.log && h('details', {open: p.status === 'failed'}, h('summary', {}, 'Output'), h('div', {class: 'log'}, p.log)))));
};

/* ---- the numbers of the text ---- */
const WHERE = {title: 'Title', abstract: 'Abstract', conclusion: 'Conclusion', story: 'Story', caption: 'Captions', text: 'Text'};
const texExpr = e => e.replace(/([%#&])/g, '\\$1');
/* the number stays as it is printed; only what stands behind it is written down */
const tie = (n, what) => { if (S.nums?.text !== S.text) return toast('The source changed in the meantime. Try again'); code.replace(n.start, n.end, `\\val{${what}}{${S.text.slice(n.start, n.end)}}`); };
panels.numbers = async box => {
  if (S.nums?.v !== S.v) {
    const text = S.text, v = S.v; if (S.nums) numbers(box);
    const got = await api('numbers', {name: S.name, text}).catch(e => { toast(e.message); }); if (!got || S.tab !== 'numbers' || v !== S.v) return; S.nums = {text, v, got};
  }
  const y = box.scrollTop; numbers(box); box.scrollTop = y;
};
function numbers(box) {
  const {got} = S.nums, act = (label, f, title, cls = '') => h('button', {class: cls, title, onclick: f}, label), at = x => h('button', {class: 'link', onclick: () => code.go(x.line, {focus: true, pos: x.start})}, `Go to ${spot(x.line)}`), number = n => h('p', {}, n.before, ' ', h('b', {class: 'num'}, rich(n.text.includes('\\') ? `$${n.text}$` : n.text)), ' ', n.after);
  const item = n => h('div', {class: 'item flat'}, h('div', {}, number(n), h('div', {class: 'row'},
    n.hits.map(x => act(`Tie to ${x.expr} = ${x.value}`, () => tie(n, texExpr(x.expr)), 'It has the same value. Only you know whether it is the same thing')), n.more ? h('span', {class: 'sub'}, `and ${n.more} more of this value`) : '',
    act('Not a Result', () => tie(n, ''), 'A definition or a setting of the study, such as the number of words in a list'), n.cites.slice(0, 3).map(k => act(`From ${k}`, () => tie(n, `cite=${k}`), 'The value is taken from this source')), at(n))));
  box.replaceChildren(h('p', {class: 'intro', style: 'margin:-4px 0 14px'}, `${count(got.tied, 'number')} of the text ${got.tied === 1 ? 'is' : 'are'} compared with results or tables${got.free ? `, and ${got.free} ${got.free === 1 ? 'is' : 'are'} marked as not computed here` : ''}. The others are listed below. This is a list to go through, not a list of mistakes.`));
  for (const c of got.changes) {
    if (!c.items.length) continue;
    box.append(h('div', {class: 'row top'}, h('h2', {class: 'section', style: 'flex:1'}, `Changed Results of ${c.id}`), act('Mark as Seen', guard(async () => { take(await api('numbers_seen', {name: S.name, text: S.text}), {history: false}); }), 'Compare with the present results from now on', 'primary')),
      h('p', {class: 'sub'}, `From ${c.since || 'an earlier run'} to ${c.time}.`),
      h('div', {class: 'box list'}, c.items.map(x => h('div', {class: 'item flat'}, h('div', {}, h('p', {}, h('code', {}, x.expr), '  ', h('b', {class: 'num'}, x.old), ' → ', h('b', {class: 'num'}, x.new ?? 'gone')),
        x.places.length + x.loose.length ? '' : h('small', {}, 'Used nowhere in the paper'),
        x.places.map(p => h('div', {class: 'use'}, h('span', {class: p.fine ? 'textok' : 'textbad'}, p.fine ? '✓' : '✗'), h('span', {}, p.what === 'text' ? `The text says ${p.text}` : `${sentence(p.what).replace(/\.$/, '')}: ${p.was || '?'} → ${p.now || '?'}`), h('button', {class: 'link', onclick: () => code.go(p.line, {focus: true})}, spot(p.line)))),
        x.loose.map(n => h('div', {class: 'use'}, h('span', {class: 'textwarn'}, '?'), h('span', {}, `${WHERE[n.where]}: `, n.before, ' ', h('b', {class: 'num'}, n.text), ' ', n.after, h('small', {style: 'display:block'}, 'Tied to nothing, but it is what this result was before')), h('span', {class: 'row'}, x.new === null ? '' : act('Tie to It', () => tie(n, texExpr(x.expr)), 'Only you know whether it is the same thing'), at(n)))))))));
  }
  for (const [k, name] of Object.entries(WHERE)) { const list = got.numbers.filter(n => n.where === k); if (list.length) box.append(h('h2', {class: 'section'}, `${name}: Tied to Nothing`), h('div', {class: 'box list'}, list.map(item))); }
  if (got.tables.length) box.append(h('h2', {class: 'section'}, 'Tables Not Compared With a Program'), h('div', {class: 'box list'}, got.tables.map(t => h('div', {class: 'item flat'}, h('div', {class: 'row'}, h('span', {style: 'flex:1'}, t.id), h('button', {class: 'link', onclick: () => code.go(t.line, {focus: true})}, `Go to ${spot(t.line)}`))))));
  if (!got.numbers.length && !got.tables.length) box.append(h('p', {}, 'No number of the text is left that is tied to nothing.'));
  box.append(h('p', {class: 'sub', style: 'margin-top:16px'}, 'Not found here: numbers in words (forty), in pictures, and in macros of your own. Left out on purpose: section and figure numbers, years, formulas and references. That a result has the same value may be a coincidence, so nothing is tied unless you press a button.'));
}

panels.check = box => {
  const list = finds(), bad = list.some(d => d.level === 'error');
  if (!list.length) box.append(h('div', {class: 'headline'}, icon('done', 22), h('strong', {}, 'No Errors in Form')), h('p', {class: 'sub'}, 'What is marked ○ is taken as true without a check, and a citation shows only that a source is named, not that it says so.'));
  if (!bad) box.append(...sayings());
  for (const [name, part] of [['Argument', S.v.diags], ['Typesetting (Last Run)', S.run?.diags || []]]) {
    if (!part.length) continue; if (S.run?.diags?.length || !bad) box.append(h('h2', {class: 'section'}, S.run?.diags?.length ? name : 'Findings'));
    box.append(h('div', {class: 'box list'}, part.map(d => { const mark = icon(d.level === 'error' ? 'error' : 'warning', 18); mark.classList.add('badge', d.level); return h('div', {class: 'item ' + d.level}, mark, h('div', {}, h('p', {}, rich(sentence(d.msg))), h('span', {class: 'kind'}, `${title(d.level)}: ${d.code}`), d.notes.map(x => h('small', {style: 'display:block'}, sentence(x))),
      h('div', {class: 'row'}, d.fixes.map(f => h('button', {onclick: () => commit(...f.ops)}, f.label)), !WEB && d.code === 'not-run' && h('button', {onclick: () => run()}, 'Run') || '', d.line ? h('button', {class: 'link', onclick: () => code.go(d.line, {focus: true})}, `Go to ${spot(d.line)}`) : null, h('button', {class: 'link', onclick: () => consult(`Find a way to resolve this finding, and fix it.\n${d.code}${d.line ? ` (line ${d.line})` : ''}: ${d.msg}`, d.nodes[0])}, 'Ask Claude…')))); })));
  }
  if (bad) box.append(...sayings());
  if (!S.v.bare) box.append(...standsOn());
};
/* what the paper says, side by side: a person judges it, so nothing here is marked right or wrong */
function sayings() {
  const o = S.v.overview, told = new Set(), top = S.text.search(/\\title\s*[[{]/), row = (cls, name, text, line, ...more) => h('button', {class: 'say ' + cls, disabled: !line, title: line ? `Go to ${spot(line)}` : null, onclick: () => code.go(line, {focus: true})}, h('b', {}, name), h('span', {}, rich(text), more.map(x => h('small', {}, x))));
  const end = id => { const k = o.ends.find(k => k.id === id); if (told.has(id)) return row('end', id, 'as above', node(id).line); told.add(id); return row('end', id, k.text, node(id).line, title(k.standing), `Judged by: ${k.judged}`); };
  const t = S.v.story, beats = t ? [...(t.one ? [t.one] : []), ...t.beats] : [];
  const tell = b => row('', b.n || 'In one', b.text, b.line, b.ties.length ? b.ties.map(x => `${x.tie} (${x.standing})`).join(', ') : b.why ? `Tied to nothing: ${b.why}` : 'Tied to nothing', ...b.problems.map(x => h('span', {class: 'textwarn'}, sentence(x))), ...b.notes.map(sentence));
  const state = t && {draft: ['Draft', 'Nobody has agreed to this story yet'], changed: ['Changed', `It has changed since ${t.agreed} agreed to it`], agreed: ['Agreed', `By ${t.agreed}${t.on ? ' on ' + t.on : ''}`]}[t.status];
  return [h('h2', {class: 'section'}, 'What the Paper Says'), h('p', {class: 'sub'}, `Not checked: ${o.unchecked}.`), S.v.bare ? '' : h('div', {class: 'row story'}, h('strong', {}, 'Story'), t ? [h('span', {class: 'pill ' + t.status}, state[0]), h('span', {class: 'sub', style: 'flex:1'}, state[1]), t.status === 'agreed' ? h('button', {onclick: () => commit({op: 'story_agree'})}, 'Withdraw') : t.beats.length ? h('button', {class: 'primary', onclick: agree}, 'Agree…') : '', h('button', {onclick: tellIt}, 'Draft Another…')] : [h('span', {class: 'sub', style: 'flex:1'}, 'The paper in one sentence, then in five to seven. It is kept in the source and not printed.'), h('button', {onclick: tellIt}, 'Write a Story…')]), h('div', {class: 'box says'},
    row('', 'Title', o.title || 'None', top < 0 ? 0 : code.line(top), `Tied to: ${o.tied.map(x => `${x.id} (${x.standing})`).join(', ') || 'nothing'}`), beats.map(tell), t && !beats.some(b => b.problems.length) && !t.problems.length ? h('p', {class: 'sub'}, `In ties, order and strength no difference was found. Not looked at: ${t.unchecked}.`) : '', t?.settled.length ? h('p', {class: 'sub'}, 'Differs, with a reason: ', t.settled.map((x, i) => [i ? '; ' : '', `${x.what} (${x.reason.replace(/[.。]$/, '')})`]), '.') : '',
    o.questions.flatMap(q => [row('', q.id, q.text, node(q.id).line), ...q.ends.map(end)]), o.ends.filter(k => !told.has(k.id)).map(k => end(k.id)))].filter(Boolean);
}
/* a person says that this is the story. The mark holds for these sentences only */
function agree() {
  const t = S.v.story, off = [t.one, ...t.beats].filter(Boolean).reduce((n, b) => n + b.problems.length, t.problems.length), name = h('input', {type: 'text', value: t.agreed || localStorage.judge || '', placeholder: 'Your name', 'aria-label': 'Your name', spellcheck: 'false'});
  sheet('Agree to This Story', [h('ol', {class: 'tale'}, t.one && h('li', {class: 'one'}, rich(t.one.text)), t.beats.map(b => h('li', {}, rich(b.text)))), off ? h('div', {class: 'caution'}, `${count(off, 'difference')} from the paper ${off === 1 ? 'is' : 'are'} still listed. You can agree all the same.`) : null,
    h('p', {class: 'sub'}, `Ronri compared ties, order and strength. It has not looked at ${t.unchecked}. If a sentence changes, the mark no longer counts.`), name], [['Agree', async () => {
    const by = name.value.trim(), d = new Date(); if (!by) { name.focus(); toast('This needs a name'); return false; } localStorage.judge = by;
    await commit({op: 'story_agree', by, on: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, 0)}-${String(d.getDate()).padStart(2, 0)}`, seen: t.seen, held: t.held});
  }, true]]);
}
/* writing the story: from an assistant, or from the words of the paper. The person changes it and puts it in */
function tellIt() { S.adopt = null; S.telling = {}; S.tab = 'claude'; show(); }
async function drafting(box) {
  const st = S.telling, fail = e => { toast(e.message); return null; }, gone = () => S.telling !== st || S.tab !== 'claude';
  if (!st.got) { const got = await api('story', {name: S.name, text: S.text}).catch(fail); if (!got || gone()) return; st.got = got; st.got.one ||= {text: '', ties: []}; }
  const info = st.info ||= await api('claude').catch(fail); if (!info || gone()) return; box.replaceChildren();
  const g = st.got, again = () => panel(), ids = Object.values(S.v.nodes).filter(n => n.kind !== 'formula').map(n => n.id);
  const ask = how => guard(async () => { const r = await api('story_ask', {name: S.name, text: S.text, how}); if (how === 'copy') return copy(r.prompt); if (how === 'app') { S.request = {instruction: 'Draft the story', story: true}; return panel(); } S.job = r.job; tabs(); panel(); watch(); });
  const acts = h('div', {class: 'row'});
  if (S.job) acts.append(h('span', {}, 'Claude is reading the paper…'), h('button', {onclick: guard(async () => { await api('job', {name: S.name, id: S.job, stop: true}); })}, 'Stop'));
  else acts.append(info.cli && h('button', {onclick: ask('cli')}, g.source ? 'Ask Claude Again' : 'Ask Claude for a Draft') || '', info.connection?.connected && h('button', {onclick: ask('app')}, 'Hand to the Claude App') || '', h('button', {onclick: ask('copy')}, 'Copy the Request'), h('button', {onclick: () => pasteReply(acts, 'Read as a Draft', async reply => { await api('story_paste', {name: S.name, reply}); S.telling = {}; await poll(); panel(true); })}, 'Paste a Reply'), g.source && h('button', {onclick: guard(async () => { await api('story_drop', {name: S.name}); S.telling = {}; await poll(); panel(true); })}, 'Discard It') || '');
  const names = b => { const bad = h('small', {class: 'textwarn'}), look = () => { const x = b.ties.map(t => t.replace(/^not\s+/, '')).filter(t => !ids.includes(t)); bad.textContent = x.length ? `Not in the paper: ${x.join(', ')}` : ''; }; look(); return [h('input', {type: 'text', value: b.ties.join(', '), placeholder: 'What it tells, such as C1, C2 or not H1', 'aria-label': 'tied to', spellcheck: 'false', oninput: e => { b.ties = e.target.value.split(',').map(x => x.trim()).filter(Boolean); look(); }}), bad]; };
  const words = (b, name) => h('textarea', {rows: 2, value: b.text, 'aria-label': name, oninput: e => b.text = e.target.value});
  box.append(h('div', {class: 'row', style: 'margin-bottom:12px'}, h('button', {onclick: () => view('check')}, 'Back'), h('strong', {}, 'The Story of This Paper')),
    h('div', {class: 'card'}, h('p', {}, g.source ? `A draft ${g.source === 'a pasted reply' ? 'from' : 'by'} ${g.source}. Change it until it says what you mean. It stays a draft until you agree to it.` : 'These are the questions, the claims next to the conclusions, and the conclusions, in the words of the paper. Shorten them to what a reader should remember, or ask for a draft.'), acts,
      h('p', {class: 'sub', style: 'margin-top:8px'}, WEB ? 'Paste the request into an assistant such as Claude, and its reply here. The request holds the whole source.' : 'Asking sends the whole source to the assistant.'), S.request?.story && h('p', {}, 'The request is waiting. In the Claude app, write "handle my ronri request" and the draft will arrive here. ', h('button', {class: 'link', onclick: guard(async () => { await api('withdraw', {name: S.name}); S.request = null; panel(); })}, 'Withdraw'))));
  if (g.lost) box.append(h('div', {class: 'caution'}, `${g.lost + (g.lost === 1 ? ' name or passage' : ' names or passages')} of the draft ${g.lost === 1 ? 'does' : 'do'} not fit the paper and ${g.lost === 1 ? 'was' : 'were'} left out.`));
  box.append(h('h2', {class: 'section'}, 'In One Sentence'), h('div', {class: 'box beats'}, h('div', {}, words(g.one, 'in one sentence'), names(g.one))),
    h('div', {class: 'row top'}, h('h2', {class: 'section', style: 'flex:1'}, 'The Story'), h('span', {class: 'sub'}, `${count(g.beats.length, 'sentence')}; five to seven are easy to remember`)),
    h('div', {class: 'box beats'}, g.beats.map((b, i) => h('div', {}, h('div', {class: 'row'}, h('b', {style: 'flex:1'}, i + 1), h('button', {class: 'quiet', disabled: !i, onclick: () => { g.beats.splice(i - 1, 0, g.beats.splice(i, 1)[0]); again(); }}, 'Up'), h('button', {class: 'quiet', disabled: i === g.beats.length - 1, onclick: () => { g.beats.splice(i + 1, 0, g.beats.splice(i, 1)[0]); again(); }}, 'Down'), h('button', {class: 'quiet', onclick: () => { g.beats.splice(i, 1); again(); }}, 'Remove')), words(b, `sentence ${i + 1}`), names(b))), h('div', {}, h('button', {onclick: () => { g.beats.push({text: '', ties: []}); again(); }}, 'Add a Sentence'))),
    h('h2', {class: 'section'}, 'Not in the Story'), h('p', {class: 'sub'}, 'Sections, questions or conclusions that it can do without, each with the reason.'),
    h('div', {class: 'box beats'}, g.asides.map((a, i) => h('div', {class: 'row'}, h('input', {type: 'text', style: 'flex:1', value: a.what, 'aria-label': 'what', oninput: e => a.what = e.target.value}), h('input', {type: 'text', style: 'flex:2', value: a.reason, placeholder: 'Reason', 'aria-label': 'reason', oninput: e => a.reason = e.target.value}), h('button', {class: 'quiet', onclick: () => { g.asides.splice(i, 1); again(); }}, 'Remove'))), h('div', {}, h('button', {onclick: () => { g.asides.push({what: '', reason: ''}); again(); }}, 'Add One'))),
    h('div', {class: 'row foot'}, h('span', {class: 'sub', style: 'flex:1'}, S.v.story ? 'This takes the place of the present story.' : 'It goes before the abstract. No other word of the paper changes.'), h('button', {class: 'primary', onclick: guard(async () => {
      const beats = g.beats.filter(b => b.text.trim()), was = S.text; if (!beats.length) return toast('Write a sentence first');
      await commit({op: 'story_new', one: g.one.text.trim() ? g.one : null, beats, asides: g.asides.filter(a => a.what.trim())}); if (S.text === was) return;
      if (g.source) await api('story_drop', {name: S.name}); S.telling = null; view('check');
    })}, S.v.story ? 'Replace the Story' : 'Put It into the Paper')));
}
function consult(text, id) { S.ask = text; S.adopt = null; S.telling = null; S.useFocus = !!id; if (id && node(id)) select({node: id}, 'panel'); S.tab = 'claude'; show(); $('#ask')?.focus(); }

/* what exactly differs */
function marked(a, b) { let i = 0, j = 0; while (i < a.length && a[i] === b[i]) i++; while (j < a.length - i && j < b.length - i && a[a.length - 1 - j] === b[b.length - 1 - j]) j++; const near = a && b && i + j > Math.min(a.length, b.length) * .3, cut = x => near ? [x.slice(0, i), h('mark', {}, x.slice(i, x.length - j)), x.slice(x.length - j)] : x; return [a.trim() && h('div', {class: 'old'}, cut(a)), b.trim() && h('div', {class: 'new'}, cut(b))]; }
function changes(list, picks) {
  return list.map(d => h('div', {class: 'chg'}, picks ? h('input', {type: 'checkbox', checked: picks.has(d.i), 'aria-label': `accept the change at line ${d.line}`, onchange: e => e.target.checked ? picks.add(d.i) : picks.delete(d.i)}) : h('span'), h('div', {}, h('span', {class: 'what'}, `Line ${d.line}: ${!d.old ? 'added' : !d.new ? 'removed' : 'changed'}`), marked(d.old.replace(/\n$/, ''), d.new.replace(/\n$/, '')))));
}
panels.claude = async box => {
  if (S.telling) return drafting(box);
  if (S.adopt) return adopting(box);
  const hold = h('div'); box.append(hold);
  const asked = h('textarea', {id: 'ask', rows: 4, 'aria-label': 'Request', placeholder: 'For example: is the conclusion too strong? Weaken it if necessary', value: S.ask, oninput: e => S.ask = e.target.value});
  const say = t => () => { S.ask = asked.value = t; asked.focus(); }, focus = () => S.useFocus && S.sel?.node ? [S.sel.node] : [];
  const send = how => guard(async () => { const r = await api('ask', {name: S.name, text: S.text, instruction: S.ask, focus: focus(), how}); if (how === 'copy') return copy(r.prompt); if (how === 'app') { S.request = {instruction: S.ask}; return panel(); } S.job = r.job; tabs(); panel(); watch(); });
  const act = h('div', {class: 'row', style: 'margin-top:10px'});
  box.append(h('h2', {class: 'section'}, 'Ask for a Revision'), asked, h('div', {class: 'presets'}, h('button', {onclick: say('Resolve the errors the checker found, without inventing evidence or facts.')}, 'Fix the Errors'), h('button', {onclick: say('Find what this argument silently takes for granted and state it as assumptions.')}, 'Find Hidden Assumptions'), h('button', {onclick: say('As a referee, add the strongest rebuttal and connect it. Do not write the answer.')}, 'Raise a Rebuttal'), h('button', {onclick: say('Rewrite the abstract so that every sentence states something the body establishes, no stronger than the body does.')}, 'Rewrite the Abstract'), h('button', {onclick: markUp}, 'Mark Up an Existing Paper…'), !S.v.bare && h('button', {onclick: tellIt}, 'Draft the Story…') || ''),
    S.sel?.node ? h('label', {class: 'toggle'}, h('input', {type: 'checkbox', checked: S.useFocus, onchange: e => S.useFocus = e.target.checked}), `About ${S.sel.node}, which is selected`) : '', act);
  const [info, got] = await Promise.all([api('claude'), S.seen.size ? api('proposals', {name: S.name, text: S.text}) : {proposals: []}]).catch(e => { toast(e.message); return [null, {proposals: []}]; });
  if (!box.contains(hold) || !info) return;
  const c = info.connection || {}, on = c.connected;
  if (S.job) act.append(h('span', {}, 'Claude is working…'), h('button', {onclick: guard(async () => { await api('job', {name: S.name, id: S.job, stop: true}); })}, 'Stop'));
  else act.append(info.cli && h('button', {class: 'primary', onclick: send('cli')}, 'Ask') || '', on && h('button', {class: info.cli ? '' : 'primary', onclick: send('app')}, 'Hand to the Claude App') || '', h('button', {onclick: send('copy')}, 'Copy the Request'), h('button', {onclick: () => paste(act)}, 'Paste a Reply'));
  box.append(h('p', {class: 'sub', style: 'margin-top:8px'}, WEB ? 'Paste the request into an assistant such as Claude, and its reply here. The request holds the whole source. Nothing in the reply changes the paper until you accept it.' : 'Asking sends the whole source to the assistant. Nothing it returns changes the paper until you accept it.'));
  if (S.request) box.append(h('div', {class: 'card'}, h('p', {}, 'The request is waiting. In the Claude app, write "handle my ronri request" and the proposal will arrive here.'), h('div', {class: 'old', style: 'border-color:var(--line)'}, S.request.instruction), h('div', {class: 'row', style: 'margin-top:8px'}, h('button', {onclick: guard(async () => { await api('withdraw', {name: S.name}); S.request = null; panel(); })}, 'Withdraw'))));
  if (!WEB && info.connection) box.append(h('div', {class: 'card', style: 'margin-top:18px'}, h('h2', {}, 'Claude App'), on ? h('p', {}, 'Connected. From a conversation in the Claude app, Claude can read these papers and propose revisions. If it does not show up, quit the Claude app completely and reopen it.') : c.broken || !c.app ? h('p', {}, 'The settings of the Claude app were not found or cannot be read.') : [h('p', {}, 'This adds an entry named ronri to the settings file of the Claude app. The other settings stay, and a backup is left beside the file. Claude can then read the papers in this folder and propose revisions, nothing else.'), h('p', {class: 'sub'}, c.path), h('button', {onclick: guard(async () => { await api('connect'); toast('Done. Quit the Claude app completely and reopen it'); panel(); })}, 'Connect the Claude App')]));
  hold.replaceChildren(...got.proposals.map(p => {
    const picks = new Set(p.changes.map(x => x.i)), done = guard(async v => { S.seen.delete(p.id); if (v) take(v); tabs(); panel(); });
    return h('div', {class: 'card'}, h('h2', {}, `Proposal from ${p.source}`), h('p', {}, p.summary), h('p', {}, `Errors: ${p.before} now, `, h('strong', {class: p.after > p.before ? 'textbad' : ''}, `${p.after} with this`)), ...(p.changes.length ? effect(p) : []),
      p.stale && h('div', {class: 'caution'}, 'It is based on an older state of the paper. Check that nothing here undoes your later changes.'), p.cautions.length ? h('div', {class: 'caution'}, 'The checker cannot know whether these are true. Verify them:', h('ul', {}, p.cautions.map(x => h('li', {}, x)))) : null, p.fresh.length ? h('div', {class: 'caution bad'}, 'Errors this would introduce:', h('ul', {}, p.fresh.map(x => h('li', {}, x)))) : null,
      p.changes.length ? changes(p.changes, picks) : h('p', {class: 'sub'}, 'It does not differ from the paper.'), h('div', {class: 'row', style: 'margin-top:12px'}, h('button', {class: 'primary', disabled: !p.changes.length, onclick: guard(async () => done(await api('accept', {name: S.name, id: p.id, text: S.text, picks: [...picks]})))}, 'Accept Selected Changes'), h('button', {onclick: guard(async () => { await api('reject', {name: S.name, id: p.id}); done(); })}, 'Dismiss')));
  }));
};
/* an ordinary paper: which of its sentences carry the argument? The person picks; the words stay */
function markUp() { S.telling = null; S.adopt = {}; S.tab = 'claude'; show(); }
const HOW = {strict: '=>', empirical: '->', conjecture: '~>', attacks: '-x'};
async function adopting(box) {
  const st = S.adopt, fail = e => { toast(e.message); return null; };
  if (!st.got || st.text !== S.text) { const text = S.text, got = await api('adopt', {name: S.name, text}).catch(fail); if (!got || S.adopt !== st || S.tab !== 'claude') return; const was = new Map((st.got?.items || []).map(x => [x.quote, x])); st.text = text; st.got = got; for (const x of got.items) { const w = was.get(x.quote); x.on = w ? w.on : !!got.source; if (w && x.kind !== 'figure' && x.kind !== 'table') x.kind = w.kind; } for (const x of [...got.links, ...got.abstract]) x.on = true; if (!box.isConnected) return; box.replaceChildren(); }
  const info = st.info ||= await api('claude').catch(fail); if (!info || S.adopt !== st || S.tab !== 'claude') return; box.replaceChildren();
  const g = st.got, again = () => panel(), on = new Set([...g.items.filter(x => x.on).map(x => x.id), ...Object.keys(S.v.nodes)]);
  const ask = how => guard(async () => { const r = await api('adopt_ask', {name: S.name, text: S.text, how}); if (how === 'copy') return copy(r.prompt); if (how === 'app') { S.request = {instruction: 'Mark up this paper', markup: true}; return panel(); } S.job = r.job; tabs(); panel(); watch(); });
  const acts = h('div', {class: 'row'});
  if (S.job) acts.append(h('span', {}, 'Claude is reading the paper…'), h('button', {onclick: guard(async () => { await api('job', {name: S.name, id: S.job, stop: true}); })}, 'Stop'));
  else acts.append(info.cli && h('button', {class: g.source ? '' : 'primary', onclick: ask('cli')}, g.source ? 'Ask Claude Again' : 'Ask Claude') || '', info.connection?.connected && h('button', {class: info.cli || g.source ? '' : 'primary', onclick: ask('app')}, 'Hand to the Claude App') || '', h('button', {onclick: ask('copy')}, 'Copy the Request'), h('button', {onclick: () => pasteReply(acts, 'Read as a Suggestion', async reply => { await api('adopt_paste', {name: S.name, reply}); S.adopt = {}; await poll(); panel(true); })}, 'Paste a Reply'), g.source && h('button', {onclick: guard(async () => { await api('adopt_drop', {name: S.name}); S.adopt = {}; await poll(); panel(true); })}, 'Discard It') || '');
  box.append(h('div', {class: 'row', style: 'margin-bottom:12px'}, h('button', {onclick: () => view(S.v.bare ? 'map' : 'claude')}, 'Back'), h('strong', {}, 'Mark Up This Paper')),
    h('div', {class: 'card'}, h('p', {}, g.source ? `${g.source === 'a pasted reply' ? 'From' : 'Read by'} ${g.source}. Pick what is right. Each sentence stays where it is, word for word.` : 'So far only the wording was looked at, which finds phrases such as "we assume" and "these results suggest". Claude reads for the meaning, and also says what follows from what.'), acts,
      h('p', {class: 'sub', style: 'margin-top:8px'}, WEB ? 'Paste the request into an assistant such as Claude, and its reply here. The request holds the whole source.' : 'Asking sends the whole source to the assistant.'), S.request?.markup && h('p', {}, 'The request is waiting. In the Claude app, write "handle my ronri request" and the suggestion will arrive here. ', h('button', {class: 'link', onclick: guard(async () => { await api('withdraw', {name: S.name}); S.request = null; panel(); })}, 'Withdraw'))));
  const need = x => [...x.from, x.to, ...x.assuming].filter(i => !on.has(i)), fits = g.links.filter(x => x.on && !need(x).length), says = g.abstract.filter(x => x.on && x.id && on.has(x.id)), some = g.items.filter(x => x.on);
  if (g.lost) box.append(h('div', {class: 'caution'}, `${count(g.lost, 'passage')} in the reply ${g.lost === 1 ? 'is' : 'are'} not in the paper word for word, and ${g.lost === 1 ? 'was' : 'were'} left out.`));
  if (!g.items.length && !g.links.length) return box.append(empty('doc', 'Nothing Found', g.source ? 'Every passage of the suggestion is marked already, or the text has changed since.' : 'No sentence uses the usual phrases. Ask Claude, or write \\begin{claim}{C1} around a sentence yourself.'));
  const all = some.length === g.items.length;
  box.append(h('div', {class: 'row'}, h('h2', {class: 'section', style: 'flex:1'}, 'Sentences'), h('button', {class: 'quiet', onclick: () => { g.items.forEach(x => x.on = !all); again(); }}, all ? 'Select None' : 'Select All')),
    h('div', {class: 'box list picks'}, g.items.map(x => { const fixed = x.kind === 'figure' || x.kind === 'table'; return h('div', {class: 'item' + (x.on ? '' : ' off')}, h('input', {type: 'checkbox', checked: x.on, 'aria-label': `mark ${x.id}`, onchange: e => { x.on = e.target.checked; again(); }}), h('div', {}, h('div', {class: 'row'}, glyph(x.kind), h('strong', {}, x.id), fixed ? h('span', {}, KIND[x.kind]) : h('select', {'aria-label': `what ${x.id} is`, onchange: e => { x.kind = e.target.value; x.on = true; again(); }}, OWN.map(k => { const o = h('option', {value: k}, KIND[k]); o.selected = k === x.kind; return o; })), h('button', {class: 'link', onclick: () => code.go(x.line)}, spot(x.line))), h('p', {}, rich(x.text)), h('small', {}, sentence(x.why)))); })));
  if (g.links.length) box.append(h('h2', {class: 'section'}, 'Steps'), h('div', {class: 'box list picks'}, g.links.map(x => { const lack = need(x); return h('label', {class: 'item' + (x.on && !lack.length ? '' : ' off')}, h('input', {type: 'checkbox', checked: x.on && !lack.length, disabled: !!lack.length, onchange: e => { x.on = e.target.checked; again(); }}), h('div', {}, h('code', {}, `${x.from.join(', ')} ${HOW[x.how]}${x.assuming.length ? `[${x.assuming.join(', ')}]` : ''} ${x.to}`), lack.length ? h('small', {style: 'display:block'}, `needs ${[...new Set(lack)].join(', ')}`) : null)); })));
  const ties = g.abstract.filter(x => x.id);
  if (ties.length) box.append(h('h2', {class: 'section'}, 'Abstract'), h('div', {class: 'box list picks'}, ties.map(x => { const lack = !on.has(x.id); return h('label', {class: 'item' + (x.on && !lack ? '' : ' off')}, h('input', {type: 'checkbox', checked: x.on && !lack, disabled: lack, onchange: e => { x.on = e.target.checked; again(); }}), h('div', {}, h('small', {}, `states ${x.id}`), h('p', {}, rich(x.quote)))); })));
  const total = some.length + fits.length + says.length;
  box.append(h('div', {class: 'row foot'}, h('span', {class: 'sub', style: 'flex:1'}, `${count(some.length, 'sentence')}, ${count(fits.length, 'step')}`), h('button', {class: 'primary', disabled: !total, onclick: guard(async () => {
    const v = await api('adopt_apply', {name: S.name, text: S.text, items: some, links: fits, abstract: says}); S.adopt = null; S.tab = 'map'; S.auto = true; S.fitted = false; take(v); show(); toast(`Marked ${count(some.length, 'sentence')}. No word of the text has changed`);
  })}, 'Mark Selected')));
}
function pasteReply(at, name, read) { const area = h('textarea', {rows: 6, placeholder: 'Paste the whole reply'}); at.after(h('div', {style: 'margin-top:10px'}, area, h('button', {class: 'primary', style: 'margin-top:6px', onclick: guard(() => read(area.value))}, name))); area.focus(); }
const paste = at => pasteReply(at, 'Read as a Proposal', async reply => { await api('paste', {name: S.name, reply}); await poll(); panel(true); });
async function copy(text) { try { await navigator.clipboard.writeText(text); } catch { const a = h('textarea', {value: text, style: 'position:fixed;opacity:0'}); document.body.append(a); a.select(); document.execCommand('copy'); a.remove(); } toast('Copied. Paste it into an assistant, and bring the reply back here'); }
async function watch() { while (S.job) { await new Promise(r => setTimeout(r, 1000)); try { const r = await api('job', {name: S.name, id: S.job}); if (r.state === 'running') continue; S.job = null; if (r.state === 'failed') toast('Claude could not be called: ' + r.error); await poll(); } catch (e) { S.job = null; toast(e.message); } tabs(); if (S.tab === 'claude' && !(S.adopt && S.adopt.got) && !(S.telling && S.telling.got)) panel(true); } }

/* what a revision does to the argument, from the older text to the newer one */
const effect = c => [['Weaker than before', c.weaker, 'caution bad'], ['Check yourself', c.unsure, 'caution'], ['Stronger than before', c.stronger, 'caution fine']].map(([t, xs, cls]) => xs.length ? h('div', {class: cls}, h('strong', {}, t), h('ul', {}, xs.map(x => h('li', {}, x)))) : null).concat(c.verdict ? h('p', {class: 'row held'}, h('span', {class: 'textok'}, '✓'), c.verdict) : null).filter(Boolean);
panels.versions = async box => {
  const name = h('input', {type: 'text', 'aria-label': 'Name of the version', placeholder: 'Name, such as First Submission'}), list = h('div');
  box.append(h('div', {class: 'row', style: 'margin-bottom:14px'}, name, h('button', {class: 'primary', onclick: guard(async () => { await api('save_version', {name: S.name, text: S.text, label: name.value}); panel(); })}, 'Keep This State')), list);
  if (S.cmp) { const c = S.cmp; return list.append(h('div', {class: 'row', style: 'margin-bottom:10px'}, h('button', {onclick: () => { S.cmp = null; panel(); }}, 'All Versions'), h('strong', {}, `Since "${c.label}"`), h('button', {onclick: guard(async () => { const v = await api('analyze', {name: S.name, text: c.text}); S.cmp = null; take(v); toast('Restored. You can undo this'); })}, 'Restore')), h('p', {}, `Errors: ${c.before} then, ${c.after} now`), ...(c.changes.length ? effect(c) : []), ...(c.changes.length ? changes(c.changes) : [h('p', {class: 'sub'}, 'Nothing has changed.')])); }
  const r = await api('versions', {name: S.name}).catch(e => toast(e.message)); if (!r) return;
  list.replaceChildren(h('div', {class: 'box'}, r.versions.map(v => h('div', {class: 'row'}, h('div', {style: 'flex:1'}, h('div', {}, v.label), h('small', {}, v.time.replace('T', ' '))), h('button', {onclick: guard(async () => { S.cmp = await api('version', {name: S.name, id: v.id, text: S.text}); panel(true); })}, 'Compare with Now')))));
  if (!r.versions.length) list.replaceChildren(r.commits.length ? h('p', {class: 'sub'}, 'Keep a state at a milestone to see later how the paper changed.') : empty('clock', 'No Versions', 'Keep one at a milestone to see later how the paper changed.'));
  if (r.commits.length) box.append(h('h2', {class: 'section'}, 'Commits'), h('div', {class: 'box'}, r.commits.map(v => h('div', {class: 'row'}, h('div', {style: 'flex:1;min-width:0'}, h('div', {}, v.label), h('small', {}, `${v.who}, ${v.time.replace('T', ' ')}`)), h('button', {onclick: guard(async () => { S.cmp = await api('version', {name: S.name, id: v.id, text: S.text}); panel(true); })}, 'Compare with Now')))));
  const g = r.github, put = guard(async () => { const x = await api('github', {name: S.name}); toast(x.files.length ? `Wrote ${x.files.join(' and ')}` : 'Nothing to do'); panel(); });
  if (g.root) box.append(h('div', {class: 'card', style: 'margin-top:18px'}, h('h2', {}, 'Check on GitHub'), g.on ? [h('p', {}, 'The files are in place. Once they are committed and pushed, GitHub checks the argument at every push and pull request, and says so when a conclusion got weaker.'), g.stale && h('button', {onclick: put}, 'Update to This Version of Ronri')] : [h('p', {}, 'This paper is in a git repository. Ronri can add two files to it, .github/workflows/ronri.yml and .github/ronri.pyz. After you commit and push them, GitHub checks the argument at every push and pull request, and says so when a conclusion got weaker.'), h('button', {onclick: put}, 'Add the Files')]));
};

/* ---- toolbar and start page ---- */
const verdictLine = () => { const n = S.v.errors; return n ? count(n, 'error') : S.v.programs.some(p => p.status !== 'fresh') ? 'No errors so far, programs not run' : 'No errors in form'; };
let telling = false;
function tell() {
  if (!MAC || telling) return; telling = true;
  setTimeout(() => {
    telling = false; if (!S.name) return MAC.postMessage({screen: 'home', folder: S.folder || ''});
    MAC.postMessage({screen: 'paper', title: S.name.replace(/\.tex$/, ''), subtitle: S.running ? 'Running…' : verdictLine(), tab: S.tab, views: views(), running: S.running, stoppable: !!S.now?.running, undo: !!S.undo.length, redo: !!S.redo.length, draft: !!S.draft, full: !!S.full, hides: S.v.hides.length, pdf: !!S.run?.pages.length, related: S.related, legend: !$('#legend').hidden,
      tree: (S.tree || []).map(x => ({key: x.key, title: x.title, level: x.level, note: x.note || '', hint: x.hint || '', items: x.items.map(n => ({key: n.key, id: n.id, kind: n.kind, text: n.plain, hint: n.hint || n.plain, hidden: !!n.hidden, bad: !!n.bad, on: !!n.on, mark: MARK(n.truth)}))}))});
  });
}
function bar() {
  if (MAC) return tell();
  const tool = (k, name, fn, more = {}) => h('button', {class: 'icon', title: name, 'aria-label': name, onclick: fn, ...more}, icon(k));
  $('#bar').replaceChildren(h('div', {class: 'group'}, tool('back', 'Papers', home), tool('sidebar', 'Sidebar', () => document.documentElement.classList.toggle('noside'))), h('div', {class: 'name'}, h('b', {title: S.v.title}, S.name.replace(/\.tex$/, '')), h('small', {class: S.v.errors && 'bad'}, S.running ? 'Running…' : verdictLine())), h('span', {class: 'gap'}),
    h('div', {class: 'group', id: 'tabs', role: 'tablist'}, views().map(({id, name, n}) => h('button', {role: 'tab', 'aria-selected': String(S.tab === id), onclick: () => view(id)}, name, n ? h('small', {}, String(n)) : null))),
    h('div', {class: 'group'}, tool('undo', `Undo (${KEYS[0]}Z)`, undo, {disabled: !S.undo.length}), tool('redo', `Redo (${KEYS[1]}Z)`, redo, {disabled: !S.redo.length}), tool('plus', 'Insert an object', e => insertMenu(under(e)))),
    h('div', {class: 'group'}, WEB ? h('button', {class: 'primary', title: 'The paper with everything it needs, as a zip file. It typesets with any LaTeX', onclick: () => takeAlong()}, icon('down'), 'Download') : S.now?.running ? h('button', {class: 'primary', onclick: () => act('stop')}, icon('stop'), 'Stop') : h('button', {class: 'primary', disabled: S.running, title: `Run the programs, check, then typeset (${KEYS[0]}↩)`, onclick: () => run()}, icon('play'), 'Run')));
}
async function home() {
  const box = $('#home'); if (S.name) { await look(); await chain; } if (WEB) history.replaceState(null, '', location.pathname); const r = await api('list').catch(e => ({error: e.message, files: []})); S.name = ''; S.folder = r.folder; box.hidden = false; document.title = 'Ronri'; tell();
  if (!MAC) $('#bar').replaceChildren(h('div', {class: 'name'}, h('b', {}, 'Papers'), h('small', {}, r.folder)), h('span', {class: 'gap'}), h('div', {class: 'group'}, WEB ? h('button', {onclick: e => importMenu(under(e))}, 'Import…') : null, h('button', {class: 'primary', onclick: newPaper}, 'New Paper…')));
  const examples = guard(async () => { await api('examples'); home(); }), row = f => h('button', {class: 'file', onclick: guard(async () => enter(await api(f.name.endsWith('.ronri') ? 'convert' : 'open', {name: f.name})))}, icon('doc', 24), h('span', {}, h('b', {}, f.name.replace(/\.tex$/, '')), h('small', {}, f.name.endsWith('.ronri') ? 'Convert to LaTeX' : f.name)), h('small', {}, when(f)), icon('next', 12)), when = f => new Date(f.time * 1000).toLocaleString('en-GB', {dateStyle: 'medium', timeStyle: 'short'});
  const more = [WEB && ['doc', 'Where the Papers Are', 'Only in this browser, on this computer. A browser may clear its storage, so download what you want to keep', 'Import…', e => importMenu(under(e))], r.examples && ['doc', 'Examples', WEB ? 'Five short papers to try things on. What you have here stays as it is' : 'Those not in your folder yet; your own files stay as they are', 'Add Examples', examples], (MAC || DESK) && ['doc', 'An Existing Paper', 'Choose the folder it is in. Its claims can be marked without changing a word', 'Choose Folder…', guard(async () => MAC ? MAC.postMessage({screen: 'folder'}) : api('folder'))], ['book', 'Tutorial', WEB ? 'Write a short paper, step by step. The pictures show the app for the Mac' : 'Write a short paper, step by step, with pictures', 'Open', () => tutorial()]].filter(Boolean);
  box.replaceChildren(h('div', {class: 'wide'}, r.error ? h('p', {class: 'textbad'}, r.error) : null,
    r.files.length ? h('div', {class: 'box list'}, r.files.map(f => WEB ? h('div', {class: 'filerow'}, row(f), h('button', {class: 'icon', title: `Download ${f.name}`, 'aria-label': `Download ${f.name}`, onclick: () => takeAlong(f.name)}, icon('down')), h('button', {class: 'icon', title: `Delete ${f.name}`, 'aria-label': `Delete ${f.name}`, onclick: () => dropPaper(f.name)}, icon('trash'))) : row(f)))
      : empty('doc', 'No Papers', 'A paper is one LaTeX file. Its claims, evidence and assumptions are written down, and checked like a program.', h('button', {class: 'primary', onclick: newPaper}, 'New Paper…')),
    h('div', {class: 'more'}, more.map(([k, name, text, label, fn]) => h('div', {class: 'card'}, icon(k, 26), h('div', {}, h('strong', {}, name), h('p', {}, text)), h('button', {onclick: fn}, label)))),
    WEB ? h('p', {class: 'sub', style: 'margin-top:20px'}, h('a', {href: 'licences.html', target: '_blank', rel: 'noopener'}, 'Licences')) : null));
}
/* only in a browser: files come in and go out by hand */
const takeAlong = guard(async (name = S.name) => { if (S.name) { await look(); await chain; } toast(`Downloaded ${await WEB.take(name)}`); });
function dropPaper(name) { sheet(`Delete ${name}?`, [h('p', {}, 'The paper and its versions are removed from this browser. This cannot be undone. A download holds the paper as it is now, with its pictures and data, but not the versions.')], [['Download First', async () => { await takeAlong(name); return false; }], ['Delete', guard(async () => { await WEB.drop(name); home(); }), true]]); }
const bringIn = guard(async list => { try { const {files} = await WEB.add(list); toast(files.length ? `Imported ${count(files.length, 'file')}` : 'Everything in it is here already'); } finally { if (!S.name) home(); } });
function importMenu(spot) {
  const from = more => { const f = h('input', {type: 'file', multiple: true, ...more}); f.onchange = () => f.files.length && bringIn([...f.files]); closeMenu(); f.click(); };
  menu(...spot, [h('button', {onclick: () => from({})}, 'Files or a Zip File…'), h('button', {onclick: () => from({webkitdirectory: true})}, 'A Folder…'), h('p', {}, 'Choose the paper with its pictures, tables and bibliography. They stay on this computer.')]);
}
if (WEB) {
  addEventListener('dragover', e => { if (!S.name && e.dataTransfer?.types.includes('Files')) e.preventDefault(); });
  addEventListener('drop', e => { if (!S.name && e.dataTransfer?.files.length) { e.preventDefault(); bringIn([...e.dataTransfer.files]); } });
  addEventListener('beforeunload', e => { if (S.name && (S.wait || S.saved !== S.text)) e.preventDefault(); });
}
function newPaper() {
  const name = h('input', {type: 'text', 'aria-label': 'Title', placeholder: 'Title of the paper'});
  const make = guard(async () => { const t = name.value.trim(); if (!t) { name.focus(); return false; } if (S.name) { await look(); await chain; } const v = await api('new', {name: t.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '').slice(0, 60) || 'paper', title: t}); enter(v); return true; });
  const box = sheet('New Paper', [h('p', {class: 'sub'}, 'It starts with a small skeleton that you fill in. The title also names the file.'), h('div', {class: 'field'}, h('label', {}, 'Title'), name)], [['Create', async () => await make() === true, true]]);
  name.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) box.querySelector('.primary').click(); }; name.focus();
}
function enter(v) { Object.assign(S, {name: v.name, hash: v.hash, text: v.text, saved: v.text, v, fresh: true, sel: null, aside: null, undo: [], redo: [], tab: 'map', seen: new Set(), request: null, job: null, cmp: null, adopt: null, suggestion: undefined, telling: null, told: undefined, open: new Set(), fold: null, ask: '', run: null, pics: {}, auto: true, fitted: false}); $('#home').hidden = true; $('#notice').replaceChildren(); document.title = v.name; if (WEB) history.replaceState(null, '', '#' + new URLSearchParams({f: v.name})); code.set(v.text, 0); code.view.scrollTop = 0; draw(); show(); poll(); }
/* redrawing must not lose what is being typed, or the button being pressed */
let down = false, waiting = false;
addEventListener('pointerdown', () => down = true, true);
for (const e of ['pointerup', 'pointercancel']) addEventListener(e, () => { down = false; if (waiting) setTimeout(() => { waiting = false; draw(); }); }, true);
function keep(box, fn) {
  const now = document.activeElement, fields = () => [...box.querySelectorAll('input,textarea,select,button')], at = box.contains(now) ? fields().indexOf(now) : -1;
  if (at < 0) return fn();
  const typed = /^(text|textarea)$/.test(now.type), was = [now.value, typed && now.selectionStart, typed && now.selectionEnd, now.first !== now.value]; now.onblur = null; fn();
  const next = fields()[at]; if (!next || next.type !== now.type) return;
  next.focus(); if (typed) { if (was[3]) next.value = was[0]; next.setSelectionRange(was[1], was[2]); }
}
addEventListener('focusin', e => { if (e.target !== code.area && e.target.first === undefined) e.target.first = e.target.value; });
function draw() {
  if (!S.name) return;
  if (down) { waiting = true; return; }
  code.know(Object.fromEntries(Object.values(S.v.nodes).map(n => [n.id, n.kind])));
  const marks = new Map(); finds().forEach(d => { if (!d.line) return; const m = marks.get(d.line); marks.set(d.line, {level: m?.level === 'error' ? 'error' : d.level, text: (m ? m.text + '\n' : '') + `${d.code}: ${d.msg}`}); }); code.mark(marks, veiled()); band();
  keep($('#bar'), bar); side(); status();
  if ($('#map').hidden !== (S.tab !== 'map')) return show();
  if (S.tab === 'map') { map(); keep($('#inspector'), inspector); if (S.auto) fit(); } else keep($('#panel'), panel);
}
/* a menu opens below the control that was clicked; one chosen in the Mac's own toolbar opens at the top right */
const under = ev => { const b = ev.currentTarget.getBoundingClientRect(); return [b.left, b.bottom + 6]; }, corner = () => [innerWidth - 270, 10];
async function insert(k, spot = corner()) {
  if (k === 'code') return codeMenu(spot);
  if (k !== 'figure') { const v = await commit({op: 'add_node', kind: k, after: S.sel?.node}), n = v?.nodes[v.focus]; if (n) { const at = S.text.indexOf(n.body, n.start); code.go(n.line, {focus: true, pos: at}); code.area.setSelectionRange(at, at + n.body.length); } return; }
  const f = h('input', {type: 'file', accept: '.pdf,.png,.jpg,.jpeg,.eps'}); f.onchange = guard(async () => { if (f.files[0]) await addPicture(f.files[0]); });
  menu(...spot, [h('button', {onclick: () => { closeMenu(); f.click(); }}, 'Choose a Picture…'), h('button', {onclick: () => { closeMenu(); commit({op: 'add_node', kind: 'figure', after: S.sel?.node}); }}, 'Without a Picture for Now'), h('p', {}, 'You can also drop a picture on the source.')]);
}
const insertMenu = spot => menu(...spot, Object.entries(KIND).map(([k, t]) => h('button', {title: title(HINT[k]), onclick: () => { closeMenu(); insert(k, spot); }}, glyph(k), t)));
function legend(on = $('#legend').hidden) { if (on && S.tab !== 'map') view('map'); $('#legend').hidden = !on; tell(); }
/* the controls over the map and the pages say how large, and what the other one can show */
const VIEW = {};
function controls() {
  const pdf = S.tab === 'pdf', on = S.name && (S.tab === 'map' || pdf && S.run?.pages.length); $('#zoom').hidden = !on; if (!on) return;
  const sel = S.sel, what = sel ? sel.node || (sel.attack ? 'Attack' : 'Inference') : '', run = !pdf && !S.run?.pages.length;
  VIEW.level.textContent = `${Math.round((pdf ? S.page : S.cam.k) * 100)}%`; VIEW.related.hidden = VIEW.legend.hidden = pdf; VIEW.related.setAttribute('aria-pressed', String(S.related)); VIEW.related.title = S.related ? 'Only the paths through the selection stand out. Click to show everything alike' : 'Let only the paths through the selection stand out';
  VIEW.across.hidden = !!WEB; VIEW.across.disabled = run; VIEW.across.replaceChildren(h('span', {class: what && 'verb'}, 'Show'), what && h('span', {class: 'what'}, what), pdf ? 'on Map' : 'in PDF'); VIEW.across.title = `${run ? 'Run the paper first' : `Show ${what ? 'the selection' : 'the paper'} ${pdf ? 'on the map' : 'in the PDF'}`} (${KEYS[0]}J)`;
}
function furniture() {
  const b = (k, name, fn) => h('button', {title: name, 'aria-label': name, onclick: fn}, icon(k));
  VIEW.level = h('button', {class: 'level', title: 'Zoom to Fit', onclick: zoomFit}); VIEW.across = h('button', {class: 'across', onclick: across}); VIEW.related = b('paths', 'Only Related Paths', () => setRelated()); VIEW.legend = b('help', 'Legend', () => legend());
  $('#zoom').replaceChildren(b('minus', 'Zoom Out', () => zoomBy(1 / 1.2)), VIEW.level, b('plus', 'Zoom In', () => zoomBy(1.2)), VIEW.across, VIEW.related, VIEW.legend);
  new ResizeObserver(() => $('#side').style.setProperty('--low', `${$('#inspector').offsetHeight}px`)).observe($('#inspector'));
  const row = (a, b) => [h('dt', {}, a), h('dd', {}, b)], token = (t, off, neg) => h('span', {class: `tok${off ? ' off' : ''}${neg ? ' neg' : ''}`}, t), op = t => s('svg', {width: 24, height: 24}, s('g', {class: 'op', transform: 'translate(12,12)'}, s('circle', {r: 10}), s('text', {}, t)));
  $('#legend').replaceChildren(h('h2', {}, 'Objects'), h('dl', {}, Object.keys(KIND).map(k => row(glyph(k), `${KIND[k]}: ${HINT[k]}`))), h('h2', {}, 'Arrows'), h('dl', {}, row(arrow('strict'), '=>  strict: proof or derivation'), row(arrow('empirical'), '->  empirical: supported by data'), row(arrow('conjecture'), '~>  conjecture'), row(arrow('attack'), '-x  attacks, or answers a rebuttal'), row(arrow('answers'), 'a conclusion answers a question'), row(meter(2), 'strength reached: the weakest link of the route')),
    h('h2', {}, 'Truth'), h('dl', {}, row(truth({value: 'true', basis: 'computed'}, false), 'true: computed by a test, cited, judged by a named person, or derived from what is true'), row(truth({value: 'true', basis: 'given'}, false), 'taken as true: assumed, given or observed, with nothing here that checks it'), row(truth({value: 'false'}, false), 'false: a test or a person says so'), row(truth({value: 'unknown'}, false), 'undecided')),
    h('h2', {}, 'Operations'), h('dl', {}, row(op('∧'), 'all premises are needed together'), row(glyph('formula'), 'a formula: and, or, not, xor, nor, nand, <=>, exclusive(…), one_of(…)'), row(token('A1'), 'depends on this assumption; it travels along'), row(token('A1', true), 'λ: turned into "if A1, …" and discharged'), row(token('¬R1', false, true), 'assumes that a conceded rebuttal does not apply'), row(veil(), 'hidden: in the source and the argument, but not in the printed paper'), row(h('span', {class: 'inmark still'}, '2 inside'), 'trouble in what this level of the map leaves out'), row(h('span', {class: 'unfold still'}, icon('plus')), 'shows what is inside a box')));
}
addEventListener('keydown', ev => {
  const typing = ev.target.closest?.('input,textarea,select'), cmd = ev.metaKey || ev.ctrlKey;
  if (ev.key === 'Escape') { closeMenu(); if (!$('#legend').hidden) legend(false); if (!typing && S.sel) select(null); else if (!typing && S.aside) setAside(''); }
  if (!S.name) return;
  if (cmd && ev.key === 'Enter') { ev.preventDefault(); return run(); }
  if (cmd && ev.shiftKey && ev.key.toLowerCase() === 'h' && (!typing || ev.target === code.area)) { ev.preventDefault(); return hideHere(); }
  if (cmd && ev.key.toLowerCase() === 's') { ev.preventDefault(); return look(); }
  if (cmd && ev.key.toLowerCase() === 'z' && (!typing || ev.target === code.area)) { ev.preventDefault(); return ev.shiftKey ? redo() : undo(); }
  // the menus of the apps for the Mac have these keys, and a browser its own zoom
  if (cmd && !MAC && !(DESK && /Mac/.test(navigator.platform))) {
    if (!WEB && ev.key.toLowerCase() === 'j') { ev.preventDefault(); return across(); }
    if (DESK && '+=-0'.includes(ev.key) && !ev.altKey) { ev.preventDefault(); return ev.key === '0' ? zoomFit() : zoomBy(ev.key === '-' ? 1 / 1.2 : 1.2); }
  }
  if (typing) return;
  if ((ev.key === 'Backspace' || ev.key === 'Delete') && S.sel && S.tab === 'map' && !ev.target.closest?.('button')) { ev.preventDefault(); if (S.sel.node) { if (node(S.sel.node).start >= 0) commit({op: 'delete_node', id: S.sel.node}); } else commit({op: 'delete_line', line: lineOf(S.sel)}); }
});
addEventListener('resize', () => { if (S.name && S.auto && S.tab === 'map') fit(); if (S.name && S.tab === 'pdf') sharpen(); });
/* before the app closes: finish what is being typed, and save */
window.finish = async () => { if (!S.name) return true; if (document.activeElement !== code.area) document.activeElement?.blur?.(); await look(); await queue; await chain; return !$('#notice').childElementCount && S.saved === S.text; };
/* what the menus, the toolbar and the sidebar of the Mac app ask for */
const tutorial = guard(() => WEB ? open('tutorial/index.html', '_blank', 'noopener') : api('tutorial'));
const ACTS = {
  undo: () => typingElsewhere('undo') || S.name && undo(), redo: () => typingElsewhere('redo') || S.name && redo(), run: () => run(), stop: guard(() => api('progress', {name: S.name, stop: true})), hide: () => S.name && hideHere(), home, new: newPaper, tutorial, save: () => S.name && look(), pdf: savePdf,
  view, insert: k => insert(k), go: key => { for (const x of S.tree || []) for (const y of [x, ...x.items]) if (y.key === key) return y.go(); }, draft: () => { S.draft = !S.draft; tell(); if (S.tab === 'pdf') panel(true); }, full: () => { S.full = !S.full; tell(); if (S.tab === 'pdf') panels.pdfbar?.(); if (S.run) run(); },
  in: () => zoomBy(1.2), out: () => zoomBy(1 / 1.2), fit: () => zoomFit(), across, related: () => setRelated(), legend: () => legend()
};
function typingElsewhere(how) { const e = document.activeElement; if (!e?.matches('input,textarea') || e === code.area) return false; document.execCommand(how); return true; }
const act = window.act = (what, arg) => { if (document.querySelector('dialog[open]') && !['undo', 'redo'].includes(what)) return; closeMenu(); return ACTS[what]?.(arg); };
if (MAC) MAC.postMessage({screen: 'start', kinds: Object.keys(KIND).map(k => ({kind: k, name: KIND[k], svg: `<svg xmlns="http://www.w3.org/2000/svg" width="22" height="16" viewBox="-1 -1.5 22 16"><g fill="none" stroke="#000" stroke-width="1.4" stroke-linejoin="round">${[...glyph(k).children].map(p => `<path d="${p.getAttribute('d')}"/>`).join('')}</g></svg>`}))});
furniture();
hash.get('f') ? api('open', {name: hash.get('f')}).then(enter, e => { home(); toast(e.message); }) : home();

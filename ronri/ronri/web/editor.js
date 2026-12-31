'use strict';
/* The source editor: a plain textarea on top of a coloured copy of its text. */
const ENV = {question: 'question', given: 'given', assumption: 'assume', evidence: 'evidence', claim: 'claim', hypothesis: 'hypothesis', rebuttal: 'rebuttal', conclusion: 'conclusion', figure: 'figure', table: 'table', equation: 'equation', align: 'equation', gather: 'equation'};
const esc = t => t.replace(/[&<>"]/g, c => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;'}[c]));
const LOGIC = /(#.*|(?<!\\)%.*)|("[^"]*")|(\.\.\.|<[=\-~]>|[=\-~]>|-x(?=\s)|[∧=<>+*/])|((?<![\w:.\-])(?:lambda|from|import|def|class|assert|if|elif|else|for|in|pass|xor|nor|nand|iff|one_of|exclusive|equivalent|code|run|basis|unit(?=\s)|true|false|when|return|as|and|or|not)(?![\w:.\-]))|([\p{L}_](?:[\p{L}\p{N}_:.\-]*[\p{L}\p{N}_])?)|(\d+(?:\.\d+)?)/gu;
const TEX = /(%.*)|\\(begin|end)(\s*\{)([^{}]*)(\})(\[(?:[^\[\]]|\[[^\]]*\])*\])?(?:(\{)([^{}]*)(\}))?|\\(states|beat(?:\[(?:[^\[\]{}]|\{[^{}]*\})*\])?|label|(?:[cC]|auto|name|eq|page)?ref)(\s*\{)([^{}]*)(\})|\\(val)(\s*\{)([^{}]*)(\})|(\\(?:sub)*section\*?|\\title|\\chapter)|(\\[a-zA-Z@]+\*?|\\.)|(\$[^$]*\$)|([{}])/g;

class CodeEditor {
  constructor(host, on) {
    this.on = on; this.rows = []; this.kinds = {}; this.marks = new Map(); this.veil = new Set(); this.band = [0, -1]; this.words = () => [];
    this.view = document.createElement('div'); this.view.className = 'code';
    this.back = document.createElement('div'); this.back.className = 'back'; this.back.setAttribute('aria-hidden', 'true');
    this.area = document.createElement('textarea'); Object.assign(this.area, {spellcheck: false, autocapitalize: 'off', autocomplete: 'off'}); this.area.setAttribute('aria-label', 'LaTeX source'); this.area.setAttribute('autocorrect', 'off');
    this.pop = document.createElement('div'); this.pop.className = 'pop'; this.pop.hidden = true; this.pop.setAttribute('role', 'listbox');
    const page = document.createElement('div'); page.className = 'whole'; page.append(this.back, this.area, this.pop); this.view.append(page); host.append(this.view);
    this.area.addEventListener('input', () => { this.paint(); this.on.change(this.area.value); this.show(); this.offer(); });
    this.area.addEventListener('keydown', ev => this.key(ev));
    this.area.addEventListener('beforeinput', ev => { if (ev.inputType === 'historyUndo' || ev.inputType === 'historyRedo') { ev.preventDefault(); this.on.undo(ev.inputType === 'historyRedo'); } });
    this.area.addEventListener('blur', () => setTimeout(() => this.pop.hidden = true, 150));
    document.addEventListener('selectionchange', () => { if (document.activeElement === this.area && this.last !== this.area.selectionStart) { this.last = this.area.selectionStart; this.on.cursor(this.last); } });
    this.back.addEventListener('click', ev => { const row = ev.target.closest('.ln'); if (row) this.on.gutter(+row.dataset.n, ev); });
    for (const e of ['dragover', 'drop']) this.view.addEventListener(e, ev => { const f = [...(ev.dataTransfer?.files || [])]; if (ev.dataTransfer?.types.includes('Files')) { ev.preventDefault(); if (e === 'drop' && f.length) this.on.drop(f); } });
  }
  get text() { return this.area.value; }
  get caret() { return this.area.selectionStart; }
  set(text, caret) {
    if (text !== this.area.value) { const top = this.view.scrollTop, at = caret ?? Math.min(this.area.selectionStart, text.length); this.area.value = text; this.area.setSelectionRange(at, at); this.last = at; this.paint(); this.view.scrollTop = top; }
    else if (caret !== undefined) this.area.setSelectionRange(caret, caret);
    this.pop.hidden = true;
  }
  /* ---- colours ---- */
  name(id) { const k = this.kinds[id]; return `<span class="${k ? 'id' : 'id un'}"${k ? ` style="--c:var(--${k})"` : ''}>${esc(id)}</span>`; }
  names(t) { return t.replace(/[^,\s]+|[,\s]+/g, x => /[,\s]/.test(x) ? x : this.name(x)); }
  logic(t) {
    let out = '', i = 0;
    for (const m of t.matchAll(LOGIC)) {
      out += esc(t.slice(i, m.index)); i = m.index + m[0].length;
      out += m[1] ? `<span class="cm">${esc(m[1])}</span>` : m[2] ? `<span class="st">${esc(m[2])}</span>` : m[3] ? `<span class="ar">${esc(m[3])}</span>` : m[4] ? `<span class="kw">${m[4]}</span>` : m[5] ? (this.kinds[m[5]] ? this.name(m[5]) : esc(m[5])) : `<span class="nu">${m[0]}</span>`;
    }
    return out + esc(t.slice(i));
  }
  tex(t) {
    const part = t.match(/^(.*?)( ?)(%%% (?:from|to) here: \S.*)$/); if (part) return this.tex(part[1]) + part[2] + `<span class="part">${esc(part[3])}</span>`;
    let out = '', i = 0; const g = (c, x) => `<span class="${c}">${esc(x)}</span>`;
    for (const m of t.matchAll(TEX)) {
      out += esc(t.slice(i, m.index)); i = m.index + m[0].length;
      if (m[1]) out += g('cm', m[1]);
      else if (m[2]) {
        const k = ENV[m[4].replace('*', '')], own = k && m[2] === 'begin' && m[8] !== undefined;
        out += g('kw', '\\' + m[2]) + esc(m[3]) + (k ? `<span class="en" style="--c:var(--${k})">${esc(m[4])}</span>` : g(m[4] === 'logic' || /^(ronri)?story$/.test(m[4]) ? 'ar' : 'en0', m[4])) + esc(m[5]) + (m[6] ? (own ? '[' + this.logic(m[6].slice(1, -1)) + ']' : esc(m[6])) : '') + (m[7] ? esc(m[7]) + (own ? this.name(m[8]) : esc(m[8])) + esc(m[9]) : '');
      } else if (m[10]) out += g('kw', '\\' + m[10]) + esc(m[11]) + this.names(m[12]) + esc(m[13]);
      else if (m[14]) out += g('kw', '\\val') + esc(m[15]) + this.logic(m[16]) + esc(m[17]);
      else if (m[18]) out += g('se', m[18]); else if (m[19]) out += g('co', m[19]); else if (m[20]) out += g('ma', m[20]); else out += g('br', m[21]);
    }
    return out + esc(t.slice(i));
  }
  html(t, state) {
    const at = state ? t.indexOf(`\\end{${state}}`) : -1;
    if (state && at < 0) return [state === 'logic' ? this.logic(t) : `<span class="cm">${esc(t)}</span>`, state];
    const rest = state ? t.slice(at) : t, open = rest.match(/^[^%]*\\begin\{(logic|verbatim|lstlisting|comment)\}(?![\s\S]*\\end\{\1\})/);
    return [(state ? (state === 'logic' ? this.logic(t.slice(0, at)) : esc(t.slice(0, at))) : '') + this.tex(rest), open ? open[1] : ''];
  }
  paint(all) {
    const lines = this.area.value.split('\n'), rows = this.rows; let a = 0, b = 0;
    if (!all) { while (a < rows.length && a < lines.length && rows[a].text === lines[a]) a++; while (b < rows.length - a && b < lines.length - a && rows[rows.length - 1 - b].text === lines[lines.length - 1 - b]) b++; }
    const old = rows.splice(a, rows.length - a - b, ...lines.slice(a, lines.length - b).map(text => ({text, el: document.createElement('div')})));
    old.forEach(r => r.el.remove());
    let state = a ? rows[a - 1].out : '';
    const fresh = document.createDocumentFragment(), stop = rows.length - b;
    for (let i = a; i < rows.length; i++) {
      const r = rows[i]; if (i >= stop && r.in === state) break;
      const [html, out] = this.html(r.text, state); r.in = state; r.out = state = out; r.el.innerHTML = html || '<br>'; if (i < stop) fresh.append(r.el);
    }
    this.back.insertBefore(fresh, rows[stop]?.el || null);
    if (old.length !== stop - a || all || old.length) this.dress(old.length === stop - a && !all ? a : 0, old.length === stop - a && !all ? stop : rows.length);
  }
  dress(from = 0, to = this.rows.length) {
    for (let i = from; i < to; i++) {
      const m = this.marks.get(i + 1), e = this.rows[i].el, cls = 'ln' + (m ? ' ' + m.level : '') + (i + 1 >= this.band[0] && i + 1 <= this.band[1] ? ' in' : '') + (this.veil.has(i + 1) ? ' hid' : '') + (/%%% (?:from|to) here: \S/.test(this.rows[i].text) ? ' file' : '');
      if (e.className !== cls) e.className = cls; e.dataset.n = i + 1; const t = m ? m.text : ''; if (e.title !== t) e.title = t;
    }
  }
  know(kinds) { const now = JSON.stringify(kinds); if (now !== this.known) { this.known = now; this.kinds = kinds; this.paint(true); } }
  mark(marks, veil = new Set()) { this.marks = marks; this.veil = veil; this.dress(); }
  highlight(a, b) { this.band = [a, b]; this.dress(); }
  /* ---- places ---- */
  line(pos = this.caret) { let n = 1; const t = this.area.value; for (let i = t.indexOf('\n'); i >= 0 && i < pos; i = t.indexOf('\n', i + 1)) n++; return n; }
  start(line) { let p = 0; for (let i = 0; i < line - 1 && i < this.rows.length - 1; i++) p += this.rows[i].text.length + 1; return p; }
  go(line, {focus = false, pos} = {}) {
    const e = this.rows[Math.min(line, this.rows.length) - 1]?.el; if (!e) return;
    const top = e.offsetTop, H = this.view.clientHeight; if (top < this.view.scrollTop + 20 || top + e.offsetHeight > this.view.scrollTop + H - 40) this.view.scrollTo({top: Math.max(0, top - H / 3), behavior: matchMedia('(prefers-reduced-motion:reduce)').matches ? 'auto' : 'smooth'});
    if (focus) { const p = pos ?? this.start(line); this.area.focus({preventScroll: true}); this.area.setSelectionRange(p, p); }
  }
  rect() {
    const n = this.line(), row = this.rows[n - 1]?.el; if (!row) return null; let left = this.caret - this.start(n);
    const walk = document.createTreeWalker(row, NodeFilter.SHOW_TEXT), r = document.createRange(); let t;
    while ((t = walk.nextNode())) { if (left <= t.length) { r.setStart(t, left); r.setEnd(t, left); const b = r.getClientRects()[0]; if (b) return b; break; } left -= t.length; }
    const b = row.getBoundingClientRect(); return {left: b.left + 52, top: b.top, bottom: b.top + 21};
  }
  show() { const r = this.rect(), v = this.view.getBoundingClientRect(); if (!r) return; if (r.bottom > v.bottom - 24) this.view.scrollTop += r.bottom - v.bottom + 48; else if (r.top < v.top + 8) this.view.scrollTop -= v.top + 30 - r.top; }
  replace(a, b, text, caret) { this.area.focus({preventScroll: true}); this.area.setRangeText(text, a, b, 'end'); if (caret !== undefined) this.area.setSelectionRange(caret, caret); this.paint(); this.on.change(this.area.value); this.show(); }
  /* ---- keys and completion ---- */
  key(ev) {
    if (ev.isComposing) return;
    if (!this.pop.hidden) {
      const n = this.pop.children.length;
      if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') { ev.preventDefault(); this.pick = (this.pick + (ev.key === 'ArrowDown' ? 1 : n - 1)) % n; return this.light(); }
      if (ev.key === 'Enter' && !ev.metaKey && !ev.ctrlKey || ev.key === 'Tab') { ev.preventDefault(); return this.accept(this.pick); }
      if (ev.key === 'Escape') { ev.stopPropagation(); this.pop.hidden = true; return; }
      if (/^(Arrow|Home|End|Page)/.test(ev.key)) this.pop.hidden = true;
    }
    const {selectionStart: a, selectionEnd: b, value: t} = this.area;
    if (ev.key === 'Tab' && !ev.shiftKey) { ev.preventDefault(); this.replace(a, b, '  '); }
    if (ev.key === 'Enter' && !ev.metaKey && !ev.ctrlKey && !ev.shiftKey) { const lead = t.slice(t.lastIndexOf('\n', a - 1) + 1, a).match(/^[ \t]*/)[0]; if (lead) { ev.preventDefault(); this.replace(a, b, '\n' + lead); } }
    if (ev.key === '/' && (ev.metaKey || ev.ctrlKey)) {
      ev.preventDefault(); const from = t.lastIndexOf('\n', a - 1) + 1, to = t.indexOf('\n', b) < 0 ? t.length : t.indexOf('\n', b), lines = t.slice(from, to).split('\n'), off = lines.every(x => !x.trim() || /^\s*%/.test(x));
      this.replace(from, to, lines.map(x => off ? x.replace(/^(\s*)% ?/, '$1') : x.trim() ? '% ' + x : x).join('\n'));
    }
  }
  offer() {
    const p = this.caret, before = this.area.value.slice(Math.max(0, p - 600), p), row = this.rows[this.line() - 1], got = this.area.selectionEnd === p && this.words(before, row?.in === 'logic' && !/\\end\{logic\}/.test(before.split('\n').pop()));
    if (!got || !got.list.length || got.list.length === 1 && got.list[0].text === got.word) { this.pop.hidden = true; return; }
    this.list = got.list.slice(0, 9); this.word = got.word; this.pick = 0;
    this.pop.replaceChildren(...this.list.map((x, i) => { const e = document.createElement('div'); e.setAttribute('role', 'option'); if (x.icon) e.append(x.icon); const b = document.createElement('b'); b.textContent = x.text; const s = document.createElement('small'); s.textContent = x.hint || ''; e.append(b, s); e.onpointerdown = ev => { ev.preventDefault(); this.accept(i); }; return e; }));
    const r = this.rect(), v = this.view.getBoundingClientRect(); this.pop.hidden = false; this.light();
    const low = r.bottom + this.pop.offsetHeight + 8 > v.bottom; this.pop.style.left = Math.max(4, Math.min(r.left - v.left, v.width - this.pop.offsetWidth - 12)) + 'px'; this.pop.style.top = (low ? r.top - this.pop.offsetHeight - 3 : r.bottom + 3) - v.top + this.view.scrollTop + 'px';
  }
  light() { [...this.pop.children].forEach((e, i) => e.setAttribute('aria-selected', String(i === this.pick))); }
  accept(i) {
    const x = this.list[i], a = this.caret - this.word.length, text = x.insert ?? x.text, at = text.indexOf('\u0000'), after = this.area.value[this.caret]; let b = this.caret; if (x.closes && after === '}') b++;
    this.pop.hidden = true; this.replace(a, b, text.replace('\u0000', ''), at < 0 ? undefined : a + at); this.pop.hidden = true;
  }
}

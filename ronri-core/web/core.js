'use strict';
/* What the server of the Mac app does, inside the page: the checker as WebAssembly, and the papers in the storage of this browser.
   Nothing leaves the computer; the page is not even allowed to connect to another address. */
class Core {
  constructor(module) { this.module = module; this.start(); }
  start() { this.x = new WebAssembly.Instance(this.module, {}).exports; }
  give(data) { const at = this.x.room(data.length); new Uint8Array(this.x.memory.buffer, at, data.length).set(data); return [at, data.length]; }
  taken(at) { return new Uint8Array(this.x.memory.buffer, at, this.x.length()).slice(); }
  put(name, data, time) { this.x.put(...this.give(new TextEncoder().encode(name)), ...this.give(data), time); }
  get(name) { return this.taken(this.x.get(...this.give(new TextEncoder().encode(name)))); }
  call(ask) { return JSON.parse(new TextDecoder().decode(this.taken(this.x.call(...this.give(new TextEncoder().encode(JSON.stringify(ask))))))); }
}

/* ---- zip files: enough to take a paper along, and to bring one in ---- */
const CRC = Array.from({length: 256}, (_, n) => { for (let k = 0; k < 8; k++) n = n & 1 ? 0xedb88320 ^ n >>> 1 : n >>> 1; return n >>> 0; });
const crc = data => { let c = ~0; for (const b of data) c = CRC[(c ^ b) & 255] ^ c >>> 8; return ~c >>> 0; };
function zip(files, now = new Date()) {
  const day = (now.getFullYear() - 1980) << 9 | now.getMonth() + 1 << 5 | now.getDate(), time = now.getHours() << 11 | now.getMinutes() << 5 | now.getSeconds() >> 1;
  const out = [], list = []; let at = 0;
  const bytes = (...xs) => { const v = new DataView(new ArrayBuffer(xs.reduce((n, x) => n + x[1], 0))); let i = 0; for (const [x, n] of xs) { n === 2 ? v.setUint16(i, x, true) : v.setUint32(i, x, true); i += n; } return new Uint8Array(v.buffer); };
  for (const [name, data] of files) {
    const n = new TextEncoder().encode(name), same = [[20, 2], [0x800, 2], [0, 2], [time, 2], [day, 2], [crc(data), 4], [data.length, 4], [data.length, 4], [n.length, 2], [0, 2]];
    const head = bytes([0x04034b50, 4], ...same); out.push(head, n, data);
    list.push(bytes([0x02014b50, 4], [20, 2], ...same, [0, 2], [0, 2], [0, 2], [0, 4], [at, 4]), n); at += head.length + n.length + data.length;
  }
  const size = list.reduce((n, x) => n + x.length, 0);
  return new Blob([...out, ...list, bytes([0x06054b50, 4], [0, 4], [files.length, 2], [files.length, 2], [size, 4], [at, 4], [0, 2])], {type: 'application/zip'});
}
async function unzip(data) {
  const v = new DataView(data.buffer, data.byteOffset, data.length), out = []; let end = data.length - 22;
  while (end >= 0 && v.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw new Error('This zip file cannot be read');
  let at = v.getUint32(end + 16, true), total = 0;
  for (let k = v.getUint16(end + 10, true); k > 0; k--) {
    if (at + 46 > data.length || v.getUint32(at, true) !== 0x02014b50) throw new Error('This zip file cannot be read');
    const how = v.getUint16(at + 10, true), packed = v.getUint32(at + 20, true), size = v.getUint32(at + 24, true), n = v.getUint16(at + 28, true), from = v.getUint32(at + 42, true);
    const name = new TextDecoder().decode(data.subarray(at + 46, at + 46 + n)); at += 46 + n + v.getUint16(at + 30, true) + v.getUint16(at + 32, true);
    if (name.endsWith('/')) continue;
    total += size; if (total > 200e6) throw new Error('This zip file is too large');
    const start = from + 30 + v.getUint16(from + 26, true) + v.getUint16(from + 28, true), part = data.slice(start, start + packed);
    if (how !== 0 && how !== 8) throw new Error(`${name} is packed in a way that cannot be read here`);
    if (!how) { out.push([name, part]); continue; }
    const read = new Blob([part]).stream().pipeThrough(new DecompressionStream('deflate-raw')).getReader(), got = new Uint8Array(size); let i = 0;
    for (;;) { const {done, value} = await read.read(); if (done) break; if (i + value.length > size) throw new Error('This zip file cannot be read'); got.set(value, i); i += value.length; }
    out.push([name, got.subarray(0, i)]);
  }
  return out;
}

if (typeof module !== 'undefined') module.exports = {Core, zip, unzip};
else window.ronri = (() => {
  const files = new Map(), done = r => new Promise((ok, no) => { r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
  let core, db, seen = -1;
  const EXAMPLES = ['fall.csv', 'fall.py', 'fall.tex', 'pendulum.tex', 'plain.tex', 'references.bib', 'sleep-broken.tex', 'sleep-recall.pdf', 'sleep.csv', 'sleep.py', 'sleep.tex', 'sleep_figure.py', '.ronri/fall/code.json', '.ronri/sleep/code.json'];
  const load = async path => { const r = await fetch(path); if (!r.ok) throw new Error(`${path} could not be loaded`); return new Uint8Array(await r.arrayBuffer()); };

  /* the storage: one entry for every file, and a count of the changes, so that another tab notices them */
  const ready = (async () => {
    const [module] = await Promise.all([load('ronri.wasm').then(x => WebAssembly.compile(x)), (async () => {
      const ask = indexedDB.open('ronri', 1); ask.onupgradeneeded = () => { ask.result.createObjectStore('files'); ask.result.createObjectStore('about'); };
      db = await done(ask).catch(() => { throw new Error('This browser does not let the page keep files. It may be a private window'); });
      db.onversionchange = () => db.close();
    })()]);
    core = new Core(module);
  })();
  ready.catch(() => { });
  function fill() { core.start(); for (const [name, x] of files) core.put(name, x.data, x.time); }
  async function sync() {
    const t = db.transaction(['files', 'about']), n = await done(t.objectStore('about').get('changes')) || 0; if (n === seen) return;
    const all = t.objectStore('files'), [keys, vals] = await Promise.all([done(all.getAllKeys()), done(all.getAll())]);
    files.clear(); keys.forEach((k, i) => files.set(k, vals[i])); seen = n; fill();
  }
  /* new: name to {data, time}, or null for a file that goes */
  async function keep(changes) {
    if (!changes.size) return;
    try {
      const t = db.transaction(['files', 'about'], 'readwrite'), end = new Promise((ok, no) => { t.oncomplete = ok; t.onabort = t.onerror = () => no(t.error); }), all = t.objectStore('files');
      for (const [name, x] of changes) x ? all.put(x, name) : all.delete(name);
      t.objectStore('about').put(seen + 1, 'changes'); await end;
    } catch (e) { fill(); throw new Error(e?.name === 'QuotaExceededError' ? 'The storage of this browser is full' : 'This browser did not keep the file'); }
    seen++; for (const [name, x] of changes) x ? files.set(name, x) : files.delete(name);
  }
  /* one after the other, in all tabs together */
  let line = Promise.resolve();
  const alone = fn => navigator.locks ? navigator.locks.request('ronri', fn) : line = line.then(fn, fn);
  const two = n => String(n).padStart(2, 0);
  function ask(call, body) {
    const d = new Date(), rand = [...crypto.getRandomValues(new Uint8Array(8))].map(x => x.toString(16).padStart(2, 0)).join('');
    const now = `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
    try { return core.call({call, body, now, rand, time: d / 1000}); }
    catch (e) { console.error(e); fill(); throw new Error('The checker failed on this text. What was saved is safe: undo the last step and go on'); }
  }
  async function call(path, body = {}) {
    await ready;
    if (path === 'analyze' || path === 'op') { if (seen < 0) await alone(sync); const r = ask(path, body); if (r.error) throw new Error(r.error); return r.out; } // only looks
    if (path === 'examples') return bring(await Promise.all(EXAMPLES.map(async x => [x, await load('examples/' + x.replace('.ronri', 'results'))])), {quiet: true});
    return alone(async () => {
      await sync(); const r = ask(path, body), time = Date.now() / 1000;
      await keep(new Map(r.changed.map(([name, there]) => [name, there ? {data: core.get(name), time} : null])));
      if (r.error) throw new Error(r.error);
      if (path === 'list') { r.out.examples = EXAMPLES.some(x => x.endsWith('.tex') && !files.has(x)); r.out.folder = 'Kept in this browser'; }
      return r.out;
    });
  }

  /* ---- bringing in and taking along ---- */
  const usable = name => name.length < 300 && !name.split('/').some((p, i) => !p || p === '..' || p === '__MACOSX' || /[\\\0:]/.test(p) || p.startsWith('.') && !(i === 0 && p === '.ronri'));
  /* files that are here already with other contents are named, never overwritten */
  const bring = (list, {quiet} = {}) => ready.then(() => alone(async () => {
    await sync(); const time = Date.now() / 1000, fresh = new Map(), other = [];
    for (const [name, data] of list) {
      if (!usable(name)) continue; const x = files.get(name);
      if (!x) fresh.set(name, {data, time}); else if (x.data.length !== data.length || x.data.some((b, i) => b !== data[i])) other.push(name);
    }
    await keep(fresh); for (const [name, x] of fresh) core.put(name, x.data, x.time);
    if (!quiet && other.length) throw new Error(`Already here with another content, and left as they are: ${other.slice(0, 5).join(', ')}${other.length > 5 ? ' and more' : ''}`);
    return {files: [...fresh.keys()]};
  }));
  async function add(chosen) {
    const list = [];
    for (const f of chosen) {
      const data = new Uint8Array(await f.arrayBuffer()), name = (f.webkitRelativePath || f.name).normalize();
      if (/\.zip$/i.test(name)) list.push(...await unzip(data)); else list.push([name, data]);
    }
    /* a folder that was chosen, or is all there is in the zip, is left out of the names */
    const top = list[0]?.[0].split('/')[0] + '/', bare = list.length && list.every(([n]) => n.startsWith(top) || n.startsWith('__MACOSX')) && top !== '.ronri/' ? list.map(([n, d]) => [n.startsWith(top) ? n.slice(top.length) : n, d]) : list;
    return bring(bare);
  }
  async function take(name) {
    const {files: names} = await call('parts', {name}), one = name.replace(/^.*\//, '').replace(/\.\w+$/, '');
    const url = URL.createObjectURL(zip(names.map(n => [n, files.get(n).data]))), a = Object.assign(document.createElement('a'), {href: url, download: one + '.zip'});
    document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(url), 60000); return one + '.zip';
  }
  return {call, add, take, drop: name => call('delete', {name})};
})();
